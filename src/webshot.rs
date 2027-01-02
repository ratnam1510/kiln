//! Headless and live interactive webpage rendering inside the terminal.
//!
//! Static previews (`render_file`) capture a single PNG via a tiny Swift `WKWebView`
//! helper on macOS (or headless Chromium elsewhere). Live interactive sessions (`LiveWeb`)
//! keep that lightweight `WKWebView` worker alive over JSON-line IPC so both local `.html`
//! files and `http://localhost:...` dev servers render, click, scroll, type, resize, and
//! live-reload directly inside kiln's side panel with zero Electron/Chromium bloat.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::text::Line;
use tokio::sync::mpsc::UnboundedSender;

#[cfg(target_os = "macos")]
const SWIFT_VERSION: &str = "v1";
#[cfg(target_os = "macos")]
const LIVE_SWIFT_VERSION: &str = "v4";

pub const DESKTOP_SIZE: (u32, u32) = (1200, 760);
pub const MOBILE_SIZE: (u32, u32) = (390, 844);

#[cfg(target_os = "macos")]
const WEBSHOT_SWIFT: &str = r#"
import Cocoa
import WebKit

let args = CommandLine.arguments
guard args.count >= 4 else {
    fputs("usage: kiln-webshot <html_path> <out_png> <width> [min_height]\n", stderr)
    exit(2)
}
let htmlPath = args[1]
let outPath = args[2]
let width = CGFloat(Double(args[3]) ?? 1200)
let defaultH = CGFloat(args.count > 4 ? (Double(args[4]) ?? 760) : 760)

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)

final class Shot: NSObject, WKNavigationDelegate {
    let web: WKWebView
    let win: NSWindow
    let outPath: String
    let width: CGFloat
    let defaultH: CGFloat
    var finished = false

    init(htmlPath: String, outPath: String, width: CGFloat, defaultH: CGFloat) {
        self.outPath = outPath
        self.width = width
        self.defaultH = defaultH
        let cfg = WKWebViewConfiguration()
        cfg.websiteDataStore = .nonPersistent()
        cfg.preferences.setValue(true, forKey: "allowFileAccessFromFileURLs")
        self.web = WKWebView(frame: NSRect(x: 0, y: 0, width: width, height: defaultH), configuration: cfg)
        self.win = NSWindow(
            contentRect: NSRect(x: -10000, y: -10000, width: width, height: defaultH),
            styleMask: [.borderless],
            backing: .buffered,
            defer: false
        )
        self.win.contentView = self.web
        super.init()
        self.web.navigationDelegate = self
        let fileURL = URL(fileURLWithPath: htmlPath)
        self.web.loadFileURL(fileURL, allowingReadAccessTo: fileURL.deletingLastPathComponent())
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        // Let synchronous JS boot + CSS layout settle.
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.22) {
            webView.evaluateJavaScript("Math.max(document.body ? document.body.scrollHeight : 0, document.documentElement ? document.documentElement.scrollHeight : 0)") { res, _ in
                let rawH = (res as? NSNumber)?.doubleValue ?? Double(self.defaultH)
                let h = CGFloat(min(max(rawH, Double(self.defaultH)), 3200.0))
                self.win.setContentSize(NSSize(width: self.width, height: h))
                self.web.frame = NSRect(x: 0, y: 0, width: self.width, height: h)
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.10) {
                    let sc = WKSnapshotConfiguration()
                    sc.rect = CGRect(x: 0, y: 0, width: self.width, height: h)
                    sc.snapshotWidth = NSNumber(value: Double(self.width))
                    webView.takeSnapshot(with: sc) { image, err in
                        guard let image = image,
                              let tiff = image.tiffRepresentation,
                              let rep = NSBitmapImageRep(data: tiff),
                              let png = rep.representation(using: .png, properties: [:]) else {
                            fputs("snapshot failed: \(String(describing: err))\n", stderr)
                            exit(1)
                        }
                        do {
                            try png.write(to: URL(fileURLWithPath: self.outPath))
                            self.finished = true
                            exit(0)
                        } catch {
                            fputs("write failed: \(error)\n", stderr)
                            exit(1)
                        }
                    }
                }
            }
        }
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        fputs("navigation failed: \(error)\n", stderr)
        exit(1)
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        fputs("provisional failed: \(error)\n", stderr)
        exit(1)
    }
}

let shot = Shot(htmlPath: htmlPath, outPath: outPath, width: width, defaultH: defaultH)
withExtendedLifetime(shot) {
    DispatchQueue.main.asyncAfter(deadline: .now() + 12.0) {
        if !shot.finished {
            fputs("timeout\n", stderr)
            exit(1)
        }
    }
    app.run()
}
"#;

#[cfg(target_os = "macos")]
const WEB_LIVE_SWIFT: &str = r#"
import Cocoa
import Foundation
import ImageIO
import UniformTypeIdentifiers
import WebKit

let args = CommandLine.arguments
let initW = CGFloat(args.count > 1 ? (Double(args[1]) ?? 1200) : 1200)
let initH = CGFloat(args.count > 2 ? (Double(args[2]) ?? 760) : 760)

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)

let outLock = NSLock()
let outHandle = FileHandle.standardOutput

func writeAll(_ bytes: Data) {
    bytes.withUnsafeBytes { raw in
        guard let base = raw.baseAddress else { return }
        var off = 0
        let total = raw.count
        while off < total {
            let n = fwrite(base.advanced(by: off), 1, total - off, stdout)
            if n <= 0 { break }
            off += n
        }
    }
}

func emitJson(_ dict: [String: Any]) {
    guard JSONSerialization.isValidJSONObject(dict),
          let data = try? JSONSerialization.data(withJSONObject: dict, options: []) else { return }
    var hdr = Data(count: 5)
    hdr[0] = 0x4A // 'J'
    let len = UInt32(data.count).bigEndian
    withUnsafeBytes(of: len) { hdr.replaceSubrange(1..<5, with: $0) }
    outLock.lock()
    writeAll(hdr)
    writeAll(data)
    fflush(stdout)
    outLock.unlock()
}

func emitFrame(_ dict: [String: Any], png: Data) {
    guard JSONSerialization.isValidJSONObject(dict),
          let meta = try? JSONSerialization.data(withJSONObject: dict, options: []) else { return }
    var hdr = Data(count: 9)
    hdr[0] = 0x46 // 'F'
    let mLen = UInt32(meta.count).bigEndian
    let pLen = UInt32(png.count).bigEndian
    withUnsafeBytes(of: mLen) { hdr.replaceSubrange(1..<5, with: $0) }
    withUnsafeBytes(of: pLen) { hdr.replaceSubrange(5..<9, with: $0) }
    outLock.lock()
    writeAll(hdr)
    writeAll(meta)
    writeAll(png)
    fflush(stdout)
    outLock.unlock()
}

func encodePngFast(_ image: NSImage) -> Data? {
    var rect = CGRect(origin: .zero, size: image.size)
    guard let cg = image.cgImage(forProposedRect: &rect, context: nil, hints: nil) else {
        guard let tiff = image.tiffRepresentation,
              let rep = NSBitmapImageRep(data: tiff) else { return nil }
        return rep.representation(using: .png, properties: [:])
    }
    let out = NSMutableData()
    guard let dest = CGImageDestinationCreateWithData(out, UTType.png.identifier as CFString, 1, nil) else { return nil }
    CGImageDestinationAddImage(dest, cg, nil)
    guard CGImageDestinationFinalize(dest) else { return nil }
    return out as Data
}

func fnv1a64(_ data: Data) -> UInt64 {
    var h: UInt64 = 0xcbf29ce484222325
    data.withUnsafeBytes { raw in
        for b in raw {
            h ^= UInt64(b)
            h &*= 0x100000001b3
        }
    }
    return h
}

let USER_SCRIPT = """
(function() {
  if (window.__kilnLiveInstalled) return;
  window.__kilnLiveInstalled = true;
  window.__kilnLastPt = { x: Math.round(window.innerWidth / 2), y: Math.round(window.innerHeight / 2) };
  var hoverEl = null;
  function post(msg) {
    try { window.webkit.messageHandlers.kiln.postMessage(msg); } catch (_) {}
  }
  function isEditable(el) {
    if (!el) return false;
    var tag = (el.tagName || '').toLowerCase();
    if (tag === 'textarea') return !el.readOnly && !el.disabled;
    if (tag === 'input') {
      var t = (el.type || 'text').toLowerCase();
      return !['checkbox','radio','button','submit','reset','file','range','color','hidden'].includes(t) && !el.readOnly && !el.disabled;
    }
    return !!el.isContentEditable;
  }
  function notifyFocus() {
    post({ kind: 'focus', input: isEditable(document.activeElement) });
  }
  document.addEventListener('focusin', notifyFocus, true);
  document.addEventListener('focusout', function() { setTimeout(notifyFocus, 0); }, true);

  var mutTimer = 0;
  function scheduleDom() {
    if (mutTimer) return;
    mutTimer = setTimeout(function() { mutTimer = 0; post({ kind: 'dom' }); }, 16);
  }
  if (window.MutationObserver) {
    var obs = new MutationObserver(scheduleDom);
    obs.observe(document.documentElement, { childList: true, subtree: true, attributes: true, characterData: true });
  }
  window.addEventListener('resize', scheduleDom);
  window.addEventListener('scroll', scheduleDom, true);
  window.addEventListener('load', scheduleDom);

  // Lightweight animation frame pump only while CSS animations/transitions run.
  var animRaf = 0;
  function hasActiveAnims() {
    try {
      if (!document.getAnimations) return false;
      return document.getAnimations({ subtree: true }).some(function(a) { return a.playState === 'running'; });
    } catch (_) { return false; }
  }
  function tickAnims() {
    animRaf = 0;
    post({ kind: 'dom' });
    if (hasActiveAnims()) animRaf = setTimeout(tickAnims, 32);
  }
  function wakeAnims() {
    if (!animRaf) animRaf = setTimeout(tickAnims, 16);
  }
  document.addEventListener('animationstart', wakeAnims, true);
  document.addEventListener('transitionstart', wakeAnims, true);

  window.__kilnHover = function(nx, ny) {
    var px = Math.max(0, Math.min(window.innerWidth - 1, Math.round(nx * window.innerWidth)));
    var py = Math.max(0, Math.min(window.innerHeight - 1, Math.round(ny * window.innerHeight)));
    window.__kilnLastPt = { x: px, y: py };
    var el = document.elementFromPoint(px, py);
    var opts = { bubbles: true, cancelable: true, view: window, clientX: px, clientY: py };
    if (el !== hoverEl) {
      if (hoverEl) {
        try { hoverEl.dispatchEvent(new PointerEvent('pointerout', opts)); } catch (_) {}
        hoverEl.dispatchEvent(new MouseEvent('mouseout', opts));
      }
      hoverEl = el;
      if (el) {
        try { el.dispatchEvent(new PointerEvent('pointerover', opts)); } catch (_) {}
        el.dispatchEvent(new MouseEvent('mouseover', opts));
      }
    }
    if (el) {
      try { el.dispatchEvent(new PointerEvent('pointermove', opts)); } catch (_) {}
      el.dispatchEvent(new MouseEvent('mousemove', opts));
    }
  };

  window.__kilnClick = function(nx, ny) {
    var px = Math.max(0, Math.min(window.innerWidth - 1, Math.round(nx * window.innerWidth)));
    var py = Math.max(0, Math.min(window.innerHeight - 1, Math.round(ny * window.innerHeight)));
    window.__kilnLastPt = { x: px, y: py };
    var el = document.elementFromPoint(px, py);
    if (!el) {
      if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
      return { input: false };
    }
    var opts = { bubbles: true, cancelable: true, view: window, clientX: px, clientY: py, button: 0 };
    try { el.dispatchEvent(new PointerEvent('pointerdown', opts)); } catch (_) {}
    el.dispatchEvent(new MouseEvent('mousedown', opts));
    if (isEditable(el)) {
      el.focus();
    } else if (el.closest && el.closest('label')) {
      var lbl = el.closest('label');
      if (lbl && lbl.focus) lbl.focus();
    } else if (document.activeElement && document.activeElement !== el && document.activeElement.blur) {
      document.activeElement.blur();
    }
    try { el.dispatchEvent(new PointerEvent('pointerup', opts)); } catch (_) {}
    el.dispatchEvent(new MouseEvent('mouseup', opts));
    if (typeof el.click === 'function') {
      el.click();
    } else {
      el.dispatchEvent(new MouseEvent('click', opts));
    }
    return { input: isEditable(document.activeElement) };
  };

  // Smooth eased momentum scroll that stops rAF cleanly once settled.
  var pendX = 0, pendY = 0, scrollRaf = 0;
  function findScroller(dx, dy) {
    var pt = window.__kilnLastPt || { x: Math.round(window.innerWidth / 2), y: Math.round(window.innerHeight / 2) };
    var el = document.elementFromPoint(pt.x, pt.y);
    while (el && el !== document.body && el !== document.documentElement) {
      var cs = getComputedStyle(el);
      var sy = (cs.overflowY === 'auto' || cs.overflowY === 'scroll') && el.scrollHeight > el.clientHeight;
      var sx = (cs.overflowX === 'auto' || cs.overflowX === 'scroll') && el.scrollWidth > el.clientWidth;
      if ((Math.abs(dy) > 0.1 && sy) || (Math.abs(dx) > 0.1 && sx)) return el;
      el = el.parentElement;
    }
    return null;
  }
  function stepScroll() {
    scrollRaf = 0;
    var sx = Math.abs(pendX) < 1.2 ? pendX : pendX * 0.42;
    var sy = Math.abs(pendY) < 1.2 ? pendY : pendY * 0.42;
    pendX -= sx;
    pendY -= sy;
    var target = findScroller(sx, sy);
    if (target) target.scrollBy({ left: sx, top: sy, behavior: 'instant' });
    else window.scrollBy({ left: sx, top: sy, behavior: 'instant' });
    post({ kind: 'dom' });
    if (Math.abs(pendX) > 0.4 || Math.abs(pendY) > 0.4) {
      scrollRaf = setTimeout(stepScroll, 16);
    } else {
      pendX = 0; pendY = 0;
    }
  }
  window.__kilnScroll = function(dx, dy, instant) {
    if (instant) {
      var target = findScroller(dx, dy);
      if (target) target.scrollBy({ left: dx, top: dy, behavior: 'instant' });
      else window.scrollBy({ left: dx, top: dy, behavior: 'instant' });
      return;
    }
    pendX += dx;
    pendY += dy;
    // Apply an immediate first step so the very first frame feels instant.
    var fx = Math.abs(pendX) < 1.2 ? pendX : pendX * 0.48;
    var fy = Math.abs(pendY) < 1.2 ? pendY : pendY * 0.48;
    pendX -= fx;
    pendY -= fy;
    var t0 = findScroller(fx, fy);
    if (t0) t0.scrollBy({ left: fx, top: fy, behavior: 'instant' });
    else window.scrollBy({ left: fx, top: fy, behavior: 'instant' });
    if (!scrollRaf && (Math.abs(pendX) > 0.4 || Math.abs(pendY) > 0.4)) {
      scrollRaf = setTimeout(stepScroll, 16);
    }
  };

  function setNativeValue(el, val) {
    var proto = el.tagName === 'TEXTAREA' ? window.HTMLTextAreaElement.prototype : window.HTMLInputElement.prototype;
    var desc = Object.getOwnPropertyDescriptor(proto, 'value');
    if (desc && desc.set) desc.set.call(el, val);
    else el.value = val;
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  }
  window.__kilnKey = function(key, text) {
    var el = document.activeElement;
    if (isEditable(el)) {
      var tag = (el.tagName || '').toLowerCase();
      if (tag === 'input' || tag === 'textarea') {
        var s = el.selectionStart != null ? el.selectionStart : el.value.length;
        var e = el.selectionEnd != null ? el.selectionEnd : el.value.length;
        if (key === 'Backspace') {
          if (s === e && s > 0) {
            setNativeValue(el, el.value.slice(0, s - 1) + el.value.slice(e));
            el.setSelectionRange(s - 1, s - 1);
          } else if (s !== e) {
            setNativeValue(el, el.value.slice(0, s) + el.value.slice(e));
            el.setSelectionRange(s, s);
          }
          return { input: true };
        }
        if (key === 'Enter') {
          el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
          if (tag === 'textarea') {
            setNativeValue(el, el.value.slice(0, s) + '\\n' + el.value.slice(e));
            el.setSelectionRange(s + 1, s + 1);
          } else if (el.form) {
            if (typeof el.form.requestSubmit === 'function') el.form.requestSubmit();
            else el.form.submit();
          }
          el.dispatchEvent(new KeyboardEvent('keyup', { key: 'Enter', bubbles: true }));
          return { input: isEditable(document.activeElement) };
        }
        if (key === 'Escape') {
          el.blur();
          return { input: false };
        }
        if (key === 'Tab') {
          var focusables = Array.from(document.querySelectorAll('input,textarea,select,button,a[href],[tabindex]:not([tabindex="-1"])')).filter(function(n) { return !n.disabled && n.offsetParent !== null; });
          var idx = focusables.indexOf(el);
          if (idx >= 0 && focusables.length > 1) {
            focusables[(idx + 1) % focusables.length].focus();
          }
          return { input: isEditable(document.activeElement) };
        }
        if (text && text.length > 0) {
          setNativeValue(el, el.value.slice(0, s) + text + el.value.slice(e));
          var np = s + text.length;
          try { el.setSelectionRange(np, np); } catch (_) {}
          return { input: true };
        }
      } else if (el.isContentEditable) {
        if (key === 'Escape') { el.blur(); return { input: false }; }
        if (key === 'Backspace') { document.execCommand('delete', false); return { input: true }; }
        if (key === 'Enter') { document.execCommand('insertLineBreak', false); return { input: true }; }
        if (text && text.length > 0) { document.execCommand('insertText', false, text); return { input: true }; }
      }
    }
    if (key === 'ArrowDown') window.__kilnScroll(0, 96, false);
    else if (key === 'ArrowUp') window.__kilnScroll(0, -96, false);
    else if (key === 'ArrowRight') window.__kilnScroll(96, 0, false);
    else if (key === 'ArrowLeft') window.__kilnScroll(-96, 0, false);
    else if (key === 'PageDown') window.__kilnScroll(0, Math.round(window.innerHeight * 0.8), false);
    else if (key === 'PageUp') window.__kilnScroll(0, -Math.round(window.innerHeight * 0.8), false);
    else if (key === 'Home') window.scrollTo(0, 0);
    else if (key === 'End') window.scrollTo(0, document.documentElement.scrollHeight);
    return { input: isEditable(document.activeElement) };
  };
})();
"""

final class LiveHost: NSObject, WKNavigationDelegate, WKUIDelegate, WKScriptMessageHandler {
    let web: WKWebView
    let win: NSWindow
    var width: CGFloat
    var height: CGFloat
    var focusedInput = false
    var snapScheduled = false
    var snapInFlight = false
    var snapPending = false
    var lastSnap = Date.distantPast
    var lastHash: UInt64 = 0
    var hasFrame = false
    var titleWatch: NSKeyValueObservation?
    let minGap: TimeInterval = 0.015 // ~66 fps ceiling

    init(width: CGFloat, height: CGFloat) {
        self.width = width
        self.height = height
        let cfg = WKWebViewConfiguration()
        cfg.websiteDataStore = .nonPersistent()
        cfg.preferences.setValue(true, forKey: "allowFileAccessFromFileURLs")
        let ucc = WKUserContentController()
        let script = WKUserScript(source: USER_SCRIPT, injectionTime: .atDocumentEnd, forMainFrameOnly: true)
        ucc.addUserScript(script)
        cfg.userContentController = ucc
        self.web = WKWebView(frame: NSRect(x: 0, y: 0, width: width, height: height), configuration: cfg)
        self.win = NSWindow(
            contentRect: NSRect(x: -10000, y: -10000, width: width, height: height),
            styleMask: [.borderless],
            backing: .buffered,
            defer: false
        )
        self.win.contentView = self.web
        super.init()
        ucc.add(self, name: "kiln")
        self.web.navigationDelegate = self
        self.web.uiDelegate = self
        // WebKit hears of a new title a moment after the script that set it has answered.
        self.titleWatch = self.web.observe(\.title) { [weak self] _, _ in
            DispatchQueue.main.async { self?.emitState() }
        }
    }

    func emitState() {
        emitJson([
            "ev": "state",
            "url": web.url?.absoluteString ?? "",
            "title": web.title ?? "",
            "back": web.canGoBack,
            "fwd": web.canGoForward,
            "loading": web.isLoading,
            "focused_input": focusedInput,
        ])
    }

    func scheduleSnap(delay: TimeInterval = 0.0) {
        if snapInFlight {
            snapPending = true
            return
        }
        if snapScheduled { return }
        snapScheduled = true
        let elapsed = Date().timeIntervalSince(lastSnap)
        let wait = max(delay, minGap - elapsed)
        if wait <= 0.001 {
            DispatchQueue.main.async { [weak self] in
                guard let self = self else { return }
                self.snapScheduled = false
                self.captureFrame(force: false)
            }
        } else {
            DispatchQueue.main.asyncAfter(deadline: .now() + wait) { [weak self] in
                guard let self = self else { return }
                self.snapScheduled = false
                self.captureFrame(force: false)
            }
        }
    }

    func captureFrame(force: Bool) {
        if snapInFlight {
            snapPending = true
            return
        }
        snapInFlight = true
        lastSnap = Date()
        let sc = WKSnapshotConfiguration()
        sc.rect = CGRect(x: 0, y: 0, width: width, height: height)
        sc.snapshotWidth = NSNumber(value: Double(width))
        let wInt = Int(width)
        let hInt = Int(height)
        web.takeSnapshot(with: sc) { [weak self] image, err in
            guard let self = self else { return }
            self.snapInFlight = false
            if let image = image, let png = encodePngFast(image) {
                let h = fnv1a64(png)
                if force || !self.hasFrame || h != self.lastHash {
                    self.hasFrame = true
                    self.lastHash = h
                    emitFrame([
                        "w": wInt,
                        "h": hInt,
                        "url": self.web.url?.absoluteString ?? "",
                        "title": self.web.title ?? "",
                        "back": self.web.canGoBack,
                        "fwd": self.web.canGoForward,
                        "loading": self.web.isLoading,
                        "focused_input": self.focusedInput,
                    ], png: png)
                }
            } else if let err = err {
                emitJson(["ev": "err", "msg": "snapshot: \(err.localizedDescription)"])
            }
            if self.snapPending {
                self.snapPending = false
                self.scheduleSnap(delay: 0.0)
            }
        }
    }

    func handle(_ msg: [String: Any]) {
        guard let op = msg["op"] as? String else { return }
        switch op {
        case "load":
            guard let raw = msg["url"] as? String, let url = URL(string: raw) else { return }
            hasFrame = false
            if url.isFileURL {
                web.loadFileURL(url, allowingReadAccessTo: url.deletingLastPathComponent())
            } else {
                web.load(URLRequest(url: url))
            }
            emitState()
        case "nav":
            hasFrame = false
            switch msg["dir"] as? String ?? "" {
            case "back": web.goBack()
            case "forward": web.goForward()
            case "reload": web.reload()
            default: break
            }
            emitState()
            scheduleSnap(delay: 0.04)
        case "resize":
            let nw = CGFloat(max(240.0, min(2000.0, (msg["w"] as? NSNumber)?.doubleValue ?? Double(width))))
            let nh = CGFloat(max(200.0, min(2000.0, (msg["h"] as? NSNumber)?.doubleValue ?? Double(height))))
            if abs(nw - width) > 1 || abs(nh - height) > 1 {
                width = nw
                height = nh
                hasFrame = false
                win.setContentSize(NSSize(width: width, height: height))
                web.frame = NSRect(x: 0, y: 0, width: width, height: height)
                scheduleSnap(delay: 0.02)
            }
        case "hover":
            let nx = (msg["x"] as? NSNumber)?.doubleValue ?? 0.5
            let ny = (msg["y"] as? NSNumber)?.doubleValue ?? 0.5
            web.evaluateJavaScript("window.__kilnHover && window.__kilnHover(\(nx), \(ny))") { [weak self] _, _ in
                self?.scheduleSnap(delay: 0.0)
            }
        case "click":
            let nx = (msg["x"] as? NSNumber)?.doubleValue ?? 0.5
            let ny = (msg["y"] as? NSNumber)?.doubleValue ?? 0.5
            web.evaluateJavaScript("window.__kilnClick ? window.__kilnClick(\(nx), \(ny)) : {input:false}") { [weak self] res, err in
                guard let self = self else { return }
                if let err = err { emitJson(["ev": "err", "msg": "click: \(err.localizedDescription)"]) }
                if let d = res as? [String: Any], let inp = d["input"] as? Bool {
                    self.focusedInput = inp
                }
                self.emitState()
                self.scheduleSnap(delay: 0.01)
            }
        case "scroll":
            let dx = (msg["dx"] as? NSNumber)?.doubleValue ?? 0.0
            let dy = (msg["dy"] as? NSNumber)?.doubleValue ?? 0.0
            web.evaluateJavaScript("window.__kilnScroll && window.__kilnScroll(\(dx), \(dy), false)") { [weak self] _, _ in
                self?.scheduleSnap(delay: 0.0)
            }
        case "key":
            let key = msg["key"] as? String ?? ""
            let text = msg["text"] as? String ?? ""
            guard let keyData = try? JSONSerialization.data(withJSONObject: [key, text], options: []),
                  let arr = String(data: keyData, encoding: .utf8) else { return }
            web.evaluateJavaScript("(() => { const [k, t] = \(arr); return window.__kilnKey ? window.__kilnKey(k, t) : {input:false}; })()") { [weak self] res, _ in
                guard let self = self else { return }
                if let d = res as? [String: Any], let inp = d["input"] as? Bool {
                    self.focusedInput = inp
                }
                self.emitState()
                self.scheduleSnap(delay: 0.01)
            }
        case "snap":
            captureFrame(force: true)
        case "quit":
            exit(0)
        default:
            break
        }
    }

    func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        guard let body = message.body as? [String: Any], let kind = body["kind"] as? String else { return }
        if kind == "dom" {
            scheduleSnap(delay: 0.0)
        } else if kind == "focus" {
            let inp = body["input"] as? Bool ?? false
            if inp != focusedInput {
                focusedInput = inp
                emitState()
            }
        }
    }

    func webView(_ webView: WKWebView, didStartProvisionalNavigation navigation: WKNavigation!) {
        emitState()
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        emitState()
        scheduleSnap(delay: 0.04)
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        emitJson(["ev": "err", "msg": error.localizedDescription])
        emitState()
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        emitJson(["ev": "err", "msg": error.localizedDescription])
        emitState()
    }

    func webView(_ webView: WKWebView, createWebViewWith configuration: WKWebViewConfiguration, for navigationAction: WKNavigationAction, windowFeatures: WKWindowFeatures) -> WKWebView? {
        if navigationAction.targetFrame == nil, let url = navigationAction.request.url {
            webView.load(URLRequest(url: url))
        }
        return nil
    }
}

let host = LiveHost(width: initW, height: initH)
withExtendedLifetime(host) {
    emitJson(["ev": "ready"])
    DispatchQueue.global(qos: .userInitiated).async {
        while let line = readLine(strippingNewline: true) {
            guard !line.isEmpty,
                  let data = line.data(using: .utf8),
                  let obj = try? JSONSerialization.jsonObject(with: data, options: []),
                  let dict = obj as? [String: Any] else { continue }
            DispatchQueue.main.async {
                host.handle(dict)
            }
        }
        DispatchQueue.main.async { exit(0) }
    }
    app.run()
}
"#;

#[cfg(target_os = "macos")]
static COMPILE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
#[cfg(target_os = "macos")]
static LIVE_COMPILE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Whether kiln can run a persistent live interactive web view on this platform.
pub fn live_supported() -> bool {
    #[cfg(target_os = "macos")]
    {
        let bin = crate::store::data_dir().join("bin").join(format!("kiln-web-live-{LIVE_SWIFT_VERSION}"));
        bin.is_file() || Path::new("/usr/bin/swiftc").is_file()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// Normalize user input (port, host:port, http/https/file URL) into a navigable URL.
pub fn normalize_web_url(raw: &str) -> Result<String, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("Enter a URL, port (e.g. :3000), or HTML file path".into());
    }
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("javascript:") || lower.starts_with("data:") || lower.starts_with("vbscript:") {
        return Err("Unsupported URL scheme".into());
    }
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("file://") {
        return Ok(s.to_string());
    }
    if let Some(port) = s.strip_prefix(':') {
        let p = port.split('/').next().unwrap_or("");
        if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) {
            let rest = &port[p.len()..];
            let tail = if rest.is_empty() { "/" } else { rest };
            return Ok(format!("http://localhost:{p}{tail}"));
        }
    }
    if s.chars().all(|c| c.is_ascii_digit()) && s.len() <= 5 {
        return Ok(format!("http://localhost:{s}/"));
    }
    if lower.starts_with("localhost")
        || lower.starts_with("127.0.0.1")
        || lower.starts_with("0.0.0.0")
        || lower.starts_with("[::1]")
    {
        return Ok(format!("http://{s}"));
    }
    if s.contains('.') && !s.contains(' ') {
        return Ok(format!("https://{s}"));
    }
    Err(format!("Not a valid URL or port: {s}"))
}

/// True for localhost / loopback URLs that should open right inside kiln's live preview.
pub fn is_local_web_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix("http://").or_else(|| lower.strip_prefix("https://")) else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_no_port = if host.starts_with('[') {
        host.split(']').next().map(|h| format!("{h}]")).unwrap_or_default()
    } else {
        host.split(':').next().unwrap_or("").to_string()
    };
    matches!(host_no_port.as_str(), "localhost" | "127.0.0.1" | "0.0.0.0" | "[::1]")
        || host_no_port.ends_with(".localhost")
}

/// Convert a local path to a properly percent-encoded `file://` URL.
pub fn path_to_file_url(path: &Path) -> String {
    let abs = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let s = abs.to_string_lossy();
    let mut out = String::from("file://");
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[derive(Debug, Clone)]
pub enum LiveEvent {
    Frame {
        pic: crate::pic::Pic,
        w: u32,
        h: u32,
        url: String,
        title: String,
        can_back: bool,
        can_forward: bool,
        loading: bool,
        focused_input: bool,
    },
    State {
        url: String,
        title: String,
        can_back: bool,
        can_forward: bool,
        loading: bool,
        focused_input: bool,
    },
    Error(String),
    Exited,
}

/// Persistent interactive browser session owned and driven by Rust.
pub struct LiveWeb {
    stdin: Arc<Mutex<ChildStdin>>,
    child: Arc<Mutex<Option<Child>>>,
    stop: Arc<AtomicBool>,
    pub pic_id: u32,
    pub pic: Option<crate::pic::Pic>,
    pub width: u32,
    pub height: u32,
    pub mobile: bool,
    pub url: String,
    pub title: String,
    pub can_back: bool,
    pub can_forward: bool,
    pub loading: bool,
    pub focused_input: bool,
    pub last_error: Option<String>,
    pub file_path: Option<PathBuf>,
    last_sent_dims: Option<(usize, usize)>,
    frame_seq: u64,
    last_pushed_seq: u64,
    last_hover_at: Option<Instant>,
}

impl LiveWeb {
    pub fn open_file(
        path: &Path,
        under: [u8; 3],
        serial: u64,
        out: UnboundedSender<crate::event::Msg>,
    ) -> Result<Self, String> {
        let abs = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let url = path_to_file_url(&abs);
        let live = Self::spawn(url, Some(abs.clone()), under, DESKTOP_SIZE, serial, out)?;
        live.spawn_file_watcher(abs);
        Ok(live)
    }

    pub fn open_url(
        url: &str,
        under: [u8; 3],
        serial: u64,
        out: UnboundedSender<crate::event::Msg>,
    ) -> Result<Self, String> {
        let norm = normalize_web_url(url)?;
        Self::spawn(norm, None, under, DESKTOP_SIZE, serial, out)
    }

    fn spawn(
        url: String,
        file_path: Option<PathBuf>,
        under: [u8; 3],
        size: (u32, u32),
        serial: u64,
        out: UnboundedSender<crate::event::Msg>,
    ) -> Result<Self, String> {
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (url, file_path, under, size, serial, out);
            return Err("Live interactive preview currently requires macOS WebKit".into());
        }
        #[cfg(target_os = "macos")]
        {
            let bin = ensure_macos_live_helper()?;
            let mut child = Command::new(&bin)
                .arg(size.0.to_string())
                .arg(size.1.to_string())
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("failed to launch live WebKit helper: {e}"))?;
            let stdin = child.stdin.take().ok_or("live WebKit helper missing stdin")?;
            let stdout = child.stdout.take().ok_or("live WebKit helper missing stdout")?;
            let pic_id = crate::pic::allocate_id();
            let stdin = Arc::new(Mutex::new(stdin));
            let child = Arc::new(Mutex::new(Some(child)));
            let stop = Arc::new(AtomicBool::new(false));
            let use_kitty = crate::pic::kitty();

            let stop_r = Arc::clone(&stop);
            std::thread::Builder::new()
                .name("kiln-web-live-reader".into())
                .spawn(move || {
                    let mut reader = std::io::BufReader::with_capacity(128 * 1024, stdout);
                    let mut tag = [0u8; 1];
                    let mut len4 = [0u8; 4];
                    while !stop_r.load(Ordering::Relaxed) {
                        if reader.read_exact(&mut tag).is_err() {
                            break;
                        }
                        let ev = match tag[0] {
                            b'F' => {
                                if reader.read_exact(&mut len4).is_err() { break; }
                                let meta_len = u32::from_be_bytes(len4) as usize;
                                if reader.read_exact(&mut len4).is_err() { break; }
                                let png_len = u32::from_be_bytes(len4) as usize;
                                if meta_len > 1024 * 1024 || png_len > 32 * 1024 * 1024 {
                                    break;
                                }
                                let mut meta_buf = vec![0u8; meta_len];
                                if reader.read_exact(&mut meta_buf).is_err() { break; }
                                let mut png = vec![0u8; png_len];
                                if reader.read_exact(&mut png).is_err() { break; }
                                let Ok(v) = serde_json::from_slice::<serde_json::Value>(&meta_buf) else { continue };
                                let w = v["w"].as_u64().unwrap_or(1200) as u32;
                                let h = v["h"].as_u64().unwrap_or(760) as u32;
                                let pic = if use_kitty {
                                    crate::pic::kitty_frame(pic_id, w, h, png)
                                } else if let Some(mut p) = crate::pic::Pic::decode(&png, under) {
                                    p.id = pic_id;
                                    p.for_terminal()
                                } else {
                                    continue;
                                };
                                LiveEvent::Frame {
                                    pic,
                                    w,
                                    h,
                                    url: v["url"].as_str().unwrap_or("").to_string(),
                                    title: v["title"].as_str().unwrap_or("").to_string(),
                                    can_back: v["back"].as_bool().unwrap_or(false),
                                    can_forward: v["fwd"].as_bool().unwrap_or(false),
                                    loading: v["loading"].as_bool().unwrap_or(false),
                                    focused_input: v["focused_input"].as_bool().unwrap_or(false),
                                }
                            }
                            b'J' => {
                                if reader.read_exact(&mut len4).is_err() { break; }
                                let jlen = u32::from_be_bytes(len4) as usize;
                                if jlen > 4 * 1024 * 1024 {
                                    break;
                                }
                                let mut buf = vec![0u8; jlen];
                                if reader.read_exact(&mut buf).is_err() { break; }
                                let Ok(v) = serde_json::from_slice::<serde_json::Value>(&buf) else { continue };
                                match v["ev"].as_str().unwrap_or("") {
                                    "state" => LiveEvent::State {
                                        url: v["url"].as_str().unwrap_or("").to_string(),
                                        title: v["title"].as_str().unwrap_or("").to_string(),
                                        can_back: v["back"].as_bool().unwrap_or(false),
                                        can_forward: v["fwd"].as_bool().unwrap_or(false),
                                        loading: v["loading"].as_bool().unwrap_or(false),
                                        focused_input: v["focused_input"].as_bool().unwrap_or(false),
                                    },
                                    "err" => LiveEvent::Error(v["msg"].as_str().unwrap_or("WebKit error").to_string()),
                                    _ => continue,
                                }
                            }
                            _ => break,
                        };
                        if out.send(crate::event::Msg::LiveWeb { serial, ev }).is_err() {
                            break;
                        }
                    }
                    if !stop_r.load(Ordering::Relaxed) {
                        let _ = out.send(crate::event::Msg::LiveWeb { serial, ev: LiveEvent::Exited });
                    }
                })
                .map_err(|e| e.to_string())?;

            let live = LiveWeb {
                stdin,
                child,
                stop,
                pic_id,
                pic: None,
                width: size.0,
                height: size.1,
                mobile: false,
                url: url.clone(),
                title: String::new(),
                can_back: false,
                can_forward: false,
                loading: true,
                focused_input: false,
                last_error: None,
                file_path,
                last_sent_dims: None,
                frame_seq: 0,
                last_pushed_seq: 0,
                last_hover_at: None,
            };
            live.send_cmd(serde_json::json!({ "op": "load", "url": url }));
            Ok(live)
        }
    }

    fn spawn_file_watcher(&self, path: PathBuf) {
        let stop = Arc::clone(&self.stop);
        let stdin = Arc::clone(&self.stdin);
        let mut last_mod: Option<SystemTime> = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let _ = std::thread::Builder::new()
            .name("kiln-web-live-watch".into())
            .spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(500));
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let cur = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
                    if cur.is_some() && cur != last_mod {
                        last_mod = cur;
                        if let Ok(mut w) = stdin.lock() {
                            let _ = writeln!(w, r#"{{"op":"nav","dir":"reload"}}"#);
                            let _ = w.flush();
                        }
                    }
                }
            });
    }

    fn send_cmd(&self, cmd: serde_json::Value) {
        if self.stop.load(Ordering::Relaxed) {
            return;
        }
        if let Ok(mut w) = self.stdin.lock() {
            if let Ok(s) = serde_json::to_string(&cmd) {
                let _ = writeln!(w, "{s}");
                let _ = w.flush();
            }
        }
    }

    pub fn apply(&mut self, ev: LiveEvent) {
        match ev {
            LiveEvent::Frame { pic, w, h, url, title, can_back, can_forward, loading, focused_input } => {
                self.pic = Some(pic);
                self.frame_seq = self.frame_seq.wrapping_add(1);
                self.width = w;
                self.height = h;
                if !url.is_empty() {
                    self.url = url;
                }
                self.title = title;
                self.can_back = can_back;
                self.can_forward = can_forward;
                self.loading = loading;
                self.focused_input = focused_input;
                self.last_error = None;
            }
            LiveEvent::State { url, title, can_back, can_forward, loading, focused_input } => {
                if !url.is_empty() {
                    self.url = url;
                }
                if !title.is_empty() {
                    self.title = title;
                }
                self.can_back = can_back;
                self.can_forward = can_forward;
                self.loading = loading;
                self.focused_input = focused_input;
            }
            LiveEvent::Error(msg) => {
                self.last_error = Some(msg);
                self.loading = false;
            }
            LiveEvent::Exited => {
                self.loading = false;
            }
        }
    }

    pub fn navigate(&mut self, raw: &str) -> Result<(), String> {
        let norm = normalize_web_url(raw)?;
        self.url = norm.clone();
        self.file_path = None;
        self.loading = true;
        self.last_error = None;
        self.send_cmd(serde_json::json!({ "op": "load", "url": norm }));
        Ok(())
    }

    pub fn back(&mut self) {
        if self.can_back {
            self.loading = true;
            self.send_cmd(serde_json::json!({ "op": "nav", "dir": "back" }));
        }
    }

    pub fn forward(&mut self) {
        if self.can_forward {
            self.loading = true;
            self.send_cmd(serde_json::json!({ "op": "nav", "dir": "forward" }));
        }
    }

    pub fn reload(&mut self) {
        self.loading = true;
        self.last_error = None;
        self.send_cmd(serde_json::json!({ "op": "nav", "dir": "reload" }));
    }

    pub fn click(&self, nx: f64, ny: f64) {
        let x = nx.clamp(0.0, 1.0);
        let y = ny.clamp(0.0, 1.0);
        self.send_cmd(serde_json::json!({ "op": "click", "x": x, "y": y }));
    }

    pub fn hover(&mut self, nx: f64, ny: f64) {
        let now = Instant::now();
        if self.last_hover_at.is_some_and(|t| now.duration_since(t) < Duration::from_millis(33)) {
            return;
        }
        self.last_hover_at = Some(now);
        let x = nx.clamp(0.0, 1.0);
        let y = ny.clamp(0.0, 1.0);
        self.send_cmd(serde_json::json!({ "op": "hover", "x": x, "y": y }));
    }

    pub fn scroll(&self, dx: f64, dy: f64) {
        self.send_cmd(serde_json::json!({ "op": "scroll", "dx": dx, "dy": dy }));
    }

    pub fn send_key(&self, k: &KeyEvent) -> bool {
        let (key, text) = match k.code {
            KeyCode::Backspace => ("Backspace", String::new()),
            KeyCode::Enter => ("Enter", String::new()),
            KeyCode::Esc => ("Escape", String::new()),
            KeyCode::Tab => ("Tab", String::new()),
            KeyCode::Left => ("ArrowLeft", String::new()),
            KeyCode::Right => ("ArrowRight", String::new()),
            KeyCode::Up => ("ArrowUp", String::new()),
            KeyCode::Down => ("ArrowDown", String::new()),
            KeyCode::PageUp => ("PageUp", String::new()),
            KeyCode::PageDown => ("PageDown", String::new()),
            KeyCode::Home => ("Home", String::new()),
            KeyCode::End => ("End", String::new()),
            KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) && !k.modifiers.contains(KeyModifiers::ALT) => {
                ("", c.to_string())
            }
            _ => return false,
        };
        self.send_cmd(serde_json::json!({ "op": "key", "key": key, "text": text }));
        true
    }

    pub fn toggle_mobile(&mut self) {
        self.mobile = !self.mobile;
        let (w, h) = if self.mobile { MOBILE_SIZE } else { DESKTOP_SIZE };
        self.width = w;
        self.height = h;
        self.last_sent_dims = None;
        self.send_cmd(serde_json::json!({ "op": "resize", "w": w, "h": h }));
    }

    /// Compute the centered viewport rect and render lines (pushing Kitty pixels in-place).
    pub fn fit_lines(&mut self, area: Rect) -> (Rect, Vec<Line<'static>>) {
        let Some(pic) = self.pic.as_mut() else {
            return (area, Vec::new());
        };
        if area.width == 0 || area.height == 0 {
            return (area, Vec::new());
        }
        let (cols, rows) = if pic.png.is_some() {
            pic.fit_placement(area.width as usize, area.height as usize)
        } else {
            let max_cols = area.width.max(1) as usize;
            let max_rows = area.height.max(1) as usize;
            let pw = pic.w.max(1) as f32;
            let ph = pic.h.max(1) as f32;
            let mut c = max_cols;
            let mut r = ((c as f32 * ph) / (pw * 2.0)).round() as usize;
            if r > max_rows {
                r = max_rows;
                c = ((r as f32 * 2.0 * pw) / ph).round() as usize;
            }
            (c.clamp(1, max_cols), r.clamp(1, max_rows))
        };
        let x = area.x + area.width.saturating_sub(cols as u16) / 2;
        let y = area.y + area.height.saturating_sub(rows as u16) / 2;
        let fitted = Rect::new(x, y, cols as u16, rows as u16);
        let lines = if pic.png.is_some() {
            if self.frame_seq != self.last_pushed_seq || self.last_sent_dims != Some((cols, rows)) {
                pic.push_pixels_fit(cols, rows);
                self.last_pushed_seq = self.frame_seq;
                self.last_sent_dims = Some((cols, rows));
            }
            pic.live_lines_fit(cols, rows, area.width as usize)
        } else {
            pic.fit_lines_in(area.width as usize, area.height as usize, true)
        };
        (fitted, lines)
    }

    pub fn display_url(&self) -> String {
        if let Some(p) = &self.file_path {
            return p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| self.url.clone());
        }
        self.url
            .strip_prefix("http://")
            .or_else(|| self.url.strip_prefix("https://"))
            .unwrap_or(&self.url)
            .to_string()
    }
}

impl Drop for LiveWeb {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(mut w) = self.stdin.lock() {
            let _ = writeln!(w, r#"{{"op":"quit"}}"#);
            let _ = w.flush();
        }
        if let Ok(mut guard) = self.child.lock() {
            if let Some(mut c) = guard.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
        crate::pic::forget([self.pic_id]);
    }
}

#[cfg(target_os = "macos")]
fn ensure_macos_live_helper() -> Result<PathBuf, String> {
    let _guard = LIVE_COMPILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = crate::store::data_dir().join("bin");
    let bin = dir.join(format!("kiln-web-live-{LIVE_SWIFT_VERSION}"));
    if bin.is_file() {
        return Ok(bin);
    }
    if !Path::new("/usr/bin/swiftc").is_file() {
        return Err("swiftc not found".into());
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let src = dir.join(format!("kiln-web-live-{LIVE_SWIFT_VERSION}.swift"));
    std::fs::write(&src, WEB_LIVE_SWIFT).map_err(|e| e.to_string())?;
    let tmp_bin = dir.join(format!("kiln-web-live-{LIVE_SWIFT_VERSION}.tmp-{}", std::process::id()));
    let out = Command::new("/usr/bin/swiftc")
        .args(["-O"])
        .arg(&src)
        .arg("-o")
        .arg(&tmp_bin)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&tmp_bin);
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let _ = std::fs::rename(&tmp_bin, &bin);
    Ok(bin)
}

pub struct Rendered {
    pub pic: crate::pic::Pic,
    pub width: u32,
    pub height: u32,
    pub engine: &'static str,
}

/// Render a local HTML file to a terminal-ready bitmap using WebKit (macOS) or Chromium.
pub fn render_file(path: &Path, under: [u8; 3]) -> Result<Rendered, String> {
    let abs = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let (bytes, engine) = render_png_bytes(&abs, 1200, 760)?;
    let pic = crate::pic::Pic::decode(&bytes, under).ok_or_else(|| "could not decode rendered webpage image".to_string())?;
    let (width, height) = (pic.w, pic.h);
    Ok(Rendered { pic: pic.for_terminal(), width, height, engine })
}

fn render_png_bytes(path: &Path, width: u32, min_height: u32) -> Result<(Vec<u8>, &'static str), String> {
    let tmp = tempfile::Builder::new().prefix("kiln-webshot-").suffix(".png").tempfile().map_err(|e| e.to_string())?;
    let out = tmp.path().to_path_buf();

    #[cfg(target_os = "macos")]
    {
        if let Ok(bin) = ensure_macos_helper() {
            let status = Command::new(&bin)
                .arg(path)
                .arg(&out)
                .arg(width.to_string())
                .arg(min_height.to_string())
                .output();
            if let Ok(o) = status
                && o.status.success()
                && let Ok(bytes) = std::fs::read(&out)
                && !bytes.is_empty()
            {
                return Ok((bytes, "WebKit"));
            }
        }
    }

    if let Some(browser) = find_chromium() {
        let url = format!("file://{}", path.to_string_lossy());
        let win = format!("--window-size={width},{min_height}");
        let shot = format!("--screenshot={}", out.display());
        let status = Command::new(browser)
            .args(["--headless=new", "--disable-gpu", "--hide-scrollbars", &win, &shot, &url])
            .output();
        if let Ok(o) = status
            && o.status.success()
            && let Ok(bytes) = std::fs::read(&out)
            && !bytes.is_empty()
        {
            return Ok((bytes, "Chromium"));
        }
    }

    Err("no headless web engine available (WebKit swiftc or Chromium)".into())
}

#[cfg(target_os = "macos")]
fn ensure_macos_helper() -> Result<PathBuf, String> {
    let _guard = COMPILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = crate::store::data_dir().join("bin");
    let bin = dir.join(format!("kiln-webshot-{SWIFT_VERSION}"));
    if bin.is_file() {
        return Ok(bin);
    }
    if !Path::new("/usr/bin/swiftc").is_file() {
        return Err("swiftc not found".into());
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let src = dir.join(format!("kiln-webshot-{SWIFT_VERSION}.swift"));
    std::fs::write(&src, WEBSHOT_SWIFT).map_err(|e| e.to_string())?;
    let tmp_bin = dir.join(format!("kiln-webshot-{SWIFT_VERSION}.tmp-{}", std::process::id()));
    let out = Command::new("/usr/bin/swiftc")
        .args(["-O"])
        .arg(&src)
        .arg("-o")
        .arg(&tmp_bin)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&tmp_bin);
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let _ = std::fs::rename(&tmp_bin, &bin);
    Ok(bin)
}

fn find_chromium() -> Option<PathBuf> {
    for name in ["google-chrome", "chromium", "chromium-browser", "brave-browser", "microsoft-edge"] {
        if let Some(p) = which_path(name) {
            return Some(p);
        }
    }
    #[cfg(target_os = "macos")]
    for app in [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
    ] {
        let p = Path::new(app);
        if p.is_file() {
            return Some(p.to_path_buf());
        }
    }
    None
}

fn which_path(bin: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let cand = dir.join(bin);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn renders_html_with_css_svg_and_js_via_webkit() {
        let dir = tempfile::tempdir().unwrap();
        let html = dir.path().join("card.html");
        std::fs::write(
            &html,
            r#"<!doctype html><html><body style="margin:0;background:#101018;display:flex;align-items:center;justify-content:center;height:100vh">
            <div id="box" style="padding:32px;border-radius:16px;background:#FF7A2E;color:#111;font:bold 36px system-ui">JS pending</div>
            <script>document.getElementById("box").textContent = "Rendered!";</script></body></html>"#,
        )
        .unwrap();
        let r = render_file(&html, [15, 16, 17]).unwrap();
        assert_eq!(r.engine, "WebKit");
        assert!(r.width >= 400 && r.height >= 200, "{}x{}", r.width, r.height);
        // Center pixel should be warm orange #FF7A2E or dark text over it (not blank white/black).
        let rgb_ok = if let Some(png) = &r.pic.png {
            let img = image::load_from_memory(png).unwrap().to_rgb8();
            let px = img.get_pixel(img.width() / 2, img.height() / 2).0;
            px != [255, 255, 255] && px != [0, 0, 0]
        } else {
            let (rx, ry) = (r.width as usize / 2, r.height as usize / 2);
            let idx = (ry * r.width as usize + rx) * 3;
            let px = [r.pic.rgb[idx], r.pic.rgb[idx + 1], r.pic.rgb[idx + 2]];
            px != [255, 255, 255] && px != [0, 0, 0]
        };
        assert!(rgb_ok, "expected rendered page pixel, got blank");
    }

    #[test]
    fn normalizes_urls_and_detects_local_hosts() {
        assert_eq!(normalize_web_url(":3000").unwrap(), "http://localhost:3000/");
        assert_eq!(normalize_web_url("5173").unwrap(), "http://localhost:5173/");
        assert_eq!(normalize_web_url(":8080/app").unwrap(), "http://localhost:8080/app");
        assert_eq!(normalize_web_url("localhost:3000/login").unwrap(), "http://localhost:3000/login");
        assert_eq!(normalize_web_url("127.0.0.1:4000").unwrap(), "http://127.0.0.1:4000");
        assert_eq!(normalize_web_url("https://example.com").unwrap(), "https://example.com");
        assert_eq!(normalize_web_url("example.com/docs").unwrap(), "https://example.com/docs");
        assert!(normalize_web_url("javascript:alert(1)").is_err());
        assert!(normalize_web_url("data:text/html,hi").is_err());
        assert!(normalize_web_url("   ").is_err());

        assert!(is_local_web_url("http://localhost:3000/"));
        assert!(is_local_web_url("http://127.0.0.1:5173/test"));
        assert!(is_local_web_url("http://[::1]:8080"));
        assert!(is_local_web_url("http://app.localhost:3000"));
        assert!(!is_local_web_url("https://example.com"));
        assert!(!is_local_web_url("file:///tmp/a.html"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn live_web_loads_clicks_and_updates_frame() {
        let dir = tempfile::tempdir().unwrap();
        let html = dir.path().join("interactive.html");
        std::fs::write(
            &html,
            r#"<!doctype html><html><body style="margin:0;width:100vw;height:100vh;background:#101020;display:flex;align-items:center;justify-content:center">
            <button id="b" onclick="this.style.background='#22aa44';document.body.style.background='#22aa44';this.textContent='Clicked!'"
              style="width:100%;height:100%;background:#cc3322;color:#fff;border:0;font:bold 48px system-ui">Click me</button>
            </body></html>"#,
        )
        .unwrap();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut live = LiveWeb::open_file(&html, [15, 16, 17], 7, tx).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(8);
        let mut got_initial = false;
        while std::time::Instant::now() < deadline {
            if let Ok(crate::event::Msg::LiveWeb { serial: 7, ev }) = rx.try_recv() {
                let is_frame = matches!(&ev, LiveEvent::Frame { .. });
                live.apply(ev);
                if is_frame {
                    got_initial = true;
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(got_initial, "expected initial live WebKit frame");

        let px_at_center = |live: &LiveWeb| -> [u8; 3] {
            let pic = live.pic.as_ref().unwrap();
            if let Some(png) = &pic.png {
                let img = image::load_from_memory(png).unwrap().to_rgb8();
                img.get_pixel(10, 10).0
            } else {
                let idx = (10 * pic.w as usize + 10) * 3;
                [pic.rgb[idx], pic.rgb[idx + 1], pic.rgb[idx + 2]]
            }
        };
        let before = px_at_center(&live);
        assert!(before[0] > before[1], "expected initial red button pixel, got {before:?}");

        live.click(0.5, 0.5);
        let deadline2 = std::time::Instant::now() + Duration::from_secs(5);
        let mut turned_green = false;
        while std::time::Instant::now() < deadline2 {
            if let Ok(crate::event::Msg::LiveWeb { serial: 7, ev }) = rx.try_recv() {
                let is_frame = matches!(&ev, LiveEvent::Frame { .. });
                live.apply(ev);
                if is_frame {
                    let after = px_at_center(&live);
                    if after[1] > after[0] {
                        turned_green = true;
                        break;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(turned_green, "expected click to flip button green via live JS");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn live_web_loads_localhost_focuses_input_and_types() {
        use std::io::Write as _;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let body = r#"<!doctype html><html><body style="margin:0;width:100vw;height:100vh;background:#111">
                <input id="q" oninput="document.title='VAL:'+this.value"
                  style="width:100vw;height:100vh;font-size:48px;border:0;padding:24px;box-sizing:border-box">
                </body></html>"#;
            for stream in listener.incoming().flatten().take(4) {
                let mut s = stream;
                let mut buf = [0u8; 1024];
                let _ = std::io::Read::read(&mut s, &mut buf);
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = s.write_all(resp.as_bytes());
                let _ = s.flush();
            }
        });

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let url = format!("http://127.0.0.1:{port}/");
        let mut live = LiveWeb::open_url(&url, [15, 16, 17], 9, tx).unwrap();

        let wait_until = |live: &mut LiveWeb, rx: &mut tokio::sync::mpsc::UnboundedReceiver<crate::event::Msg>, secs: u64, pred: &dyn Fn(&LiveWeb) -> bool| -> bool {
            let deadline = std::time::Instant::now() + Duration::from_secs(secs);
            while std::time::Instant::now() < deadline {
                if let Ok(crate::event::Msg::LiveWeb { serial: 9, ev }) = rx.try_recv() {
                    live.apply(ev);
                    if pred(live) {
                        return true;
                    }
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            false
        };

        assert!(wait_until(&mut live, &mut rx, 8, &|l| l.pic.is_some()), "expected initial localhost frame");
        live.click(0.5, 0.5);
        assert!(wait_until(&mut live, &mut rx, 4, &|l| l.focused_input), "expected clicking <input> to set focused_input");
        for ch in "kiln".chars() {
            live.send_key(&KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        assert!(wait_until(&mut live, &mut rx, 5, &|l| l.title == "VAL:kiln"), "expected live typing to update document.title, got {:?}", live.title);
        drop(live);
        drop(server);
    }
}
