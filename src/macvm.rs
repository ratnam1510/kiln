//! Optional sidebar integration for `terminal-mac` (https://github.com/govijr/terminal-mac),
//! an isolated macOS virtual machine running inside Apple's Virtualization framework.
//!
//! When `terminal-mac` is installed on `PATH` or `~/.local/bin`, kiln shows its screen
//! inline in the right-hand sidebar via Kitty graphics (or half-blocks fallback), forwards
//! clicks, scrolls, and keys to `terminal-mac action`, and exposes start/stop/refresh controls.
//! When it is not installed, kiln never auto-downloads it — it shows setup instructions instead.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use ratatui::layout::Rect;
use ratatui::text::Line;
use tokio::sync::mpsc::UnboundedSender;

pub const INSTALL_CMD: &str =
    "curl -fsSL https://github.com/govijr/terminal-mac/releases/latest/download/get.sh | bash";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    NotInstalled,
    Unknown,
    Stopped,
    Starting,
    Running,
    Error(String),
}

#[derive(Clone, Debug)]
pub enum Event {
    Status(State, String),
    Frame { pic: crate::pic::Pic, w: u32, h: u32 },
    Err(String),
}

pub struct MacVm {
    pub bin: Option<PathBuf>,
    pub name: String,
    pub state: State,
    pub status_text: String,
    pub pic_id: u32,
    pub pic: Option<crate::pic::Pic>,
    pub width: u32,
    pub height: u32,
    pub last_rect: Option<Rect>,
    pub busy: bool,
    pub error: Option<String>,
    pub last_poll: Option<Instant>,
    frame_seq: u64,
    last_pushed_seq: u64,
    last_dims: Option<(usize, usize)>,
}

impl MacVm {
    pub fn new() -> Self {
        let bin = find_bin();
        let state = if bin.is_some() { State::Unknown } else { State::NotInstalled };
        let status_text = if bin.is_some() {
            "ready to check status".into()
        } else {
            "terminal-mac is not installed".into()
        };
        Self {
            bin,
            name: "default".into(),
            state,
            status_text,
            pic_id: crate::pic::allocate_id(),
            pic: None,
            width: 1280,
            height: 800,
            last_rect: None,
            busy: false,
            error: None,
            last_poll: None,
            frame_seq: 0,
            last_pushed_seq: 0,
            last_dims: None,
        }
    }

    pub fn installed(&self) -> bool {
        self.bin.is_some()
    }

    pub fn recheck(&mut self) {
        self.bin = find_bin();
        if self.bin.is_none() {
            self.state = State::NotInstalled;
            self.status_text = "terminal-mac is not installed".into();
            self.error = None;
        } else if matches!(self.state, State::NotInstalled) {
            self.state = State::Unknown;
            self.status_text = "detected — refreshing…".into();
            self.error = None;
        }
    }

    pub fn apply(&mut self, ev: Event) {
        match ev {
            Event::Status(st, txt) => {
                self.state = st;
                self.status_text = txt;
                self.busy = false;
                if !matches!(self.state, State::Error(_)) {
                    self.error = None;
                }
            }
            Event::Frame { pic, w, h } => {
                self.pic = Some(pic);
                self.width = w.max(1);
                self.height = h.max(1);
                self.frame_seq = self.frame_seq.wrapping_add(1);
                self.state = State::Running;
                self.busy = false;
                self.error = None;
            }
            Event::Err(msg) => {
                self.error = Some(msg);
                self.busy = false;
            }
        }
    }

    pub fn poll_due(&self) -> bool {
        matches!(self.state, State::Running)
            && !self.busy
            && self.last_poll.is_none_or(|t| t.elapsed() >= Duration::from_secs(2))
    }

    pub fn refresh_async(&mut self, under: [u8; 3], out: UnboundedSender<crate::event::Msg>) {
        let Some(bin) = self.bin.clone() else {
            self.state = State::NotInstalled;
            return;
        };
        let name = self.name.clone();
        let pic_id = self.pic_id;
        self.last_poll = Some(Instant::now());
        self.busy = true;
        std::thread::spawn(move || {
            let status_out = Command::new(&bin)
                .args(["status", &name])
                .stdin(Stdio::null())
                .output();
            let (st, txt) = match status_out {
                Ok(o) => {
                    let s = format!(
                        "{}{}",
                        String::from_utf8_lossy(&o.stdout),
                        String::from_utf8_lossy(&o.stderr)
                    )
                    .trim()
                    .to_string();
                    let parsed = parse_status(&s, o.status.success());
                    (parsed, if s.is_empty() { "no output".into() } else { s })
                }
                Err(e) => (State::Error(e.to_string()), e.to_string()),
            };
            let is_running = matches!(st, State::Running);
            let _ = out.send(crate::event::Msg::MacVm(Event::Status(st, txt)));
            if is_running {
                if let Some(ev) = capture_frame(&bin, &name, pic_id, under) {
                    let _ = out.send(crate::event::Msg::MacVm(ev));
                }
            }
        });
    }

    pub fn start_async(&mut self, out: UnboundedSender<crate::event::Msg>) {
        let Some(bin) = self.bin.clone() else {
            self.state = State::NotInstalled;
            return;
        };
        let name = self.name.clone();
        self.state = State::Starting;
        self.status_text = format!("starting {name}…");
        self.error = None;
        self.busy = true;
        std::thread::spawn(move || {
            match Command::new(&bin)
                .args(["up", &name])
                .stdin(Stdio::null())
                .output()
            {
                Ok(o) if o.status.success() => {
                    let _ = out.send(crate::event::Msg::MacVm(Event::Status(
                        State::Running,
                        format!("{name} is running"),
                    )));
                }
                Ok(o) => {
                    let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                    let msg = if err.is_empty() {
                        String::from_utf8_lossy(&o.stdout).trim().to_string()
                    } else {
                        err
                    };
                    let _ = out.send(crate::event::Msg::MacVm(Event::Err(if msg.is_empty() {
                        "terminal-mac up failed".into()
                    } else {
                        msg
                    })));
                }
                Err(e) => {
                    let _ = out.send(crate::event::Msg::MacVm(Event::Err(e.to_string())));
                }
            }
        });
    }

    pub fn stop_async(&mut self, out: UnboundedSender<crate::event::Msg>) {
        let Some(bin) = self.bin.clone() else {
            self.state = State::NotInstalled;
            return;
        };
        let name = self.name.clone();
        self.status_text = format!("stopping {name}…");
        self.busy = true;
        std::thread::spawn(move || {
            match Command::new(&bin)
                .args(["stop", &name])
                .stdin(Stdio::null())
                .output()
            {
                Ok(o) if o.status.success() => {
                    let _ = out.send(crate::event::Msg::MacVm(Event::Status(
                        State::Stopped,
                        format!("{name} stopped"),
                    )));
                }
                Ok(o) => {
                    let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                    let _ = out.send(crate::event::Msg::MacVm(Event::Err(if err.is_empty() {
                        "terminal-mac stop failed".into()
                    } else {
                        err
                    })));
                }
                Err(e) => {
                    let _ = out.send(crate::event::Msg::MacVm(Event::Err(e.to_string())));
                }
            }
        });
    }

    pub fn click_async(&self, nx: f64, ny: f64, under: [u8; 3], out: UnboundedSender<crate::event::Msg>) {
        let Some(bin) = self.bin.clone() else { return };
        let name = self.name.clone();
        let (x, y) = scale_point(nx, ny, self.width, self.height);
        let pic_id = self.pic_id;
        std::thread::spawn(move || {
            let _ = Command::new(&bin)
                .args(["action", &name, "click", "--x", &x.to_string(), "--y", &y.to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            std::thread::sleep(Duration::from_millis(80));
            if let Some(ev) = capture_frame(&bin, &name, pic_id, under) {
                let _ = out.send(crate::event::Msg::MacVm(ev));
            }
        });
    }

    pub fn scroll_async(&self, dy: i64, under: [u8; 3], out: UnboundedSender<crate::event::Msg>) {
        let Some(bin) = self.bin.clone() else { return };
        let name = self.name.clone();
        let pic_id = self.pic_id;
        std::thread::spawn(move || {
            let _ = Command::new(&bin)
                .args(["action", &name, "scroll", "--dy", &dy.to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            std::thread::sleep(Duration::from_millis(80));
            if let Some(ev) = capture_frame(&bin, &name, pic_id, under) {
                let _ = out.send(crate::event::Msg::MacVm(ev));
            }
        });
    }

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
            if self.frame_seq != self.last_pushed_seq || self.last_dims != Some((cols, rows)) {
                pic.push_pixels_fit(cols, rows);
                self.last_pushed_seq = self.frame_seq;
                self.last_dims = Some((cols, rows));
            }
            pic.live_lines_fit(cols, rows, area.width as usize)
        } else {
            pic.fit_lines_in(area.width as usize, area.height as usize, true)
        };
        (fitted, lines)
    }
}

impl Drop for MacVm {
    fn drop(&mut self) {
        crate::pic::forget([self.pic_id]);
    }
}

/// Find `terminal-mac` in `PATH` or `~/.local/bin`.
pub fn find_bin() -> Option<PathBuf> {
    if let Some(pv) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&pv) {
            let cand = dir.join("terminal-mac");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    if let Some(home) = dirs::home_dir() {
        for rel in [".local/bin/terminal-mac", "bin/terminal-mac", "/opt/homebrew/bin/terminal-mac"] {
            let p = if rel.starts_with('/') { PathBuf::from(rel) } else { home.join(rel) };
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn parse_status(raw: &str, ok: bool) -> State {
    let low = raw.to_ascii_lowercase();
    if low.contains("running") || low.contains("ready") || low.contains("active") {
        State::Running
    } else if low.contains("starting") || low.contains("booting") {
        State::Starting
    } else if low.contains("stopped") || low.contains("not running") || low.contains("shut down") {
        State::Stopped
    } else if ok {
        State::Unknown
    } else {
        State::Error(raw.lines().next().unwrap_or("status failed").to_string())
    }
}

fn scale_point(nx: f64, ny: f64, w: u32, h: u32) -> (i64, i64) {
    let x = (nx.clamp(0.0, 1.0) * f64::from(w.max(1))).round() as i64;
    let y = (ny.clamp(0.0, 1.0) * f64::from(h.max(1))).round() as i64;
    (x, y)
}

fn capture_frame(bin: &PathBuf, name: &str, pic_id: u32, under: [u8; 3]) -> Option<Event> {
    let tmp = tempfile::Builder::new().prefix("kiln-macvm-").suffix(".png").tempfile().ok()?;
    let path = tmp.path().to_path_buf();
    let out = Command::new(bin)
        .args(["action", name, "screenshot", "--output"])
        .arg(&path)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let bytes = std::fs::read(&path).ok()?;
    let (w, h) = image::image_dimensions(&path).unwrap_or((1280, 800));
    let pic = if crate::pic::kitty() {
        crate::pic::kitty_frame(pic_id, w, h, bytes)
    } else {
        let mut p = crate::pic::Pic::decode(&bytes, under)?;
        p.id = pic_id;
        p.for_terminal()
    };
    Some(Event::Frame { pic, w, h })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_status_and_scales_clicks() {
        assert_eq!(parse_status("VM default is running", true), State::Running);
        assert_eq!(parse_status("VM stopped", true), State::Stopped);
        assert_eq!(parse_status("booting macOS...", true), State::Starting);
        assert!(matches!(parse_status("boom", false), State::Error(_)));
        assert_eq!(scale_point(0.5, 0.25, 1200, 800), (600, 200));
        assert_eq!(scale_point(2.0, -1.0, 1200, 800), (1200, 0));
    }

    #[test]
    fn missing_binary_reports_not_installed_cleanly() {
        let mut vm = MacVm::new();
        vm.bin = None;
        vm.state = State::NotInstalled;
        assert!(!vm.installed());
        assert!(!vm.poll_due());
    }
}
