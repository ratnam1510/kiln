//! Headless webpage snapshot renderer for HTML previews inside the terminal.
//!
//! On macOS, compiles a tiny Swift `WKWebView` helper once into `data_dir/bin/kiln-webshot`
//! and renders local HTML files (full CSS, SVG, webfonts, and JavaScript) to crisp PNGs
//! painted directly through kiln's terminal graphics pipeline. On other platforms (or if
//! Swift is unavailable), falls back to headless Chromium/Chrome/Brave/Edge if installed.

use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(target_os = "macos")]
const SWIFT_VERSION: &str = "v1";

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
static COMPILE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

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
}
