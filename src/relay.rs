//! The line out to kiln.jpdz.app, so a browser anywhere can reach this computer without an open port.
//!
//! kiln dials the relay and keeps the connection. Browsers dial the same relay. Everything they say to
//! each other is sealed here and opened there: AES-256-GCM, with fresh keys for every connection made
//! from a key only the two of them have. That key comes from an ephemeral P-256 exchange at pairing,
//! authenticated by the secret in the link, which is after `#` and so never reaches any server.
//!
//! The same requests the local server answers are answered here (`remote::Conn`), by the same code.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use futures::{SinkExt, StreamExt};
use ring::{aead, agreement, hkdf, hmac, rand::SecureRandom, rand::SystemRandom};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::{client::IntoClientRequest, Message};

use crate::remote::{Conn, Event, Request};

pub const HOME: &str = "https://kiln.jpdz.app";
/// Sealed frames are kept well under the relay's limit.
const PIECE: usize = 256 * 1024;
const OPEN_CALLS: usize = 64;
const BEAT: Duration = Duration::from_secs(15);

/// Where this computer lives on the relay. The address is unguessable and the key proves it is ours.
#[derive(Clone, Serialize, Deserialize)]
pub struct Address {
    pub id: String,
    key: String,
}

impl Address {
    pub fn load() -> std::io::Result<Address> {
        let path: PathBuf = crate::store::data_dir().join("relay.json");
        if let Some(a) = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice::<Address>(&b).ok()).filter(|a| a.id.len() == 22 && a.key.len() >= 40) {
            return Ok(a);
        }
        let a = Address::new()?;
        crate::remote::write_private(&path, &serde_json::to_vec(&a)?)?;
        Ok(a)
    }
    fn new() -> std::io::Result<Address> {
        Ok(Address { id: B64.encode(random::<16>()?), key: B64.encode(random::<32>()?) })
    }
}

pub fn random<const N: usize>() -> std::io::Result<[u8; N]> {
    let mut b = [0u8; N];
    SystemRandom::new().fill(&mut b).map_err(|_| std::io::Error::other("no randomness available"))?;
    Ok(b)
}

struct Len(usize);
impl hkdf::KeyType for Len {
    fn len(&self) -> usize {
        self.0
    }
}
fn derive(secret: &[u8], salt: &[u8], info: &[&[u8]]) -> [u8; 32] {
    let mut out = [0u8; 32];
    hkdf::Salt::new(hkdf::HKDF_SHA256, salt).extract(secret).expand(info, Len(32)).and_then(|o| o.fill(&mut out)).expect("32 bytes is a valid length");
    out
}
fn aes(key: &[u8]) -> aead::LessSafeKey {
    aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_256_GCM, key).expect("32-byte key"))
}

/// One direction each way, counted, so a frame can be neither read, changed, repeated nor reordered.
struct Seal {
    out: aead::LessSafeKey,
    back: aead::LessSafeKey,
    sent: u64,
    seen: u64,
}

impl Seal {
    /// `me` is what this end's messages are derived under, `them` the other's.
    fn new(key: &[u8], salt: &[u8], me: &str, them: &str) -> Seal {
        Seal { out: aes(&derive(key, salt, &[me.as_bytes()])), back: aes(&derive(key, salt, &[them.as_bytes()])), sent: 0, seen: 0 }
    }
    fn nonce(n: u64) -> aead::Nonce {
        let mut b = [0u8; 12];
        b[4..].copy_from_slice(&n.to_be_bytes());
        aead::Nonce::assume_unique_for_key(b)
    }
    fn seal(&mut self, plain: &[u8]) -> Vec<u8> {
        self.sent += 1;
        let mut head = vec![1u8];
        head.extend_from_slice(&self.sent.to_be_bytes());
        let mut body = plain.to_vec();
        self.out.seal_in_place_append_tag(Self::nonce(self.sent), aead::Aad::from(&head), &mut body).expect("sealing cannot fail at this size");
        head.extend_from_slice(&body);
        head
    }
    fn open(&mut self, frame: &[u8]) -> Option<Vec<u8>> {
        let (head, body) = frame.split_at_checked(9)?;
        let n = u64::from_be_bytes(head[1..].try_into().ok()?);
        if n <= self.seen {
            return None;
        }
        let mut body = body.to_vec();
        let len = self.back.open_in_place(Self::nonce(n), aead::Aad::from(head), &mut body).ok()?.len();
        body.truncate(len);
        self.seen = n;
        Some(body)
    }
}

/// A message left while this computer slept.
fn open_mail(key: &[u8], d: &[u8]) -> Option<Value> {
    let (iv, body) = d.split_at_checked(12)?;
    let mut body = body.to_vec();
    let k = aes(&derive(key, &[], &[b"kiln mail"]));
    let plain = k.open_in_place(aead::Nonce::try_assume_unique_for_key(iv).ok()?, aead::Aad::from(b"kiln mail"), &mut body).ok()?;
    serde_json::from_slice(plain).ok()
}

struct Stop(tokio::task::AbortHandle);
impl Drop for Stop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

type Out = mpsc::UnboundedSender<Message>;

/// One browser on the line.
struct Peer {
    n: u32,
    since: Instant,
    who: String,
    seal: Option<Arc<Mutex<Seal>>>,
    /// Requests still arriving in pieces, and those being answered.
    parts: HashMap<u64, (Value, Vec<u8>)>,
    calls: HashMap<u64, tokio::task::AbortHandle>,
}

impl Drop for Peer {
    fn drop(&mut self) {
        for (_, c) in self.calls.drain() {
            c.abort();
        }
    }
}

fn plain(out: &Out, c: u32, v: &Value) {
    let mut f = c.to_be_bytes().to_vec();
    f.push(0);
    f.extend_from_slice(v.to_string().as_bytes());
    let _ = out.send(Message::binary(f));
}

/// Seal and queue under one lock, so frames leave in the order they were counted.
fn sealed(out: &Out, c: u32, seal: &Mutex<Seal>, head: &Value, body: &[u8]) {
    let h = head.to_string();
    let mut p = (h.len() as u32).to_be_bytes().to_vec();
    p.extend_from_slice(h.as_bytes());
    p.extend_from_slice(body);
    let mut s = seal.lock().unwrap();
    let mut f = c.to_be_bytes().to_vec();
    f.extend_from_slice(&s.seal(&p));
    let _ = out.send(Message::binary(f));
}

fn split(p: &[u8]) -> Option<(Value, &[u8])> {
    let (n, rest) = p.split_at_checked(4)?;
    let (h, body) = rest.split_at_checked(u32::from_be_bytes(n.try_into().ok()?) as usize)?;
    Some((serde_json::from_slice(h).ok()?, body))
}

/// Choose the crypto behind TLS, once. A second call changes nothing.
fn secure() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

/// Keep the line up for as long as kiln wants it.
pub async fn run(home: String, me: Address, conn: Arc<Conn>) {
    secure();
    let mut tries = 0u32;
    loop {
        let t = Instant::now();
        let why = match line(&home, &me, &conn).await {
            Ok(()) => "closed".to_string(),
            Err(e) => e.to_string(),
        };
        conn.tell(Event::Line(false, why));
        // A line that held and then broke is retried at once; one that never works is not hammered.
        tries = if t.elapsed() > Duration::from_secs(30) { 0 } else { (tries + 1).min(6) };
        let pause = Duration::from_millis([250, 1000, 2000, 4000, 8000, 15000, 30000][tries as usize]);
        woke(pause).await;
    }
}

/// Wait, but not through a sleep: this returns as soon as the computer is awake again.
async fn woke(pause: Duration) {
    let end = Instant::now() + pause;
    let mut wall = SystemTime::now();
    while let Some(left) = end.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) {
        tokio::time::sleep(left.min(Duration::from_secs(1))).await;
        if slept(&mut wall) {
            return;
        }
    }
}

/// The wall clock ran on while this process stood still: the computer was asleep.
fn slept(wall: &mut SystemTime) -> bool {
    let gap = wall.elapsed().unwrap_or_default();
    *wall = SystemTime::now();
    gap > Duration::from_secs(8)
}

async fn line(home: &str, me: &Address, conn: &Arc<Conn>) -> anyhow::Result<()> {
    let ws = home.trim_end_matches('/').replacen("http", "ws", 1);
    let mut req = format!("{ws}/r/{}/host", me.id).into_client_request()?;
    req.headers_mut().insert("authorization", format!("Bearer {}", me.key).parse()?);
    let dial = tokio_tungstenite::connect_async(req);
    let (mut ws, _) = match tokio::time::timeout(Duration::from_secs(15), dial).await {
        Err(_) => anyhow::bail!("no answer"),
        Ok(Err(tokio_tungstenite::tungstenite::Error::Http(r))) => anyhow::bail!("{}", r.body().as_deref().map(String::from_utf8_lossy).filter(|b| b.len() < 80 && !b.contains('<')).map_or_else(|| r.status().to_string(), |b| b.into_owned())),
        Ok(r) => r?,
    };
    conn.tell(Event::Line(true, String::new()));
    let (out, mut queue) = mpsc::unbounded_channel::<Message>();
    let mut peers: HashMap<u32, Peer> = HashMap::new();
    // Left messages go in one at a time, in the order they were left.
    let (post, mut letters) = mpsc::unbounded_channel::<(Value, String)>();
    let mail = {
        let (conn, out) = (conn.clone(), out.clone());
        tokio::spawn(async move {
            while let Some((n, d)) = letters.recv().await {
                let (who, d) = d.split_once('.').unwrap_or_default();
                if let Some(m) = conn.key(who).and_then(|k| open_mail(&k, &B64.decode(d).ok()?)) {
                    conn.mail(who, m).await;
                }
                // Delivered, or not ours to read: either way it need not wait any longer.
                let _ = out.send(Message::text(json!({ "t": "got", "n": n }).to_string()));
            }
        })
    };
    let _stop = Stop(mail.abort_handle());
    let mut beat = tokio::time::interval(BEAT);
    let mut look = tokio::time::interval(Duration::from_secs(1));
    look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let (mut wall, mut heard) = (SystemTime::now(), Instant::now());
    loop {
        tokio::select! {
            m = ws.next() => match m {
                None => return Ok(()),
                Some(Err(e)) => return Err(e.into()),
                Some(Ok(m)) => {
                    heard = Instant::now();
                    match m {
                        Message::Binary(b) => if let Some((c, f)) = b.split_at_checked(4) {
                            frame(conn, &out, &mut peers, u32::from_be_bytes(c.try_into()?), f);
                        },
                        Message::Text(t) if t.as_str() != "q" => note(&post, &mut peers, serde_json::from_str(&t).unwrap_or(Value::Null)),
                        Message::Close(c) => anyhow::bail!("{}", c.map(|c| c.reason.to_string()).filter(|r| !r.is_empty()).unwrap_or_else(|| "closed".into())),
                        _ => {}
                    }
                }
            },
            Some(m) = queue.recv() => {
                // Whatever is ready goes out together.
                ws.feed(m).await?;
                while let Ok(m) = queue.try_recv() {
                    ws.feed(m).await?;
                }
                tokio::time::timeout(Duration::from_secs(20), ws.flush()).await??;
            }
            _ = beat.tick() => ws.send(Message::text("p")).await?,
            _ = look.tick() => {
                // After a sleep this connection is dead even if it does not know yet.
                anyhow::ensure!(!slept(&mut wall), "this computer was asleep");
                anyhow::ensure!(heard.elapsed() < BEAT + Duration::from_secs(12), "the relay went quiet");
                peers.retain(|_, p| {
                    let ok = p.seal.is_some() || p.since.elapsed() < Duration::from_secs(15);
                    if !ok {
                        let _ = out.send(Message::text(json!({ "t": "kick", "c": p.n }).to_string()));
                    }
                    ok
                });
            }
        }
    }
}

/// Word from the relay itself.
fn note(post: &mpsc::UnboundedSender<(Value, String)>, peers: &mut HashMap<u32, Peer>, v: Value) {
    let c = v["c"].as_u64().unwrap_or(0) as u32;
    match v["t"].as_str() {
        Some("peer") => {
            peers.insert(c, Peer { n: c, since: Instant::now(), who: String::new(), seal: None, parts: HashMap::new(), calls: HashMap::new() });
        }
        Some("gone") => {
            peers.remove(&c);
        }
        Some("mail") => {
            let _ = post.send((v["n"].clone(), v["d"].as_str().unwrap_or("").to_string()));
        }
        _ => {}
    }
}

/// A frame from a browser: first the handshake in the open, then only sealed requests.
fn frame(conn: &Arc<Conn>, out: &Out, peers: &mut HashMap<u32, Peer>, c: u32, f: &[u8]) {
    let Some(p) = peers.get_mut(&c) else { return };
    if let Some(seal) = p.seal.clone() {
        let Some(plain) = seal.lock().unwrap().open(f) else { return };
        if let Some((h, body)) = split(&plain) {
            request(conn, out, p, seal, h, body);
        }
        return;
    }
    let v: Value = match f.split_first() {
        Some((0, j)) => serde_json::from_slice(j).unwrap_or(Value::Null),
        _ => return,
    };
    let bytes = |k: &str| v[k].as_str().and_then(|s| B64.decode(s).ok()).unwrap_or_default();
    let n = bytes("n");
    let Ok(mine) = random::<32>() else { return };
    if n.len() != 32 {
        return;
    }
    let salt = [&n[..], &mine].concat();
    match v["t"].as_str() {
        Some("hello") => {
            let who = v["id"].as_str().unwrap_or("").to_string();
            let Some(key) = conn.key(&who) else { return plain(out, c, &json!({ "t": "no" })) };
            plain(out, c, &json!({ "t": "hi", "n": B64.encode(mine) }));
            let seal = Arc::new(Mutex::new(Seal::new(&key, &salt, "kiln to browser", "kiln to computer")));
            // Reading this proves to the browser that it reached the computer it paired with.
            sealed(out, c, &seal, &json!({ "i": 0 }), &[]);
            (p.who, p.seal) = (who, Some(seal));
        }
        Some("pair") => {
            let theirs = bytes("pub");
            let said = [b"browser", &n[..], &theirs].concat();
            let secret = match conn.pairing(|s| hmac::verify(&hmac::Key::new(hmac::HMAC_SHA256, s.as_bytes()), &said, &bytes("mac")).is_ok()) {
                Ok(s) => s,
                Err(why) => return plain(out, c, &json!({ "t": "no", "why": why })),
            };
            let made = (|| {
                let rng = SystemRandom::new();
                let ours = agreement::EphemeralPrivateKey::generate(&agreement::ECDH_P256, &rng).ok()?;
                let public = ours.compute_public_key().ok()?.as_ref().to_vec();
                let key = agreement::agree_ephemeral(ours, &agreement::UnparsedPublicKey::new(&agreement::ECDH_P256, &theirs), |z| derive(z, secret.as_bytes(), &[b"kiln device", &n, &mine])).ok()?;
                Some((public, key))
            })();
            let Some((public, key)) = made else { return plain(out, c, &json!({ "t": "no", "why": "This browser could not agree on a key. Update it and try a new link." })) };
            let ua = v["ua"].as_str().unwrap_or("");
            let Some(who) = conn.welcome(ua, &key) else { return };
            let mac = hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes()), &[b"computer", &n[..], &mine, &theirs, &public].concat());
            plain(out, c, &json!({ "t": "paired", "n": B64.encode(mine), "pub": B64.encode(&public), "mac": B64.encode(mac.as_ref()) }));
            let seal = Arc::new(Mutex::new(Seal::new(&key, &salt, "kiln to browser", "kiln to computer")));
            sealed(out, c, &seal, &json!({ "i": 0, "id": who }), &[]);
            (p.who, p.seal) = (who, Some(seal));
        }
        _ => {}
    }
}

fn request(conn: &Arc<Conn>, out: &Out, p: &mut Peer, seal: Arc<Mutex<Seal>>, h: Value, body: &[u8]) {
    let Some(i) = h["i"].as_u64().filter(|i| *i > 0) else { return };
    if h["x"] == 1 {
        p.parts.remove(&i);
        if let Some(c) = p.calls.remove(&i) {
            c.abort();
        }
        return;
    }
    p.calls.retain(|_, c| !c.is_finished());
    if p.calls.len() + p.parts.len() >= OPEN_CALLS && !p.parts.contains_key(&i) {
        return sealed(out, p.n, &seal, &json!({ "i": i, "s": 429 }), br#"{"error":"Too much at once. Try again."}"#);
    }
    let part = p.parts.entry(i).or_insert_with(|| (h.clone(), Vec::new()));
    let limit = crate::remote::body_limit(part.0["p"].as_str().unwrap_or("")).max(crate::remote::MAX_UPLOAD);
    if part.1.len() + body.len() > limit {
        p.parts.remove(&i);
        return sealed(out, p.n, &seal, &json!({ "i": i, "s": 413 }), br#"{"error":"This upload exceeds the size limit."}"#);
    }
    part.1.extend_from_slice(body);
    if h["more"] == true {
        return;
    }
    let (h, body) = p.parts.remove(&i).unwrap_or_default();
    let text = |k: &str| h[k].as_str().unwrap_or("").to_string();
    let r = Request::sealed(text("m"), text("p"), text("ct"), body, p.who.clone());
    let (conn, out, n) = (conn.clone(), out.clone(), p.n);
    let task = tokio::spawn(async move {
        let a = conn.answer(&r).await;
        let (status, kind, body) = a.parts();
        let mut left = body;
        loop {
            let (now, rest) = left.split_at(left.len().min(PIECE));
            sealed(&out, n, &seal, &json!({ "i": i, "s": status, "ct": kind, "more": !rest.is_empty() }), now);
            left = rest;
            if left.is_empty() {
                break;
            }
        }
    });
    p.calls.insert(i, task.abort_handle());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ends() -> (Seal, Seal) {
        (Seal::new(&[7; 32], &[9; 64], "a", "b"), Seal::new(&[7; 32], &[9; 64], "b", "a"))
    }

    #[test]
    fn frames_open_once_in_order_and_unchanged() {
        let (mut a, mut b) = ends();
        let (one, two, three) = (a.seal(b"one"), a.seal(b"two"), a.seal(b"three"));
        assert!(!one.windows(3).any(|w| w == b"one"), "nothing readable on the wire");
        assert_eq!(b.open(&one).unwrap(), b"one");
        assert!(b.open(&one).is_none(), "a repeat is refused");
        assert_eq!(b.open(&three).unwrap(), b"three");
        assert!(b.open(&two).is_none(), "an old frame is refused");
        let mut bent = a.seal(b"four");
        *bent.last_mut().unwrap() ^= 1;
        assert!(b.open(&bent).is_none(), "a changed frame is refused");
        let mut moved = a.seal(b"five");
        moved[8] += 1;
        assert!(b.open(&moved).is_none(), "the count is part of the seal");
        assert_eq!(b.open(&a.seal(b"six")).unwrap(), b"six", "and none of that breaks the line");
        assert!(a.open(&one).is_none(), "your own words do not come back as theirs");
        assert!(b.open(b"").is_none() && b.open(&[1; 9]).is_none());
    }

    #[test]
    fn keys_match_the_browser() {
        // From WebCrypto: HKDF-SHA256, 32 bytes, for secret 0x01 x32, salt "salt", info "kiln to browser".
        let k: String = derive(&[1; 32], b"salt", &[b"kiln to browser"]).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(k, "00e505ee2c0b04cfc40ec88f001889ba01763af683a165e050d5ad38c398cb6b");
        assert_eq!(derive(&[1; 32], b"", &[b"kiln", b" mail"]), derive(&[1; 32], b"", &[b"kiln mail"]));
    }

    /// The relay is always https in real life, but plain http in a local test: this has to be checked on its own.
    #[tokio::test]
    async fn a_secure_line_gets_as_far_as_the_network() {
        secure();
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("wss://localhost:{}/", l.local_addr().unwrap().port());
        let heard = tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            let mut b = [0u8; 3];
            tokio::io::AsyncReadExt::read_exact(&mut s, &mut b).await.unwrap();
            b
        });
        let _ = tokio::time::timeout(Duration::from_secs(5), tokio_tungstenite::connect_async(url)).await;
        assert_eq!(heard.await.unwrap()[..2], [0x16, 0x03], "a TLS hello was sent");
    }

    #[test]
    fn a_long_gap_on_the_wall_clock_is_a_sleep() {
        let mut t = SystemTime::now() - Duration::from_secs(60);
        assert!(slept(&mut t));
        assert!(!slept(&mut t), "once");
    }
}
