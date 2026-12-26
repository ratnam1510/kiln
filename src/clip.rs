//! Putting text on the clipboard, wherever kiln runs: through the system, through tmux, and through the
//! terminal itself (OSC 52), which many terminals ignore without saying so.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Duration;

/// Copy, and say whether the clipboard is known to have it. `false`: it was only handed to the terminal,
/// which may or may not have passed it on.
pub fn copy(text: &str) -> bool {
    let _ = std::io::stdout().write_all(sequence(text, &|k| std::env::var_os(k).is_some()).as_bytes()).and_then(|_| std::io::stdout().flush());
    if cfg!(test) {
        return true;
    }
    let mut sure = false;
    for (cmd, args, wide) in ways(&|k| std::env::var_os(k).is_some(), cfg!(target_os = "macos"), wsl()) {
        // tmux holds its own copy as well; the system's is the one that counts.
        let ok = give(cmd, args, text, wide);
        sure |= ok && cmd != "tmux";
        if ok && cmd != "tmux" {
            break;
        }
    }
    sure
}

/// What the user should read after copying `what`.
pub fn told(sure: bool, what: &str) -> String {
    if sure { format!("copied {what}") } else { format!("sent {what} to your terminal's clipboard; some terminals ignore that") }
}

fn wsl() -> bool {
    cfg!(target_os = "linux") && std::fs::read_to_string("/proc/version").is_ok_and(|v| v.to_ascii_lowercase().contains("microsoft"))
}

type Way = (&'static str, &'static [&'static str], bool);

/// The programs worth trying, best first, and whether each wants UTF-16.
fn ways(has: &dyn Fn(&str) -> bool, mac: bool, wsl: bool) -> Vec<Way> {
    let mut v: Vec<Way> = Vec::new();
    if has("TMUX") {
        v.push(("tmux", &["load-buffer", "-w", "-"], false));
    }
    // Over SSH the clipboard here is not the one in front of you.
    if has("SSH_CONNECTION") || has("SSH_TTY") {
        return v;
    }
    if mac {
        v.push(("/usr/bin/pbcopy", &[], false));
        return v;
    }
    if wsl {
        v.push(("clip.exe", &[], true));
    }
    if has("WAYLAND_DISPLAY") {
        v.push(("wl-copy", &[], false));
    }
    if has("DISPLAY") {
        v.push(("xclip", &["-selection", "clipboard"], false));
        v.push(("xsel", &["--clipboard", "--input"], false));
    }
    v
}

fn give(cmd: &str, args: &[&str], text: &str, wide: bool) -> bool {
    let bytes = if wide { [0xFEFFu16].into_iter().chain(text.encode_utf16()).flat_map(u16::to_le_bytes).collect() } else { text.as_bytes().to_vec() };
    // Without a language set, pbcopy mangles everything but plain ASCII.
    let child = Command::new(cmd).args(args).env("LC_CTYPE", "UTF-8").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = child else { return false };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let wrote = child.stdin.take().is_some_and(|mut i| i.write_all(&bytes).is_ok());
        let _ = tx.send(wrote && child.wait().is_ok_and(|s| s.success()));
    });
    rx.recv_timeout(Duration::from_millis(1200)).unwrap_or(false)
}

/// OSC 52, wrapped so that tmux and screen hand it to the terminal around them.
fn sequence(text: &str, has: &dyn Fn(&str) -> bool) -> String {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD.encode(text.as_bytes());
    let plain = format!("\x1b]52;c;{b64}\x07");
    if has("TMUX") {
        format!("\x1bPtmux;\x1b{plain}\x1b\\")
    } else if has("STY") {
        // screen drops a string longer than this, so it goes in pieces.
        plain.as_bytes().chunks(512).map(|c| format!("\x1bP{}\x1b\\", String::from_utf8_lossy(c))).collect()
    } else {
        plain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(env: &[&str], mac: bool, wsl: bool) -> Vec<&'static str> {
        ways(&|k| env.contains(&k), mac, wsl).into_iter().map(|w| w.0).collect()
    }

    #[test]
    fn every_kind_of_computer_has_a_way() {
        assert_eq!(names(&[], true, false), ["/usr/bin/pbcopy"]);
        assert_eq!(names(&["TMUX"], true, false), ["tmux", "/usr/bin/pbcopy"]);
        assert_eq!(names(&["SSH_CONNECTION", "TMUX"], true, false), ["tmux"], "the far computer's clipboard is no use");
        assert_eq!(names(&["WAYLAND_DISPLAY", "DISPLAY"], false, false), ["wl-copy", "xclip", "xsel"]);
        assert_eq!(names(&["DISPLAY"], false, true), ["clip.exe", "xclip", "xsel"]);
        assert!(names(&[], false, false).is_empty());
    }

    #[test]
    fn the_terminal_is_told_through_whatever_is_around_it() {
        let s = |env: &'static [&'static str], t: &str| sequence(t, &|k| env.contains(&k));
        assert_eq!(s(&[], "hi"), "\x1b]52;c;aGk=\x07");
        assert_eq!(s(&["TMUX"], "hi"), "\x1bPtmux;\x1b\x1b]52;c;aGk=\x07\x1b\\");
        assert_eq!(s(&["STY"], &"x".repeat(900)).matches("\x1bP").count(), 3);
    }

    #[test]
    fn a_program_that_fails_or_is_missing_does_not_count() {
        assert!(give("cat", &[], "x", false));
        assert!(!give("false", &[], "x", false));
        assert!(!give("no-such-program-here", &[], "x", false));
        let t = std::time::Instant::now();
        assert!(!give("sleep", &["5"], "x", false));
        assert!(t.elapsed() < Duration::from_secs(3), "a stuck one does not hold kiln up");
    }
}
