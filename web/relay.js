// The browser's end of the line through kiln.jpdz.app. Requests and answers are sealed here with a key only
// this browser and your computer have, so the relay in between carries them without being able to read them.
// The matching half is src/relay.rs.

const S = crypto.subtle, te = new TextEncoder(), td = new TextDecoder();
const b64 = (b) => btoa(String.fromCharCode(...new Uint8Array(b))).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
const un64 = (s) => Uint8Array.from(atob(s.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));
const join = (...a) => { const p = a.map((x) => (typeof x === "string" ? te.encode(x) : new Uint8Array(x))), o = new Uint8Array(p.reduce((n, x) => n + x.length, 0)); let i = 0; for (const x of p) { o.set(x, i); i += x.length; } return o; };
const rand = (n) => crypto.getRandomValues(new Uint8Array(n));
const aes = (key, salt, info, use) => S.deriveKey({ name: "HKDF", hash: "SHA-256", salt, info: te.encode(info) }, key, { name: "AES-GCM", length: 256 }, false, use);
const PIECE = 256 * 1024;

/* ---- what this browser remembers ------------------------------------------ */
// Keys are kept in a form scripts can use but not read out.
const db = () => new Promise((ok, no) => {
  const r = indexedDB.open("kiln", 1);
  r.onupgradeneeded = () => { r.result.createObjectStore("computers", { keyPath: "id" }); r.result.createObjectStore("seen"); };
  r.onsuccess = () => ok(r.result); r.onerror = () => no(r.error);
});
async function tx(store, mode, f) {
  const d = await db();
  try { return await new Promise((ok, no) => { const t = d.transaction(store, mode), q = f(t.objectStore(store)); t.oncomplete = () => ok(q?.result); t.onerror = t.onabort = () => no(t.error); }); } finally { d.close(); }
}
export const computers = {
  all: () => tx("computers", "readonly", (s) => s.getAll()).catch(() => []),
  put: (c) => tx("computers", "readwrite", (s) => s.put(c)),
  drop: async (id) => { await tx("computers", "readwrite", (s) => s.delete(id)); await tx("seen", "readwrite", (s) => s.delete(IDBKeyRange.bound([id], [id, []]))).catch(() => {}); },
};
/** The last thing kiln showed, so there is something to read while the computer sleeps. */
export const seen = {
  get: (id, k) => tx("seen", "readonly", (s) => s.get([id, k])).catch(() => undefined),
  put: (id, k, v) => tx("seen", "readwrite", (s) => s.put(v, [id, k])).catch(() => {}),
};

/* ---- the sealed line ------------------------------------------------------ */
class Seal {
  constructor(out, back) { this.out = out; this.back = back; this.sent = 0; this.seen = 0; this.lane = Promise.resolve(); this.lane2 = Promise.resolve(); }
  static async from(key, salt) { return new Seal(await aes(key, salt, "kiln to computer", ["encrypt"]), await aes(key, salt, "kiln to browser", ["decrypt"])); }
  head(n) { const h = new Uint8Array(9); h[0] = 1; new DataView(h.buffer).setBigUint64(1, BigInt(n)); return h; }
  iv(n) { const v = new Uint8Array(12); new DataView(v.buffer).setBigUint64(4, BigInt(n)); return v; }
  /** Sealing takes a moment; the lane keeps frames in the order they were counted. */
  seal(plain, send) {
    const n = ++this.sent, h = this.head(n), done = S.encrypt({ name: "AES-GCM", iv: this.iv(n), additionalData: h }, this.out, plain);
    return (this.lane = this.lane.then(async () => send(join(h, await done))));
  }
  open(f, take) {
    this.lane2 = this.lane2.then(async () => {
      const h = f.slice(0, 9), n = Number(new DataView(h.buffer).getBigUint64(1));
      if (h[0] !== 1 || n <= this.seen) return;
      let p; try { p = new Uint8Array(await S.decrypt({ name: "AES-GCM", iv: this.iv(n), additionalData: h }, this.back, f.slice(9))); } catch { return; }
      this.seen = n;
      const k = new DataView(p.buffer).getUint32(0);
      take(JSON.parse(td.decode(p.subarray(4, 4 + k))), p.subarray(4 + k));
    }).catch(() => {});
  }
}

const err = (text, more) => Object.assign(new Error(text), more);
const away = () => err("Your computer is asleep or offline.", { offline: true, asleep: true });

/** One computer, reached through the relay. Looks like `fetch` to the rest of the page. */
export class Line extends EventTarget {
  /** Whether the computer is on the line: `null` until the relay has said. */
  on = null; since = null; calls = new Map(); next = 0;
  constructor(computer) { super(); this.pc = computer; }
  tell(type, detail) { this.dispatchEvent(new CustomEvent(type, { detail })); }

  /** Resolves when sealed requests can go, or rejects saying why not. */
  ready() {
    if (this.seal) return Promise.resolve();
    return (this.opening ||= this.dial(async (send, n) => { send({ t: "hello", id: this.pc.me, n: b64(n) }); }).finally(() => { this.opening = null; }));
  }
  drop(why) {
    const ws = this.ws; this.ws = this.seal = null; clearInterval(this.beat);
    try { ws?.close(); } catch {}
    this.fail?.(why || away()); for (const c of this.calls.values()) c.no(why || away());
    this.calls.clear();
  }

  dial(open, pairing) {
    return new Promise((ok, no) => {
      this.drop();
      const ws = (this.ws = new WebSocket(`${location.origin.replace(/^http/, "ws")}/r/${this.pc.id}/peer`)), n = rand(32);
      ws.binaryType = "arraybuffer";
      let done = false;
      const end = (e) => { if (!done) { done = true; clearTimeout(slow); this.fail = null; e ? no(e) : ok(); } };
      const slow = setTimeout(() => { end(err("Can't reach your computer.", { offline: true })); if (this.ws === ws) this.drop(); }, 12000);
      this.fail = (e) => end(e);
      const plain = (v) => ws.send(join(new Uint8Array([0]), JSON.stringify(v)));
      ws.onclose = (e) => { end(e.code === 4001 ? err("signed out", { status: 401 }) : err(navigator.onLine === false ? "This device is offline." : "Can't reach kiln.jpdz.app.", { offline: true })); if (this.ws === ws) this.drop(err("The line dropped.", { offline: true })); };
      ws.onmessage = async ({ data }) => {
        if (this.ws !== ws) return;
        this.heard = Date.now();
        if (typeof data === "string") {
          if (data === "q") return;
          const v = JSON.parse(data);
          if (v.t === "host") {
            const was = this.on; this.on = v.on; this.since = v.since;
            if (was !== v.on) this.tell("presence");
            if (v.on && !this.seal && !this.greeted) { this.greeted = true; try { await open(plain, n); } catch (e) { end(e); } }
            if (!v.on) { this.greeted = false; this.seal = null; for (const c of this.calls.values()) c.no(away()); this.calls.clear(); end(away()); }
          } else this.tell("mail", v);
          return;
        }
        // One at a time: a sealed frame can arrive while the key it needs is still being worked out.
        lane = lane.then(() => take(new Uint8Array(data)));
      };
      let lane = Promise.resolve();
      const take = async (f) => {
        if (this.ws !== ws) return;
        if (f[0] === 1) { this.seal?.open(f, (h, body) => { if (h.i === 0) { this.id0?.(h); return end(); } this.take(h, body); }); return; }
        const v = JSON.parse(td.decode(f.subarray(1)));
        if (v.t === "no") return end(err(v.why || "signed out", { status: 401, why: v.why }));
        try {
          if (v.t === "hi" && !pairing) this.seal = await Seal.from(this.pc.key, join(n, un64(v.n)));
          if (v.t === "paired" && pairing) this.seal = await pairing(v, n);
        } catch (e) { end(e); }
      };
      this.greeted = false;
      clearInterval(this.beat);
      this.beat = setInterval(() => {
        if (ws.readyState !== 1) return;
        if (Date.now() - this.heard > 40000) return this.drop(err("The line went quiet.", { offline: true }));
        ws.send("p");
        // While someone is looking, notice within seconds that the computer went to sleep.
        if (!document.hidden && this.on) ws.send('{"t":"host?"}');
      }, 12000);
      this.heard = Date.now();
    });
  }

  take(h, body) {
    const c = this.calls.get(h.i);
    if (!c) return;
    c.parts.push(body.slice());
    if (h.more) return;
    this.calls.delete(h.i);
    c.ok(new Response([204, 304].includes(h.s) ? null : new Blob(c.parts), { status: h.s, headers: { "content-type": h.ct || "application/json" } }));
  }

  /** `fetch`, over the line. */
  async fetch(path, { method = "GET", body, headers = {}, signal } = {}) {
    if (signal?.aborted) throw err("stopped", { name: "AbortError" });
    if (this.on === false && this.ws) { this.say({ t: "host?" }); throw away(); }
    await this.ready();
    const i = ++this.next, seal = this.seal, ws = this.ws, bytes = body == null ? new Uint8Array() : typeof body === "string" ? te.encode(body) : new Uint8Array(await body.arrayBuffer());
    if (!seal) throw away();
    return new Promise((ok, no) => {
      this.calls.set(i, { ok, no, parts: [] });
      signal?.addEventListener("abort", () => { if (this.calls.delete(i)) { this.send(seal, ws, { i, x: 1 }); no(err("stopped", { name: "AbortError" })); } }, { once: true });
      let at = 0;
      do { const piece = bytes.subarray(at, at + PIECE); at += PIECE; this.send(seal, ws, at <= PIECE ? { i, m: method, p: path, ct: headers["content-type"], more: at < bytes.length } : { i, more: at < bytes.length }, piece); } while (at < bytes.length);
    });
  }
  send(seal, ws, head, body = new Uint8Array()) {
    const h = te.encode(JSON.stringify(head)), n = new Uint8Array(4); new DataView(n.buffer).setUint32(0, h.length);
    seal.seal(join(n, h, body), (f) => { if (ws.readyState === 1) ws.send(f); });
  }
  say(v) { if (this.ws?.readyState === 1) this.ws.send(JSON.stringify(v)); }

  /** Leave a message with the relay for when the computer wakes. It is sealed like everything else. */
  async leave(id, v) {
    const iv = rand(12), k = await aes(this.pc.key, new Uint8Array(), "kiln mail", ["encrypt"]);
    const d = await S.encrypt({ name: "AES-GCM", iv, additionalData: te.encode("kiln mail") }, k, te.encode(JSON.stringify({ ...v, id, at: Math.floor(Date.now() / 1000) })));
    if (this.ws?.readyState !== 1) throw err("You're offline too. Try again when you have a connection.", { offline: true });
    const word = `${this.pc.me}.${b64(join(iv, d))}`;
    return new Promise((ok, no) => {
      const t = setTimeout(() => { this.removeEventListener("mail", on); no(err("kiln.jpdz.app did not take the message. Try again.")); }, 8000);
      const on = ({ detail: m }) => { if (m.id !== id) return; clearTimeout(t); this.removeEventListener("mail", on); m.t === "held" ? ok(m.n) : no(err(m.why)); };
      this.addEventListener("mail", on);
      this.say({ t: "mail", id, d: word });
    });
  }
  unleave(n) { this.say({ t: "unmail", n }); }
}

/** Pair with the computer a link names. The secret proves each side to the other and is used up. */
export async function pair(id, secret) {
  const line = new Line({ id }), mac = await S.importKey("raw", te.encode(secret), { name: "HMAC", hash: "SHA-256" }, false, ["sign", "verify"]);
  const ours = await S.generateKey({ name: "ECDH", namedCurve: "P-256" }, false, ["deriveBits"]), pub = new Uint8Array(await S.exportKey("raw", ours.publicKey));
  let key, me;
  line.id0 = (h) => { me = h.id; };
  await line.dial(async (send, n) => send({ t: "pair", n: b64(n), pub: b64(pub), ua: navigator.userAgent, mac: b64(await S.sign("HMAC", mac, join("browser", n, pub))) }), async (v, n) => {
    const theirs = un64(v.pub), m = un64(v.n);
    if (!(await S.verify("HMAC", mac, un64(v.mac), join("computer", n, m, pub, theirs)))) throw err("That wasn't your computer answering. Make a new link and try again.");
    const z = await S.deriveBits({ name: "ECDH", public: await S.importKey("raw", theirs, { name: "ECDH", namedCurve: "P-256" }, false, []) }, ours.privateKey, 256);
    const raw = await S.deriveBits({ name: "HKDF", hash: "SHA-256", salt: te.encode(secret), info: join("kiln device", n, m) }, await S.importKey("raw", z, "HKDF", false, ["deriveBits"]), 256);
    key = await S.importKey("raw", raw, "HKDF", false, ["deriveKey"]);
    return Seal.from(key, join(n, m));
  });
  line.pc = { id, me, key, name: "Computer", at: Date.now() };
  await computers.put(line.pc);
  return line;
}
