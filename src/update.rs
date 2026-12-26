//! Self-update check, CLI (`kiln update`), and shared forge-stage progress.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crossterm::event::{Event, EventStream, KeyCode, KeyEventKind};
use crossterm::execute;
use futures::StreamExt;
use serde::{Deserialize, Serialize};

pub const REPO: &str = "ratnam1510/kiln";
pub const HOMEBREW_TAP: &str = "ratnam1510/tap/kiln";
const TAP: &str = "ratnam1510/tap";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const CACHE_TTL_SECS: u64 = 12 * 3600;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub tag: String,
    pub version: String,
    pub url: String,
    #[serde(default)]
    pub assets: Vec<ReleaseAsset>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallKind {
    Homebrew { formula: &'static str },
    Standalone { exe: PathBuf },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    Checking,
    Downloading { version: String, progress: f32 },
    Installing { detail: String, progress: f32 },
    Done { version: String, already_latest: bool },
    Failed(String),
}

impl Stage {
    pub fn progress(&self) -> f32 {
        match self {
            Stage::Checking => 0.14,
            Stage::Downloading { progress, .. } => *progress,
            Stage::Installing { progress, .. } => *progress,
            Stage::Done { .. } => 1.0,
            Stage::Failed(_) => 0.25,
        }
    }

    pub fn is_finished(&self) -> bool {
        matches!(self, Stage::Done { .. } | Stage::Failed(_))
    }

    pub fn copy(&self) -> (&'static str, String) {
        match self {
            Stage::Checking => ("checking for kiln updates", format!("current v{CURRENT_VERSION}")),
            Stage::Downloading { version, .. } => ("forging kiln update", format!("downloading v{version}")),
            Stage::Installing { detail, .. } => ("forging kiln update", detail.clone()),
            Stage::Done { version, already_latest: true } => ("kiln is up to date", format!("running latest v{version}")),
            Stage::Done { version, already_latest: false } => ("kiln reforged", format!("ready on v{version}")),
            Stage::Failed(err) => ("update could not finish", err.clone()),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct CachedCheck {
    checked_at: u64,
    release: Option<ReleaseInfo>,
}

/// Strip leading `v` and parse `major.minor.patch[-pre]`.
pub fn parse_semver(s: &str) -> Option<(u64, u64, u64, String)> {
    let trimmed = s.trim().trim_start_matches(['v', 'V']);
    let (core, pre) = match trimmed.split_once('-') {
        Some((c, p)) => (c, p.to_string()),
        None => (trimmed, String::new()),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch, pre))
}

/// True when `latest` represents a strictly newer version than `current`.
pub fn is_newer(latest: &str, current: &str) -> bool {
    let (Some(a), Some(b)) = (parse_semver(latest), parse_semver(current)) else {
        return false;
    };
    let num_a = (a.0, a.1, a.2);
    let num_b = (b.0, b.1, b.2);
    if num_a != num_b {
        return num_a > num_b;
    }
    match (a.3.is_empty(), b.3.is_empty()) {
        (true, false) => true,
        (false, true) => false,
        _ => a.3 > b.3,
    }
}

/// Matches `dist-workspace.toml` targets.
pub fn target_triple() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Some("aarch64-apple-darwin"),
        ("macos", "x86_64") => Some("x86_64-apple-darwin"),
        ("linux", "aarch64") => Some("aarch64-unknown-linux-gnu"),
        ("linux", "x86_64") => Some("x86_64-unknown-linux-gnu"),
        _ => None,
    }
}

pub fn detect_install_at(exe: &Path) -> InstallKind {
    let resolved = std::fs::canonicalize(exe).unwrap_or_else(|_| exe.to_path_buf());
    let s = resolved.to_string_lossy();
    if s.contains("/Cellar/kiln/") || s.contains("/Caskroom/kiln/") {
        InstallKind::Homebrew { formula: HOMEBREW_TAP }
    } else {
        InstallKind::Standalone { exe: resolved }
    }
}

pub fn pick_asset<'a>(assets: &'a [ReleaseAsset], triple: &str) -> Option<&'a ReleaseAsset> {
    let want_prefix = format!("kiln-{triple}");
    assets
        .iter()
        .find(|a| a.name.starts_with(&want_prefix) && (a.name.ends_with(".tar.xz") || a.name.ends_with(".tar.gz")))
}

pub fn parse_release_json(raw: &str) -> Option<ReleaseInfo> {
    let v: serde_json::Value = serde_json::from_str(raw).ok()?;
    let tag = v.get("tag_name")?.as_str()?.trim().to_string();
    if tag.is_empty() || v.get("draft").and_then(|d| d.as_bool()) == Some(true) {
        return None;
    }
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    parse_semver(&version)?;
    let url = v
        .get("html_url")
        .and_then(|u| u.as_str())
        .unwrap_or("https://github.com/ratnam1510/kiln/releases/latest")
        .to_string();
    let assets = v
        .get("assets")
        .and_then(|a| a.as_array())
        .into_iter()
        .flatten()
        .filter_map(|item| {
            Some(ReleaseAsset {
                name: item.get("name")?.as_str()?.to_string(),
                url: item.get("browser_download_url")?.as_str()?.to_string(),
            })
        })
        .collect();
    Some(ReleaseInfo { tag, version, url, assets })
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn cache_path(data_dir: &Path) -> PathBuf {
    data_dir.join("update.json")
}

pub fn load_cached(data_dir: &Path, now: u64) -> Option<Option<ReleaseInfo>> {
    let text = std::fs::read_to_string(cache_path(data_dir)).ok()?;
    let cached: CachedCheck = serde_json::from_str(&text).ok()?;
    // Older kilns also wrote down that they could not find out.
    if cached.release.is_some() && now.saturating_sub(cached.checked_at) <= CACHE_TTL_SECS {
        Some(cached.release)
    } else {
        None
    }
}

pub fn save_cached(data_dir: &Path, now: u64, release: &Option<ReleaseInfo>) {
    let _ = std::fs::create_dir_all(data_dir);
    if let Ok(json) = serde_json::to_string(&CachedCheck { checked_at: now, release: release.clone() }) {
        let _ = std::fs::write(cache_path(data_dir), json);
    }
}

/// A child that never waits for a person, never outlives us, and gives up in the end.
async fn quiet(cmd: &mut tokio::process::Command, secs: u64) -> Result<std::process::Output, String> {
    cmd.stdin(std::process::Stdio::null()).kill_on_drop(true).env("GIT_TERMINAL_PROMPT", "0");
    match tokio::time::timeout(Duration::from_secs(secs), cmd.output()).await {
        Ok(r) => r.map_err(|e| e.to_string()),
        Err(_) => Err(format!("no answer after {} minutes", secs.div_ceil(60))),
    }
}

async fn curl(args: &[&str], secs: u64) -> Result<String, String> {
    let max = secs.to_string();
    let out = quiet(tokio::process::Command::new("curl").args(["-sSL", "--fail", "--retry", "2", "--connect-timeout", "10", "--max-time", &max, "-H", "User-Agent: kiln-updater"]).args(args), secs * 3 + 15).await.map_err(|e| format!("curl: {e}"))?;
    if out.status.success() { Ok(String::from_utf8_lossy(&out.stdout).into_owned()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

/// A release known only by its tag. Every one carries the same files.
fn release_from_tag(tag: &str) -> Option<ReleaseInfo> {
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    parse_semver(&version)?;
    let assets = ["aarch64-apple-darwin", "x86_64-apple-darwin", "aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu"].iter().map(|t| {
        let name = format!("kiln-{t}.tar.xz");
        ReleaseAsset { url: format!("https://github.com/{REPO}/releases/download/{tag}/{name}"), name }
    }).collect();
    Some(ReleaseInfo { tag: tag.into(), version, url: format!("https://github.com/{REPO}/releases/tag/{tag}"), assets })
}

/// The newest release. GitHub's API answers 60 times an hour for everyone behind one address, which an
/// office or VPN uses up, so its ordinary web page is asked when the API will not say.
pub async fn fetch_latest_release() -> anyhow::Result<ReleaseInfo> {
    let api = curl(&["-H", "Accept: application/vnd.github+json", &format!("https://api.github.com/repos/{REPO}/releases/latest")], 12).await;
    if let Some(r) = api.as_deref().ok().and_then(parse_release_json) {
        return Ok(r);
    }
    let page = curl(&["-o", "/dev/null", "-w", "%{url_effective}", &format!("https://github.com/{REPO}/releases/latest")], 15).await;
    match page {
        Ok(url) => url.trim().rsplit_once("/tag/").and_then(|(_, t)| release_from_tag(t)).ok_or_else(|| anyhow::anyhow!("GitHub did not name a release")),
        Err(e) => Err(anyhow::anyhow!("could not reach GitHub: {}", if e.is_empty() { api.err().unwrap_or_default() } else { e })),
    }
}

/// Checks GitHub Releases (with a 12-hour disk cache) and returns `Some(info)` if a newer release exists.
pub async fn check_for_update(data_dir: &Path, force: bool) -> Option<ReleaseInfo> {
    if !force && std::env::var_os("KILN_NO_UPDATE_CHECK").is_some() {
        return None;
    }
    let now = now_secs();
    let rel = match load_cached(data_dir, now).filter(|_| !force) {
        Some(cached) => cached,
        // Only an answer is worth remembering; a bad line is tried again at the next start.
        None => {
            let fetched = fetch_latest_release().await.ok();
            if fetched.is_some() {
                save_cached(data_dir, now, &fetched);
            }
            fetched
        }
    };
    rel.filter(|r| is_newer(&r.version, CURRENT_VERSION))
}

/// `kiln --version` from `exe` on disk (not the running process).
async fn installed_binary_version(exe: &Path) -> Option<String> {
    let out = quiet(tokio::process::Command::new(exe).arg("--version"), 30).await.ok()?;
    if !out.status.success() {
        return None;
    }
    let line = String::from_utf8_lossy(&out.stdout);
    line.split_whitespace().nth(1).map(|s| s.to_string())
}

/// The Homebrew a keg belongs to: `/opt/homebrew`, `/usr/local`, `/home/linuxbrew/.linuxbrew` or anywhere else.
fn brew_prefix(exe: &Path) -> Option<PathBuf> {
    let text = exe.to_string_lossy();
    ["/Cellar/", "/Caskroom/"].iter().find_map(|m| text.find(m)).map(|i| PathBuf::from(&text[..i]))
}

/// `brew upgrade` installs a new keg and retargets `$(prefix)/bin/kiln`.
/// The running process stays the old Cellar file, so its `--version` does not move.
fn homebrew_linked_bin(exe: &Path) -> PathBuf {
    let Some(prefix) = brew_prefix(exe) else { return exe.to_path_buf() };
    let link = prefix.join("bin/kiln");
    // Someone may have unlinked it; `opt` points at the current keg either way.
    let opt = prefix.join("opt/kiln/bin/kiln");
    if !link.exists() && opt.exists() { opt } else { link }
}

/// Homebrew's own program, from where kiln is installed: a kiln started by an editor or a launcher often
/// has no `brew` on its path.
fn brew(prefix: Option<&Path>) -> tokio::process::Command {
    let own = prefix.map(|p| p.join("bin/brew")).filter(|p| p.is_file());
    let mut c = tokio::process::Command::new(own.as_deref().unwrap_or(Path::new("brew")));
    let path = std::env::var("PATH").unwrap_or_default();
    let first = prefix.map(|p| format!("{0}/bin:{0}/sbin:", p.display())).unwrap_or_default();
    c.env("PATH", format!("{first}{path}:/usr/bin:/bin:/usr/sbin:/sbin"));
    // The kiln that is running keeps its files, so its open rooms keep their tools until you restart.
    for k in ["HOMEBREW_NO_AUTO_UPDATE", "HOMEBREW_NO_ENV_HINTS", "HOMEBREW_NO_ASK", "HOMEBREW_NO_INSTALL_CLEANUP", "NONINTERACTIVE"] {
        c.env(k, "1");
    }
    c
}

/// Binary to exec after a successful update. Homebrew must relaunch the prefix
/// link: `current_exe()` is the keg brew may already have deleted.
pub fn launch_exe(current: &Path) -> PathBuf {
    let resolved = std::fs::canonicalize(current).unwrap_or_else(|_| current.to_path_buf());
    let next = match detect_install_at(&resolved) {
        InstallKind::Homebrew { .. } => homebrew_linked_bin(&resolved),
        InstallKind::Standalone { exe } => exe,
    };
    if next.is_file() { next } else { resolved }
}

fn same_release(installed: &str, release: &str) -> bool {
    match (parse_semver(installed), parse_semver(release)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// The line of a command's output that says what went wrong.
fn gist(out: &std::process::Output) -> String {
    let text = format!("{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let line = lines.iter().find(|l| l.starts_with("Error:")).or_else(|| lines.iter().rev().find(|l| l.contains("rror") || l.starts_with("fatal"))).or(lines.last()).copied().unwrap_or("it gave no reason");
    crate::provider::one_line(line.trim_start_matches("Error:").trim(), 220)
}

/// What brew left on disk, judged by the program it installed rather than by what it printed.
async fn brew_landed(linked: &Path, release: &str) -> Result<(), String> {
    match installed_binary_version(linked).await {
        Some(v) if same_release(&v, release) || is_newer(&v, release) => Ok(()),
        Some(v) => Err(format!("it left kiln at {v}")),
        None => Err(format!("{} does not start", linked.display())),
    }
}

/// Let Homebrew do it. Only kiln's own tap is refreshed first: someone else's broken tap must not stand in
/// the way, and it takes a second instead of a minute. The full `brew update` is there if that is not enough.
async fn upgrade_with_brew(exe: &Path, release: &str, on_stage: &(impl Fn(Stage) + Send + Sync)) -> Result<(), String> {
    let prefix = brew_prefix(exe);
    let linked = homebrew_linked_bin(exe);
    let mut why = String::new();
    for full in [false, true] {
        on_stage(Stage::Installing { detail: if full { "refreshing Homebrew".into() } else { "asking Homebrew for the new version".into() }, progress: if full { 0.52 } else { 0.40 } });
        if full {
            let _ = quiet(brew(prefix.as_deref()).args(["update", "--quiet"]), 300).await.map_err(|e| why = e.clone());
        } else {
            let tap = quiet(brew(prefix.as_deref()).args(["--repository", TAP]), 30).await.map_err(|e| format!("could not run brew: {e}"))?;
            let dir = PathBuf::from(String::from_utf8_lossy(&tap.stdout).trim());
            if dir.join(".git").exists() {
                let git = |args: &[&str]| { let mut c = tokio::process::Command::new("git"); c.arg("-C").arg(&dir).args(args); c };
                if quiet(&mut git(&["fetch", "--quiet", "origin", "HEAD"]), 60).await.is_ok_and(|o| o.status.success()) {
                    let _ = quiet(&mut git(&["merge", "--ff-only", "--quiet", "FETCH_HEAD"]), 30).await;
                }
            }
        }
        on_stage(Stage::Installing { detail: format!("brew upgrade {HOMEBREW_TAP}"), progress: if full { 0.66 } else { 0.58 } });
        match quiet(brew(prefix.as_deref()).args(["upgrade", "--formula", HOMEBREW_TAP]), 600).await {
            Ok(o) => match brew_landed(&linked, release).await {
                Ok(()) => return Ok(()),
                Err(left) => why = if o.status.success() { left } else { gist(&o) },
            },
            Err(e) => why = e,
        }
    }
    Err(why)
}

fn sha256_of(path: &Path) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    Ok(Sha256::digest(std::fs::read(path)?).iter().map(|b| format!("{b:02x}")).collect())
}

/// Download the release for this computer, check it against its published checksum, see that it starts
/// here, and only then put it in place of `exe`.
async fn install_release(rel: &ReleaseInfo, exe: &Path, on_stage: &(impl Fn(Stage) + Send + Sync)) -> Result<(), String> {
    let triple = target_triple().ok_or("there is no ready-made kiln for this kind of computer")?;
    let asset = pick_asset(&rel.assets, triple).ok_or_else(|| format!("the release has no file for {triple}"))?;
    let tmp = tempfile::tempdir().map_err(|e| format!("no temporary folder: {e}"))?;
    let archive = tmp.path().join(&asset.name);
    on_stage(Stage::Downloading { version: rel.version.clone(), progress: 0.70 });
    curl(&["-o", &archive.to_string_lossy(), &asset.url], 300).await.map_err(|e| format!("the download failed: {e}"))?;
    let sums = curl(&[&format!("{}.sha256", asset.url)], 30).await.map_err(|e| format!("its checksum could not be read: {e}"))?;
    let want = sums.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
    if want.len() != 64 || sha256_of(&archive).map_err(|e| e.to_string())? != want {
        return Err("the download does not match its published checksum, so it was not used".into());
    }
    on_stage(Stage::Installing { detail: format!("unpacking {}", asset.name), progress: 0.84 });
    let out = quiet(tokio::process::Command::new("tar").arg("-xf").arg(&archive).arg("-C").arg(tmp.path()), 120).await?;
    if !out.status.success() {
        return Err(format!("could not unpack it: {}", gist(&out)));
    }
    let new = find_extracted_bin(tmp.path()).ok_or("the release has no kiln in it")?;
    let _ = std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755));
    match installed_binary_version(&new).await {
        Some(v) if same_release(&v, &rel.version) => {}
        _ => return Err("the new version does not start on this computer; its system may be too old".into()),
    }
    on_stage(Stage::Installing { detail: format!("installing v{}", rel.version), progress: 0.93 });
    replace_exe(&new, exe).map_err(|e| {
        let at = exe.parent().unwrap_or(Path::new("/")).display().to_string();
        if e.kind() == std::io::ErrorKind::PermissionDenied { format!("{at} belongs to another account. Run there: sudo kiln update") } else { format!("could not write to {at}: {e}") }
    })
}

/// Swap in one step, so there is a whole kiln at `exe` at every moment. The running one keeps its own file.
fn replace_exe(new: &Path, exe: &Path) -> std::io::Result<()> {
    let staged = exe.with_file_name(format!(".kiln-update-{}", std::process::id()));
    let done = std::fs::copy(new, &staged)
        .and_then(|_| std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755)))
        .and_then(|_| std::fs::rename(&staged, exe));
    if done.is_err() {
        let _ = std::fs::remove_file(&staged);
    }
    done
}

fn find_extracted_bin(root: &Path) -> Option<PathBuf> {
    let direct = root.join("kiln");
    if direct.is_file() {
        return Some(direct);
    }
    for entry in std::fs::read_dir(root).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let candidate = path.join("kiln");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Bring this kiln to the newest release: through Homebrew when it came from there, else, or when Homebrew
/// cannot, straight from the release.
pub async fn perform_upgrade(on_stage: impl Fn(Stage) + Send + Sync) -> Stage {
    let end = |s: Stage| { on_stage(s.clone()); s };
    on_stage(Stage::Checking);
    let rel = match fetch_latest_release().await {
        Ok(r) => r,
        Err(e) => return end(Stage::Failed(e.to_string())),
    };
    if !is_newer(&rel.version, CURRENT_VERSION) {
        return end(Stage::Done { version: CURRENT_VERSION.into(), already_latest: true });
    }
    let done = Stage::Done { version: rel.version.clone(), already_latest: false };
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => return end(Stage::Failed(format!("cannot find the kiln that is running: {e}"))),
    };
    match detect_install_at(&exe) {
        InstallKind::Homebrew { .. } => {
            let exe = std::fs::canonicalize(&exe).unwrap_or(exe);
            // Another window may have updated it already.
            if brew_landed(&homebrew_linked_bin(&exe), &rel.version).await.is_ok() {
                return end(done);
            }
            let Err(brew) = upgrade_with_brew(&exe, &rel.version, &on_stage).await else { return end(done) };
            let linked = homebrew_linked_bin(&exe);
            let real = std::fs::canonicalize(&linked).unwrap_or(linked);
            match install_release(&rel, &real, &on_stage).await {
                Ok(()) => end(done),
                Err(own) => end(Stage::Failed(format!("Homebrew: {brew}. Directly: {own}"))),
            }
        }
        InstallKind::Standalone { exe } => match install_release(&rel, &exe, &on_stage).await {
            Ok(()) => end(done),
            Err(e) => end(Stage::Failed(e)),
        },
    }
}

/// CLI entrypoint for `kiln update [--check|--demo]`.
pub async fn cli(args: &[String]) -> anyhow::Result<()> {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!(
            "kiln update [options]\n\nOptions:\n  --check   check GitHub releases without installing\n  --demo    preview the kiln update animation locally"
        );
        return Ok(());
    }
    let check_only = args.iter().any(|a| a == "--check");
    let demo = args.iter().any(|a| a == "--demo");
    if check_only {
        let r = fetch_latest_release().await?;
        if is_newer(&r.version, CURRENT_VERSION) {
            println!("kiln update available: v{CURRENT_VERSION} -> v{}\n{}", r.version, r.url);
        } else {
            println!("kiln v{CURRENT_VERSION} is up to date (latest release: {})", r.tag);
        }
        return Ok(());
    }

    if !std::io::IsTerminal::is_terminal(&std::io::stdout()) && !demo {
        let stage = perform_upgrade(|s| {
            let (title, detail) = s.copy();
            println!("{title}: {detail}");
        })
        .await;
        if let Stage::Failed(e) = stage {
            anyhow::bail!("{e}");
        }
        return Ok(());
    }

    let state = Arc::new(Mutex::new(Stage::Checking));
    if demo {
        let st = Arc::clone(&state);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(650)).await;
            *st.lock().unwrap() = Stage::Downloading { version: "0.2.0".into(), progress: 0.44 };
            tokio::time::sleep(Duration::from_millis(900)).await;
            *st.lock().unwrap() = Stage::Installing { detail: "swapping binary cleanly".into(), progress: 0.84 };
            tokio::time::sleep(Duration::from_millis(900)).await;
            *st.lock().unwrap() = Stage::Done { version: "0.2.0".into(), already_latest: false };
        });
    } else {
        let st = Arc::clone(&state);
        tokio::spawn(async move {
            perform_upgrade(|s| *st.lock().unwrap() = s).await;
        });
    }

    let pal = if std::env::var("KILN_THEME").is_ok_and(|v| v == "day") {
        crate::theme::Pal::day()
    } else {
        crate::theme::Pal::night()
    };
    let mut terminal = ratatui::init();
    let _ = execute!(std::io::stdout(), crossterm::terminal::EnterAlternateScreen);
    let mut events = EventStream::new();
    let mut frame_tick = tokio::time::interval(Duration::from_millis(16));
    let start = Instant::now();
    let mut done_at: Option<Instant> = None;
    let res = loop {
        let cur = state.lock().unwrap().clone();
        if cur.is_finished() && done_at.is_none() {
            done_at = Some(Instant::now());
        }
        let clock = start.elapsed().as_secs_f32();
        let (title, detail) = cur.copy();
        let hint = if cur.is_finished() { "press Enter or Esc to exit" } else { "Ctrl-C to cancel" };
        terminal.draw(|f| {
            let area = f.area();
            let buf = f.buffer_mut();
            buf.set_style(area, ratatui::style::Style::new().bg(pal.ground));
            crate::entrance::render_forge(buf, area, &pal, clock, cur.progress(), title, &detail, hint);
        })?;
        if demo && done_at.is_some_and(|t| t.elapsed() >= Duration::from_secs(1)) {
            break cur;
        }
        tokio::select! {
            _ = frame_tick.tick() => {}
            ev = events.next() => {
                if let Some(Ok(Event::Key(k))) = ev {
                    if k.kind == KeyEventKind::Press && matches!(k.code, KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q' | 'c')) {
                        break cur;
                    }
                }
            }
        }
    };
    ratatui::restore();
    if let Stage::Failed(e) = res {
        anyhow::bail!("{e}");
    }
    let (title, detail) = res.copy();
    println!("{title}: {detail}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_ordering_handles_v_prefix_and_prereleases() {
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("0.1.1", "0.1.0"));
        assert!(is_newer("0.2.0", "0.2.0-rc.1"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
        assert!(!is_newer("0.2.0-rc.1", "0.2.0"));
    }

    #[test]
    fn release_json_and_asset_matching_follow_cargo_dist_conventions() {
        let json = r#"{
            "tag_name": "v0.2.0",
            "html_url": "https://github.com/ratnam1510/kiln/releases/tag/v0.2.0",
            "draft": false,
            "assets": [
                {"name": "kiln-aarch64-apple-darwin.tar.xz", "browser_download_url": "https://example.com/mac-arm.tar.xz"},
                {"name": "kiln-x86_64-unknown-linux-gnu.tar.gz", "browser_download_url": "https://example.com/linux.tar.gz"}
            ]
        }"#;
        let info = parse_release_json(json).expect("valid release");
        assert_eq!(info.version, "0.2.0");
        assert_eq!(
            pick_asset(&info.assets, "aarch64-apple-darwin").map(|a| a.name.as_str()),
            Some("kiln-aarch64-apple-darwin.tar.xz")
        );
        assert_eq!(
            pick_asset(&info.assets, "x86_64-unknown-linux-gnu").map(|a| a.name.as_str()),
            Some("kiln-x86_64-unknown-linux-gnu.tar.gz")
        );
        assert!(pick_asset(&info.assets, "x86_64-pc-windows-msvc").is_none());
    }

    #[test]
    fn a_release_is_known_from_its_tag_alone() {
        let r = release_from_tag("v0.1.11").unwrap();
        assert_eq!((r.version.as_str(), pick_asset(&r.assets, "x86_64-apple-darwin").unwrap().url.as_str()), ("0.1.11", "https://github.com/ratnam1510/kiln/releases/download/v0.1.11/kiln-x86_64-apple-darwin.tar.xz"));
        assert!(release_from_tag("latest").is_none());
        if let Some(t) = target_triple() {
            assert!(pick_asset(&r.assets, t).is_some(), "{t} has a file");
        }
    }

    #[test]
    fn a_failed_check_is_not_remembered() {
        let d = tempfile::tempdir().unwrap();
        save_cached(d.path(), 1000, &None);
        assert!(load_cached(d.path(), 1001).is_none(), "an older kiln wrote that it knew nothing");
        save_cached(d.path(), 1000, &release_from_tag("v9.9.9"));
        assert!(load_cached(d.path(), 1001).is_some());
        assert!(load_cached(d.path(), 1001 + CACHE_TTL_SECS).is_none());
    }

    #[tokio::test]
    async fn brew_is_judged_by_the_kiln_it_leaves() {
        let d = tempfile::tempdir().unwrap();
        let bin = d.path().join("kiln");
        let says = |v: &str| { std::fs::write(&bin, format!("#!/bin/sh\necho kiln {v}\n")).unwrap(); std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap(); };
        says("0.1.2");
        assert!(brew_landed(&bin, "0.1.3").await.unwrap_err().contains("0.1.2"));
        says("0.1.3");
        assert!(brew_landed(&bin, "0.1.3").await.is_ok());
        assert!(brew_landed(&d.path().join("gone"), "0.1.3").await.is_err());
        // A swap leaves one whole file and nothing beside it.
        let new = d.path().join("new");
        std::fs::write(&new, b"new").unwrap();
        replace_exe(&new, &bin).unwrap();
        assert_eq!(std::fs::read(&bin).unwrap(), b"new");
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 2);
    }

    #[test]
    fn the_reason_is_picked_out_of_the_noise() {
        use std::os::unix::process::ExitStatusExt;
        let out = |e: &str| std::process::Output { status: std::process::ExitStatus::from_raw(256), stdout: b"==> Fetching\n".to_vec(), stderr: e.as_bytes().to_vec() };
        assert_eq!(gist(&out("Warning: x\nError: kiln is pinned\nPlease do not file issues")), "kiln is pinned");
        assert_eq!(gist(&out("")), "==> Fetching");
    }

    #[test]
    fn launch_exe_restarts_the_homebrew_link_not_the_old_keg() {
        let tmp = tempfile::tempdir().unwrap();
        let keg = tmp.path().join("Cellar/kiln/0.1.2/bin");
        std::fs::create_dir_all(&keg).unwrap();
        let old = keg.join("kiln");
        std::fs::write(&old, b"old").unwrap();
        let bin = tmp.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let link = bin.join("kiln");
        std::fs::write(&link, b"new").unwrap();
        assert_eq!(launch_exe(&old), link.canonicalize().unwrap());
        let solo = tmp.path().join("kiln-standalone");
        std::fs::write(&solo, b"solo").unwrap();
        assert_eq!(launch_exe(&solo), solo.canonicalize().unwrap());
    }

    #[test]
    fn homebrew_version_check_follows_the_link_brew_retargets() {
        assert_eq!(
            homebrew_linked_bin(Path::new("/opt/homebrew/Cellar/kiln/0.1.2/bin/kiln")),
            PathBuf::from("/opt/homebrew/bin/kiln")
        );
        assert_eq!(
            homebrew_linked_bin(Path::new("/usr/local/Cellar/kiln/0.1.2/bin/kiln")),
            PathBuf::from("/usr/local/bin/kiln")
        );
        assert_eq!(
            homebrew_linked_bin(Path::new("/home/linuxbrew/.linuxbrew/Cellar/kiln/0.1.2/bin/kiln")),
            PathBuf::from("/home/linuxbrew/.linuxbrew/bin/kiln")
        );
        let link = Path::new("/opt/homebrew/bin/kiln");
        assert_eq!(homebrew_linked_bin(link), link);
    }

    #[test]
    fn install_kind_detects_homebrew_cellar_vs_standalone() {
        assert_eq!(
            detect_install_at(Path::new("/opt/homebrew/Cellar/kiln/0.1.0/bin/kiln")),
            InstallKind::Homebrew { formula: HOMEBREW_TAP }
        );
        assert!(matches!(
            detect_install_at(Path::new("/usr/local/bin/kiln")),
            InstallKind::Standalone { .. }
        ));
    }
}
