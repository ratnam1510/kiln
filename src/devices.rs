//! Local-first paired devices (Phase 1): connect two kiln machines directly over
//! LAN, Tailscale, or SSH with zero cloud account, relay, or subscription.
//!
//! Each machine keeps a stable device id, friendly name, and revocable bearer tokens
//! in `data_dir/devices.json` (mode 0600 on Unix). Hosting exposes a minimal JSON
//! API (`GET /api/info`, `POST /api/pair`, `GET /api/state`, `GET /api/thread/{id}`,
//! `GET /api/diff/{id}`, `POST /api/action`) guarded by constant-time token checks.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

pub const DEFAULT_PORT: u16 = 4789;
const PAIR_TTL_SECS: u64 = 600;
const MAX_BODY: usize = 512 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LocalDevice {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Peer {
    pub id: String,
    pub name: String,
    /// Base HTTP URL (`http://100.x.y.z:4789` or `http://127.0.0.1:4789`).
    pub url: String,
    /// Bearer token issued during pairing (revoked via `/device remove`).
    pub token: String,
    /// Optional SSH host (e.g. `user@mac-mini`) used to auto-forward the port.
    #[serde(default)]
    pub ssh_host: Option<String>,
    /// Remote port on the SSH host when `ssh_host` is set.
    #[serde(default)]
    pub ssh_port: Option<u16>,
    #[serde(default)]
    pub added_at: u64,
    #[serde(default)]
    pub last_seen: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeviceStore {
    pub local: LocalDevice,
    #[serde(default)]
    pub peers: Vec<Peer>,
    /// Tokens issued to clients that paired with *this* host (id, name, token_sha256_hex).
    #[serde(default)]
    pub clients: Vec<ClientToken>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClientToken {
    pub id: String,
    pub name: String,
    pub token_hash: String,
    #[serde(default)]
    pub added_at: u64,
}

impl Default for DeviceStore {
    fn default() -> Self {
        Self {
            local: LocalDevice {
                id: random_hex(12),
                name: default_device_name(),
            },
            peers: Vec::new(),
            clients: Vec::new(),
        }
    }
}

impl DeviceStore {
    pub fn path() -> PathBuf {
        if cfg!(test) {
            return std::env::temp_dir().join(format!("kiln-devices-test-{}.json", std::process::id()));
        }
        crate::store::data_dir().join("devices.json")
    }

    pub fn load() -> Self {
        let p = Self::path();
        if let Ok(raw) = std::fs::read_to_string(&p) {
            if let Ok(mut st) = serde_json::from_str::<DeviceStore>(&raw) {
                if st.local.id.is_empty() {
                    st.local.id = random_hex(12);
                }
                if st.local.name.trim().is_empty() {
                    st.local.name = default_device_name();
                }
                return st;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), String> {
        let p = Self::path();
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let body = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        let tmp = p.with_extension(format!("tmp-{}", std::process::id()));
        std::fs::write(&tmp, &body).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        std::fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn upsert_peer(&mut self, peer: Peer) {
        if let Some(existing) = self.peers.iter_mut().find(|p| p.id == peer.id) {
            *existing = peer;
        } else {
            self.peers.push(peer);
        }
    }

    pub fn remove_peer(&mut self, needle: &str) -> Option<Peer> {
        let low = needle.trim().to_ascii_lowercase();
        let idx = self
            .peers
            .iter()
            .position(|p| p.id.eq_ignore_ascii_case(&low) || p.name.to_ascii_lowercase() == low)?;
        let removed = self.peers.remove(idx);
        self.clients.retain(|c| c.id != removed.id);
        Some(removed)
    }

    pub fn issue_client(&mut self, id: String, name: String) -> String {
        let token = random_hex(32);
        let token_hash = hash_token(&token);
        let added_at = now_secs();
        if let Some(c) = self.clients.iter_mut().find(|c| c.id == id) {
            c.name = name;
            c.token_hash = token_hash;
            c.added_at = added_at;
        } else {
            self.clients.push(ClientToken { id, name, token_hash, added_at });
        }
        token
    }

    pub fn verify_token(&self, token: &str) -> bool {
        if token.is_empty() {
            return false;
        }
        let got = hash_token(token);
        let mut ok = false;
        for c in &self.clients {
            if ct_eq(c.token_hash.as_bytes(), got.as_bytes()) {
                ok = true;
            }
        }
        ok
    }
}

#[derive(Clone, Debug)]
pub enum DeviceReq {
    State,
    Thread(u64),
    Diff(u64),
    Action(Value),
}

#[derive(Clone, Debug)]
pub enum DeviceEvent {
    Online(String, bool, Option<String>),
    Paired(Peer),
    HostPaired(ClientToken),
    State { peer_id: String, snap: Value },
    Thread { peer_id: String, thread_id: u64, detail: Value },
    ActionResult { peer_id: String, res: Result<Value, String> },
    Error { peer_id: String, msg: String },
}

#[derive(Clone, Debug)]
pub struct PairCode {
    pub code: String,
    pub expires_at: u64,
}

/// Active local device host serving kiln's JSON peer API.
pub struct HostHandle {
    pub addr: SocketAddr,
    pub lan: bool,
    stop: Arc<AtomicBool>,
    pair_code: Arc<Mutex<Option<PairCode>>>,
    store: Arc<Mutex<DeviceStore>>,
    pub local: LocalDevice,
}

impl HostHandle {
    pub fn start(
        lan: bool,
        port: u16,
        store: DeviceStore,
        out: UnboundedSender<crate::event::Msg>,
    ) -> Result<Self, String> {
        let bind_ip = if lan { "0.0.0.0" } else { "127.0.0.1" };
        let listener = TcpListener::bind(format!("{bind_ip}:{port}"))
            .map_err(|e| format!("could not bind device host on {bind_ip}:{port}: {e}"))?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).ok();

        let stop = Arc::new(AtomicBool::new(false));
        let pair_code = Arc::new(Mutex::new(Some(new_pair_code())));
        let local = store.local.clone();
        let store_arc = Arc::new(Mutex::new(store));

        let stop_t = Arc::clone(&stop);
        let pair_t = Arc::clone(&pair_code);
        let store_t = Arc::clone(&store_arc);
        let local_t = local.clone();
        std::thread::Builder::new()
            .name("kiln-device-host".into())
            .spawn(move || {
                while !stop_t.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let pair_c = Arc::clone(&pair_t);
                            let store_c = Arc::clone(&store_t);
                            let out_c = out.clone();
                            let local_c = local_t.clone();
                            std::thread::spawn(move || {
                                handle_conn(stream, &local_c, &pair_c, &store_c, &out_c);
                            });
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(40));
                        }
                        Err(_) => {
                            std::thread::sleep(Duration::from_millis(80));
                        }
                    }
                }
            })
            .map_err(|e| e.to_string())?;

        Ok(Self { addr, lan, stop, pair_code, store: store_arc, local })
    }

    pub fn mint_pair_code(&self) -> PairCode {
        let pc = new_pair_code();
        *self.pair_code.lock().unwrap_or_else(|e| e.into_inner()) = Some(pc.clone());
        pc
    }

    pub fn current_pair_code(&self) -> Option<String> {
        let g = self.pair_code.lock().unwrap_or_else(|e| e.into_inner());
        g.as_ref().filter(|p| p.expires_at > now_secs()).map(|p| p.code.clone())
    }

    pub fn sync_clients(&self, clients: Vec<ClientToken>) {
        if let Ok(mut st) = self.store.lock() {
            st.clients = clients;
        }
    }

    pub fn url(&self) -> String {
        if self.lan {
            let host = local_lan_ip().unwrap_or_else(|| "127.0.0.1".into());
            format!("http://{host}:{}", self.addr.port())
        } else {
            format!("http://127.0.0.1:{}", self.addr.port())
        }
    }
}

impl Drop for HostHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Optional SSH local port-forward tunnel for `ssh://user@host` peers.
pub struct SshTunnel {
    child: Child,
    pub local_url: String,
}

impl SshTunnel {
    pub fn open(ssh_host: &str, remote_port: u16) -> Result<Self, String> {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        let local_port = listener.local_addr().map_err(|e| e.to_string())?.port();
        drop(listener);
        let fwd = format!("127.0.0.1:{local_port}:127.0.0.1:{remote_port}");
        let child = Command::new("ssh")
            .args(["-N", "-o", "ExitOnForwardFailure=yes", "-o", "BatchMode=yes", "-L", &fwd, ssh_host])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("ssh tunnel failed: {e}"))?;
        let addr = SocketAddr::from(([127, 0, 0, 1], local_port));
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            if TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_ok() {
                return Ok(Self { child, local_url: format!("http://127.0.0.1:{local_port}") });
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let mut c = child;
        let _ = c.kill();
        let _ = c.wait();
        Err(format!("SSH tunnel to {ssh_host} did not open port {remote_port}"))
    }
}

impl Drop for SshTunnel {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Pair with a remote kiln host using its one-time pairing code and URL (or `ssh://host`).
pub fn pair_with(code: &str, raw_target: &str, local: &LocalDevice) -> Result<Peer, String> {
    let (base_url, ssh_host, ssh_port) = parse_target(raw_target)?;
    let _tunnel = match (&ssh_host, ssh_port) {
        (Some(host), Some(port)) => Some(SshTunnel::open(host, port)?),
        _ => None,
    };
    let active_url = _tunnel.as_ref().map(|t| t.local_url.clone()).unwrap_or_else(|| base_url.clone());
    let body = json!({
        "code": code.trim().to_ascii_uppercase(),
        "client_id": local.id,
        "client_name": local.name,
    });
    let resp = http_json(&active_url, "POST", "/api/pair", None, Some(&body))?;
    if let Some(err) = resp["error"].as_str() {
        return Err(err.to_string());
    }
    let id = resp["device_id"].as_str().ok_or("peer did not return device_id")?.to_string();
    let name = resp["device_name"].as_str().unwrap_or("Peer").to_string();
    let token = resp["token"].as_str().ok_or("peer did not return token")?.to_string();
    Ok(Peer {
        id,
        name,
        url: base_url,
        token,
        ssh_host,
        ssh_port,
        added_at: now_secs(),
        last_seen: Some(now_secs()),
    })
}

pub fn ping(url: &str, token: &str) -> Result<String, String> {
    let v = http_json(url, "GET", "/api/info", Some(token), None)?;
    if let Some(err) = v["error"].as_str() {
        return Err(err.to_string());
    }
    Ok(v["device_name"].as_str().unwrap_or("Peer").to_string())
}

pub fn fetch_state(url: &str, token: &str) -> Result<Value, String> {
    let v = http_json(url, "GET", "/api/state", Some(token), None)?;
    if let Some(err) = v["error"].as_str() {
        return Err(err.to_string());
    }
    Ok(v)
}

pub fn fetch_thread(url: &str, token: &str, id: u64) -> Result<Value, String> {
    let v = http_json(url, "GET", &format!("/api/thread/{id}"), Some(token), None)?;
    if let Some(err) = v["error"].as_str() {
        return Err(err.to_string());
    }
    Ok(v)
}

#[allow(dead_code)]
pub fn fetch_diff(url: &str, token: &str, id: u64) -> Result<Value, String> {
    let v = http_json(url, "GET", &format!("/api/diff/{id}"), Some(token), None)?;
    if let Some(err) = v["error"].as_str() {
        return Err(err.to_string());
    }
    Ok(v)
}

pub fn send_action(url: &str, token: &str, payload: &Value) -> Result<Value, String> {
    let v = http_json(url, "POST", "/api/action", Some(token), Some(payload))?;
    if let Some(err) = v["error"].as_str() {
        return Err(err.to_string());
    }
    Ok(v)
}

pub fn parse_target(raw: &str) -> Result<(String, Option<String>, Option<u16>), String> {
    let s = raw.trim().trim_end_matches('/');
    if s.is_empty() {
        return Err("enter a peer URL (e.g. http://100.x.y.z:4789 or ssh://mac-mini)".into());
    }
    if let Some(rest) = s.strip_prefix("ssh://") {
        let (host, port_str) = rest.split_once(':').unwrap_or((rest, ""));
        let host = host.trim();
        if host.is_empty() {
            return Err("invalid ssh:// host".into());
        }
        let port = if port_str.is_empty() {
            DEFAULT_PORT
        } else {
            port_str.parse::<u16>().map_err(|_| "invalid SSH remote port")?
        };
        return Ok((format!("http://127.0.0.1:{port}"), Some(host.to_string()), Some(port)));
    }
    if s.starts_with("http://") {
        return Ok((s.to_string(), None, None));
    }
    if s.starts_with("https://") {
        return Err("Phase 1 uses direct http:// over LAN, Tailscale, or ssh:// (no TLS cert needed)".into());
    }
    if s.contains(':') {
        Ok((format!("http://{s}"), None, None))
    } else {
        Ok((format!("http://{s}:{DEFAULT_PORT}"), None, None))
    }
}

fn handle_conn(
    mut stream: TcpStream,
    local: &LocalDevice,
    pair_code: &Arc<Mutex<Option<PairCode>>>,
    store: &Arc<Mutex<DeviceStore>>,
    out: &UnboundedSender<crate::event::Msg>,
) {
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(5))).ok();
    let Ok((method, path, auth, body)) = read_http_req(&mut stream) else { return };
    let path_clean = path.split('?').next().unwrap_or(&path);

    // Unauthenticated health info & single-use pairing handshake.
    if method == "GET" && path_clean == "/api/info" {
        let authed = auth.as_deref().is_some_and(|t| store.lock().is_ok_and(|s| s.verify_token(t)));
        let info = json!({
            "device_id": local.id,
            "device_name": local.name,
            "version": env!("CARGO_PKG_VERSION"),
            "authenticated": authed,
        });
        write_http_json(&mut stream, 200, &info);
        return;
    }

    if method == "POST" && path_clean == "/api/pair" {
        let Ok(req) = serde_json::from_slice::<Value>(&body) else {
            write_http_json(&mut stream, 400, &json!({"error": "invalid json"}));
            return;
        };
        let got_code = req["code"].as_str().unwrap_or("").trim().to_ascii_uppercase();
        let client_id = req["client_id"].as_str().unwrap_or("").trim();
        let client_name = req["client_name"].as_str().unwrap_or("Peer").trim();
        if client_id.is_empty() {
            write_http_json(&mut stream, 400, &json!({"error": "missing client_id"}));
            return;
        }
        let valid = {
            let mut g = pair_code.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(pc) = g.as_ref()
                && pc.expires_at > now_secs()
                && ct_eq(pc.code.as_bytes(), got_code.as_bytes())
            {
                *g = None; // single-use
                true
            } else {
                false
            }
        };
        if !valid {
            write_http_json(&mut stream, 403, &json!({"error": "invalid or expired pairing code"}));
            return;
        }
        let token = {
            let mut st = store.lock().unwrap_or_else(|e| e.into_inner());
            let tok = st.issue_client(client_id.to_string(), client_name.to_string());
            let _ = st.save();
            let rec = ClientToken {
                id: client_id.to_string(),
                name: client_name.to_string(),
                token_hash: hash_token(&tok),
                added_at: now_secs(),
            };
            let _ = out.send(crate::event::Msg::DeviceEvent(DeviceEvent::HostPaired(rec)));
            tok
        };
        write_http_json(
            &mut stream,
            200,
            &json!({
                "device_id": local.id,
                "device_name": local.name,
                "token": token,
            }),
        );
        return;
    }

    // All remaining routes require a valid bearer token.
    let authorized = auth
        .as_deref()
        .is_some_and(|t| store.lock().is_ok_and(|s| s.verify_token(t)));
    if !authorized {
        write_http_json(&mut stream, 401, &json!({"error": "unauthorized"}));
        return;
    }

    let req = if method == "GET" && path_clean == "/api/state" {
        DeviceReq::State
    } else if method == "GET" && let Some(id_s) = path_clean.strip_prefix("/api/thread/") {
        let Ok(id) = id_s.parse::<u64>() else {
            write_http_json(&mut stream, 400, &json!({"error": "invalid thread id"}));
            return;
        };
        DeviceReq::Thread(id)
    } else if method == "GET" && let Some(id_s) = path_clean.strip_prefix("/api/diff/") {
        let Ok(id) = id_s.parse::<u64>() else {
            write_http_json(&mut stream, 400, &json!({"error": "invalid thread id"}));
            return;
        };
        DeviceReq::Diff(id)
    } else if method == "POST" && path_clean == "/api/action" {
        let Ok(payload) = serde_json::from_slice::<Value>(&body) else {
            write_http_json(&mut stream, 400, &json!({"error": "invalid json"}));
            return;
        };
        DeviceReq::Action(payload)
    } else {
        write_http_json(&mut stream, 404, &json!({"error": "not found"}));
        return;
    };

    let (tx, rx) = oneshot::channel();
    if out.send(crate::event::Msg::DeviceReq(req, tx)).is_err() {
        write_http_json(&mut stream, 503, &json!({"error": "host shutting down"}));
        return;
    }
    match rx.blocking_recv() {
        Ok(val) => write_http_json(&mut stream, 200, &val),
        Err(_) => write_http_json(&mut stream, 503, &json!({"error": "host dropped request"})),
    }
}

fn read_http_req(stream: &mut TcpStream) -> Result<(String, String, Option<String>, Vec<u8>), String> {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let sep = loop {
        let n = stream.read(&mut tmp).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("eof".into());
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if buf.len() > 64 * 1024 {
            return Err("headers too large".into());
        }
    };
    let head = String::from_utf8_lossy(&buf[..sep]).to_string();
    let mut lines = head.lines();
    let req_line = lines.next().ok_or("empty request")?;
    let mut parts = req_line.split_whitespace();
    let method = parts.next().ok_or("no method")?.to_string();
    let path = parts.next().ok_or("no path")?.to_string();
    let mut content_len = 0usize;
    let mut auth = None;
    for l in lines {
        if let Some((k, v)) = l.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let vt = v.trim();
            if kl == "content-length" {
                content_len = vt.parse().unwrap_or(0).min(MAX_BODY);
            } else if kl == "authorization" {
                auth = vt.strip_prefix("Bearer ").or_else(|| vt.strip_prefix("bearer ")).map(str::to_string);
            }
        }
    }
    let mut body = buf[sep + 4..].to_vec();
    while body.len() < content_len {
        let n = stream.read(&mut tmp).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    body.truncate(content_len);
    Ok((method, path, auth, body))
}

fn write_http_json(stream: &mut TcpStream, status: u16, val: &Value) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Service Unavailable",
    };
    let body = serde_json::to_vec(val).unwrap_or_else(|_| b"{}".to_vec());
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&body);
    let _ = stream.flush();
}

fn http_json(
    base_url: &str,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<&Value>,
) -> Result<Value, String> {
    let stripped = base_url.strip_prefix("http://").ok_or("only http:// peer URLs are supported")?;
    let hostport = stripped.split('/').next().unwrap_or(stripped);
    let (host, port_s) = hostport.split_once(':').unwrap_or((hostport, "4789"));
    let port: u16 = port_s.parse().map_err(|_| "invalid peer port")?;
    let addr = format!("{host}:{port}");
    let mut sock = std::net::ToSocketAddrs::to_socket_addrs(&addr)
        .map_err(|e| format!("resolve {addr}: {e}"))?
        .next()
        .ok_or_else(|| format!("could not resolve {addr}"))?;
    let _ = &mut sock;
    let mut stream = TcpStream::connect_timeout(&sock, Duration::from_secs(3))
        .map_err(|e| format!("connect {addr}: {e}"))?;
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(5))).ok();

    let payload = body.map(|b| serde_json::to_vec(b).unwrap_or_default()).unwrap_or_default();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {hostport}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
        payload.len()
    );
    if let Some(t) = token {
        req.push_str(&format!("Authorization: Bearer {t}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    if !payload.is_empty() {
        stream.write_all(&payload).map_err(|e| e.to_string())?;
    }
    stream.flush().map_err(|e| e.to_string())?;

    let mut resp = Vec::new();
    stream.read_to_end(&mut resp).map_err(|e| e.to_string())?;
    let sep = resp.windows(4).position(|w| w == b"\r\n\r\n").ok_or("malformed HTTP response")?;
    let raw_body = &resp[sep + 4..];
    serde_json::from_slice(raw_body).map_err(|e| format!("invalid peer JSON: {e}"))
}

fn hash_token(token: &str) -> String {
    let mut h = Sha256::new();
    h.update(token.as_bytes());
    let out = h.finalize();
    out.iter().map(|b| format!("{b:02x}")).collect()
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn random_hex(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let _ = f.read_exact(&mut b);
    } else {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(1);
        for (i, slot) in b.iter_mut().enumerate() {
            *slot = ((nanos >> ((i % 16) * 4)) as u8) ^ (i as u8).wrapping_mul(37);
        }
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn new_pair_code() -> PairCode {
    let h = random_hex(4).to_ascii_uppercase();
    PairCode {
        code: format!("{}-{}", &h[..4], &h[4..8]),
        expires_at: now_secs() + PAIR_TTL_SECS,
    }
}

pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn default_device_name() -> String {
    if let Ok(n) = std::env::var("COMPUTERNAME")
        && !n.trim().is_empty()
    {
        return n.trim().to_string();
    }
    if let Ok(out) = Command::new("hostname").arg("-s").stdin(Stdio::null()).output()
        && out.status.success()
    {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !s.is_empty() {
            return s;
        }
    }
    "This machine".into()
}

fn local_lan_ip() -> Option<String> {
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("1.1.1.1:80").ok()?;
    Some(sock.local_addr().ok()?.ip().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_targets_and_checks_tokens_constant_time() {
        assert_eq!(parse_target("ssh://mac-mini").unwrap(), ("http://127.0.0.1:4789".into(), Some("mac-mini".into()), Some(4789)));
        assert_eq!(parse_target("100.64.0.12").unwrap().0, "http://100.64.0.12:4789");
        assert_eq!(parse_target("http://127.0.0.1:5000/").unwrap().0, "http://127.0.0.1:5000");
        assert!(parse_target("").is_err());
        assert!(parse_target("https://example.com").is_err());

        let mut st = DeviceStore::default();
        let tok = st.issue_client("c1".into(), "MacBook".into());
        assert!(st.verify_token(&tok));
        assert!(!st.verify_token("wrong"));
        assert!(!st.verify_token(""));
    }

    #[test]
    fn host_pairs_authenticates_and_serves_state_and_actions() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut host_store = DeviceStore::default();
        host_store.local = LocalDevice { id: "host-1".into(), name: "Mac Mini".into() };
        let host = HostHandle::start(false, 0, host_store, tx).unwrap();
        let url = host.url();
        let code = host.current_pair_code().unwrap();

        let client_dev = LocalDevice { id: "cli-1".into(), name: "MacBook Air".into() };
        // Wrong pairing code is rejected.
        assert!(pair_with("BAD0-CODE", &url, &client_dev).is_err());
        // Real pairing code succeeds once.
        let peer = pair_with(&code, &url, &client_dev).unwrap();
        assert_eq!(peer.id, "host-1");
        assert_eq!(peer.name, "Mac Mini");
        // Re-using the same single-use pairing code fails.
        assert!(pair_with(&code, &url, &client_dev).is_err());

        // Drain HostPaired event from channel.
        let ev = rx.try_recv().unwrap();
        assert!(matches!(ev, crate::event::Msg::DeviceEvent(DeviceEvent::HostPaired(_))));

        // Unauthorized request fails.
        assert!(fetch_state(&url, "forged").is_err());

        // Serve a real /api/state and /api/action round-trip.
        let srv = std::thread::spawn(move || {
            for _ in 0..2 {
                if let Some(crate::event::Msg::DeviceReq(req, reply)) = rx.blocking_recv() {
                    match req {
                        DeviceReq::State => {
                            let _ = reply.send(json!({"threads": [{"id": 7, "title": "Remote room"}]}));
                        }
                        DeviceReq::Action(a) => {
                            let _ = reply.send(json!({"ok": true, "echo": a["text"]}));
                        }
                        _ => {}
                    }
                }
            }
        });

        let st = fetch_state(&url, &peer.token).unwrap();
        assert_eq!(st["threads"][0]["title"], "Remote room");
        let act = send_action(&url, &peer.token, &json!({"op": "send", "thread_id": 7, "text": "hi"})).unwrap();
        assert_eq!(act["echo"], "hi");
        drop(host);
        let _ = srv.join();
    }
}
