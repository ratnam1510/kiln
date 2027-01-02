//! The website's server. A paired browser gets kiln's rooms over plain HTTP: files, a sync call
//! that waits for news, and actions. Reached on this computer, on the local network, or from
//! anywhere through kiln.jpdz.app (`relay.rs`), which carries the same requests sealed.
//!
//! Live updates use long polling, so one way of asking works over every road.
//!
//! A browser signs in once with a single-use link (the QR code), and keeps an HttpOnly cookie.
//! kiln stores only the cookie's hash, in `data_dir/remote.json`.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot, watch, Semaphore};

use crate::event::{Msg, ThreadId};

pub const DEFAULT_PORT: u16 = 4790;
const PAIR_TTL: Duration = Duration::from_secs(600);
const SESSION_SECS: u64 = 30 * 24 * 3600;
const COOKIE: &str = "kiln_session";
const MAX_BODY: usize = 256 * 1024;
pub const MAX_UPLOAD: usize = 10 * 1024 * 1024;
const MAX_ATTACHMENT: usize = 25 * 1024 * 1024;
const MAX_CONNS: usize = 256;
/// How long a sync call waits for news: under most proxies' 30 s.
const WAIT: Duration = Duration::from_secs(25);
/// Streaming text is sent in steps this far apart, so a fast agent does not mean a flood.
const STEP: Duration = Duration::from_millis(45);
const MAX_DIFF: usize = 512 * 1024;
const SLOW: &str = "Too many tries. Wait a minute, then open the link again.";
const USED: &str = "This link was already used or has expired. Run /remote in kiln for a new one.";

#[derive(Clone, Copy, Debug)]
pub struct Opts {
    pub readonly: bool,
    pub lan: bool,
    /// Also reachable through kiln.jpdz.app.
    pub anywhere: bool,
    pub port: u16,
}

impl Default for Opts {
    fn default() -> Self {
        Self { readonly: false, lan: false, anywhere: true, port: DEFAULT_PORT }
    }
}

/// What the browser already has, so only the difference is sent.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Have {
    /// Fingerprint of the room list it shows.
    pub state: u32,
    pub room: Option<ThreadId>,
    /// Fingerprint of the open room's header, approvals and queue.
    pub meta: u32,
    /// Index of the first block it holds, and a fingerprint per block from there.
    pub from: usize,
    pub sigs: Vec<u32>,
    /// UTF-16 length of the last block's text, when more may be appended to it.
    pub tail: usize,
    /// Fingerprint of each room's line in the list. A page that draws no traces does not ask.
    pub briefs: Option<HashMap<ThreadId, u32>>,
    /// First piece of the open room's trace it holds, and a fingerprint per piece.
    pub trace: Option<(usize, Vec<u32>)>,
}

#[derive(Clone, Debug)]
pub enum Req {
    Sync(Have),
    /// Blocks before `from`, for scrolling back.
    Earlier(ThreadId, usize),
    /// Folder and baseline to diff; git itself runs off the UI thread.
    Diff(ThreadId, bool),
    /// Path of the image in block `n`.
    Image(ThreadId, usize),
    Action(Value),
    /// What a panel shows, and whether this browser may only look.
    Page(Value, bool),
}

#[derive(Clone, Debug)]
pub enum Event {
    /// The line to kiln.jpdz.app came up, or went down and why.
    Line(bool, String),
    Note(String),
    Paired(String),
    Clients,
    /// The lid guard changed its mind.
    Lid,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Client {
    pub id: String,
    /// Of the cookie, for a browser that talks to this computer directly.
    #[serde(default)]
    hash: String,
    /// The shared key of a browser that comes through the relay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key: Option<String>,
    /// Names of its latest messages, so each is delivered once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    mail: Vec<String>,
    pub name: String,
    pub created: u64,
    pub seen: u64,
}

struct Auth {
    pair: Option<(String, Instant)>,
    clients: Vec<Client>,
    /// Failed pairings per address and overall, in the last minute.
    failures: HashMap<String, Vec<Instant>>,
    all_failures: Vec<Instant>,
    /// Open sync calls per client, so kiln can say who is connected.
    live: HashMap<String, Instant>,
    /// Your own https address for this port, if you gave one.
    public_url: Option<String>,
    local_url: String,
    /// kiln.jpdz.app and this computer's place on it.
    relay: Option<(String, crate::relay::Address)>,
    line: Option<bool>,
    note: Option<String>,
    readonly: bool,
    /// What the latest named requests came to, for a browser whose answer got lost. `None`: still at it.
    answers: std::collections::VecDeque<(String, Option<Value>)>,
}

pub struct Handle {
    auth: Arc<Mutex<Auth>>,
    news: watch::Sender<u64>,
    tasks: Vec<tokio::task::AbortHandle>,
    #[cfg(test)]
    local_url: String,
    pub readonly: bool,
}

fn now() -> u64 {
    crate::devices::now_secs()
}

fn store_path() -> PathBuf {
    if cfg!(test) {
        return std::env::temp_dir().join(format!("kiln-remote-test-{}.json", std::process::id()));
    }
    crate::store::data_dir().join("remote.json")
}

fn load_clients() -> Vec<Client> {
    let list: Vec<Client> = std::fs::read(store_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let oldest = now().saturating_sub(SESSION_SECS);
    list.into_iter().filter(|c| c.seen > oldest).collect()
}

fn save_clients(clients: &[Client]) {
    let _ = serde_json::to_vec_pretty(clients).map_err(std::io::Error::other).and_then(|b| write_private(&store_path(), &b));
}

/// Replace a file only you can read, whole or not at all.
pub fn write_private(path: &std::path::Path, body: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut f = o.open(&tmp)?;
    f.write_all(body)?;
    f.sync_all()?;
    std::fs::rename(&tmp, path)
}

fn hash(token: &str) -> String {
    Sha256::digest(token.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// 256 random bits. There is no fallback: without real randomness kiln must not hand out keys.
fn secret() -> std::io::Result<String> {
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(crate::relay::random::<32>()?))
}

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

/// FNV-1a over UTF-16, so the browser can check a text it assembled from pieces.
pub fn fingerprint(s: &str) -> u32 {
    s.encode_utf16().fold(0x811c_9dc5u32, |h, u| (h ^ u as u32).wrapping_mul(0x0100_0193))
}

/// "Safari on iPhone", from the browser's own description.
fn browser_name(ua: &str) -> String {
    let on = [("iPhone", "iPhone"), ("iPad", "iPad"), ("Android", "Android"), ("Macintosh", "Mac"), ("Windows", "Windows"), ("CrOS", "Chromebook"), ("Linux", "Linux")];
    let with = [("Edg", "Edge"), ("OPR", "Opera"), ("Firefox", "Firefox"), ("FxiOS", "Firefox"), ("CriOS", "Chrome"), ("Chrome", "Chrome"), ("Safari", "Safari")];
    let find = |l: &[(&str, &'static str)]| l.iter().find(|(k, _)| ua.contains(k)).map(|(_, v)| *v);
    match (find(&with), find(&on)) {
        (Some(b), Some(d)) => format!("{b} on {d}"),
        (Some(b), None) => b.into(),
        (None, Some(d)) => d.into(),
        _ => "A browser".into(),
    }
}

impl Handle {
    pub fn start(opts: Opts, public: Option<String>, out: mpsc::UnboundedSender<Msg>) -> anyhow::Result<Handle> {
        let ip = if opts.lan { "0.0.0.0" } else { "127.0.0.1" };
        // A steady port keeps a browser signed in across restarts; any free one will do if it is taken.
        let listener = std::net::TcpListener::bind((ip, opts.port)).or_else(|_| std::net::TcpListener::bind((ip, 0)))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let listener = TcpListener::from_std(listener)?;
        let host = if opts.lan { lan_ip().unwrap_or_else(|| "127.0.0.1".into()) } else { "127.0.0.1".into() };
        let local_url = format!("http://{host}:{port}");
        let public_url = public
            .or_else(|| std::env::var("KILN_REMOTE_PUBLIC_URL").ok())
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty());

        let relay = if opts.anywhere && public_url.is_none() && !opts.lan {
            let home = std::env::var("KILN_RELAY").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| crate::relay::HOME.into());
            Some((home, crate::relay::Address::load()?))
        } else {
            None
        };

        let auth = Arc::new(Mutex::new(Auth {
            pair: Some((secret()?, Instant::now() + PAIR_TTL)),
            clients: load_clients(),
            failures: HashMap::new(),
            all_failures: Vec::new(),
            live: HashMap::new(),
            public_url,
            local_url: local_url.clone(),
            relay: relay.clone(),
            line: None,
            note: None,
            readonly: opts.readonly,
            answers: Default::default(),
        }));
        let (news, _) = watch::channel(0u64);
        let mut tasks = Vec::new();
        {
            let (auth, news, out) = (auth.clone(), news.clone(), out.clone());
            let room = Arc::new(Semaphore::new(MAX_CONNS));
            tasks.push(tokio::spawn(async move {
                loop {
                    let Ok((stream, peer)) = listener.accept().await else {
                        tokio::time::sleep(Duration::from_millis(50)).await;
                        continue;
                    };
                    let Ok(permit) = room.clone().try_acquire_owned() else { continue };
                    let _ = stream.set_nodelay(true);
                    let conn = Conn { auth: auth.clone(), news: news.clone(), out: out.clone(), peer: Some(peer) };
                    tokio::spawn(async move {
                        let _ = conn.serve(stream).await;
                        drop(permit);
                    });
                }
            }).abort_handle());
        }
        if let Some((home, me)) = relay {
            let conn = Arc::new(Conn { auth: auth.clone(), news: news.clone(), out, peer: None });
            tasks.push(tokio::spawn(crate::relay::run(home, me, conn)).abort_handle());
        }
        Ok(Handle {
            auth, news, tasks, readonly: opts.readonly,
            #[cfg(test)]
            local_url,
        })
    }

    /// Something in kiln may have changed: waiting browsers look again.
    pub fn poke(&self) {
        self.news.send_modify(|n| *n += 1);
    }

    pub fn new_link(&self) -> std::io::Result<()> {
        self.auth.lock().unwrap().pair = Some((secret()?, Instant::now() + PAIR_TTL));
        Ok(())
    }

    /// Sign out one browser, or all of them. Their open calls end now, not at the next request.
    pub fn sign_out(&self, id: Option<&str>) {
        let mut a = self.auth.lock().unwrap();
        a.clients.retain(|c| id.is_some_and(|id| c.id != id));
        save_clients(&a.clients);
        drop(a);
        self.poke();
    }

    /// Signed-in browsers, newest first, and whether each is connected now.
    pub fn clients(&self) -> Vec<(Client, bool)> {
        let a = self.auth.lock().unwrap();
        let mut v: Vec<_> = a.clients.iter().map(|c| (c.clone(), a.live.get(&c.id).is_some_and(|t| t.elapsed() < Duration::from_secs(8)))).collect();
        v.sort_by_key(|(c, on)| (!on, std::cmp::Reverse(c.seen)));
        v
    }

    /// The link a browser signs in with, and seconds until it stops working. The secret sits after
    /// `#`, which browsers never send to a server or proxy.
    pub fn link(&self) -> Option<(String, u64)> {
        let a = self.auth.lock().unwrap();
        let (tok, end) = a.pair.as_ref()?;
        let left = end.checked_duration_since(Instant::now())?.as_secs();
        Some((match (&a.relay, &a.public_url) {
            (Some((home, me)), _) if a.line == Some(true) => format!("{home}/#kiln={}.{tok}", me.id),
            (_, Some(url)) => format!("{url}/#pair={tok}"),
            _ => format!("{}/#pair={tok}", a.local_url),
        }, left))
    }

    /// Reachable from anywhere (`None` while it is still connecting), and anything worth saying.
    pub fn reach(&self) -> (Option<bool>, Option<String>) {
        let a = self.auth.lock().unwrap();
        (if a.relay.is_some() { a.line } else { Some(a.public_url.is_some()) }, a.note.clone())
    }

    pub fn set_line(&self, up: bool, why: String) {
        let mut a = self.auth.lock().unwrap();
        a.line = Some(up);
        let home = a.relay.as_ref().map_or("", |(h, _)| h.as_str()).trim_start_matches("https://").to_string();
        a.note = (!up).then(|| format!("Can't reach {home} ({why}). Trying again; this link only works on this computer."));
    }

    /// Whether anyone had kiln open in a browser this recently.
    pub fn watched(&self, within: Duration) -> bool {
        self.auth.lock().unwrap().live.values().any(|t| t.elapsed() < within)
    }

    pub fn set_note(&self, note: String) {
        self.auth.lock().unwrap().note = Some(note);
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        for t in self.tasks.drain(..) {
            t.abort();
        }
    }
}

fn lan_ip() -> Option<String> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("1.1.1.1:80").ok()?;
    Some(s.local_addr().ok()?.ip().to_string())
}

pub struct Request {
    method: String,
    target: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
    /// Set when it came sealed from a browser we share a key with; nobody else could have sent it.
    from: Option<String>,
}

impl Request {
    pub fn sealed(method: String, target: String, kind: String, body: Vec<u8>, from: String) -> Request {
        Request { method, target, headers: HashMap::from([("content-type".to_string(), kind)]), body, from: Some(from) }
    }

    fn header(&self, k: &str) -> &str {
        self.headers.get(k).map(String::as_str).unwrap_or("")
    }

    fn cookie(&self) -> Option<&str> {
        self.header("cookie").split(';').filter_map(|p| p.trim().split_once('=')).find(|(k, _)| *k == COOKIE).map(|(_, v)| v)
    }
}

/// Keep the same attachment limit on the local HTTP and sealed relay paths.
pub(crate) fn body_limit(target: &str) -> usize {
    match target.split('?').next().unwrap_or("") {
        "/api/upload" => MAX_ATTACHMENT,
        "/api/image" => MAX_UPLOAD,
        _ => MAX_BODY,
    }
}

/// `None` when the browser closed the connection between requests.
async fn read_request(s: &mut TcpStream) -> anyhow::Result<Option<Request>> {
    let mut buf = Vec::with_capacity(2048);
    let mut tmp = [0u8; 8192];
    let end = loop {
        // Idle connections are kept a while; a half-sent request is not.
        let patience = Duration::from_secs(if buf.is_empty() { 60 } else { 10 });
        let n = tokio::time::timeout(patience, s.read(&mut tmp)).await??;
        if n == 0 {
            anyhow::ensure!(buf.is_empty(), "closed mid-request");
            return Ok(None);
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break p;
        }
        anyhow::ensure!(buf.len() < 32 * 1024, "headers too large");
    };
    let head = std::str::from_utf8(&buf[..end])?.to_string();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let (method, target) = (first.next().unwrap_or("").to_string(), first.next().unwrap_or("").to_string());
    let headers: HashMap<_, _> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string())).collect();
    anyhow::ensure!(!headers.contains_key("transfer-encoding"), "chunked bodies are not accepted");
    let want: usize = match headers.get("content-length") {
        Some(v) => v.parse()?,
        None => 0,
    };
    anyhow::ensure!(want <= body_limit(&target), "too large");
    let mut body = buf.split_off(end + 4);
    while body.len() < want {
        let n = tokio::time::timeout(Duration::from_secs(20), s.read(&mut tmp)).await??;
        anyhow::ensure!(n > 0, "closed mid-request");
        body.extend_from_slice(&tmp[..n]);
    }
    body.truncate(want);
    Ok(Some(Request { method, target, headers, body, from: None }))
}

pub struct Reply {
    status: &'static str,
    kind: String,
    extra: Vec<(&'static str, String)>,
    body: std::borrow::Cow<'static, [u8]>,
}

impl Reply {
    fn json(status: &'static str, v: &Value) -> Reply {
        Reply { status, kind: "application/json".into(), extra: vec![("Cache-Control", "no-store".into())], body: serde_json::to_vec(v).unwrap_or_default().into() }
    }
    fn ok(v: &Value) -> Reply {
        if v["error"].is_string() { Reply::json("400 Bad Request", v) } else { Reply::json("200 OK", v) }
    }
    /// Status number, type and body.
    pub fn parts(&self) -> (u16, &str, &[u8]) {
        (self.status.split(' ').next().and_then(|n| n.parse().ok()).unwrap_or(500), &self.kind, &self.body)
    }
    fn err(status: &'static str, msg: &str) -> Reply {
        Reply::json(status, &json!({ "error": msg }))
    }

    async fn send(self, s: &mut TcpStream) -> std::io::Result<()> {
        // The page may only load from kiln itself and may not be framed.
        let mut h = format!(
            "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\
             X-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\n\
             Cross-Origin-Resource-Policy: same-origin\r\nPermissions-Policy: camera=(), microphone=(), geolocation=()\r\n\
             Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' blob: data:; font-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n",
            self.status, self.kind, self.body.len()
        );
        for (k, v) in &self.extra {
            h.push_str(&format!("{k}: {v}\r\n"));
        }
        h.push_str("\r\n");
        let mut all = h.into_bytes();
        all.extend_from_slice(&self.body);
        s.write_all(&all).await?;
        s.flush().await
    }
}

/// The way into kiln for one connection, or for everyone on the relay.
pub struct Conn {
    auth: Arc<Mutex<Auth>>,
    news: watch::Sender<u64>,
    out: mpsc::UnboundedSender<Msg>,
    peer: Option<SocketAddr>,
}

impl Conn {
    pub fn tell(&self, e: Event) {
        let _ = self.out.send(Msg::RemoteEvent(e));
    }

    /// The key we share with a browser that came through the relay.
    pub fn key(&self, id: &str) -> Option<[u8; 32]> {
        let a = self.auth.lock().unwrap();
        let k = a.clients.iter().find(|c| c.id == id && now().saturating_sub(c.seen) < SESSION_SECS)?.key.as_ref()?;
        base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(k).ok()?.try_into().ok()
    }

    /// Spend the link's secret if `proof` accepts it. Guesses are counted like any other.
    pub fn pairing(&self, proof: impl Fn(&str) -> bool) -> Result<String, &'static str> {
        let mut a = self.auth.lock().unwrap();
        a.all_failures.retain(|t| t.elapsed() < Duration::from_secs(60));
        if a.all_failures.len() >= 30 {
            return Err(SLOW);
        }
        match a.pair.take() {
            Some((t, end)) if Instant::now() < end && proof(&t) => Ok(t),
            old => {
                a.pair = old;
                a.all_failures.push(Instant::now());
                Err(USED)
            }
        }
    }

    /// Remember a browser that just paired through the relay.
    pub fn welcome(&self, ua: &str, key: &[u8; 32]) -> Option<String> {
        self.remember(ua, String::new(), Some(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(key)))
    }

    fn remember(&self, ua: &str, hash: String, key: Option<String>) -> Option<String> {
        let id = secret().ok()?[..12].to_string();
        let (name, t) = (browser_name(ua), now());
        let mut a = self.auth.lock().unwrap();
        a.clients.push(Client { id: id.clone(), hash, key, mail: Vec::new(), name: name.clone(), created: t, seen: t });
        save_clients(&a.clients);
        drop(a);
        self.tell(Event::Paired(name));
        Some(id)
    }

    /// Whether this is the first time a browser asks for `id`. Remembered across restarts, so nothing is
    /// done twice when an answer was lost or a message went both ways.
    fn first(&self, who: &str, id: &str) -> bool {
        let mut a = self.auth.lock().unwrap();
        let Some(c) = a.clients.iter_mut().find(|c| c.id == who) else { return false };
        if id.len() > 64 || c.mail.iter().any(|x| x == id) {
            return false;
        }
        c.mail.push(id.to_string());
        let extra = c.mail.len().saturating_sub(200);
        c.mail.drain(..extra);
        save_clients(&a.clients);
        true
    }

    fn keep_answer(&self, key: &str, v: Option<Value>) {
        let mut a = self.auth.lock().unwrap();
        match a.answers.iter_mut().find(|(k, _)| k == key) {
            Some(e) => e.1 = v,
            None => {
                a.answers.push_back((key.into(), v));
                if a.answers.len() > 64 {
                    a.answers.pop_front();
                }
            }
        }
    }

    /// What a request came to the first time it was made, waiting for it if it is still under way.
    async fn answered(&self, key: &str) -> Option<Value> {
        for _ in 0..600 {
            match self.auth.lock().unwrap().answers.iter().find(|(k, _)| k == key) {
                None => return None,
                Some((_, Some(v))) => return Some(v.clone()),
                Some((_, None)) => {}
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        None
    }

    /// Something a browser asked for while this computer was asleep. Each is done once.
    pub async fn mail(&self, who: &str, m: Value) {
        let (Some(id), Some(at)) = (m["id"].as_str().filter(|s| s.len() <= 64), m["at"].as_u64()) else { return };
        if now().saturating_sub(at) > 8 * 86400 || self.auth.lock().unwrap().readonly || !self.first(who, id) {
            return;
        }
        // Queued, so each gets a turn of its own instead of cutting into the reply to the one before.
        let done = self.ask(Req::Action(json!({ "op": "queue", "room": m["room"], "text": m["text"] }))).await;
        self.news.send_modify(|n| *n += 1);
        if let Some(e) = done["error"].as_str() {
            self.tell(Event::Note(format!("A message left while this computer was asleep could not be sent: {e}")));
        }
    }

    async fn serve(&self, mut s: TcpStream) -> anyhow::Result<()> {
        loop {
            let req = match read_request(&mut s).await {
                Ok(Some(r)) => r,
                Ok(None) => return Ok(()),
                Err(e) if e.to_string() == "too large" => return Ok(Reply::err("413 Payload Too Large", "That file is over 10 MB.").send(&mut s).await?),
                Err(_) => return Ok(Reply::err("400 Bad Request", "bad request").send(&mut s).await?),
            };
            let close = req.header("connection").eq_ignore_ascii_case("close");
            self.answer(&req).await.send(&mut s).await?;
            if close {
                return Ok(());
            }
        }
    }

    /// Where a request came from, for counting failed pairings.
    fn from(&self) -> String {
        self.peer.map_or_else(String::new, |p| p.ip().to_string())
    }

    /// A page on another site must not be able to act here with this browser's cookie.
    fn own_page(&self, r: &Request) -> bool {
        if r.from.is_some() {
            return true;
        }
        let origin = r.header("origin");
        let Some((_, at)) = origin.split_once("://") else { return false };
        at.eq_ignore_ascii_case(r.header("host")) || self.auth.lock().unwrap().public_url.as_deref().is_some_and(|u| u.eq_ignore_ascii_case(origin))
    }

    /// The signed-in browser behind a request.
    fn who(&self, r: &Request) -> Option<String> {
        let h = match &r.from {
            Some(_) => String::new(),
            None => hash(r.cookie()?),
        };
        let mut a = self.auth.lock().unwrap();
        let t = now();
        let c = a.clients.iter_mut().find(|c| match &r.from {
            Some(id) => c.id == *id && c.key.is_some(),
            None => c.key.is_none() && same(&c.hash, &h),
        })?;
        if t.saturating_sub(c.seen) > SESSION_SECS {
            return None;
        }
        let id = c.id.clone();
        if t.saturating_sub(c.seen) > 600 {
            c.seen = t;
            save_clients(&a.clients);
        }
        Some(id)
    }

    async fn ask(&self, req: Req) -> Value {
        // Git, search and a push take longer than a glance at the rooms.
        let limit = Duration::from_secs(if matches!(req, Req::Page(..) | Req::Action(_)) { 180 } else { 15 });
        let (tx, rx) = oneshot::channel();
        if self.out.send(Msg::Remote(req, tx)).is_err() {
            return json!({ "error": "kiln is closing" });
        }
        match tokio::time::timeout(limit, rx).await {
            Ok(Ok(v)) => v,
            _ => json!({ "error": "kiln did not answer. Try again" }),
        }
    }

    pub async fn answer(&self, r: &Request) -> Reply {
        let (path, query) = r.target.split_once('?').unwrap_or((&r.target, ""));
        match r.method.as_str() {
            "GET" | "HEAD" if !path.starts_with("/api/") => {
                let Some((kind, body)) = crate::web::get(path) else { return Reply::err("404 Not Found", "not found") };
                let tag = format!("\"{:08x}\"", crc(body));
                let fresh = r.header("if-none-match") == tag;
                // Always checked, rarely sent: an update to kiln shows at the next load.
                return Reply {
                    status: if fresh { "304 Not Modified" } else { "200 OK" },
                    kind: kind.into(),
                    extra: vec![("ETag", tag), ("Cache-Control", "no-cache".into())],
                    body: if fresh || r.method == "HEAD" { (&[] as &[u8]).into() } else { body.into() },
                };
            }
            "GET" => {}
            "POST" if self.own_page(r) => {}
            "POST" => return Reply::err("403 Forbidden", "This request came from another site."),
            _ => return Reply::err("405 Method Not Allowed", "method not allowed"),
        }
        if (r.method.as_str(), path) == ("POST", "/api/pair") && r.from.is_none() {
            return self.pair(r);
        }
        let Some(me) = self.who(r) else { return Reply::err("401 Unauthorized", "signed out") };
        let readonly = self.auth.lock().unwrap().readonly;
        let id = |p: &str| path.strip_prefix(p).and_then(|s| s.parse::<ThreadId>().ok());
        let arg = |k: &str| query.split('&').filter_map(|p| p.split_once('=')).find(|(n, _)| *n == k).map(|(_, v)| v);
        if r.method == "GET" {
            if let Some(room) = id("/api/diff/") {
                let turn = arg("turn") == Some("1");
                let v = self.ask(Req::Diff(room, turn)).await;
                let Some(dir) = v["dir"].as_str().map(PathBuf::from) else { return Reply::ok(&v) };
                let base = v["base"].as_str().map(str::to_string);
                let has_base = v["has_base"].clone();
                let text = tokio::task::spawn_blocking(move || {
                    if crate::git::root(&dir).is_none() {
                        return Err("This room's folder is not a git repository, so there is no diff to show.");
                    }
                    Ok((crate::git::diff_from(&dir, base.as_deref()), crate::git::standing(&dir)))
                }).await;
                return match text {
                    Ok(Ok((mut t, at))) => {
                        let cut = t.len() > MAX_DIFF;
                        if cut {
                            t.truncate((0..=MAX_DIFF).rev().find(|&i| t.is_char_boundary(i)).unwrap_or(0));
                        }
                        Reply::ok(&json!({ "diff": if t == "no changes" { String::new() } else { t }, "cut": cut, "turn": turn, "has_base": has_base, "git": at.map(|g| json!({
                            "path": g.path, "branch": g.branch, "own": g.own, "dirty": g.dirty, "ahead": g.ahead, "into": g.into, "main_dirty": g.main_dirty,
                        })) }))
                    }
                    Ok(Err(e)) => Reply::ok(&json!({ "diff": "", "why": e })),
                    Err(_) => Reply::err("500 Internal Server Error", "git failed"),
                };
            }
            if let (Some(room), Some(n)) = (id("/api/image/"), arg("n").and_then(|n| n.parse().ok())) {
                let v = self.ask(Req::Image(room, n)).await;
                let Some(p) = v["path"].as_str().map(PathBuf::from) else { return Reply::err("404 Not Found", "not found") };
                let Some(kind) = image_kind(&p) else { return Reply::err("404 Not Found", "not found") };
                let is_video = kind.starts_with("video/");
                let cap = if is_video { 64 * 1024 * 1024 } else { 4 * MAX_UPLOAD };
                return match tokio::fs::read(&p).await {
                    Ok(b) if b.len() <= cap => {
                        let total = b.len();
                        let range_hdr = r.header("range");
                        if is_video {
                            if let Some((start, end)) = parse_byte_range(range_hdr, total) {
                                return Reply {
                                    status: "206 Partial Content",
                                    kind: kind.into(),
                                    extra: vec![
                                        ("Accept-Ranges", "bytes".into()),
                                        ("Content-Range", format!("bytes {start}-{end}/{total}")),
                                        ("Cache-Control", "private, max-age=3600".into()),
                                    ],
                                    body: b[start..=end].to_vec().into(),
                                };
                            }
                        }
                        let mut extra = vec![("Cache-Control", "private, max-age=3600".into())];
                        if is_video {
                            extra.push(("Accept-Ranges", "bytes".into()));
                        }
                        Reply { status: "200 OK", kind: kind.into(), extra, body: b.into() }
                    }
                    _ => Reply::err("404 Not Found", "That media file is gone or too large."),
                };
            }
            if let (Some(room), Some(n)) = (id("/api/earlier/"), arg("from").and_then(|n| n.parse().ok())) {
                return Reply::ok(&self.ask(Req::Earlier(room, n)).await);
            }
            return Reply::err("404 Not Found", "not found");
        }
        match path {
            "/api/sync" => {
                let v: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
                let seq = v["seq"].as_u64();
                let Ok(have) = serde_json::from_value::<Have>(v) else { return Reply::err("400 Bad Request", "bad sync") };
                self.sync(r, &me, seq, have, readonly).await
            }
            "/api/signout" => {
                let v: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
                let id = v["id"].as_str().unwrap_or(&me).to_string();
                let mut a = self.auth.lock().unwrap();
                a.clients.retain(|c| c.id != id);
                save_clients(&a.clients);
                drop(a);
                self.news.send_modify(|n| *n += 1);
                let mut re = Reply::ok(&json!({ "ok": true }));
                if id == me {
                    re.extra.push(("Set-Cookie", format!("{COOKIE}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0")));
                }
                re
            }
            "/api/action" | "/api/image" | "/api/upload" | "/api/file" if readonly => Reply::err("403 Forbidden", "This link can look but not touch. Start /remote without view only to change things."),
            "/api/page" => {
                let Ok(v) = serde_json::from_slice::<Value>(&r.body) else { return Reply::err("400 Bad Request", "bad page") };
                Reply::ok(&self.ask(Req::Page(v, readonly)).await)
            }
            // A picture to show, or any file to save. Never a type the browser would run.
            "/api/file" => {
                let Ok(v) = serde_json::from_slice::<Value>(&r.body) else { return Reply::err("400 Bad Request", "bad file") };
                let v = self.ask(Req::Page(json!({ "page": "path", "room": v["room"], "text": v["path"] }), false)).await;
                let Some(p) = v["path"].as_str().map(PathBuf::from) else { return Reply::ok(&v) };
                match tokio::fs::metadata(&p).await {
                    Ok(m) if m.is_file() && m.len() <= 4 * MAX_UPLOAD as u64 => {}
                    Ok(m) if m.is_file() => return Reply::err("400 Bad Request", "That file is over 40 MB, too big to send here."),
                    _ => return Reply::err("404 Not Found", "That file is gone."),
                }
                match tokio::fs::read(&p).await {
                    Ok(b) => Reply { status: "200 OK", kind: image_kind(&p).unwrap_or("application/octet-stream").into(), extra: vec![("Cache-Control", "no-store".into()), ("Content-Disposition", "attachment".into())], body: b.into() },
                    Err(_) => Reply::err("404 Not Found", "That file could not be read."),
                }
            }
            "/api/upload" => {
                let name = crate::app::percent_decode_path(arg("name").unwrap_or(""));
                match save_attachment(&r.body, &name).await {
                    Ok(path) => Reply::ok(&json!({ "picture": crate::app::is_image(&path), "path": path })),
                    Err(e) => Reply::err("400 Bad Request", &e),
                }
            }
            "/api/image" => match save_image(&r.body, r.header("content-type")).await {
                Ok(p) => Reply::ok(&json!({ "path": p })),
                Err(e) => Reply::err("400 Bad Request", &e),
            },
            "/api/action" => {
                let Ok(v) = serde_json::from_slice::<Value>(&r.body) else { return Reply::err("400 Bad Request", "bad action") };
                // A browser that lost its line mid-request asks again under the same name.
                let key = v["once"].as_str().map(|id| format!("{me} {id}"));
                if let (Some(id), Some(key)) = (v["once"].as_str(), &key) {
                    if !self.first(&me, id) {
                        return Reply::ok(&self.answered(key).await.unwrap_or_else(|| json!({ "ok": true, "room": v["room"], "again": true })));
                    }
                    self.keep_answer(key, None);
                }
                let done = self.ask(Req::Action(v)).await;
                if let Some(key) = &key {
                    self.keep_answer(key, Some(done.clone()));
                }
                self.news.send_modify(|n| *n += 1);
                Reply::ok(&done)
            }
            _ => Reply::err("404 Not Found", "not found"),
        }
    }

    /// Trade the single-use secret for a cookie.
    fn pair(&self, r: &Request) -> Reply {
        let v: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
        let given = v["token"].as_str().unwrap_or("");
        let from = self.from();
        {
            let mut a = self.auth.lock().unwrap();
            a.failures.retain(|_, l| { l.retain(|t| t.elapsed() < Duration::from_secs(60)); !l.is_empty() });
            if a.failures.get(&from).is_some_and(|l| l.len() >= 8) {
                return Reply::err("429 Too Many Requests", SLOW);
            }
        }
        match self.pairing(|t| same(t, given)) {
            Ok(_) => {}
            Err(SLOW) => return Reply::err("429 Too Many Requests", SLOW),
            Err(e) => {
                self.auth.lock().unwrap().failures.entry(from).or_default().push(Instant::now());
                return Reply::err("401 Unauthorized", e);
            }
        }
        let Ok(tok) = secret() else { return Reply::err("500 Internal Server Error", "no randomness available") };
        if self.remember(r.header("user-agent"), hash(&tok), None).is_none() {
            return Reply::err("500 Internal Server Error", "no randomness available");
        }
        let https = r.header("x-forwarded-proto") == "https" || self.auth.lock().unwrap().public_url.as_deref().is_some_and(|u| u.starts_with("https://") && !self.local(r));
        let mut re = Reply::ok(&json!({ "ok": true }));
        re.extra.push(("Set-Cookie", format!("{COOKIE}={tok}; HttpOnly; SameSite=Strict; Path=/; Max-Age={SESSION_SECS}{}", if https { "; Secure" } else { "" })));
        re
    }

    fn local(&self, r: &Request) -> bool {
        let h = r.header("host");
        h.starts_with("127.0.0.1") || h.starts_with("localhost") || h.starts_with("[::1]")
    }

    /// Answer with what changed since `have`, waiting for something to change if nothing has.
    async fn sync(&self, r: &Request, me: &str, seq: Option<u64>, mut have: Have, readonly: bool) -> Reply {
        have.sigs.truncate(2000);
        let mut rx = self.news.subscribe();
        let end = tokio::time::Instant::now() + WAIT;
        let first = {
            let mut a = self.auth.lock().unwrap();
            let known = a.live.insert(me.to_string(), Instant::now()).is_some_and(|t| t.elapsed() < Duration::from_secs(8));
            !known
        };
        if first {
            let _ = self.out.send(Msg::RemoteEvent(Event::Clients));
        }
        loop {
            let at = *rx.borrow_and_update();
            if self.who(r).is_none() {
                return Reply::err("401 Unauthorized", "signed out");
            }
            let mut v = self.ask(Req::Sync(have.clone())).await;
            if v["error"].is_string() {
                return Reply::json("503 Service Unavailable", &v);
            }
            let late = tokio::time::Instant::now() >= end;
            if v["news"] == true || seq.is_none() || late {
                self.auth.lock().unwrap().live.insert(me.to_string(), Instant::now());
                if let Some(o) = v.as_object_mut() {
                    o.remove("news");
                    o.insert("seq".into(), json!(at));
                    o.insert("readonly".into(), json!(readonly));
                    o.insert("me".into(), json!(me));
                    if o.contains_key("state") {
                        let a = self.auth.lock().unwrap();
                        o.insert("browsers".into(), a.clients.iter().map(|c| json!({ "id": c.id, "name": c.name, "seen": c.seen, "created": c.created })).collect());
                    }
                }
                return Reply::ok(&v);
            }
            tokio::select! {
                _ = tokio::time::sleep_until(end) => {}
                c = rx.changed() => {
                    if c.is_err() { return Reply::err("503 Service Unavailable", "kiln is closing"); }
                    tokio::time::sleep(STEP).await;
                    self.auth.lock().unwrap().live.insert(me.to_string(), Instant::now());
                }
                // Long quiet waits still count as connected.
                _ = tokio::time::sleep(Duration::from_secs(5)) => { self.auth.lock().unwrap().live.insert(me.to_string(), Instant::now()); }
            }
        }
    }
}

fn crc(b: &[u8]) -> u32 {
    b.iter().fold(0x811c_9dc5u32, |h, &x| (h ^ x as u32).wrapping_mul(0x0100_0193))
}

fn image_kind(p: &std::path::Path) -> Option<&'static str> {
    Some(match p.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mov" | "m4v" => "video/quicktime",
        "mkv" => "video/x-matroska",
        _ => return None,
    })
}

fn parse_byte_range(hdr: &str, total: usize) -> Option<(usize, usize)> {
    if total == 0 {
        return None;
    }
    let spec = hdr.trim().strip_prefix("bytes=")?;
    let (s, e) = spec.split_once('-')?;
    if s.is_empty() {
        let len: usize = e.trim().parse().ok()?;
        let start = total.saturating_sub(len.min(total));
        return Some((start, total - 1));
    }
    let start: usize = s.trim().parse().ok()?;
    if start >= total {
        return None;
    }
    let end = if e.trim().is_empty() {
        total - 1
    } else {
        e.trim().parse::<usize>().ok()?.min(total - 1)
    };
    (start <= end).then_some((start, end))
}

pub fn upload_dir() -> PathBuf {
    if cfg!(test) {
        return std::env::temp_dir().join(format!("kiln-uploads-test-{}", std::process::id()));
    }
    crate::store::data_dir().join("remote_uploads")
}

pub(crate) fn is_upload(path: &std::path::Path) -> bool {
    use std::path::Component::Normal;
    let root = upload_dir();
    let Ok(relative) = path.strip_prefix(&root) else { return false };
    let regular = |p: &std::path::Path| p.symlink_metadata().is_ok_and(|m| m.is_file());
    match relative.components().collect::<Vec<_>>().as_slice() {
        [Normal(_)] => crate::app::is_image(&path.to_string_lossy()) && regular(path), // Older image-only clients.
        [Normal(folder), Normal(_)] if folder.to_string_lossy().starts_with("file-") => {
            root.join(folder).symlink_metadata().is_ok_and(|m| m.is_dir()) && regular(path)
        }
        _ => false,
    }
}

pub(crate) async fn save_attachment(b: &[u8], name: &str) -> Result<String, String> {
    use std::path::Path;
    if b.len() > MAX_ATTACHMENT {
        return Err("This file is over 25 MiB.".into());
    }
    if name.is_empty() || name.len() > 240 || name.ends_with(['.', ' '])
        || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) || name.chars().any(char::is_control)
    {
        return Err("This file's name isn't supported. Rename it and try again.".into());
    }
    let name = Path::new(name);
    let ext = match image::guess_format(b) {
        Ok(image::ImageFormat::Png) => Some("png"),
        Ok(image::ImageFormat::Jpeg) => Some("jpg"),
        Ok(image::ImageFormat::Gif) => Some("gif"),
        Ok(image::ImageFormat::WebP) => Some("webp"),
        _ => None,
    };
    let is_jpeg = |e: &str| e.eq_ignore_ascii_case("jpeg") || e.eq_ignore_ascii_case("jpg");
    let supplied = name.extension().and_then(|e| e.to_str()).unwrap_or("");
    let filename = if let Some(ext) = ext {
        if supplied.eq_ignore_ascii_case(ext) || ext == "jpg" && is_jpeg(supplied) {
            name.to_owned()
        } else {
            name.with_extension(ext)
        }
    } else if crate::app::is_image(&name.to_string_lossy()) {
        return Err("This file does not match its image format.".into());
    } else {
        name.to_owned()
    };

    let err = |e: std::io::Error| format!("Could not save attachment: {e}");
    let root = upload_dir();
    tokio::fs::create_dir_all(&root).await.map_err(err)?;
    let dir = tempfile::Builder::new().prefix("file-").rand_bytes(20).tempdir_in(root).map_err(err)?;
    let path = dir.path().join(filename);
    let mut opts = tokio::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    opts.mode(0o600);
    let mut file = opts.open(&path).await.map_err(err)?;
    file.write_all(b).await.map_err(err)?;
    file.flush().await.map_err(err)?;
    drop(file);

    #[cfg(target_os = "macos")]
    let path = if ext.is_none() && ["heic", "heif", "hif"].iter().any(|ext| supplied.eq_ignore_ascii_case(ext)) {
        photo_jpeg(&path).await.unwrap_or(path)
    } else {
        path
    };

    let _ = dir.keep();
    Ok(path.to_string_lossy().into_owned())
}

/// Keep the original if the host can't decode it; agents can still read it as a file.
#[cfg(target_os = "macos")]
async fn photo_jpeg(path: &std::path::Path) -> Option<PathBuf> {
    let jpeg = path.with_extension("jpg");
    let mut probe = tokio::process::Command::new("/usr/bin/sips");
    probe.args(["-g", "pixelWidth", "-g", "pixelHeight"]).arg(path).kill_on_drop(true);
    let dims = tokio::time::timeout(Duration::from_secs(5), probe.output()).await.ok()?.ok()?;
    if !dims.status.success() { return None; }
    let max_side = String::from_utf8_lossy(&dims.stdout).lines()
        .filter_map(|l| l.trim().strip_prefix("pixelWidth: ").or_else(|| l.trim().strip_prefix("pixelHeight: ")))
        .filter_map(|n| n.parse::<u32>().ok()).max()?;
    let mut cmd = tokio::process::Command::new("/usr/bin/sips");
    cmd.args(["-s", "format", "jpeg", "-s", "formatOptions", "best"]);
    if max_side > 2400 { cmd.args(["-Z", "2400"]); }
    cmd.arg(path).arg("--out").arg(&jpeg)
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null()).kill_on_drop(true);
    let valid = tokio::time::timeout(Duration::from_secs(15), cmd.status()).await.ok()?.ok()?.success();
    if !valid || !jpeg.is_file() {
        return None;
    }
    Some(jpeg)
}

/// Keep an attached image. The bytes decide what it is, not the name or the claimed type.
async fn save_image(b: &[u8], _claimed: &str) -> Result<String, String> {
    let ext = match b {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xFF, 0xD8, 0xFF, ..] => "jpg",
        [b'G', b'I', b'F', b'8', ..] => "gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "webp",
        _ => return Err("kiln takes PNG, JPEG, GIF and WebP images.".into()),
    };
    let dir = upload_dir();
    tokio::fs::create_dir_all(&dir).await.map_err(|e| format!("Could not save the image: {e}"))?;
    let name = secret().map_err(|e| e.to_string())?;
    let path = dir.join(format!("{}-{}.{ext}", now(), &name[..10]));
    tokio::fs::write(&path, b).await.map_err(|e| format!("Could not save the image: {e}"))?;
    #[cfg(unix)]
    let _ = std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o600));
    Ok(path.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn call(port: u16, raw: String) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        s.write_all(raw.as_bytes()).await.unwrap();
        let mut out = Vec::new();
        s.read_to_end(&mut out).await.unwrap();
        String::from_utf8_lossy(&out).into_owned()
    }
    fn post(port: u16, path: &str, cookie: &str, body: &str) -> String {
        format!("POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nCookie: {cookie}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len())
    }

    /// A server with a stand-in kiln that answers every question, and a data folder of its own.
    fn server(readonly: bool) -> (Handle, u16, String) {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let h = Handle::start(Opts { readonly, lan: false, anywhere: false, port: 0 }, None, tx).unwrap();
        h.auth.lock().unwrap().clients.clear();
        tokio::spawn(async move {
            while let Some(m) = rx.recv().await {
                if let Msg::Remote(req, reply) = m {
                    let _ = reply.send(match req {
                        Req::Sync(h) => json!({ "news": h.state != 7, "state": { "hash": 7 } }),
                        Req::Action(a) => json!({ "ok": true, "did": a["op"] }),
                        _ => json!({ "error": "no" }),
                    });
                }
            }
        });
        let port = h.local_url.rsplit(':').next().unwrap().parse().unwrap();
        let tok = h.link().unwrap().0.split("#pair=").nth(1).unwrap().to_string();
        (h, port, tok)
    }
    async fn sign_in(port: u16, tok: &str) -> String {
        let r = call(port, post(port, "/api/pair", "", &json!({ "token": tok }).to_string())).await;
        assert!(r.starts_with("HTTP/1.1 200"), "{r}");
        let c = r.lines().find(|l| l.starts_with("Set-Cookie: ")).unwrap();
        assert!(c.contains("HttpOnly") && c.contains("SameSite=Strict"), "{c}");
        c["Set-Cookie: ".len()..].split(';').next().unwrap().to_string()
    }

    #[tokio::test]
    async fn a_link_works_once_and_nothing_works_without_it() {
        let (h, port, tok) = server(false);
        assert!(call(port, post(port, "/api/sync", "", "{}")).await.starts_with("HTTP/1.1 401"));
        assert!(call(port, post(port, "/api/pair", "", r#"{"token":"wrong"}"#)).await.starts_with("HTTP/1.1 401"));
        let c = sign_in(port, &tok).await;
        assert!(call(port, post(port, "/api/pair", "", &json!({ "token": tok }).to_string())).await.starts_with("HTTP/1.1 401"), "a link must not work twice");
        assert_eq!(h.clients().len(), 1);
        let r = call(port, post(port, "/api/action", &c, r#"{"op":"stop"}"#)).await;
        assert!(r.starts_with("HTTP/1.1 200") && r.contains("\"did\":\"stop\""), "{r}");
        // Signed out from kiln: the cookie is dead at once.
        h.sign_out(None);
        assert!(call(port, post(port, "/api/action", &c, r#"{"op":"stop"}"#)).await.starts_with("HTTP/1.1 401"));
    }

    #[tokio::test]
    async fn other_sites_and_view_only_links_cannot_act() {
        let (_h, port, tok) = server(true);
        let c = sign_in(port, &tok).await;
        let r = call(port, post(port, "/api/action", &c, r#"{"op":"send"}"#)).await;
        assert!(r.starts_with("HTTP/1.1 403"), "{r}");
        let evil = post(port, "/api/sync", &c, "{}").replace(&format!("Origin: http://127.0.0.1:{port}"), "Origin: https://evil.example");
        assert!(call(port, evil).await.starts_with("HTTP/1.1 403"));
        let none = post(port, "/api/sync", &c, "{}").replace(&format!("Origin: http://127.0.0.1:{port}\r\n"), "");
        assert!(call(port, none).await.starts_with("HTTP/1.1 403"));
    }

    #[tokio::test]
    async fn guessing_is_cut_off() {
        let (_h, port, tok) = server(false);
        for _ in 0..8 {
            assert!(call(port, post(port, "/api/pair", "", r#"{"token":"guess"}"#)).await.starts_with("HTTP/1.1 401"));
        }
        // Even the right one has to wait now.
        assert!(call(port, post(port, "/api/pair", "", &json!({ "token": tok }).to_string())).await.starts_with("HTTP/1.1 429"));
    }

    #[tokio::test]
    async fn sync_waits_for_news_and_wakes_on_it() {
        let (h, port, tok) = server(false);
        let c = sign_in(port, &tok).await;
        let r = call(port, post(port, "/api/sync", &c, r#"{"seq":0,"state":1}"#)).await;
        assert!(r.contains("\"hash\":7"), "{r}");
        // Up to date: it holds the call, and signing out ends it straight away.
        let t = Instant::now();
        let wait = tokio::spawn(call(port, post(port, "/api/sync", &c, r#"{"seq":0,"state":7}"#)));
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!wait.is_finished(), "nothing changed, so it should still be waiting");
        h.sign_out(None);
        assert!(wait.await.unwrap().starts_with("HTTP/1.1 401"));
        assert!(t.elapsed() < Duration::from_secs(3));
    }

    #[tokio::test]
    async fn an_answer_that_got_lost_is_given_again_and_the_work_is_not() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let h = Handle::start(Opts { readonly: false, lan: false, anywhere: false, port: 0 }, None, tx.clone()).unwrap();
        let did = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let n = did.clone();
        tokio::spawn(async move {
            while let Some(m) = rx.recv().await {
                if let Msg::Remote(Req::Action(a), reply) = m {
                    let k = n.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    let _ = reply.send(if a["op"] == "bad" { json!({ "error": "no" }) } else { json!({ "ok": true, "text": k }) });
                }
            }
        });
        let conn = Conn { auth: h.auth.clone(), news: h.news.clone(), out: tx, peer: None };
        let me = conn.welcome("Mozilla Safari Macintosh", &[7; 32]).unwrap();
        let ask = |v: Value| { let r = Request::sealed("POST".into(), "/api/action".into(), "application/json".into(), v.to_string().into_bytes(), me.clone()); let c = &conn; async move { let r = c.answer(&r).await; (r.parts().0, serde_json::from_slice::<Value>(r.parts().2).unwrap()) } };
        // The second asks while the first is still being done.
        let (a, b) = tokio::join!(ask(json!({ "op": "x", "once": "same" })), async { tokio::time::sleep(Duration::from_millis(60)).await; ask(json!({ "op": "x", "once": "same" })).await });
        assert_eq!(a, b);
        assert_eq!(ask(json!({ "op": "x", "once": "same" })).await, a);
        assert_eq!(did.load(std::sync::atomic::Ordering::SeqCst), 1);
        // A refusal is still a refusal the second time, not a yes.
        assert_eq!(ask(json!({ "op": "bad", "once": "other" })).await.0, 400);
        assert_eq!(ask(json!({ "op": "bad", "once": "other" })).await.0, 400);
        assert_eq!(did.load(std::sync::atomic::Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn files_are_served_locked_down_and_revalidated() {
        let (_h, port, _) = server(false);
        let r = call(port, format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n")).await;
        assert!(r.starts_with("HTTP/1.1 200") && r.contains("Content-Security-Policy: default-src 'none'"), "{}", &r[..400]);
        let tag = r.lines().find_map(|l| l.strip_prefix("ETag: ")).unwrap().to_string();
        let r = call(port, format!("GET / HTTP/1.1\r\nHost: x\r\nIf-None-Match: {tag}\r\nConnection: close\r\n\r\n")).await;
        assert!(r.starts_with("HTTP/1.1 304"), "{r}");
        for p in ["/../Cargo.toml", "/%2e%2e/Cargo.toml", "/remote.json"] {
            assert!(call(port, format!("GET {p} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")).await.starts_with("HTTP/1.1 404"), "{p}");
        }
    }

    #[tokio::test]
    async fn only_real_images_are_kept() {
        assert!(save_image(b"#!/bin/sh\nrm -rf ~", "image/png").await.is_err());
        assert!(save_image(b"<svg onload=alert(1)>", "image/svg+xml").await.is_err());
        let p = save_image(&[0x89, b'P', b'N', b'G', 1, 2], "text/html").await.unwrap();
        assert!(p.ends_with(".png"));
        let _ = std::fs::remove_file(p);
    }

    #[tokio::test]
    async fn remote_upload_preserves_file_names_and_bytes_and_requires_write_access() {
        let post_upload = |port, cookie| {
            post(port, "/api/upload?name=R%C3%A9sum%C3%A9%20%26%20notes.pdf", cookie, "%PDF-1.4\n")
        };
        let (_h, port, tok) = server(false);
        assert!(call(port, post_upload(port, "")).await.starts_with("HTTP/1.1 401"));
        let cookie = sign_in(port, &tok).await;
        let reply = call(port, post_upload(port, &cookie)).await;
        assert!(reply.starts_with("HTTP/1.1 200"), "{reply}");
        let v: Value = serde_json::from_str(reply.split_once("\r\n\r\n").unwrap().1).unwrap();
        let path = std::path::Path::new(v["path"].as_str().unwrap());
        assert!(is_upload(path));
        assert_eq!(path.file_name().unwrap(), "Résumé & notes.pdf");
        assert_eq!(std::fs::read(path).unwrap(), b"%PDF-1.4\n");
        assert_eq!(v["picture"], false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::{PermissionsExt, symlink};
            assert_eq!(std::fs::metadata(path).unwrap().permissions().mode() & 0o777, 0o600);
            let link = path.with_file_name("link.txt");
            symlink(path, &link).unwrap();
            assert!(!is_upload(&link));
        }

        let duplicate = call(port, post_upload(port, &cookie)).await;
        assert!(!duplicate.contains(v["path"].as_str().unwrap()));
        assert!(duplicate.starts_with("HTTP/1.1 200"));
        let csv = save_attachment(b"x,y\n", "report.csv").await.unwrap();
        assert!(is_upload(std::path::Path::new(&csv)));
        for name in ["../../notes.pdf", "a\\b", "a\nb", ".", "fake.png"] {
            assert!(save_attachment(b"not an image", name).await.is_err(), "{name:?}");
        }
        assert_eq!(body_limit("/api/upload?name=a.pdf"), MAX_ATTACHMENT);
        assert_eq!(body_limit("/api/action"), MAX_BODY);

        let (_h, port, tok) = server(true);
        let cookie = sign_in(port, &tok).await;
        assert!(call(port, post_upload(port, &cookie)).await.starts_with("HTTP/1.1 403"));
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn iphone_heic_becomes_an_inline_jpeg() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("photo.png");
        let heic = dir.path().join("IMG_0001.HEIC");
        image::RgbImage::from_pixel(64, 64, image::Rgb([15, 80, 180])).save(&png).unwrap();
        let out = std::process::Command::new("/usr/bin/sips")
            .args(["-s", "format", "heic"]).arg(&png).arg("--out").arg(&heic).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let bytes = std::fs::read(heic).unwrap();
        let path = PathBuf::from(save_attachment(&bytes, "IMG_0001.HEIC").await.unwrap());
        assert!(is_upload(&path));
        assert_eq!(path.file_name().unwrap(), "IMG_0001.jpg");
        assert_eq!(image::image_dimensions(&path).unwrap(), (64, 64));
        assert_eq!(std::fs::read(path.with_extension("HEIC")).unwrap(), bytes);
    }

    #[test]
    fn browsers_have_readable_names() {
        assert_eq!(browser_name("Mozilla/5.0 (iPhone; CPU iPhone OS 26_0 like Mac OS X) AppleWebKit/605 Version/26.0 Mobile Safari/604.1"), "Safari on iPhone");
        assert_eq!(browser_name("curl/8"), "A browser");
        assert_eq!(fingerprint("a"), 0xe40c292c);
    }

    #[test]
    fn video_and_gif_media_types_and_byte_ranges_work() {
        use std::path::Path;
        assert_eq!(image_kind(Path::new("demo.gif")), Some("image/gif"));
        assert_eq!(image_kind(Path::new("demo.mp4")), Some("video/mp4"));
        assert_eq!(image_kind(Path::new("demo.webm")), Some("video/webm"));
        assert_eq!(image_kind(Path::new("demo.mov")), Some("video/quicktime"));
        assert_eq!(image_kind(Path::new("evil.html")), None);
        assert_eq!(parse_byte_range("bytes=0-99", 500), Some((0, 99)));
        assert_eq!(parse_byte_range("bytes=400-", 500), Some((400, 499)));
        assert_eq!(parse_byte_range("bytes=-50", 500), Some((450, 499)));
        assert_eq!(parse_byte_range("bytes=600-700", 500), None);
        assert_eq!(parse_byte_range("bytes=0-99", 0), None);
    }

    /// The relay's side of the door: the same answers, but only for a browser we share a key with.
    #[tokio::test]
    async fn sealed_requests_and_left_messages() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let h = Handle::start(Opts { readonly: false, lan: false, anywhere: false, port: 0 }, None, tx.clone()).unwrap();
        h.auth.lock().unwrap().clients.clear();
        let (done, mut did) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Some(m) = rx.recv().await {
                if let Msg::Remote(Req::Action(a), reply) = m {
                    let _ = done.send(a);
                    let _ = reply.send(json!({ "ok": true }));
                }
            }
        });
        let conn = Conn { auth: h.auth.clone(), news: h.news.clone(), out: tx, peer: None };
        let tok = h.auth.lock().unwrap().pair.clone().unwrap().0;
        assert!(conn.pairing(|t| t == "guess").is_err());
        assert_eq!(conn.pairing(|t| t == tok).unwrap(), tok);
        assert!(conn.pairing(|t| t == tok).is_err(), "once");
        let who = conn.welcome("Mozilla/5.0 (iPhone) Safari/604.1", &[3; 32]).unwrap();
        assert_eq!(conn.key(&who), Some([3; 32]));
        let ask = |from: &str| Request::sealed("POST".into(), "/api/action".into(), String::new(), br#"{"op":"stop"}"#.to_vec(), from.into());
        assert_eq!(conn.answer(&ask(&who)).await.parts().0, 200);
        assert_eq!(conn.answer(&ask("stranger")).await.parts().0, 401);
        assert_eq!(did.recv().await.unwrap()["op"], "stop");

        let left = json!({ "id": "m1", "at": now(), "room": 4, "text": "hello", "op": "archive" });
        conn.mail(&who, left.clone()).await;
        conn.mail(&who, left).await;
        conn.mail(&who, json!({ "id": "old", "at": now() - 9 * 86400, "room": 4, "text": "late" })).await;
        conn.mail("stranger", json!({ "id": "m2", "at": now(), "room": 4, "text": "x" })).await;
        let a = did.recv().await.unwrap();
        assert_eq!((a["op"].as_str(), a["text"].as_str()), (Some("queue"), Some("hello")), "left messages can only be messages");
        assert!(did.try_recv().is_err(), "delivered once, and nothing stale or strange");
        h.sign_out(Some(&who));
        assert!(conn.key(&who).is_none());
        assert_eq!(conn.answer(&ask(&who)).await.parts().0, 401);
    }
}
