//! Full-fledged macOS desktop control (CoreGraphics + Accessibility + ScreenCapture).
//!
//! Uses a tiny compiled Swift helper (`kiln-computer-v1` in `data_dir/bin/`) for real
//! `CGEvent` mouse/keyboard/wheel/drag/hotkey events, `AXUIElement` numbered snapshots
//! of interactive controls (like `chrome` snapshots, but for native apps), window/app
//! management, Retina-aware screenshots, and clipboard access.

use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

#[cfg(target_os = "macos")]
const COMPUTER_SWIFT_VERSION: &str = "v1";

/// Cached accessibility element centers from the most recent `snapshot` so `click {ref: N}`
/// and `type {ref: N, text: ...}` work directly on native macOS apps.
static AX_REFS: Mutex<Vec<(f64, f64, String)>> = Mutex::new(Vec::new());

#[cfg(target_os = "macos")]
static COMPILE_LOCK: Mutex<()> = Mutex::new(());

#[cfg(target_os = "macos")]
const COMPUTER_SWIFT: &str = r#"
import AppKit
import ApplicationServices
import Cocoa
import CoreGraphics
import Foundation

func readStdin() -> Data {
    return FileHandle.standardInput.readDataToEndOfFile()
}

func emit(_ obj: Any) {
    guard JSONSerialization.isValidJSONObject(obj),
          let data = try? JSONSerialization.data(withJSONObject: obj, options: []),
          let s = String(data: data, encoding: .utf8) else {
        fputs("{\"ok\":false,\"error\":\"json encode failed\"}\n", stdout)
        return
    }
    print(s)
}

func fail(_ msg: String) -> Never {
    emit(["ok": false, "error": msg])
    exit(0)
}

func keyCode(for name: String) -> CGKeyCode? {
    switch name.lowercased() {
    case "a": return 0
    case "s": return 1
    case "d": return 2
    case "f": return 3
    case "h": return 4
    case "g": return 5
    case "z": return 6
    case "x": return 7
    case "c": return 8
    case "v": return 9
    case "b": return 11
    case "q": return 12
    case "w": return 13
    case "e": return 14
    case "r": return 15
    case "y": return 16
    case "t": return 17
    case "1": return 18
    case "2": return 19
    case "3": return 20
    case "4": return 21
    case "6": return 22
    case "5": return 23
    case "=", "equal", "plus": return 24
    case "9": return 25
    case "7": return 26
    case "-", "minus": return 27
    case "8": return 28
    case "0": return 29
    case "]": return 30
    case "o": return 31
    case "u": return 32
    case "[": return 33
    case "i": return 34
    case "p": return 35
    case "return", "enter": return 36
    case "l": return 37
    case "j": return 38
    case "'", "quote": return 39
    case "k": return 40
    case ";", "semicolon": return 41
    case "\\", "backslash": return 42
    case ",", "comma": return 43
    case "/", "slash": return 44
    case "n": return 45
    case "m": return 46
    case ".", "period": return 47
    case "tab": return 48
    case "space", " ": return 49
    case "`", "grave": return 50
    case "delete", "backspace": return 51
    case "escape", "esc": return 53
    case "f5": return 96
    case "f6": return 97
    case "f7": return 98
    case "f3": return 99
    case "f8": return 100
    case "f9": return 101
    case "f11": return 103
    case "f10": return 109
    case "f12": return 111
    case "home": return 115
    case "pageup", "page_up": return 116
    case "forwarddelete", "forward_delete", "del": return 117
    case "f4": return 118
    case "end": return 119
    case "f2": return 120
    case "pagedown", "page_down": return 121
    case "f1": return 122
    case "left", "arrowleft": return 123
    case "right", "arrowright": return 124
    case "down", "arrowdown": return 125
    case "up", "arrowup": return 126
    default: return nil
    }
}

func modFlags(_ mods: [String]) -> CGEventFlags {
    var f: CGEventFlags = []
    for m in mods {
        switch m.lowercased() {
        case "cmd", "command", "meta", "super": f.insert(.maskCommand)
        case "shift": f.insert(.maskShift)
        case "alt", "opt", "option": f.insert(.maskAlternate)
        case "ctrl", "control": f.insert(.maskControl)
        default: break
        }
    }
    return f
}

func postMouse(_ type: CGEventType, _ pt: CGPoint, button: CGMouseButton = .left, clickCount: Int64 = 1, flags: CGEventFlags = []) {
    guard let ev = CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: pt, mouseButton: button) else { return }
    ev.setIntegerValueField(.mouseEventClickState, value: clickCount)
    ev.flags = flags
    ev.post(tap: .cghidEventTap)
}

func mouseButton(_ name: String) -> (CGMouseButton, CGEventType, CGEventType, CGEventType) {
    switch name.lowercased() {
    case "right", "secondary": return (.right, .rightMouseDown, .rightMouseUp, .rightMouseDragged)
    case "middle", "center": return (.center, .otherMouseDown, .otherMouseUp, .otherMouseDragged)
    default: return (.left, .leftMouseDown, .leftMouseUp, .leftMouseDragged)
    }
}

func typeUnicode(_ text: String) {
    let utf16 = Array(text.utf16)
    var i = 0
    while i < utf16.count {
        let end = min(i + 20, utf16.count)
        let chunk = Array(utf16[i..<end])
        if let down = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: true),
           let up = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: false) {
            chunk.withUnsafeBufferPointer { buf in
                guard let base = buf.baseAddress else { return }
                down.keyboardSetUnicodeString(stringLength: chunk.count, unicodeString: base)
                up.keyboardSetUnicodeString(stringLength: chunk.count, unicodeString: base)
            }
            down.post(tap: .cghidEventTap)
            up.post(tap: .cghidEventTap)
            usleep(3000)
        }
        i = end
    }
}

func axString(_ el: AXUIElement, _ attr: String) -> String? {
    var val: CFTypeRef?
    guard AXUIElementCopyAttributeValue(el, attr as CFString, &val) == .success, let v = val else { return nil }
    if let s = v as? String { return s }
    return nil
}

func axPoint(_ el: AXUIElement, _ attr: String) -> CGPoint? {
    var val: CFTypeRef?
    guard AXUIElementCopyAttributeValue(el, attr as CFString, &val) == .success, let v = val else { return nil }
    var pt = CGPoint.zero
    if CFGetTypeID(v) == AXValueGetTypeID() && AXValueGetValue(v as! AXValue, .cgPoint, &pt) {
        return pt
    }
    return nil
}

func axSize(_ el: AXUIElement, _ attr: String) -> CGSize? {
    var val: CFTypeRef?
    guard AXUIElementCopyAttributeValue(el, attr as CFString, &val) == .success, let v = val else { return nil }
    var sz = CGSize.zero
    if CFGetTypeID(v) == AXValueGetTypeID() && AXValueGetValue(v as! AXValue, .cgSize, &sz) {
        return sz
    }
    return nil
}

func axChildren(_ el: AXUIElement) -> [AXUIElement] {
    var val: CFTypeRef?
    guard AXUIElementCopyAttributeValue(el, kAXChildrenAttribute as CFString, &val) == .success,
          let arr = val as? [AXUIElement] else { return [] }
    return arr
}

func displayList() -> [[String: Any]] {
    var out: [[String: Any]] = []
    for s in NSScreen.screens {
        let f = s.frame
        let mainH = NSScreen.screens.first?.frame.height ?? f.height
        let topY = mainH - f.maxY
        out.append([
            "x": Int(round(f.minX)),
            "y": Int(round(topY)),
            "w": Int(round(f.width)),
            "h": Int(round(f.height)),
            "scale": Double(s.backingScaleFactor),
            "name": s.localizedName,
        ])
    }
    return out
}

func windowList() -> [[String: Any]] {
    guard let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] else {
        return []
    }
    let frontPid = NSWorkspace.shared.frontmostApplication?.processIdentifier ?? -1
    var out: [[String: Any]] = []
    for w in list {
        let layer = w[kCGWindowLayer as String] as? Int ?? 0
        if layer != 0 { continue }
        guard let b = w[kCGWindowBounds as String] as? [String: Any] else { continue }
        let ww = Int(round((b["Width"] as? Double) ?? 0))
        let wh = Int(round((b["Height"] as? Double) ?? 0))
        if ww < 40 || wh < 30 { continue }
        let pid = (w[kCGWindowOwnerPID as String] as? Int32) ?? 0
        let owner = w[kCGWindowOwnerName as String] as? String ?? ""
        let title = w[kCGWindowName as String] as? String ?? ""
        out.append([
            "app": owner,
            "title": title,
            "pid": Int(pid),
            "id": w[kCGWindowNumber as String] as? Int ?? 0,
            "x": Int(round((b["X"] as? Double) ?? 0)),
            "y": Int(round((b["Y"] as? Double) ?? 0)),
            "w": ww,
            "h": wh,
            "active": pid == frontPid,
        ])
    }
    return out
}

func findApp(_ name: String?) -> NSRunningApplication? {
    guard let name = name?.trimmingCharacters(in: .whitespacesAndNewlines), !name.isEmpty else {
        return NSWorkspace.shared.frontmostApplication
    }
    let low = name.lowercased()
    return NSWorkspace.shared.runningApplications.first { app in
        guard let n = app.localizedName?.lowercased() else { return false }
        return n == low || n.contains(low) || (app.bundleIdentifier?.lowercased().contains(low) ?? false)
    }
}

let data = readStdin()
guard let req = (try? JSONSerialization.jsonObject(with: data, options: [])) as? [String: Any],
      let op = req["op"] as? String else {
    fail("invalid request json")
}

switch op {
case "permissions":
    let ax = AXIsProcessTrusted()
    let screen = CGPreflightScreenCaptureAccess()
    emit(["ok": true, "accessibility": ax, "screen_recording": screen])

case "displays":
    emit(["ok": true, "displays": displayList()])

case "windows":
    emit(["ok": true, "windows": windowList()])

case "apps":
    let front = NSWorkspace.shared.frontmostApplication?.localizedName ?? ""
    let apps = NSWorkspace.shared.runningApplications
        .filter { $0.activationPolicy == .regular }
        .compactMap { $0.localizedName }
        .sorted()
    emit(["ok": true, "frontmost": front, "apps": apps])

case "focus":
    let targetName = req["app"] as? String
    guard let app = findApp(targetName) else {
        fail("app not running: \(targetName ?? "")")
    }
    app.activate(options: [.activateAllWindows, .activateIgnoringOtherApps])
    if let winSub = req["window"] as? String, !winSub.isEmpty {
        let axApp = AXUIElementCreateApplication(app.processIdentifier)
        var val: CFTypeRef?
        if AXUIElementCopyAttributeValue(axApp, kAXWindowsAttribute as CFString, &val) == .success,
           let wins = val as? [AXUIElement] {
            let low = winSub.lowercased()
            for w in wins {
                if let t = axString(w, kAXTitleAttribute as String), t.lowercased().contains(low) {
                    AXUIElementPerformAction(w, kAXRaiseAction as CFString)
                    break
                }
            }
        }
    }
    emit(["ok": true, "app": app.localizedName ?? ""])

case "clipboard_read":
    let s = NSPasteboard.general.string(forType: .string) ?? ""
    emit(["ok": true, "text": s])

case "clipboard_write":
    let s = req["text"] as? String ?? ""
    NSPasteboard.general.clearContents()
    NSPasteboard.general.setString(s, forType: .string)
    emit(["ok": true])

case "move":
    let x = (req["x"] as? NSNumber)?.doubleValue ?? 0
    let y = (req["y"] as? NSNumber)?.doubleValue ?? 0
    let pt = CGPoint(x: x, y: y)
    postMouse(.mouseMoved, pt)
    emit(["ok": true])

case "click":
    let x = (req["x"] as? NSNumber)?.doubleValue ?? 0
    let y = (req["y"] as? NSNumber)?.doubleValue ?? 0
    let btnName = req["button"] as? String ?? "left"
    let count = Int64(max(1, min(3, (req["count"] as? NSNumber)?.intValue ?? 1)))
    let flags = modFlags(req["modifiers"] as? [String] ?? [])
    let (btn, downT, upT, _) = mouseButton(btnName)
    let pt = CGPoint(x: x, y: y)
    postMouse(.mouseMoved, pt, flags: flags)
    usleep(12000)
    for c in 1...count {
        postMouse(downT, pt, button: btn, clickCount: c, flags: flags)
        usleep(18000)
        postMouse(upT, pt, button: btn, clickCount: c, flags: flags)
        if c < count { usleep(40000) }
    }
    emit(["ok": true])

case "drag":
    let fx = (req["from_x"] as? NSNumber)?.doubleValue ?? 0
    let fy = (req["from_y"] as? NSNumber)?.doubleValue ?? 0
    let tx = (req["x"] as? NSNumber)?.doubleValue ?? 0
    let ty = (req["y"] as? NSNumber)?.doubleValue ?? 0
    let flags = modFlags(req["modifiers"] as? [String] ?? [])
    let (btn, downT, upT, dragT) = mouseButton(req["button"] as? String ?? "left")
    let p0 = CGPoint(x: fx, y: fy)
    let p1 = CGPoint(x: tx, y: ty)
    postMouse(.mouseMoved, p0, flags: flags)
    usleep(15000)
    postMouse(downT, p0, button: btn, clickCount: 1, flags: flags)
    let steps = 16
    for i in 1...steps {
        let t = Double(i) / Double(steps)
        let pt = CGPoint(x: fx + (tx - fx) * t, y: fy + (ty - fy) * t)
        postMouse(dragT, pt, button: btn, clickCount: 1, flags: flags)
        usleep(10000)
    }
    postMouse(upT, p1, button: btn, clickCount: 1, flags: flags)
    emit(["ok": true])

case "scroll":
    let dx = Int32((req["dx"] as? NSNumber)?.intValue ?? 0)
    let dy = Int32((req["dy"] as? NSNumber)?.intValue ?? 0)
    if let xn = req["x"] as? NSNumber, let yn = req["y"] as? NSNumber {
        postMouse(.mouseMoved, CGPoint(x: xn.doubleValue, y: yn.doubleValue))
        usleep(8000)
    }
    // Positive dy in tool API = scroll down -> negative CGEvent wheel delta.
    guard let ev = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 2, wheel1: -dy, wheel2: -dx, wheel3: 0) else {
        fail("could not create scroll event")
    }
    ev.post(tap: .cghidEventTap)
    emit(["ok": true])

case "type":
    let text = req["text"] as? String ?? ""
    typeUnicode(text)
    emit(["ok": true])

case "key":
    let name = req["key"] as? String ?? ""
    let mods = req["modifiers"] as? [String] ?? []
    let flags = modFlags(mods)
    if let code = keyCode(for: name) {
        guard let down = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: true),
              let up = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: false) else {
            fail("could not create key event")
        }
        down.flags = flags
        up.flags = flags
        down.post(tap: .cghidEventTap)
        usleep(12000)
        up.post(tap: .cghidEventTap)
        emit(["ok": true])
    } else if name.count == 1 && flags.isEmpty {
        typeUnicode(name)
        emit(["ok": true])
    } else {
        fail("unknown key: \(name)")
    }

case "snapshot":
    if !AXIsProcessTrusted() {
        fail("Accessibility permission is required for snapshot (System Settings → Privacy & Security → Accessibility)")
    }
    let appName = req["app"] as? String
    guard let app = findApp(appName) else {
        fail("app not found")
    }
    let axApp = AXUIElementCreateApplication(app.processIdentifier)
    var root: AXUIElement = axApp
    var winTitle = ""
    var winVal: CFTypeRef?
    if AXUIElementCopyAttributeValue(axApp, kAXFocusedWindowAttribute as CFString, &winVal) == .success,
       let w = winVal {
        root = (w as! AXUIElement)
        winTitle = axString(root, kAXTitleAttribute as String) ?? ""
    }
    let interactive: Set<String> = [
        "AXButton", "AXLink", "AXTextField", "AXTextArea", "AXSearchField",
        "AXCheckBox", "AXRadioButton", "AXPopUpButton", "AXComboBox",
        "AXMenuButton", "AXMenuItem", "AXTab", "AXSlider", "AXDisclosureTriangle",
        "AXOutlineRow", "AXRow", "AXIncrementor",
    ]
    var nodes: [[String: Any]] = []
    var visited = 0
    let maxNodes = max(20, min(200, (req["limit"] as? NSNumber)?.intValue ?? 120))
    func walk(_ el: AXUIElement, _ depth: Int) {
        if depth > 14 || nodes.count >= maxNodes || visited > 2500 { return }
        visited += 1
        let role = axString(el, kAXRoleAttribute as String) ?? ""
        if interactive.contains(role) {
            if let pt = axPoint(el, kAXPositionAttribute as String),
               let sz = axSize(el, kAXSizeAttribute as String),
               sz.width >= 4 && sz.height >= 4 {
                let title = axString(el, kAXTitleAttribute as String)
                    ?? axString(el, kAXDescriptionAttribute as String)
                    ?? axString(el, kAXHelpAttribute as String)
                    ?? ""
                let value = axString(el, kAXValueAttribute as String) ?? ""
                let shortVal = String(value.prefix(80))
                let shortTitle = String(title.replacingOccurrences(of: "\n", with: " ").prefix(80))
                nodes.append([
                    "ref": nodes.count,
                    "role": role.replacingOccurrences(of: "AX", with: "").lowercased(),
                    "name": shortTitle,
                    "value": shortVal,
                    "x": Int(round(pt.x + sz.width / 2)),
                    "y": Int(round(pt.y + sz.height / 2)),
                    "w": Int(round(sz.width)),
                    "h": Int(round(sz.height)),
                ])
            }
        }
        for c in axChildren(el) {
            walk(c, depth + 1)
            if nodes.count >= maxNodes || visited > 2500 { return }
        }
    }
    walk(root, 0)
    emit([
        "ok": true,
        "app": app.localizedName ?? "",
        "window": winTitle,
        "nodes": nodes,
        "displays": displayList(),
    ])

default:
    fail("unknown op: \(op)")
}
"#;

pub fn summary(a: &Value) -> String {
    let g = |k: &str| a[k].as_str().unwrap_or("").to_string();
    let action = g("action");
    match action.as_str() {
        "click" | "double_click" | "right_click" | "move" | "hover" => {
            if let Some(r) = a["ref"].as_u64() {
                format!("{action} ref {r}")
            } else {
                format!("{action} {}, {}", a["x"], a["y"])
            }
        }
        "drag" => format!("drag {},{} → {},{}", a["from_x"], a["from_y"], a["x"], a["y"]),
        "type" => format!("type {}", g("text")),
        "key" | "hotkey" => format!("key {}", g("key")),
        "scroll" => format!("scroll dx={} dy={}", a["dx"].as_i64().unwrap_or(0), a["dy"].as_i64().unwrap_or(0)),
        "focus" | "activate" => format!("focus {}", g("app")),
        "snapshot" => {
            let app = g("app");
            if app.is_empty() { "snapshot".into() } else { format!("snapshot {app}") }
        }
        "clipboard_write" => "clipboard write".into(),
        other => other.to_string(),
    }
}

pub fn run(a: &Value) -> Result<String, String> {
    let action = a["action"].as_str().unwrap_or("").trim().to_ascii_lowercase();
    match action.as_str() {
        "screenshot" | "shot" => screenshot(a),
        "wait" => {
            let ms = a["ms"].as_u64().unwrap_or(500).min(10_000);
            std::thread::sleep(std::time::Duration::from_millis(ms));
            Ok(format!("waited {ms}ms"))
        }
        "permissions" | "check" => {
            let v = call(json!({"op": "permissions"}))?;
            let ax = v["accessibility"].as_bool().unwrap_or(false);
            let sc = v["screen_recording"].as_bool().unwrap_or(false);
            Ok(format!("accessibility: {}\nscreen_recording: {}", if ax { "granted" } else { "denied" }, if sc { "granted" } else { "denied" }))
        }
        "displays" => {
            let v = call(json!({"op": "displays"}))?;
            let mut out = String::new();
            for (i, d) in v["displays"].as_array().into_iter().flatten().enumerate() {
                out.push_str(&format!(
                    "display {i}: {} ({}×{} @{}x, origin {},{})\n",
                    d["name"].as_str().unwrap_or("Display"),
                    d["w"].as_i64().unwrap_or(0),
                    d["h"].as_i64().unwrap_or(0),
                    d["scale"].as_f64().unwrap_or(1.0),
                    d["x"].as_i64().unwrap_or(0),
                    d["y"].as_i64().unwrap_or(0),
                ));
            }
            Ok(out.trim_end().to_string())
        }
        "windows" | "list_windows" => {
            let v = call(json!({"op": "windows"}))?;
            let mut out = String::new();
            for w in v["windows"].as_array().into_iter().flatten() {
                let mark = if w["active"].as_bool() == Some(true) { "*" } else { " " };
                let app = w["app"].as_str().unwrap_or("");
                let title = w["title"].as_str().unwrap_or("");
                out.push_str(&format!(
                    "{mark} {app} — {title} ({},{} {}×{})\n",
                    w["x"].as_i64().unwrap_or(0),
                    w["y"].as_i64().unwrap_or(0),
                    w["w"].as_i64().unwrap_or(0),
                    w["h"].as_i64().unwrap_or(0),
                ));
            }
            Ok(if out.is_empty() { "no visible windows".into() } else { out.trim_end().to_string() })
        }
        "apps" | "frontmost" => {
            let v = call(json!({"op": "apps"}))?;
            let front = v["frontmost"].as_str().unwrap_or("");
            let apps: Vec<&str> = v["apps"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            Ok(format!("frontmost: {front}\napps: {}", apps.join(", ")))
        }
        "focus" | "activate" => {
            let app = a["app"].as_str().unwrap_or("").trim();
            if app.is_empty() {
                return Err("focus needs app".into());
            }
            let win = a["window"].as_str().unwrap_or("").trim();
            let v = call(json!({"op": "focus", "app": app, "window": win}))?;
            Ok(format!("focused {}", v["app"].as_str().unwrap_or(app)))
        }
        "clipboard_read" => {
            let v = call(json!({"op": "clipboard_read"}))?;
            Ok(v["text"].as_str().unwrap_or("").to_string())
        }
        "clipboard_write" => {
            let text = a["text"].as_str().unwrap_or("");
            call(json!({"op": "clipboard_write", "text": text}))?;
            Ok(format!("copied {} chars to clipboard", text.chars().count()))
        }
        "snapshot" | "look" => {
            let app = a["app"].as_str().unwrap_or("").trim();
            let limit = a["limit"].as_u64().unwrap_or(120).clamp(20, 200);
            let v = call(json!({"op": "snapshot", "app": app, "limit": limit}))?;
            let mut refs = Vec::new();
            let mut out = format!(
                "{}{}\n",
                v["app"].as_str().unwrap_or(""),
                match v["window"].as_str().unwrap_or("") {
                    "" => String::new(),
                    t => format!(" — {t}"),
                }
            );
            let nodes = v["nodes"].as_array().cloned().unwrap_or_default();
            if nodes.is_empty() {
                out.push_str("\n(no interactive controls found)\n");
            } else {
                out.push('\n');
                for n in &nodes {
                    let r = n["ref"].as_u64().unwrap_or(0);
                    let role = n["role"].as_str().unwrap_or("?");
                    let name = n["name"].as_str().unwrap_or("");
                    let val = n["value"].as_str().unwrap_or("");
                    let x = n["x"].as_f64().unwrap_or(0.0);
                    let y = n["y"].as_f64().unwrap_or(0.0);
                    refs.push((x, y, format!("{role} {name}")));
                    let mut line = format!("[{r}] {role}");
                    if !name.is_empty() {
                        line.push_str(&format!(" \"{}\"", name.replace('"', "'")));
                    }
                    if !val.is_empty() && val != name {
                        line.push_str(&format!(" = \"{}\"", val.replace('"', "'")));
                    }
                    line.push_str(&format!(" ({},{})", x.round() as i64, y.round() as i64));
                    out.push_str(&line);
                    out.push('\n');
                }
            }
            *AX_REFS.lock().unwrap_or_else(|e| e.into_inner()) = refs;
            Ok(out.trim_end().to_string())
        }
        "move" | "hover" => {
            let (x, y) = resolve_point(a)?;
            call(json!({"op": "move", "x": x, "y": y}))?;
            Ok(format!("moved to {x}, {y}"))
        }
        "click" | "double_click" | "right_click" => {
            let (x, y) = resolve_point(a)?;
            let button = if action == "right_click" {
                "right"
            } else {
                a["button"].as_str().unwrap_or("left")
            };
            let count = if action == "double_click" {
                2
            } else {
                a["count"].as_u64().unwrap_or(1).clamp(1, 3)
            };
            let modifiers = parse_mods(a);
            call(json!({"op": "click", "x": x, "y": y, "button": button, "count": count, "modifiers": modifiers}))?;
            Ok(format!("{action} {x}, {y}"))
        }
        "drag" => {
            let fx = a["from_x"].as_f64().filter(|n| n.is_finite()).ok_or("drag needs from_x and from_y")?;
            let fy = a["from_y"].as_f64().filter(|n| n.is_finite()).ok_or("drag needs from_x and from_y")?;
            let (tx, ty) = resolve_point(a)?;
            let modifiers = parse_mods(a);
            let button = a["button"].as_str().unwrap_or("left");
            call(json!({"op": "drag", "from_x": fx, "from_y": fy, "x": tx, "y": ty, "button": button, "modifiers": modifiers}))?;
            Ok(format!("dragged {fx:.0},{fy:.0} → {tx:.0},{ty:.0}"))
        }
        "scroll" => {
            let dx = a["dx"].as_i64().unwrap_or(0).clamp(-4000, 4000);
            let dy = a["dy"].as_i64().unwrap_or(0).clamp(-4000, 4000);
            if dx == 0 && dy == 0 {
                return Err("scroll needs dx or dy (positive dy is down, in pixels)".into());
            }
            let mut req = json!({"op": "scroll", "dx": dx, "dy": dy});
            if a.get("ref").is_some() || (a.get("x").is_some() && a.get("y").is_some()) {
                let (x, y) = resolve_point(a)?;
                req["x"] = json!(x);
                req["y"] = json!(y);
            }
            call(req)?;
            Ok(format!("scrolled dx={dx} dy={dy}"))
        }
        "type" => {
            let text: String = a["text"].as_str().unwrap_or("").chars().take(4000).collect();
            if text.is_empty() {
                return Err("type needs text".into());
            }
            if a.get("ref").is_some() || (a.get("x").is_some() && a.get("y").is_some()) {
                let (x, y) = resolve_point(a)?;
                call(json!({"op": "click", "x": x, "y": y, "button": "left", "count": 1, "modifiers": []}))?;
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
            call(json!({"op": "type", "text": text}))?;
            Ok(format!("typed {} chars", text.chars().count()))
        }
        "key" | "hotkey" => {
            let raw = a["key"].as_str().unwrap_or("").trim();
            let (key, mut mods) = parse_key_chord(raw)?;
            for m in parse_mods(a) {
                if !mods.contains(&m) {
                    mods.push(m);
                }
            }
            call(json!({"op": "key", "key": key, "modifiers": mods}))?;
            Ok(if mods.is_empty() { format!("key {key}") } else { format!("key {}+{key}", mods.join("+")) })
        }
        _ => Err("action is screenshot, snapshot, click, double_click, right_click, move, hover, drag, scroll, type, key, hotkey, windows, apps, focus, displays, clipboard_read, clipboard_write, wait, or permissions".into()),
    }
}

fn screenshot(a: &Value) -> Result<String, String> {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let path = std::env::temp_dir().join(format!("kiln-screen-{ms}.png"));
    #[cfg(target_os = "macos")]
    {
        let mut cmd = Command::new("screencapture");
        cmd.args(["-x", "-t", "png"]);
        if let Some(r) = a.get("region") {
            let rx = r["x"].as_i64().unwrap_or(0);
            let ry = r["y"].as_i64().unwrap_or(0);
            let rw = r["w"].as_i64().unwrap_or(0);
            let rh = r["h"].as_i64().unwrap_or(0);
            if rw > 0 && rh > 0 {
                cmd.arg(format!("-R{rx},{ry},{rw},{rh}"));
            }
        }
        cmd.arg(&path);
        let out = cmd.output().map_err(|e| format!("screencapture: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() { "screencapture failed".into() } else { err });
        }
        let info = call(json!({"op": "displays"})).ok();
        if let Some(d) = info.as_ref().and_then(|v| v["displays"].as_array()).and_then(|arr| arr.first()) {
            return Ok(format!(
                "screenshot {} (logical {}×{} @{}x — click coordinates use logical points)",
                path.display(),
                d["w"].as_i64().unwrap_or(0),
                d["h"].as_i64().unwrap_or(0),
                d["scale"].as_f64().unwrap_or(1.0),
            ));
        }
        return Ok(format!("screenshot {}", path.display()));
    }
    #[cfg(target_os = "linux")]
    {
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|s| !s.is_empty());
        let region = a.get("region").and_then(|r| {
            let (rx, ry, rw, rh) = (r["x"].as_i64()?, r["y"].as_i64()?, r["w"].as_i64()?, r["h"].as_i64()?);
            (rw > 0 && rh > 0).then_some((rx, ry, rw, rh))
        });
        let status = if wayland && has_bin("grim") {
            let mut cmd = Command::new("grim");
            if let Some((rx, ry, rw, rh)) = region {
                cmd.args(["-g", &format!("{rx},{ry} {rw}x{rh}")]);
            }
            cmd.arg(&path).output()
        } else if has_bin("scrot") {
            let mut cmd = Command::new("scrot");
            if let Some((rx, ry, rw, rh)) = region {
                cmd.args(["-a", &format!("{rx},{ry},{rw},{rh}")]);
            }
            cmd.arg(&path).output()
        } else if has_bin("import") {
            let mut cmd = Command::new("import");
            cmd.args(["-window", "root"]);
            if let Some((rx, ry, rw, rh)) = region {
                cmd.args(["-crop", &format!("{rw}x{rh}+{rx}+{ry}")]);
            }
            cmd.arg(&path).output()
        } else {
            return Err("install grim (Wayland), scrot, or ImageMagick import (X11) for screenshots".into());
        };
        let out = status.map_err(|e| format!("screenshot: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        return Ok(format!("screenshot {}", path.display()));
    }
    #[cfg(target_os = "windows")]
    {
        let p = path.to_string_lossy().replace('\'', "''");
        let ps = match a.get("region").and_then(|r| {
            let (rx, ry, rw, rh) = (r["x"].as_i64()?, r["y"].as_i64()?, r["w"].as_i64()?, r["h"].as_i64()?);
            (rw > 0 && rh > 0).then_some((rx, ry, rw, rh))
        }) {
            Some((rx, ry, rw, rh)) => format!(
                "Add-Type -AssemblyName System.Windows.Forms,System.Drawing;$b=New-Object System.Drawing.Bitmap({rw},{rh});$g=[System.Drawing.Graphics]::FromImage($b);$g.CopyFromScreen({rx},{ry},0,0,$b.Size);$b.Save('{p}');Write-Output 'ok'"
            ),
            None => format!(
                "Add-Type -AssemblyName System.Windows.Forms,System.Drawing;$s=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds;$b=New-Object System.Drawing.Bitmap($s.Width,$s.Height);$g=[System.Drawing.Graphics]::FromImage($b);$g.CopyFromScreen($s.Location,[System.Drawing.Point]::Empty,$s.Size);$b.Save('{p}');Write-Output ('{0}x{1}' -f $s.Width,$s.Height)"
            ),
        };
        let dims = run_powershell(&ps)?;
        return Ok(format!("screenshot {} ({dims})", path.display()));
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = (a, path);
        Err("screenshot is supported on macOS, Linux, and Windows".into())
    }
}

fn resolve_point(a: &Value) -> Result<(f64, f64), String> {
    if let Some(r) = a["ref"].as_u64() {
        let refs = AX_REFS.lock().unwrap_or_else(|e| e.into_inner());
        let (x, y, _) = refs
            .get(r as usize)
            .ok_or_else(|| format!("no ref {r} in latest snapshot; call snapshot first"))?;
        return Ok((*x, *y));
    }
    let n = |k: &str| a[k].as_f64().filter(|n| n.is_finite());
    match (n("x"), n("y")) {
        (Some(x), Some(y)) if (-10_000.0..=20_000.0).contains(&x) && (-10_000.0..=20_000.0).contains(&y) => Ok((x, y)),
        _ => Err("needs x and y (logical coordinates) or ref from snapshot".into()),
    }
}

fn parse_mods(a: &Value) -> Vec<String> {
    a["modifiers"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| matches!(s.as_str(), "cmd" | "command" | "meta" | "super" | "shift" | "alt" | "opt" | "option" | "ctrl" | "control"))
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_key_chord(raw: &str) -> Result<(String, Vec<String>), String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("key needs a name or chord (e.g. 'return' or 'cmd+k')".into());
    }
    let parts: Vec<&str> = s.split('+').map(str::trim).filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return Err("key needs a name".into());
    }
    let mut mods = Vec::new();
    for p in &parts[..parts.len() - 1] {
        let low = p.to_ascii_lowercase();
        let norm = match low.as_str() {
            "cmd" | "command" | "meta" | "super" => "cmd",
            "ctrl" | "control" => "ctrl",
            "alt" | "opt" | "option" => "alt",
            "shift" => "shift",
            _ => return Err(format!("unknown modifier: {p}")),
        };
        if !mods.iter().any(|m| m == norm) {
            mods.push(norm.to_string());
        }
    }
    let key = parts[parts.len() - 1].to_ascii_lowercase();
    Ok((key, mods))
}

fn call(req: Value) -> Result<Value, String> {
    #[cfg(target_os = "macos")]
    {
        let bin = ensure_helper()?;
        let body = serde_json::to_vec(&req).map_err(|e| e.to_string())?;
        let mut child = Command::new(&bin)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("computer helper: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(&body);
        }
        let out = child.wait_with_output().map_err(|e| format!("computer helper: {e}"))?;
        let v: Value = serde_json::from_slice(&out.stdout)
            .map_err(|_| {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                if err.is_empty() { "computer helper returned invalid response".into() } else { err }
            })?;
        if v["ok"].as_bool() != Some(true) {
            return Err(v["error"].as_str().unwrap_or("computer action failed").to_string());
        }
        Ok(v)
    }
    #[cfg(target_os = "linux")]
    {
        call_linux(&req)
    }
    #[cfg(target_os = "windows")]
    {
        call_windows(&req)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = req;
        Err("computer control is supported on macOS, Linux, and Windows".into())
    }
}

#[cfg(target_os = "linux")]
fn has_bin(bin: &str) -> bool {
    std::env::var_os("PATH")
        .map(|pv| std::env::split_paths(&pv).any(|d| d.join(bin).is_file()))
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn run_cmd(bin: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(bin).args(args).output().map_err(|e| format!("{bin}: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() { format!("{bin} failed") } else { err });
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(target_os = "linux")]
fn call_linux(req: &Value) -> Result<Value, String> {
    let op = req["op"].as_str().unwrap_or("");
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|s| !s.is_empty());
    let has_xdo = has_bin("xdotool");
    let has_ydo = has_bin("ydotool");
    let has_wtype = has_bin("wtype");
    match op {
        "permissions" => Ok(json!({
            "ok": true,
            "accessibility": has_xdo || has_ydo || has_wtype,
            "screen_recording": has_bin("grim") || has_bin("scrot") || has_bin("import"),
            "session": if wayland { "wayland" } else { "x11" },
        })),
        "displays" => {
            if has_bin("xrandr") {
                let txt = run_cmd("xrandr", &["--current"])?;
                let mut displays = Vec::new();
                for line in txt.lines().filter(|l| l.contains(" connected")) {
                    let name = line.split_whitespace().next().unwrap_or("Display");
                    let geom = line.split_whitespace().find(|t| t.contains('x') && t.contains('+')).unwrap_or("0x0+0+0");
                    let mut p = geom.split(['x', '+']);
                    let w = p.next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
                    let h = p.next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
                    let x = p.next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
                    let y = p.next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
                    displays.push(json!({"name": name, "x": x, "y": y, "w": w, "h": h, "scale": 1.0}));
                }
                return Ok(json!({"ok": true, "displays": displays}));
            }
            Ok(json!({"ok": true, "displays": [{"name": "Display", "x": 0, "y": 0, "w": 1920, "h": 1080, "scale": 1.0}]}))
        }
        "windows" => {
            if has_bin("wmctrl") {
                let txt = run_cmd("wmctrl", &["-lG"])?;
                let mut windows = Vec::new();
                for line in txt.lines() {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if parts.len() >= 8 {
                        let title = parts[7..].join(" ");
                        windows.push(json!({
                            "app": parts[6], "title": title, "active": false,
                            "x": parts[2].parse::<i64>().unwrap_or(0),
                            "y": parts[3].parse::<i64>().unwrap_or(0),
                            "w": parts[4].parse::<i64>().unwrap_or(0),
                            "h": parts[5].parse::<i64>().unwrap_or(0),
                        }));
                    }
                }
                return Ok(json!({"ok": true, "windows": windows}));
            }
            Err("install wmctrl to list windows on Linux".into())
        }
        "apps" => Ok(json!({"ok": true, "frontmost": if has_xdo { run_cmd("xdotool", &["getactivewindow", "getwindowname"]).unwrap_or_default() } else { String::new() }, "apps": []})),
        "focus" => {
            let app = req["app"].as_str().unwrap_or("");
            if has_bin("wmctrl") {
                run_cmd("wmctrl", &["-a", app])?;
            } else if has_xdo {
                run_cmd("xdotool", &["search", "--name", app, "windowactivate"])?;
            } else {
                return Err("install wmctrl or xdotool to focus windows on Linux".into());
            }
            Ok(json!({"ok": true, "app": app}))
        }
        "clipboard_read" => {
            let text = if wayland && has_bin("wl-paste") {
                run_cmd("wl-paste", &[])?
            } else if has_bin("xclip") {
                run_cmd("xclip", &["-o", "-selection", "clipboard"])?
            } else if has_bin("xsel") {
                run_cmd("xsel", &["-ob"])?
            } else {
                return Err("install wl-paste (Wayland), xclip, or xsel for clipboard_read".into());
            };
            Ok(json!({"ok": true, "text": text}))
        }
        "clipboard_write" => {
            let text = req["text"].as_str().unwrap_or("");
            let (bin, args): (&str, &[&str]) = if wayland && has_bin("wl-copy") {
                ("wl-copy", &[])
            } else if has_bin("xclip") {
                ("xclip", &["-i", "-selection", "clipboard"])
            } else if has_bin("xsel") {
                ("xsel", &["-ib"])
            } else {
                return Err("install wl-copy (Wayland), xclip, or xsel for clipboard_write".into());
            };
            let mut child = Command::new(bin).args(args).stdin(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
            if let Some(mut s) = child.stdin.take() {
                let _ = s.write_all(text.as_bytes());
            }
            let _ = child.wait();
            Ok(json!({"ok": true}))
        }
        "move" => {
            let x = req["x"].as_f64().unwrap_or(0.0).round() as i64;
            let y = req["y"].as_f64().unwrap_or(0.0).round() as i64;
            if has_xdo && !wayland {
                run_cmd("xdotool", &["mousemove", &x.to_string(), &y.to_string()])?;
            } else if has_ydo {
                run_cmd("ydotool", &["mousemove", "--absolute", "-x", &x.to_string(), "-y", &y.to_string()])?;
            } else {
                return Err("install xdotool (X11) or ydotool (Wayland) for mouse control".into());
            }
            Ok(json!({"ok": true}))
        }
        "click" => {
            let x = req["x"].as_f64().unwrap_or(0.0).round() as i64;
            let y = req["y"].as_f64().unwrap_or(0.0).round() as i64;
            let btn = match req["button"].as_str().unwrap_or("left") {
                "right" => "3",
                "middle" => "2",
                _ => "1",
            };
            let count = req["count"].as_u64().unwrap_or(1).clamp(1, 3);
            if has_xdo && !wayland {
                run_cmd("xdotool", &["mousemove", &x.to_string(), &y.to_string(), "click", "--repeat", &count.to_string(), btn])?;
            } else if has_ydo {
                run_cmd("ydotool", &["mousemove", "--absolute", "-x", &x.to_string(), "-y", &y.to_string()])?;
                let code = match btn { "3" => "0xC1", "2" => "0xC2", _ => "0xC0" };
                for _ in 0..count {
                    run_cmd("ydotool", &["click", code])?;
                }
            } else {
                return Err("install xdotool (X11) or ydotool (Wayland) for click".into());
            }
            Ok(json!({"ok": true}))
        }
        "drag" => {
            let fx = req["from_x"].as_f64().unwrap_or(0.0).round() as i64;
            let fy = req["from_y"].as_f64().unwrap_or(0.0).round() as i64;
            let tx = req["x"].as_f64().unwrap_or(0.0).round() as i64;
            let ty = req["y"].as_f64().unwrap_or(0.0).round() as i64;
            if has_xdo && !wayland {
                run_cmd("xdotool", &["mousemove", &fx.to_string(), &fy.to_string(), "mousedown", "1", "mousemove", &tx.to_string(), &ty.to_string(), "mouseup", "1"])?;
                Ok(json!({"ok": true}))
            } else {
                Err("drag on Linux currently requires X11 + xdotool".into())
            }
        }
        "scroll" => {
            let dy = req["dy"].as_i64().unwrap_or(0);
            let clicks = (dy.unsigned_abs() / 60).clamp(1, 10);
            if has_xdo && !wayland {
                let btn = if dy >= 0 { "5" } else { "4" };
                run_cmd("xdotool", &["click", "--repeat", &clicks.to_string(), btn])?;
                Ok(json!({"ok": true}))
            } else {
                Err("scroll on Linux currently requires X11 + xdotool".into())
            }
        }
        "type" => {
            let text = req["text"].as_str().unwrap_or("");
            if wayland && has_wtype {
                run_cmd("wtype", &[text])?;
            } else if has_xdo && !wayland {
                run_cmd("xdotool", &["type", "--clearmodifiers", "--", text])?;
            } else if has_ydo {
                run_cmd("ydotool", &["type", text])?;
            } else {
                return Err("install wtype (Wayland), xdotool (X11), or ydotool for typing".into());
            }
            Ok(json!({"ok": true}))
        }
        "key" => {
            let key = req["key"].as_str().unwrap_or("");
            let mods: Vec<String> = req["modifiers"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
            let mut chord = mods.join("+");
            if !chord.is_empty() {
                chord.push('+');
            }
            let mapped = match key {
                "return" | "enter" => "Return",
                "esc" | "escape" => "Escape",
                "backspace" | "delete" => "BackSpace",
                "forward_delete" | "del" => "Delete",
                "tab" => "Tab",
                "space" => "space",
                "up" => "Up",
                "down" => "Down",
                "left" => "Left",
                "right" => "Right",
                "pageup" => "Prior",
                "pagedown" => "Next",
                "home" => "Home",
                "end" => "End",
                other => other,
            };
            chord.push_str(mapped);
            if has_xdo && !wayland {
                run_cmd("xdotool", &["key", "--clearmodifiers", &chord])?;
                Ok(json!({"ok": true}))
            } else if wayland && has_wtype {
                run_cmd("wtype", &[mapped])?;
                Ok(json!({"ok": true}))
            } else {
                Err("install xdotool (X11) or wtype (Wayland) for key input".into())
            }
        }
        "snapshot" => Err("Accessibility snapshot requires macOS AXUIElement; use screenshot + click/type on Linux".into()),
        _ => Err(format!("unsupported op on Linux: {op}")),
    }
}

#[cfg(target_os = "windows")]
fn run_powershell(script: &str) -> Result<String, String> {
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .map_err(|e| format!("powershell: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() { "powershell failed".into() } else { err });
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(target_os = "windows")]
fn call_windows(req: &Value) -> Result<Value, String> {
    let op = req["op"].as_str().unwrap_or("");
    match op {
        "permissions" => Ok(json!({"ok": true, "accessibility": true, "screen_recording": true})),
        "displays" => {
            let s = run_powershell("Add-Type -AssemblyName System.Windows.Forms;$b=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds;Write-Output (\"{0}x{1}\" -f $b.Width,$b.Height)")?;
            let (w, h) = s.split_once('x').unwrap_or(("1920", "1080"));
            Ok(json!({"ok": true, "displays": [{"name": "Primary", "x": 0, "y": 0, "w": w.parse::<i64>().unwrap_or(1920), "h": h.parse::<i64>().unwrap_or(1080), "scale": 1.0}]}))
        }
        "windows" => {
            let s = run_powershell("Get-Process | Where-Object {$_.MainWindowTitle} | ForEach-Object {\"$($_.ProcessName) — $($_.MainWindowTitle)\"}")?;
            let windows: Vec<Value> = s.lines().map(|l| {
                let (app, title) = l.split_once(" — ").unwrap_or((l, ""));
                json!({"app": app, "title": title, "active": false, "x": 0, "y": 0, "w": 0, "h": 0})
            }).collect();
            Ok(json!({"ok": true, "windows": windows}))
        }
        "apps" => {
            let s = run_powershell("Get-Process | Where-Object {$_.MainWindowTitle} | Select-Object -ExpandProperty ProcessName -Unique")?;
            let apps: Vec<&str> = s.lines().collect();
            Ok(json!({"ok": true, "frontmost": apps.first().copied().unwrap_or(""), "apps": apps}))
        }
        "focus" => {
            let app = req["app"].as_str().unwrap_or("").replace('\'', "''");
            run_powershell(&format!("$ws=New-Object -ComObject WScript.Shell;$null=$ws.AppActivate('{app}')"))?;
            Ok(json!({"ok": true, "app": app}))
        }
        "clipboard_read" => Ok(json!({"ok": true, "text": run_powershell("Get-Clipboard -Raw")?})),
        "clipboard_write" => {
            let t = req["text"].as_str().unwrap_or("").replace('\'', "''");
            run_powershell(&format!("Set-Clipboard -Value '{t}'"))?;
            Ok(json!({"ok": true}))
        }
        "move" => {
            let x = req["x"].as_f64().unwrap_or(0.0).round() as i64;
            let y = req["y"].as_f64().unwrap_or(0.0).round() as i64;
            run_powershell(&format!("Add-Type -MemberDefinition '[DllImport(\"user32.dll\")] public static extern bool SetCursorPos(int X,int Y);' -Name U -Namespace W;[W.U]::SetCursorPos({x},{y})|Out-Null"))?;
            Ok(json!({"ok": true}))
        }
        "click" => {
            let x = req["x"].as_f64().unwrap_or(0.0).round() as i64;
            let y = req["y"].as_f64().unwrap_or(0.0).round() as i64;
            let (dn, up) = match req["button"].as_str().unwrap_or("left") {
                "right" => (0x08u32, 0x10u32),
                "middle" => (0x20u32, 0x40u32),
                _ => (0x02u32, 0x04u32),
            };
            let count = req["count"].as_u64().unwrap_or(1).clamp(1, 3);
            run_powershell(&format!(
                "Add-Type -MemberDefinition '[DllImport(\"user32.dll\")] public static extern bool SetCursorPos(int X,int Y);[DllImport(\"user32.dll\")] public static extern void mouse_event(uint f,int x,int y,uint d,int e);' -Name U -Namespace W;[W.U]::SetCursorPos({x},{y})|Out-Null;1..{count}|%{{[W.U]::mouse_event({dn},0,0,0,0);[W.U]::mouse_event({up},0,0,0,0);Start-Sleep -Milliseconds 35}}"
            ))?;
            Ok(json!({"ok": true}))
        }
        "type" => {
            let t = req["text"].as_str().unwrap_or("").replace('\'', "''");
            run_powershell(&format!("Add-Type -AssemblyName System.Windows.Forms;[System.Windows.Forms.SendKeys]::SendWait('{t}')"))?;
            Ok(json!({"ok": true}))
        }
        "scroll" => {
            let dy = -(req["dy"].as_i64().unwrap_or(0));
            run_powershell(&format!("Add-Type -MemberDefinition '[DllImport(\"user32.dll\")] public static extern void mouse_event(uint f,int x,int y,int d,int e);' -Name U -Namespace W;[W.U]::mouse_event(0x0800,0,0,{dy},0)"))?;
            Ok(json!({"ok": true}))
        }
        "key" => {
            let k = req["key"].as_str().unwrap_or("").replace('\'', "''");
            run_powershell(&format!("Add-Type -AssemblyName System.Windows.Forms;[System.Windows.Forms.SendKeys]::SendWait('{k}')"))?;
            Ok(json!({"ok": true}))
        }
        "snapshot" => Err("Accessibility snapshot requires macOS AXUIElement; use screenshot + click/type on Windows".into()),
        _ => Err(format!("unsupported op on Windows: {op}")),
    }
}

#[cfg(target_os = "macos")]
fn ensure_helper() -> Result<PathBuf, String> {
    let _guard = COMPILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = crate::store::data_dir().join("bin");
    let bin = dir.join(format!("kiln-computer-{COMPUTER_SWIFT_VERSION}"));
    if bin.is_file() {
        return Ok(bin);
    }
    if !Path::new("/usr/bin/swiftc").is_file() {
        return Err("swiftc not found".into());
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let src = dir.join(format!("kiln-computer-{COMPUTER_SWIFT_VERSION}.swift"));
    std::fs::write(&src, COMPUTER_SWIFT).map_err(|e| e.to_string())?;
    let tmp_bin = dir.join(format!("kiln-computer-{COMPUTER_SWIFT_VERSION}.tmp-{}", std::process::id()));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_key_chords() {
        assert_eq!(parse_key_chord("cmd+shift+p").unwrap(), ("p".into(), vec!["cmd".into(), "shift".into()]));
        assert_eq!(parse_key_chord("ctrl+c").unwrap(), ("c".into(), vec!["ctrl".into()]));
        assert_eq!(parse_key_chord("Return").unwrap(), ("return".into(), vec![]));
        assert!(parse_key_chord("bogus+a").is_err());
        assert!(parse_key_chord("").is_err());
    }

    #[test]
    fn rejects_unknown_action_and_missing_ref() {
        assert!(run(&json!({"action": "teleport"})).is_err());
        assert!(run(&json!({"action": "click", "ref": 9999})).is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn helper_compiles_and_reports_displays_windows_and_permissions() {
        let perms = run(&json!({"action": "permissions"})).unwrap();
        assert!(perms.contains("accessibility:") && perms.contains("screen_recording:"), "{perms}");
        let displays = run(&json!({"action": "displays"})).unwrap();
        assert!(displays.contains("display 0:"), "{displays}");
        let apps = run(&json!({"action": "apps"})).unwrap();
        assert!(apps.contains("frontmost:"), "{apps}");
    }
}
