//! One persistent Python kernel per room (the `python` tool). kiln owns it, not the agent,
//! so variables survive the agent being put to sleep, resumed or switched to another model.

use serde_json::{json, Value};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot, watch};

const SCRIPT: &str = include_str!("kernel.py");

pub type Reply = oneshot::Sender<Value>;

#[cfg(unix)]
unsafe extern "C" {
    #[link_name = "kill"]
    fn libc_kill(pid: i32, sig: i32) -> i32;
}

/// A running kernel: cells go in one at a time; dropping it ends the kernel (its own
/// background commands are killed as it exits).
pub struct Kernel {
    tx: mpsc::UnboundedSender<(String, Reply)>,
    pid: Option<u32>,
    close_tx: Option<oneshot::Sender<()>>,
    done_rx: watch::Receiver<bool>,
}

pub fn available() -> bool {
    crate::provider::which("python3")
}

impl Kernel {
    pub fn start(cwd: &std::path::Path) -> Option<Kernel> {
        let mut cmd = tokio::process::Command::new("python3");
        cmd.arg("-u")
            .arg("-c")
            .arg(SCRIPT)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        #[cfg(unix)]
        cmd.process_group(0);
        let mut child = cmd.spawn().ok()?;
        let pid = child.id();
        #[cfg(unix)]
        let pgid = pid.and_then(|p| i32::try_from(p).ok()).filter(|&p| p > 0);
        let mut stdin = child.stdin.take()?;
        let mut lines = BufReader::new(child.stdout.take()?).lines();
        let (tx, mut rx) = mpsc::unbounded_channel::<(String, Reply)>();
        let (close_tx, mut close_rx) = oneshot::channel::<()>();
        let (done_tx, done_rx) = watch::channel(false);
        tokio::spawn(async move {
            let mut n = 0u64;
            let mut closing_busy = false;
            loop {
                let next = tokio::select! {
                    _ = &mut close_rx => break,
                    item = rx.recv() => match item {
                        Some(v) => v,
                        None => break,
                    },
                };
                let (code, reply) = next;
                n += 1;
                let mut line = json!({"id": n, "code": code}).to_string();
                line.push('\n');
                if stdin.write_all(line.as_bytes()).await.is_err() {
                    let _ = reply.send(json!({"error": "the python kernel has exited"}));
                    break;
                }
                let got = loop {
                    tokio::select! {
                        _ = &mut close_rx => {
                            closing_busy = true;
                            break None;
                        }
                        res = lines.next_line() => match res {
                            Ok(Some(l)) => match serde_json::from_str::<Value>(&l) {
                                Ok(v) if v["id"] == n => break Some(v),
                                _ => continue,
                            },
                            _ => break None,
                        },
                    }
                };
                if closing_busy {
                    let _ = reply.send(json!({"error": "the python kernel was closed"}));
                    break;
                }
                let Some(v) = got else {
                    let _ = reply.send(json!({"error": "the python kernel exited (variables are gone; the next cell starts a fresh one)"}));
                    break;
                };
                let out = v["out"].as_str().unwrap_or("").to_string();
                let text = if v["error"] == true { format!("Error:\n{out}") } else { out };
                let _ = reply.send(json!({"text": text}));
            }
            // Closing stdin lets the kernel kill its background commands and exit.
            drop(stdin);
            if closing_busy {
                if let Some(pid) = pid {
                    let _ = std::process::Command::new("kill").args(["-INT", &pid.to_string()]).status();
                }
            }
            let grace = if closing_busy {
                std::time::Duration::from_millis(300)
            } else {
                std::time::Duration::from_millis(500)
            };
            if tokio::time::timeout(grace, child.wait()).await.is_err() {
                #[cfg(unix)]
                if let Some(pgid) = pgid {
                    unsafe { libc_kill(-pgid, 9) };
                }
                let _ = child.kill().await;
                let _ = child.wait().await;
            } else {
                #[cfg(unix)]
                if let Some(pgid) = pgid {
                    unsafe { libc_kill(-pgid, 9) };
                }
            }
            let _ = done_tx.send(true);
        });
        Some(Kernel { tx, pid, close_tx: Some(close_tx), done_rx })
    }

    /// Run one cell; the answer goes to `reply`. Fails if the kernel has gone.
    pub fn run(&self, code: String, reply: Reply) -> Result<(), Reply> {
        self.tx.send((code, reply)).map_err(|e| e.0 .1)
    }

    pub fn alive(&self) -> bool {
        !self.tx.is_closed() && !*self.done_rx.borrow()
    }

    pub fn exit_waiter(&self) -> watch::Receiver<bool> {
        self.done_rx.clone()
    }

    /// Stop the cell that's running (Ctrl-C in the kernel); variables stay.
    pub fn interrupt(&self) {
        if let Some(pid) = self.pid {
            let _ = std::process::Command::new("kill").args(["-INT", &pid.to_string()]).status();
        }
    }
}

impl Drop for Kernel {
    fn drop(&mut self) {
        if let Some(tx) = self.close_tx.take() {
            let _ = tx.send(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn dropping_busy_kernel_terminates_process_and_resolves_exit_waiter() {
        if !available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let k = Kernel::start(dir.path()).expect("python3 kernel");
        let pid = k.pid.expect("kernel pid") as i32;
        let mut waiter = k.exit_waiter();

        // Start a background child via kernel.py's `bash()` and block the cell with sleep.
        let (rtx, rrx) = oneshot::channel();
        let pid_file = dir.path().join("bg.pid");
        let code = format!(
            "import time\nh = bash('sleep 30', cwd={:?})\nwith open({:?}, 'w') as f: f.write(str(h.pid))\ntime.sleep(30)\n",
            dir.path().to_string_lossy(),
            pid_file.to_string_lossy(),
        );
        k.run(code, rtx).unwrap();

        // Wait until the cell has actually started the background command.
        let bg_pid: i32 = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                if let Ok(s) = std::fs::read_to_string(&pid_file) {
                    if let Ok(p) = s.trim().parse::<i32>() {
                        return p;
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("background command did not start");

        drop(k);

        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            while !*waiter.borrow_and_update() {
                waiter.changed().await.unwrap();
            }
        })
        .await
        .expect("kernel did not exit promptly after drop");

        let reply = tokio::time::timeout(std::time::Duration::from_secs(1), rrx)
            .await
            .expect("cell reply not settled")
            .unwrap();
        assert!(reply.get("error").is_some(), "{reply}");

        #[cfg(unix)]
        {
            assert_ne!(unsafe { libc_kill(pid, 0) }, 0, "kernel process still alive");
            for _ in 0..20 {
                if unsafe { libc_kill(bg_pid, 0) } != 0 {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            assert_ne!(unsafe { libc_kill(bg_pid, 0) }, 0, "kernel background process still alive");
        }
    }
}
