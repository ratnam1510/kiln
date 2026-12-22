//! Drive a Chrome tab through the DevTools protocol.
//!
//! kiln opens its own Chrome window (a separate profile, so the daily browser
//! stays put). A snapshot numbers the controls on the page; click and type use
//! those numbers, the same loop a browser agent uses.

use base64::Engine;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const PORT: u16 = 9333;

static TAB: Mutex<Option<String>> = Mutex::new(None);
static SPAWNED: AtomicBool = AtomicBool::new(false);
static NEXT: AtomicU64 = AtomicU64::new(1);
static CONSOLE_LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
static NETWORK_LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
static PENDING_DIALOG: Mutex<Option<String>> = Mutex::new(None);

pub enum Action {
    Snapshot,
    Browsers,
    Tabs,
    Open(String),
    Goto(String),
    Click(El),
    DoubleClick(El),
    RightClick(El),
    Hover(El),
    Drag { from: El, to: DragTarget },
    Type { el: El, text: String },
    Press(String),
    Scroll { dx: i64, dy: i64, el: Option<El> },
    Back,
    Forward,
    Reload,
    Text,
    Html(Option<El>),
    Shot { full_page: bool, el: Option<El> },
    Wait { ms: u64, selector: Option<String>, text: Option<String> },
    Js(String),
    Close,
    Select { el: El, value: String },
    Upload { el: El, files: Vec<String> },
    Dialog { accept: bool, text: Option<String> },
    Console { clear: bool },
    Network { failed_only: bool, clear: bool },
    Cookies,
    ClearCookies,
    Viewport { width: u32, height: u32, mobile: bool, scale: f64 },
    Url,
    Title,
}

pub enum DragTarget {
    El(El),
    Point(f64, f64),
}

pub enum El {
    Ref(u32),
    Sel(String),
}

pub fn parse(a: &Value) -> Result<Action, String> {
    let action = a["action"].as_str().unwrap_or("").trim().to_ascii_lowercase();
    let text = |k: &str, n: usize| a[k].as_str().unwrap_or("").chars().take(n).collect::<String>();
    match action.as_str() {
        "" | "snapshot" | "look" => Ok(Action::Snapshot),
        "browsers" | "detect" | "engines" => Ok(Action::Browsers),
        "tabs" | "list" => Ok(Action::Tabs),
        "open" => Ok(Action::Open(http_url(a["url"].as_str().unwrap_or(""))?)),
        "goto" | "navigate" | "go" => Ok(Action::Goto(http_url(a["url"].as_str().unwrap_or(""))?)),
        "click" => Ok(Action::Click(el_of(a)?)),
        "double_click" | "dblclick" => Ok(Action::DoubleClick(el_of(a)?)),
        "right_click" | "context_click" => Ok(Action::RightClick(el_of(a)?)),
        "hover" | "move" => Ok(Action::Hover(el_of(a)?)),
        "drag" => {
            let from = el_of(a)?;
            let to = if let Some(n) = a["to_ref"].as_u64().and_then(|v| u32::try_from(v).ok()) {
                DragTarget::El(El::Ref(n))
            } else if let Some(s) = a["to_selector"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                DragTarget::El(El::Sel(s.to_string()))
            } else if let (Some(x), Some(y)) = (a["x"].as_f64(), a["y"].as_f64()) {
                DragTarget::Point(x, y)
            } else {
                return Err("drag needs to_ref, to_selector, or x/y".into());
            };
            Ok(Action::Drag { from, to })
        }
        "type" | "fill" => {
            let body = text("text", 4000);
            if body.is_empty() {
                return Err("type needs text".into());
            }
            Ok(Action::Type { el: el_of(a)?, text: body })
        }
        "press" | "key" => {
            let key = text("key", 60);
            if key.is_empty() {
                return Err("press needs a key or chord (e.g. 'enter' or 'cmd+k')".into());
            }
            Ok(Action::Press(key))
        }
        "scroll" => {
            let dx = a["dx"].as_i64().unwrap_or(0);
            let dy = a["dy"].as_i64().unwrap_or(if dx == 0 { 600 } else { 0 });
            if dx == 0 && dy == 0 {
                return Err("scroll needs dx or dy (positive dy is down)".into());
            }
            let el = el_of(a).ok();
            Ok(Action::Scroll { dx, dy, el })
        }
        "back" => Ok(Action::Back),
        "forward" => Ok(Action::Forward),
        "reload" | "refresh" => Ok(Action::Reload),
        "text" | "read" => Ok(Action::Text),
        "html" => Ok(Action::Html(el_of(a).ok())),
        "screenshot" | "shot" => Ok(Action::Shot {
            full_page: a["full_page"].as_bool().unwrap_or(false),
            el: el_of(a).ok(),
        }),
        "wait" => {
            let ms = a["ms"].as_u64().unwrap_or(1000).min(10_000);
            let selector = a["selector"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
            let wait_text = a["text"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
            Ok(Action::Wait { ms, selector, text: wait_text })
        }
        "js" | "javascript" | "eval" => {
            let code = text("code", 8000);
            if code.trim().is_empty() {
                return Err("js needs code".into());
            }
            Ok(Action::Js(code))
        }
        "close" => Ok(Action::Close),
        "select" => {
            let value = text("value", 500);
            if value.is_empty() {
                return Err("select needs value".into());
            }
            Ok(Action::Select { el: el_of(a)?, value })
        }
        "upload" => {
            let el = el_of(a)?;
            let mut files: Vec<String> = a["files"]
                .as_array()
                .map(|arr| arr.iter().filter_map(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect())
                .unwrap_or_default();
            if files.is_empty() {
                if let Some(p) = a["path"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    files.push(p.to_string());
                }
            }
            if files.is_empty() {
                return Err("upload needs files (array of paths) or path".into());
            }
            Ok(Action::Upload { el, files })
        }
        "dialog" => {
            let accept = a["accept"].as_bool().unwrap_or(true);
            let prompt_text = a["text"].as_str().map(str::to_string);
            Ok(Action::Dialog { accept, text: prompt_text })
        }
        "console" => Ok(Action::Console { clear: a["clear"].as_bool().unwrap_or(false) }),
        "network" => Ok(Action::Network {
            failed_only: a["failed_only"].as_bool().unwrap_or(false),
            clear: a["clear"].as_bool().unwrap_or(false),
        }),
        "cookies" => Ok(Action::Cookies),
        "clear_cookies" => Ok(Action::ClearCookies),
        "viewport" | "resize" => {
            let width = a["width"].as_u64().unwrap_or(1280).clamp(320, 2560) as u32;
            let height = a["height"].as_u64().unwrap_or(800).clamp(240, 2000) as u32;
            let mobile = a["mobile"].as_bool().unwrap_or(false);
            let scale = a["device_scale"].as_f64().unwrap_or(if mobile { 2.0 } else { 1.0 }).clamp(1.0, 3.0);
            Ok(Action::Viewport { width, height, mobile, scale })
        }
        "url" => Ok(Action::Url),
        "title" => Ok(Action::Title),
        _ => Err("action is snapshot, browsers, open, goto, click, double_click, right_click, hover, drag, type, press, scroll, back, forward, reload, tabs, text, html, screenshot, select, upload, dialog, console, network, cookies, clear_cookies, viewport, wait, js, url, title, or close".into()),
    }
}

pub fn run(a: &Value) -> Result<String, String> {
    let tab = num_of(a, "tab");
    let out = match parse(a)? {
        Action::Snapshot => snapshot(tab)?,
        Action::Browsers => format_browsers(),
        Action::Tabs => tabs()?,
        Action::Open(url) => open_tab(&url)?,
        Action::Goto(url) => on_page(tab, |ws| {
            navigate(ws, &url)?;
            snap(ws)
        })?,
        Action::Click(el) => on_page(tab, |ws| {
            click_with(ws, &el, "left", 1)?;
            wait_settle(ws);
            snap(ws)
        })?,
        Action::DoubleClick(el) => on_page(tab, |ws| {
            click_with(ws, &el, "left", 2)?;
            wait_settle(ws);
            snap(ws)
        })?,
        Action::RightClick(el) => on_page(tab, |ws| {
            click_with(ws, &el, "right", 1)?;
            snap(ws)
        })?,
        Action::Hover(el) => on_page(tab, |ws| {
            hover_el(ws, &el)?;
            snap(ws)
        })?,
        Action::Drag { from, to } => on_page(tab, |ws| {
            drag_el(ws, &from, &to)?;
            wait_settle(ws);
            snap(ws)
        })?,
        Action::Type { el, text } => on_page(tab, |ws| {
            fill(ws, &el, &text)?;
            snap(ws)
        })?,
        Action::Press(key) => on_page(tab, |ws| {
            press(ws, &key)?;
            wait_settle(ws);
            snap(ws)
        })?,
        Action::Scroll { dx, dy, el } => on_page(tab, |ws| {
            scroll(ws, dx, dy, el.as_ref())?;
            snap(ws)
        })?,
        Action::Back => on_page(tab, |ws| {
            eval(ws, "history.back()")?;
            wait_load(ws);
            snap(ws)
        })?,
        Action::Forward => on_page(tab, |ws| {
            eval(ws, "history.forward()")?;
            wait_load(ws);
            snap(ws)
        })?,
        Action::Reload => on_page(tab, |ws| {
            ws.call("Page.reload", json!({}))?;
            wait_load(ws);
            snap(ws)
        })?,
        Action::Text => on_page(tab, |ws| {
            let v = eval(ws, "(document.body && document.body.innerText || '').slice(0, 8000)")?;
            Ok(v.as_str().unwrap_or("").to_string())
        })?,
        Action::Html(el) => on_page(tab, |ws| {
            let expr = match el {
                Some(ref target) => format!("(() => {{ const e = {}; return e ? e.outerHTML.slice(0, 10000) : ''; }})()", el_js(target)),
                None => "document.documentElement.outerHTML.slice(0, 10000)".into(),
            };
            let v = eval(ws, &expr)?;
            Ok(v.as_str().unwrap_or("").to_string())
        })?,
        Action::Shot { full_page, el } => on_page(tab, |ws| screenshot(ws, full_page, el.as_ref()))?,
        Action::Wait { ms, selector, text } => on_page(tab, |ws| {
            wait_for(ws, ms, selector.as_deref(), text.as_deref())?;
            snap(ws)
        })?,
        Action::Js(code) => on_page(tab, |ws| {
            let v = eval(ws, &code)?;
            Ok(v.to_string())
        })?,
        Action::Close => close_current(tab)?,
        Action::Select { el, value } => on_page(tab, |ws| {
            select(ws, &el, &value)?;
            snap(ws)
        })?,
        Action::Upload { el, files } => on_page(tab, |ws| {
            upload_files(ws, &el, &files)?;
            snap(ws)
        })?,
        Action::Dialog { accept, text } => on_page(tab, |ws| {
            let mut params = json!({"accept": accept});
            if let Some(t) = text {
                params["promptText"] = json!(t);
            }
            ws.call("Page.handleJavaScriptDialog", params)?;
            *PENDING_DIALOG.lock().unwrap_or_else(|e| e.into_inner()) = None;
            snap(ws)
        })?,
        Action::Console { clear } => {
            let mut log = CONSOLE_LOG.lock().unwrap_or_else(|e| e.into_inner());
            let out = if log.is_empty() { "(no console messages)".into() } else { log.join("\n") };
            if clear {
                log.clear();
            }
            out
        }
        Action::Network { failed_only, clear } => {
            let mut log = NETWORK_LOG.lock().unwrap_or_else(|e| e.into_inner());
            let lines: Vec<&str> = log
                .iter()
                .map(String::as_str)
                .filter(|l| !failed_only || l.starts_with("[4") || l.starts_with("[5") || l.starts_with("[ERR"))
                .collect();
            let out = if lines.is_empty() { "(no matching network requests)".into() } else { lines.join("\n") };
            if clear {
                log.clear();
            }
            out
        }
        Action::Cookies => on_page(tab, |ws| {
            let v = ws.call("Network.getCookies", json!({}))?;
            let mut out = String::new();
            for c in v["cookies"].as_array().into_iter().flatten() {
                out.push_str(&format!(
                    "{}={} (domain={} path={} httpOnly={})\n",
                    c["name"].as_str().unwrap_or(""),
                    c["value"].as_str().unwrap_or("").chars().take(60).collect::<String>(),
                    c["domain"].as_str().unwrap_or(""),
                    c["path"].as_str().unwrap_or(""),
                    c["httpOnly"].as_bool().unwrap_or(false),
                ));
            }
            Ok(if out.is_empty() { "(no cookies)".into() } else { out.trim_end().to_string() })
        })?,
        Action::ClearCookies => on_page(tab, |ws| {
            ws.call("Network.clearBrowserCookies", json!({}))?;
            Ok("cookies cleared".into())
        })?,
        Action::Viewport { width, height, mobile, scale } => on_page(tab, |ws| {
            ws.call(
                "Emulation.setDeviceMetricsOverride",
                json!({"width": width, "height": height, "deviceScaleFactor": scale, "mobile": mobile}),
            )?;
            snap(ws)
        })?,
        Action::Url => on_page(tab, |ws| {
            let v = eval(ws, "location.href")?;
            Ok(v.as_str().unwrap_or("").to_string())
        })?,
        Action::Title => on_page(tab, |ws| {
            let v = eval(ws, "document.title")?;
            Ok(v.as_str().unwrap_or("").to_string())
        })?,
    };
    Ok(cut(out, 12_000))
}

fn el_of(a: &Value) -> Result<El, String> {
    if let Some(n) = ref_of(a) {
        return Ok(El::Ref(n));
    }
    let sel = a["selector"].as_str().unwrap_or("").trim();
    if sel.is_empty() {
        return Err("needs ref from a snapshot, or a selector".into());
    }
    if sel.len() > 300 {
        return Err("selector is too long".into());
    }
    Ok(El::Sel(sel.to_string()))
}

fn ref_of(a: &Value) -> Option<u32> {
    if let Some(n) = a["ref"].as_u64() {
        return u32::try_from(n).ok();
    }
    let s = a["ref"].as_str()?.trim();
    let s = s.trim_start_matches('@').trim_start_matches("ref=");
    s.parse().ok()
}

fn num_of(a: &Value, k: &str) -> Option<u32> {
    a[k].as_u64().and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0)
}

fn http_url(s: &str) -> Result<String, String> {
    let s = s.trim();
    if !(s.starts_with("https://") || s.starts_with("http://")) {
        return Err("url must start with http:// or https://".into());
    }
    if s.len() > 2000 {
        return Err("url is too long".into());
    }
    Ok(s.to_string())
}

#[derive(Clone)]
struct Target {
    id: String,
    title: String,
    url: String,
    ws: String,
}

fn on_page<T>(tab: Option<u32>, f: impl FnOnce(&mut Ws) -> Result<T, String>) -> Result<T, String> {
    let page = choose(tab)?;
    let mut ws = Ws::connect(&page.ws)?;
    ws.call("Page.enable", json!({}))?;
    ws.call("Runtime.enable", json!({}))?;
    let _ = ws.call("Network.enable", json!({}));
    let _ = ws.call("DOM.enable", json!({}));
    let _ = ws.call("Page.bringToFront", json!({}));
    remember(&page.id);
    f(&mut ws)
}

fn choose(tab: Option<u32>) -> Result<Target, String> {
    ensure()?;
    let mut pages = list_pages()?;
    if pages.is_empty() {
        let _ = http_new("about:blank");
        pages = list_pages()?;
    }
    if pages.is_empty() {
        return Err("Chrome opened, but it has no tab yet".into());
    }
    if let Some(n) = tab {
        return pages.get((n - 1) as usize).cloned().ok_or_else(|| format!("tab {n} is not open. tabs lists them"));
    }
    if let Some(id) = remembered() {
        if let Some(p) = pages.iter().find(|p| p.id == id) {
            return Ok(p.clone());
        }
    }
    Ok(pages[0].clone())
}

fn remembered() -> Option<String> {
    TAB.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn remember(id: &str) {
    *TAB.lock().unwrap_or_else(|e| e.into_inner()) = Some(id.to_string());
}

fn tabs() -> Result<String, String> {
    ensure()?;
    let pages = list_pages()?;
    if pages.is_empty() {
        return Ok("no tabs".into());
    }
    let cur = remembered();
    let mut out = String::new();
    for (i, p) in pages.iter().enumerate() {
        let mark = if cur.as_deref() == Some(p.id.as_str()) { "*" } else { " " };
        let title = if p.title.is_empty() { "(untitled)" } else { p.title.as_str() };
        out.push_str(&format!("{mark}{}. {title}\n   {}\n", i + 1, p.url));
    }
    Ok(out)
}

fn open_tab(url: &str) -> Result<String, String> {
    ensure()?;
    let body = http_new(url)?;
    let page = parse_targets(&body)?.into_iter().next().ok_or_else(|| "Chrome did not open a tab".to_string())?;
    remember(&page.id);
    let mut ws = Ws::connect(&page.ws)?;
    ws.call("Page.enable", json!({}))?;
    ws.call("Runtime.enable", json!({}))?;
    let _ = ws.call("Network.enable", json!({}));
    let _ = ws.call("DOM.enable", json!({}));
    let _ = ws.call("Page.bringToFront", json!({}));
    let here = eval(&mut ws, "location.href").ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
    if here != url {
        navigate(&mut ws, url)?;
    } else {
        wait_load(&mut ws);
    }
    snap(&mut ws)
}

fn close_current(tab: Option<u32>) -> Result<String, String> {
    let page = choose(tab)?;
    let path = format!("/json/close/{}", page.id);
    if http(PORT, "GET", &path).is_err() {
        http(PORT, "PUT", &path)?;
    }
    if remembered().as_deref() == Some(page.id.as_str()) {
        *TAB.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    Ok(format!("closed {}", page.title))
}

fn list_pages() -> Result<Vec<Target>, String> {
    parse_targets(&http(PORT, "GET", "/json/list")?)
}

fn parse_targets(body: &str) -> Result<Vec<Target>, String> {
    let v: Value = serde_json::from_str(body.trim()).map_err(|e| format!("chrome list: {e}"))?;
    let arr = match v {
        Value::Array(items) => items,
        other => vec![other],
    };
    let mut out = Vec::new();
    for t in arr {
        if t.get("type").is_some() && t["type"].as_str() != Some("page") {
            continue;
        }
        let Some(ws) = t["webSocketDebuggerUrl"].as_str() else { continue };
        if !(ws.starts_with("ws://127.0.0.1:") || ws.starts_with("ws://localhost:")) {
            continue;
        }
        let url = t["url"].as_str().unwrap_or("").to_string();
        if url.starts_with("devtools://") || url.starts_with("chrome-devtools://") {
            continue;
        }
        out.push(Target {
            id: t["id"].as_str().unwrap_or("").to_string(),
            title: t["title"].as_str().unwrap_or("").to_string(),
            url,
            ws: ws.to_string(),
        });
    }
    Ok(out)
}

fn ensure() -> Result<(), String> {
    if debugger_up() {
        return Ok(());
    }
    launch()?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(25) {
        if debugger_up() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err("Chrome did not open a debugger on port 9333".into())
}

fn debugger_up() -> bool {
    match http(PORT, "GET", "/json/version") {
        Ok(body) => body.contains("webSocketDebuggerUrl") || body.contains("\"Browser\""),
        Err(_) => false,
    }
}

fn launch() -> Result<(), String> {
    let bin = browser_bin()?;
    let dir = profile_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("chrome profile: {e}"))?;
    let child = Command::new(&bin)
        .arg(format!("--remote-debugging-port={PORT}"))
        .arg(format!("--user-data-dir={}", dir.display()))
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("about:blank")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("could not open Chrome: {e}"))?;
    let _ = std::fs::write(dir.join("pid"), child.id().to_string());
    SPAWNED.store(true, Ordering::Relaxed);
    std::thread::spawn(move || {
        let mut child = child;
        let _ = child.wait();
    });
    Ok(())
}

fn profile_dir() -> PathBuf {
    crate::store::data_dir().join("chrome")
}

fn browser_bin() -> Result<PathBuf, String> {
    if let Ok(custom) = std::env::var("KILN_BROWSER_BIN") {
        let p = PathBuf::from(custom.trim());
        if p.is_file() {
            return Ok(p);
        }
    }
    if let Some(found) = discover_cdp_browsers().into_iter().next() {
        return Ok(found.1);
    }
    let clis = discover_agent_browsers();
    if !clis.is_empty() {
        let names: Vec<String> = clis
            .iter()
            .map(|b| match &b.guide_cmd {
                Some(g) => format!("{} (`{g}`)", b.name),
                None => b.name.clone(),
            })
            .collect();
        return Err(format!(
            "No Chromium CDP browser found (set KILN_BROWSER_BIN or install Chrome/Chromium/Brave/Edge/ego lite). Available agent browser CLIs: {}",
            names.join(", ")
        ));
    }
    Err("No Chromium browser found. Set KILN_BROWSER_BIN or install Chrome, Chromium, Brave, Edge, Arc, Vivaldi, or ego lite.".into())
}

#[derive(Clone, Debug)]
pub struct AgentBrowser {
    pub name: String,
    pub path: PathBuf,
    pub guide_cmd: Option<String>,
    pub skill_path: Option<PathBuf>,
}

fn find_in_path_or_local(bin: &str) -> Option<PathBuf> {
    if let Some(pv) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&pv) {
            let cand = dir.join(bin);
            if cand.is_file() {
                return Some(cand);
            }
            #[cfg(target_os = "windows")]
            {
                let exe = dir.join(format!("{bin}.exe"));
                if exe.is_file() {
                    return Some(exe);
                }
            }
        }
    }
    if let Some(home) = dirs::home_dir() {
        for rel in [".local/bin", "bin", ".cargo/bin", ".npm-global/bin"] {
            let cand = home.join(rel).join(bin);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

fn find_skill_file(skill_names: &[&str]) -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    let roots = [
        home.join(".agents/skills"),
        home.join(".claude/skills"),
        home.join(".cursor/skills"),
        home.join(".config/kiln/skills"),
    ];
    for root in roots {
        for name in skill_names {
            let p = root.join(name).join("SKILL.md");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Detect installed agent-friendly browser CLIs and their matching skill guides
/// (Aside, ego lite / ego-browser, terminal-browser, agent-browser, Playwright, etc.).
pub fn discover_agent_browsers() -> Vec<AgentBrowser> {
    let specs: &[(&str, &str, Option<&str>, &[&str])] = &[
        ("aside", "aside", Some("aside guide"), &["aside-browser", "aside"]),
        ("ego-browser", "ego-browser", Some("ego-browser skill"), &["ego-browser", "ego-lite"]),
        ("terminal-browser", "terminal-browser", None, &["terminal-browser"]),
        ("agent-browser", "agent-browser", None, &["agent-browser"]),
    ];
    let mut out = Vec::new();
    for &(name, bin, guide, skills) in specs {
        if let Some(path) = find_in_path_or_local(bin) {
            out.push(AgentBrowser {
                name: name.to_string(),
                path,
                guide_cmd: guide.map(str::to_string),
                skill_path: find_skill_file(skills),
            });
        }
    }
    out
}

/// Detect installed Chromium-family browsers capable of CDP automation across OSes.
pub fn discover_cdp_browsers() -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    #[cfg(target_os = "macos")]
    {
        const APPS: &[(&str, &str)] = &[
            ("Google Chrome", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
            ("Chromium", "/Applications/Chromium.app/Contents/MacOS/Chromium"),
            ("Microsoft Edge", "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge"),
            ("Brave Browser", "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser"),
            ("Arc", "/Applications/Arc.app/Contents/MacOS/Arc"),
            ("Vivaldi", "/Applications/Vivaldi.app/Contents/MacOS/Vivaldi"),
            ("Opera", "/Applications/Opera.app/Contents/MacOS/Opera"),
            ("Google Chrome Canary", "/Applications/Google Chrome Canary.app/Contents/MacOS/Google Chrome Canary"),
            ("ego lite", "/Applications/ego lite.app/Contents/MacOS/ego lite"),
        ];
        for &(name, path) in APPS {
            let p = PathBuf::from(path);
            if p.is_file() {
                out.push((name.to_string(), p));
            }
        }
        if let Some(home) = dirs::home_dir() {
            for &(name, rel) in &[
                ("Google Chrome", "Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
                ("ego lite", "Applications/ego lite.app/Contents/MacOS/ego lite"),
                ("Brave Browser", "Applications/Brave Browser.app/Contents/MacOS/Brave Browser"),
            ] {
                let p = home.join(rel);
                if p.is_file() && !out.iter().any(|(_, e)| e == &p) {
                    out.push((name.to_string(), p));
                }
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        const BINS: &[(&str, &str)] = &[
            ("Google Chrome", "google-chrome"),
            ("Google Chrome", "google-chrome-stable"),
            ("Chromium", "chromium"),
            ("Chromium", "chromium-browser"),
            ("Brave Browser", "brave-browser"),
            ("Microsoft Edge", "microsoft-edge"),
            ("Vivaldi", "vivaldi"),
            ("Opera", "opera"),
            ("ego lite", "ego-lite"),
        ];
        for &(name, bin) in BINS {
            if let Some(p) = find_in_path_or_local(bin) {
                if !out.iter().any(|(_, e)| e == &p) {
                    out.push((name.to_string(), p));
                }
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        let roots = [
            std::env::var_os("ProgramFiles").map(PathBuf::from),
            std::env::var_os("ProgramFiles(x86)").map(PathBuf::from),
            std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
        ];
        const RELS: &[(&str, &str)] = &[
            ("Google Chrome", r"Google\Chrome\Application\chrome.exe"),
            ("Microsoft Edge", r"Microsoft\Edge\Application\msedge.exe"),
            ("Brave Browser", r"BraveSoftware\Brave-Browser\Application\brave.exe"),
            ("Vivaldi", r"Vivaldi\Application\vivaldi.exe"),
            ("Chromium", r"Chromium\Application\chrome.exe"),
        ];
        for root in roots.into_iter().flatten() {
            for &(name, rel) in RELS {
                let p = root.join(rel);
                if p.is_file() && !out.iter().any(|(_, e)| e == &p) {
                    out.push((name.to_string(), p));
                }
            }
        }
    }
    out
}

pub fn format_browsers() -> String {
    let mut out = String::new();
    let agents = discover_agent_browsers();
    if !agents.is_empty() {
        out.push_str("Agent browser CLIs (prefer these via their skill guide):\n");
        for b in &agents {
            out.push_str(&format!("- {} ({})", b.name, b.path.display()));
            if let Some(g) = &b.guide_cmd {
                out.push_str(&format!(" · run `{g}`"));
            }
            if let Some(s) = &b.skill_path {
                out.push_str(&format!(" · skill {}", s.display()));
            }
            out.push('\n');
        }
    }
    let cdps = discover_cdp_browsers();
    if !cdps.is_empty() {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str("CDP-compatible browsers (driven by this tool):\n");
        for (name, p) in &cdps {
            out.push_str(&format!("- {name} ({})\n", p.display()));
        }
    }
    if out.is_empty() {
        "No browser CLIs or Chromium CDP browsers detected. Install Aside, ego lite, Chrome, Chromium, Brave, or Edge (or set KILN_BROWSER_BIN).".into()
    } else {
        out.trim_end().to_string()
    }
}

fn http_new(url: &str) -> Result<String, String> {
    let path = format!("/json/new?{}", encode(url));
    match http(PORT, "PUT", &path) {
        Ok(body) if body.trim_start().starts_with('{') || body.trim_start().starts_with('[') => Ok(body),
        _ => http(PORT, "GET", &path),
    }
}

fn http(port: u16, method: &str, path: &str) -> Result<String, String> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut sock = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(|e| format!("chrome debugger: {e}"))?;
    sock.set_read_timeout(Some(Duration::from_secs(4))).ok();
    let req = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
    sock.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    // Chrome keeps the socket open, so read the headers and Content-Length instead of waiting for EOF.
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    let sep = loop {
        let n = sock.read(&mut tmp).map_err(|e| format!("chrome debugger: {e}"))?;
        if n == 0 {
            break buf.windows(4).position(|w| w == *b"\r\n\r\n").ok_or_else(|| "short chrome reply".to_string())?;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(p) = buf.windows(4).position(|w| w == *b"\r\n\r\n") {
            break p;
        }
        if buf.len() > 64_000 {
            return Err("chrome reply is too large".into());
        }
    };
    let head = String::from_utf8_lossy(&buf[..sep]).to_string();
    let status = head.lines().next().unwrap_or("");
    if !status.contains(" 200 ") && !status.contains(" 204 ") {
        return Err(if status.is_empty() { "chrome http failed".into() } else { status.to_string() });
    }
    let mut body = buf[sep + 4..].to_vec();
    let len = head.lines().find_map(|line| {
        let (k, v) = line.split_once(':')?;
        if k.eq_ignore_ascii_case("content-length") { v.trim().parse::<usize>().ok() } else { None }
    });
    if let Some(len) = len {
        while body.len() < len {
            let n = sock.read(&mut tmp).map_err(|e| format!("chrome debugger: {e}"))?;
            if n == 0 {
                break;
            }
            body.extend_from_slice(&tmp[..n]);
        }
        body.truncate(len);
    }
    Ok(String::from_utf8_lossy(&body).to_string())
}

fn encode(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

struct Ws {
    sock: TcpStream,
    buf: Vec<u8>,
}

impl Ws {
    fn connect(url: &str) -> Result<Self, String> {
        let rest = url.trim_start_matches("ws://");
        let (hostport, path) = rest.split_once('/').ok_or_else(|| "bad debugger url".to_string())?;
        let (host, port) = hostport.split_once(':').unwrap_or((hostport, "80"));
        if host != "127.0.0.1" && host != "localhost" {
            return Err("refusing a debugger that is not on this machine".into());
        }
        let port: u16 = port.parse().map_err(|_| "bad debugger port".to_string())?;
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let mut sock = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).map_err(|e| format!("debugger: {e}"))?;
        sock.set_read_timeout(Some(Duration::from_secs(20))).ok();
        sock.set_nodelay(true).ok();
        let key = base64::engine::general_purpose::STANDARD.encode(rand(16));
        let req = format!(
            "GET /{path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        sock.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
        let mut buf = Vec::new();
        let mut tmp = [0u8; 4096];
        loop {
            let k = sock.read(&mut tmp).map_err(|e| format!("debugger handshake: {e}"))?;
            if k == 0 {
                return Err("chrome closed the debugger connection".into());
            }
            buf.extend_from_slice(&tmp[..k]);
            if let Some(i) = buf.windows(4).position(|w| w == *b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&buf[..i]).to_string();
                if !head.contains(" 101 ") {
                    return Err(format!("debugger handshake failed: {}", head.lines().next().unwrap_or("")));
                }
                return Ok(Self { sock, buf: buf[i + 4..].to_vec() });
            }
            if buf.len() > 65_536 {
                return Err("debugger handshake too long".into());
            }
        }
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let msg = serde_json::to_string(&json!({"id": id, "method": method, "params": params})).map_err(|e| e.to_string())?;
        self.send(1, msg.as_bytes())?;
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if Instant::now() >= deadline {
                return Err(format!("chrome timed out during {method}"));
            }
            let text = self.next_text()?;
            let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            if v["id"].as_u64() != Some(id) {
                record_cdp_event(&v);
                continue;
            }
            if let Some(err) = v.get("error") {
                let m = err["message"].as_str().unwrap_or("chrome error");
                return Err(format!("{method}: {m}"));
            }
            return Ok(v["result"].clone());
        }
    }

    fn next_text(&mut self) -> Result<String, String> {
        let mut acc = Vec::new();
        loop {
            let (fin, opcode, data) = self.read_frame()?;
            match opcode {
                8 => return Err("chrome closed the debugger connection".into()),
                9 => {
                    self.send(10, &data)?;
                    continue;
                }
                10 => continue,
                0 | 1 | 2 => acc.extend(data),
                _ => continue,
            }
            if fin {
                break;
            }
        }
        String::from_utf8(acc).map_err(|e| e.to_string())
    }

    fn read_frame(&mut self) -> Result<(bool, u8, Vec<u8>), String> {
        self.fill(2)?;
        let b0 = self.buf[0];
        let b1 = self.buf[1];
        let fin = b0 & 0x80 != 0;
        let opcode = b0 & 0x0f;
        let masked = b1 & 0x80 != 0;
        let mut len = (b1 & 0x7f) as usize;
        let mut pos = 2;
        if len == 126 {
            self.fill(4)?;
            len = u16::from_be_bytes([self.buf[2], self.buf[3]]) as usize;
            pos = 4;
        } else if len == 127 {
            self.fill(10)?;
            let n = u64::from_be_bytes(self.buf[2..10].try_into().unwrap());
            if n > 12_000_000 {
                return Err("frame too large".into());
            }
            len = n as usize;
            pos = 10;
        }
        let mask_len = if masked { 4 } else { 0 };
        self.fill(pos + mask_len + len)?;
        let mask = if masked { self.buf[pos..pos + 4].to_vec() } else { Vec::new() };
        pos += mask_len;
        let mut data = self.buf[pos..pos + len].to_vec();
        if masked {
            for (i, b) in data.iter_mut().enumerate() {
                *b ^= mask[i % 4];
            }
        }
        self.buf.drain(..pos + len);
        Ok((fin, opcode, data))
    }

    fn fill(&mut self, n: usize) -> Result<(), String> {
        let mut tmp = [0u8; 8192];
        while self.buf.len() < n {
            let k = self.sock.read(&mut tmp).map_err(|e| format!("chrome connection: {e}"))?;
            if k == 0 {
                return Err("chrome closed the debugger connection".into());
            }
            self.buf.extend_from_slice(&tmp[..k]);
        }
        Ok(())
    }

    fn send(&mut self, opcode: u8, data: &[u8]) -> Result<(), String> {
        let bytes = frame(opcode, data);
        self.sock.write_all(&bytes).map_err(|e| format!("chrome connection: {e}"))
    }
}

fn frame(opcode: u8, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 14);
    out.push(0x80 | opcode);
    let mask = rand(4);
    let len = data.len();
    if len < 126 {
        out.push(0x80 | len as u8);
    } else if len < 65_536 {
        out.push(0x80 | 126);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        out.push(0x80 | 127);
        out.extend_from_slice(&(len as u64).to_be_bytes());
    }
    out.extend_from_slice(&mask);
    for (i, b) in data.iter().enumerate() {
        out.push(b ^ mask[i % 4]);
    }
    out
}

fn rand(n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let _ = f.read_exact(&mut b);
    }
    b
}

fn eval(ws: &mut Ws, expr: &str) -> Result<Value, String> {
    let v = ws.call("Runtime.evaluate", json!({"expression": expr, "returnByValue": true, "awaitPromise": true}))?;
    if let Some(err) = v.get("exceptionDetails") {
        let text = err["exception"]["description"].as_str().or_else(|| err["text"].as_str()).unwrap_or("javascript failed");
        return Err(text.to_string());
    }
    Ok(v["result"]["value"].clone())
}

fn navigate(ws: &mut Ws, url: &str) -> Result<(), String> {
    ws.call("Page.navigate", json!({"url": url}))?;
    wait_load(ws);
    Ok(())
}

fn wait_load(ws: &mut Ws) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(80));
        if let Ok(v) = eval(ws, "document.readyState") {
            if v.as_str() == Some("complete") && start.elapsed() > Duration::from_millis(250) {
                return;
            }
        }
    }
}

fn wait_settle(ws: &mut Ws) {
    let start = Instant::now();
    std::thread::sleep(Duration::from_millis(120));
    while start.elapsed() < Duration::from_secs(4) {
        match eval(ws, "document.readyState") {
            Ok(v) if v.as_str() == Some("complete") => return,
            _ => std::thread::sleep(Duration::from_millis(80)),
        }
    }
}

fn wait_for(ws: &mut Ws, ms: u64, selector: Option<&str>, text: Option<&str>) -> Result<(), String> {
    if selector.is_none() && text.is_none() {
        std::thread::sleep(Duration::from_millis(ms));
        return Ok(());
    }
    let start = Instant::now();
    let limit = Duration::from_millis(ms.max(200));
    while start.elapsed() < limit {
        let sel_ok = match selector {
            Some(sel) => {
                let expr = format!("(() => !!document.querySelector({}))()", serde_json::to_string(sel).unwrap_or_default());
                eval(ws, &expr).ok().and_then(|v| v.as_bool()) == Some(true)
            }
            None => true,
        };
        let text_ok = match text {
            Some(want) => {
                let expr = format!(
                    "(() => ((document.body && document.body.innerText) || '').includes({}))()",
                    serde_json::to_string(want).unwrap_or_default()
                );
                eval(ws, &expr).ok().and_then(|v| v.as_bool()) == Some(true)
            }
            None => true,
        };
        if sel_ok && text_ok {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    if selector.is_some() {
        Err("that selector is not on the page yet".into())
    } else {
        Err("that text is not on the page yet".into())
    }
}

fn push_ring(buf: &Mutex<Vec<String>>, line: String) {
    let mut g = buf.lock().unwrap_or_else(|e| e.into_inner());
    if g.len() >= 150 {
        let drop_n = g.len() - 149;
        g.drain(..drop_n);
    }
    g.push(line);
}

fn record_cdp_event(v: &Value) {
    let method = v["method"].as_str().unwrap_or("");
    let params = &v["params"];
    match method {
        "Runtime.consoleAPICalled" => {
            let kind = params["type"].as_str().unwrap_or("log");
            let args: Vec<String> = params["args"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|a| {
                    a["value"]
                        .as_str()
                        .map(str::to_string)
                        .or_else(|| a["description"].as_str().map(str::to_string))
                        .unwrap_or_else(|| a["value"].to_string())
                })
                .collect();
            push_ring(&CONSOLE_LOG, format!("[{kind}] {}", args.join(" ")));
        }
        "Runtime.exceptionThrown" => {
            let d = &params["exceptionDetails"];
            let msg = d["exception"]["description"]
                .as_str()
                .or_else(|| d["text"].as_str())
                .unwrap_or("exception");
            push_ring(&CONSOLE_LOG, format!("[error] {msg}"));
        }
        "Network.responseReceived" => {
            let r = &params["response"];
            let status = r["status"].as_u64().unwrap_or(0);
            let url = r["url"].as_str().unwrap_or("");
            let rtype = params["type"].as_str().unwrap_or("");
            if !url.is_empty() && !url.starts_with("data:") {
                push_ring(&NETWORK_LOG, format!("[{status}] {rtype} {url}"));
            }
        }
        "Network.loadingFailed" => {
            let err = params["errorText"].as_str().unwrap_or("failed");
            let rtype = params["type"].as_str().unwrap_or("");
            push_ring(&NETWORK_LOG, format!("[ERR] {rtype} {err}"));
        }
        "Page.javascriptDialogOpening" => {
            let kind = params["type"].as_str().unwrap_or("alert");
            let msg = params["message"].as_str().unwrap_or("");
            *PENDING_DIALOG.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!("{kind}: {msg}"));
        }
        "Page.javascriptDialogClosed" => {
            *PENDING_DIALOG.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
        _ => {}
    }
}

const SNAP_JS: &str = r#"(() => {
  const sel = 'a,button,input,textarea,select,summary,h1,h2,h3,[role="button"],[role="link"],[role="textbox"],[role="checkbox"],[role="radio"],[role="tab"],[role="menuitem"],[role="combobox"],[role="searchbox"],[role="switch"],[contenteditable="true"]';
  const nodes = [];
  let n = 0;
  function collect(root) {
    if (!root || n >= 120) return;
    let els = [];
    try { els = root.querySelectorAll(sel); } catch (_) {}
    for (const el of els) {
      const r = el.getBoundingClientRect();
      if (r.width < 2 || r.height < 2) continue;
      const cs = getComputedStyle(el);
      if (cs.visibility === 'hidden' || cs.display === 'none') continue;
      const role = el.getAttribute('role') || el.tagName.toLowerCase();
      let name = el.getAttribute('aria-label') || el.getAttribute('placeholder') || el.getAttribute('alt') || '';
      if (!name) name = (el.innerText || el.value || '').replace(/\s+/g, ' ').trim();
      name = name.slice(0, 80);
      el.setAttribute('data-kiln-ref', String(n));
      nodes.push({ref:n, role, name});
      n++;
      if (n >= 120) return;
    }
    let all = [];
    try { all = root.querySelectorAll('*'); } catch (_) {}
    for (const el of all) {
      if (n >= 120) return;
      if (el.shadowRoot) collect(el.shadowRoot);
      if (el.tagName === 'IFRAME') {
        try { if (el.contentDocument) collect(el.contentDocument); } catch (_) {}
      }
    }
  }
  collect(document);
  const text = (document.body && document.body.innerText || '').replace(/\s+/g, ' ').trim().slice(0, 600);
  return {url: location.href, title: document.title, nodes, text};
})()"#;

fn snap(ws: &mut Ws) -> Result<String, String> {
    let v = eval(ws, SNAP_JS)?;
    Ok(format_page(&v))
}

fn snapshot(tab: Option<u32>) -> Result<String, String> {
    on_page(tab, snap)
}

pub(crate) fn format_page(v: &Value) -> String {
    let url = v["url"].as_str().unwrap_or("");
    let title = v["title"].as_str().unwrap_or("");
    let mut out = format!("{title}\n{url}\n");
    match v["nodes"].as_array() {
        Some(nodes) if nodes.is_empty() => out.push_str("\n(no controls)\n"),
        Some(nodes) => {
            out.push('\n');
            for n in nodes {
                let r = n["ref"].as_u64().unwrap_or(0);
                let role = n["role"].as_str().unwrap_or("?");
                let name = n["name"].as_str().unwrap_or("").replace('"', "'");
                if name.is_empty() {
                    out.push_str(&format!("[{r}] {role}\n"));
                } else {
                    out.push_str(&format!("[{r}] {role} \"{name}\"\n"));
                }
            }
            if nodes.len() >= 120 {
                out.push_str("(more controls below; scroll and snapshot again)\n");
            }
        }
        None => {}
    }
    if let Some(text) = v["text"].as_str().filter(|t| !t.is_empty()) {
        out.push('\n');
        out.push_str(text);
        out.push('\n');
    }
    if let Some(d) = PENDING_DIALOG.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        out.push_str(&format!("\n[OPEN DIALOG] {d} (respond with action=dialog, accept=true/false)\n"));
    }
    out
}

fn el_center(ws: &mut Ws, el: &El) -> Result<(f64, f64), String> {
    let expr = format!(
        "(() => {{ const el = {}; if (!el) return {{ok:false, error:'no such control. snapshot the page again'}}; el.scrollIntoView({{block:'center', inline:'nearest'}}); const r = el.getBoundingClientRect(); if (r.width < 1 || r.height < 1) return {{ok:false, error:'that control is not visible'}}; return {{ok:true, x:r.left + r.width/2, y:r.top + r.height/2}}; }})()",
        el_js(el)
    );
    let v = eval(ws, &expr)?;
    if v["ok"].as_bool() != Some(true) {
        return Err(v["error"].as_str().unwrap_or("element not found").to_string());
    }
    Ok((v["x"].as_f64().unwrap_or(0.0), v["y"].as_f64().unwrap_or(0.0)))
}

fn click_with(ws: &mut Ws, el: &El, button: &str, click_count: u32) -> Result<(), String> {
    let (x, y) = el_center(ws, el)?;
    ws.call("Input.dispatchMouseEvent", json!({"type": "mouseMoved", "x": x, "y": y}))?;
    for c in 1..=click_count {
        for typ in ["mousePressed", "mouseReleased"] {
            ws.call(
                "Input.dispatchMouseEvent",
                json!({"type": typ, "x": x, "y": y, "button": button, "clickCount": c}),
            )?;
        }
    }
    Ok(())
}

fn hover_el(ws: &mut Ws, el: &El) -> Result<(), String> {
    let (x, y) = el_center(ws, el)?;
    ws.call("Input.dispatchMouseEvent", json!({"type": "mouseMoved", "x": x, "y": y}))?;
    Ok(())
}

fn drag_el(ws: &mut Ws, from: &El, to: &DragTarget) -> Result<(), String> {
    let (x0, y0) = el_center(ws, from)?;
    let (x1, y1) = match to {
        DragTarget::El(target) => el_center(ws, target)?,
        DragTarget::Point(x, y) => (*x, *y),
    };
    ws.call("Input.dispatchMouseEvent", json!({"type": "mouseMoved", "x": x0, "y": y0}))?;
    ws.call("Input.dispatchMouseEvent", json!({"type": "mousePressed", "x": x0, "y": y0, "button": "left", "clickCount": 1}))?;
    let steps = 12;
    for i in 1..=steps {
        let t = i as f64 / steps as f64;
        let x = x0 + (x1 - x0) * t;
        let y = y0 + (y1 - y0) * t;
        ws.call("Input.dispatchMouseEvent", json!({"type": "mouseMoved", "x": x, "y": y, "buttons": 1}))?;
    }
    ws.call("Input.dispatchMouseEvent", json!({"type": "mouseReleased", "x": x1, "y": y1, "button": "left", "clickCount": 1}))?;
    Ok(())
}

fn upload_files(ws: &mut Ws, el: &El, files: &[String]) -> Result<(), String> {
    let sel = match el {
        El::Ref(n) => format!("[data-kiln-ref=\"{n}\"]"),
        El::Sel(s) => s.clone(),
    };
    let doc = ws.call("DOM.getDocument", json!({"depth": 1}))?;
    let root_id = doc["root"]["nodeId"].as_u64().ok_or("could not get document root")?;
    let q = ws.call("DOM.querySelector", json!({"nodeId": root_id, "selector": sel}))?;
    let node_id = q["nodeId"].as_u64().filter(|n| *n > 0).ok_or("file input not found; snapshot again")?;
    ws.call("DOM.setFileInputFiles", json!({"nodeId": node_id, "files": files}))?;
    Ok(())
}

fn fill(ws: &mut Ws, el: &El, text: &str) -> Result<(), String> {
    let lit = serde_json::to_string(text).unwrap_or_default();
    let expr = format!(
        "(() => {{ const el = {}; if (!el) return {{ok:false, error:'no such control. snapshot the page again'}}; el.focus(); el.scrollIntoView({{block:'center', inline:'nearest'}}); const text = {lit}; if (el.isContentEditable && el.tagName !== 'INPUT' && el.tagName !== 'TEXTAREA') return {{ok:true, editable:true}}; const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype; const desc = Object.getOwnPropertyDescriptor(proto, 'value'); if (desc && desc.set && 'value' in el) desc.set.call(el, text); else if ('value' in el) el.value = text; else return {{ok:true, editable:true}}; el.dispatchEvent(new Event('input', {{bubbles:true}})); el.dispatchEvent(new Event('change', {{bubbles:true}})); return {{ok:true, editable:false}}; }})()",
        el_js(el)
    );
    let v = eval(ws, &expr)?;
    if v["ok"].as_bool() != Some(true) {
        return Err(v["error"].as_str().unwrap_or("could not type").to_string());
    }
    if v["editable"].as_bool() == Some(true) {
        ws.call("Input.insertText", json!({"text": text}))?;
    }
    Ok(())
}

fn select(ws: &mut Ws, el: &El, value: &str) -> Result<(), String> {
    let lit = serde_json::to_string(value).unwrap_or_default();
    let expr = format!(
        "(() => {{ const el = {}; if (!el) return {{ok:false, error:'no such control. snapshot the page again'}}; const want = {lit}; const opt = [...(el.options || [])].find(o => o.value === want || o.label === want || o.text === want); if (opt) el.value = opt.value; else if ('value' in el) el.value = want; el.dispatchEvent(new Event('input', {{bubbles:true}})); el.dispatchEvent(new Event('change', {{bubbles:true}})); return {{ok:true}}; }})()",
        el_js(el)
    );
    let v = eval(ws, &expr)?;
    if v["ok"].as_bool() != Some(true) {
        return Err(v["error"].as_str().unwrap_or("could not select").to_string());
    }
    Ok(())
}

fn el_js(el: &El) -> String {
    match el {
        El::Ref(n) => format!("document.querySelector('[data-kiln-ref=\"{n}\"]')"),
        El::Sel(s) => format!("document.querySelector({})", serde_json::to_string(s).unwrap_or_default()),
    }
}

fn parse_cdp_chord(raw: &str) -> Result<(String, i64), String> {
    let parts: Vec<&str> = raw.split('+').map(str::trim).filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return Err("press needs a key".into());
    }
    let mut mods = 0i64;
    for p in &parts[..parts.len() - 1] {
        match p.to_ascii_lowercase().as_str() {
            "alt" | "opt" | "option" => mods |= 1,
            "ctrl" | "control" => mods |= 2,
            "cmd" | "command" | "meta" | "super" => mods |= 4,
            "shift" => mods |= 8,
            other => return Err(format!("unknown modifier: {other}")),
        }
    }
    Ok((parts[parts.len() - 1].to_ascii_lowercase(), mods))
}

fn press(ws: &mut Ws, raw: &str) -> Result<(), String> {
    let (name, mods) = parse_cdp_chord(raw)?;
    if name.chars().count() == 1 && name != " " && mods == 0 {
        let ch = name.chars().next().unwrap().to_string();
        ws.call("Input.insertText", json!({"text": ch}))?;
        return Ok(());
    }
    let (key, code, vk) = match name.as_str() {
        "enter" | "return" => ("Enter", "Enter", 13),
        "tab" => ("Tab", "Tab", 9),
        "escape" | "esc" => ("Escape", "Escape", 27),
        "backspace" => ("Backspace", "Backspace", 8),
        "delete" => ("Delete", "Delete", 46),
        "home" => ("Home", "Home", 36),
        "end" => ("End", "End", 35),
        "pageup" | "page_up" => ("PageUp", "PageUp", 33),
        "pagedown" | "page_down" => ("PageDown", "PageDown", 34),
        "arrowup" | "up" => ("ArrowUp", "ArrowUp", 38),
        "arrowdown" | "down" => ("ArrowDown", "ArrowDown", 40),
        "arrowleft" | "left" => ("ArrowLeft", "ArrowLeft", 37),
        "arrowright" | "right" => ("ArrowRight", "ArrowRight", 39),
        "space" => (" ", "Space", 32),
        "f1" => ("F1", "F1", 112), "f2" => ("F2", "F2", 113), "f3" => ("F3", "F3", 114),
        "f4" => ("F4", "F4", 115), "f5" => ("F5", "F5", 116), "f6" => ("F6", "F6", 117),
        "f7" => ("F7", "F7", 118), "f8" => ("F8", "F8", 119), "f9" => ("F9", "F9", 120),
        "f10" => ("F10", "F10", 121), "f11" => ("F11", "F11", 122), "f12" => ("F12", "F12", 123),
        s if s.chars().count() == 1 && s.is_ascii() => {
            let c = s.chars().next().unwrap().to_ascii_uppercase();
            let code_s = format!("Key{c}");
            for typ in ["keyDown", "keyUp"] {
                ws.call(
                    "Input.dispatchKeyEvent",
                    json!({"type": typ, "key": s, "code": code_s, "modifiers": mods, "windowsVirtualKeyCode": c as u32, "nativeVirtualKeyCode": c as u32}),
                )?;
            }
            return Ok(());
        }
        _ => return Err("press needs enter, tab, escape, backspace, delete, home, end, pageup, pagedown, f1-f12, an arrow, space, one character, or a chord like cmd+k".into()),
    };
    for typ in ["keyDown", "keyUp"] {
        ws.call(
            "Input.dispatchKeyEvent",
            json!({"type": typ, "key": key, "code": code, "modifiers": mods, "windowsVirtualKeyCode": vk, "nativeVirtualKeyCode": vk}),
        )?;
    }
    Ok(())
}

fn scroll(ws: &mut Ws, dx: i64, dy: i64, el: Option<&El>) -> Result<(), String> {
    if let Some(target) = el {
        let (x, y) = el_center(ws, target)?;
        let _ = ws.call("Input.dispatchMouseEvent", json!({"type": "mouseWheel", "x": x, "y": y, "deltaX": dx, "deltaY": dy}));
        let expr = format!("(() => {{ const e = {}; if (e) e.scrollBy({dx}, {dy}); }})()", el_js(target));
        let _ = eval(ws, &expr);
        return Ok(());
    }
    let _ = ws.call("Input.dispatchMouseEvent", json!({"type": "mouseWheel", "x": 400, "y": 300, "deltaX": dx, "deltaY": dy}));
    eval(ws, &format!("window.scrollBy({dx}, {dy})"))?;
    Ok(())
}

fn screenshot(ws: &mut Ws, full_page: bool, el: Option<&El>) -> Result<String, String> {
    let params = if let Some(target) = el {
        let expr = format!(
            "(() => {{ const e = {}; if (!e) return null; e.scrollIntoView({{block:'center'}}); const r = e.getBoundingClientRect(); return {{x:r.left+scrollX,y:r.top+scrollY,width:Math.max(1,r.width),height:Math.max(1,r.height),scale:1}}; }})()",
            el_js(target)
        );
        let clip = eval(ws, &expr)?;
        if clip.is_null() {
            return Err("screenshot target not found".into());
        }
        json!({"format": "jpeg", "quality": 65, "clip": clip, "captureBeyondViewport": true})
    } else if full_page {
        json!({"format": "jpeg", "quality": 55, "captureBeyondViewport": true})
    } else {
        let metrics = ws.call("Page.getLayoutMetrics", json!({}))?;
        let w = metrics["cssLayoutViewport"]["clientWidth"].as_f64().unwrap_or(1200.0).clamp(320.0, 1400.0);
        let h = metrics["cssLayoutViewport"]["clientHeight"].as_f64().unwrap_or(800.0).clamp(240.0, 1000.0);
        json!({"format": "jpeg", "quality": 55, "clip": {"x": 0, "y": 0, "width": w, "height": h, "scale": 1}})
    };
    let shot = ws.call("Page.captureScreenshot", params)?;
    let b64 = shot["data"].as_str().ok_or_else(|| "no screenshot".to_string())?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(|e| format!("screenshot: {e}"))?;
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let path = std::env::temp_dir().join(format!("kiln-chrome-{ms}.jpg"));
    std::fs::write(&path, bytes).map_err(|e| format!("screenshot: {e}"))?;
    Ok(format!("screenshot {}", path.display()))
}

fn cut(mut s: String, n: usize) -> String {
    if s.len() <= n {
        return s;
    }
    let mut i = n;
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    s.truncate(i);
    s.push('\u{2026}');
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_is_a_browser_agent_not_a_url_bar() {
        assert!(matches!(parse(&json!({"action": "snapshot"})).unwrap(), Action::Snapshot));
        assert!(parse(&json!({"action": "open", "url": "javascript:alert(1)"})).is_err());
        assert!(parse(&json!({"action": "click"})).is_err());
        assert!(matches!(parse(&json!({"action": "click", "ref": "@4"})).unwrap(), Action::Click(El::Ref(4))));
        match parse(&json!({"action": "type", "ref": 2, "text": "hi"})).unwrap() {
            Action::Type { el: El::Ref(2), text } => assert_eq!(text, "hi"),
            _ => panic!("type"),
        }
    }

    #[test]
    fn snapshot_lists_numbered_controls() {
        let v = json!({
            "title": "Example",
            "url": "https://example.com",
            "nodes": [{"ref": 0, "role": "link", "name": "More"}, {"ref": 1, "role": "button", "name": ""}],
            "text": "Hello"
        });
        let s = format_page(&v);
        assert!(s.contains("[0] link \"More\""), "{s}");
        assert!(s.contains("[1] button"), "{s}");
        assert!(s.contains("https://example.com"), "{s}");
    }

    #[test]
    fn browser_discovery_runs_cleanly_and_reports_clis() {
        let out = format_browsers();
        assert!(!out.is_empty(), "expected non-empty browser discovery output");
        // Ensure every detected agent browser has an existing binary path.
        for b in discover_agent_browsers() {
            assert!(b.path.is_file(), "missing binary for {}", b.name);
        }
    }

    #[test]
    fn parses_new_browser_actions_and_chords() {
        assert!(matches!(parse(&json!({"action": "browsers"})).unwrap(), Action::Browsers));
        assert!(matches!(parse(&json!({"action": "hover", "ref": 1})).unwrap(), Action::Hover(El::Ref(1))));
        assert!(matches!(parse(&json!({"action": "double_click", "ref": 2})).unwrap(), Action::DoubleClick(El::Ref(2))));
        assert!(matches!(parse(&json!({"action": "right_click", "selector": "#menu"})).unwrap(), Action::RightClick(El::Sel(_))));
        assert!(matches!(parse(&json!({"action": "drag", "ref": 1, "to_ref": 3})).unwrap(), Action::Drag { .. }));
        assert!(matches!(parse(&json!({"action": "upload", "ref": 4, "path": "/tmp/a.png"})).unwrap(), Action::Upload { .. }));
        assert!(parse(&json!({"action": "upload", "ref": 4})).is_err());
        assert!(matches!(parse(&json!({"action": "dialog", "accept": false})).unwrap(), Action::Dialog { accept: false, .. }));
        assert!(matches!(parse(&json!({"action": "console", "clear": true})).unwrap(), Action::Console { clear: true }));
        assert!(matches!(parse(&json!({"action": "network", "failed_only": true})).unwrap(), Action::Network { failed_only: true, .. }));
        assert!(matches!(parse(&json!({"action": "viewport", "width": 390, "height": 844, "mobile": true})).unwrap(), Action::Viewport { width: 390, height: 844, mobile: true, .. }));
        assert!(matches!(parse(&json!({"action": "screenshot", "full_page": true})).unwrap(), Action::Shot { full_page: true, .. }));
        assert!(matches!(parse(&json!({"action": "cookies"})).unwrap(), Action::Cookies));
        assert_eq!(parse_cdp_chord("cmd+shift+p").unwrap(), ("p".into(), 4 | 8));
        assert_eq!(parse_cdp_chord("ctrl+c").unwrap(), ("c".into(), 2));
        assert!(parse_cdp_chord("nope+a").is_err());
    }

    #[test]
    fn websocket_frame_roundtrips() {
        let bytes = frame(1, br#"{"id":1}"#);
        assert_eq!(bytes[0], 0x81);
        assert_ne!(bytes[1] & 0x80, 0);
        let mask = &bytes[2..6];
        let payload: Vec<u8> = bytes[6..].iter().enumerate().map(|(i, b)| b ^ mask[i % 4]).collect();
        assert_eq!(payload, br#"{"id":1}"#);
    }

    #[test]
    #[ignore = "opens a real Chrome window"]
    fn drives_a_blank_page() {
        struct Stop;
        impl Drop for Stop {
            fn drop(&mut self) {
                if SPAWNED.load(Ordering::Relaxed) {
                    if let Ok(pid) = std::fs::read_to_string(profile_dir().join("pid")) {
                        let _ = Command::new("kill").arg(pid.trim()).status();
                    }
                }
            }
        }
        let _stop = Stop;
        let out = run(&json!({"action": "snapshot"})).unwrap();
        assert!(out.contains("about:blank") || out.contains("http"), "{out}");
        let page = run(&json!({"action": "goto", "url": "https://example.com"})).unwrap();
        assert!(page.contains("example.com"), "{page}");
        assert!(page.contains("[0]"), "{page}");
    }
}
