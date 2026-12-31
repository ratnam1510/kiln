// The line to kiln. One call waits for news and brings back only what changed: rooms, blocks, or the
// words added to a reply. It works over any link, survives sleep and tunnels, and picks up where it left off.

import { seen } from "./relay.js";

const wait = (ms) => new Promise((r) => setTimeout(r, ms));

const pictures = new Map();
/** An address an <img> can show. Through the relay a picture is fetched sealed, like everything else. */
export function picture(room, n) {
  const path = `/api/image/${room}?n=${n}`;
  if (!line) return Promise.resolve(path);
  if (!pictures.has(path)) pictures.set(path, line.fetch(path).then((r) => { if (!r.ok) throw new Error("gone"); return r.blob(); }).then((b) => URL.createObjectURL(b)).catch((e) => { pictures.delete(path); throw e; }));
  return pictures.get(path);
}

/** The same check kiln computes, over UTF-16, to know a text was put together correctly. */
export function fingerprint(s) {
  let h = 0x811c9dc5;
  for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 0x01000193);
  return h >>> 0;
}

/** The line to a computer through kiln.jpdz.app, or nothing when kiln itself serves this page. */
let line = null;
/** A name for something that must happen once, however many times it has to be asked for. */
export const name = () => [...crypto.getRandomValues(new Uint8Array(12))].map((b) => b.toString(16).padStart(2, "0")).join("");
export const use = (l) => { line = l; };

async function call(path, options = {}) {
  let r;
  try { r = line ? await line.fetch(path, options) : await fetch(path, { credentials: "same-origin", ...options }); }
  catch (e) {
    if (e.status === 401) throw e;
    throw Object.assign(new Error(line && e.message && e.name !== "AbortError" ? e.message : "Can't reach your computer. Check that kiln is running."), { offline: true, asleep: e.asleep, aborted: e.name === "AbortError" });
  }
  const v = await r.json().catch(() => ({}));
  if (r.ok) return v;
  throw Object.assign(new Error(v.error || (r.status >= 500 ? "Can't reach your computer. Check that kiln is running." : `kiln answered ${r.status}`)), { status: r.status, offline: r.status >= 500 });
}
const post = (path, v, signal) => call(path, { method: "POST", body: JSON.stringify(v), signal });

export class Kiln extends EventTarget {
  state = null; hash = 0; seq = null; me = ""; readonly = false;
  rooms = new Map();           // what we hold of each room we have opened
  briefs = new Map();          // each room's line in the list: its last steps, and what it is up to
  skew = 0;                    // how far the computer's clock is ahead of this one, in ms
  id = null;                   // the room on screen
  online = true;

  tell(type, detail) { this.dispatchEvent(new CustomEvent(type, { detail })); }
  room(id = this.id) { return this.rooms.get(id); }

  start() {
    if (this.running) return;
    this.running = true;
    this.loop();
    // A phone that wakes finds its old connection dead: start a fresh one at once.
    document.addEventListener("visibilitychange", () => { if (!document.hidden) this.again(); });
    addEventListener("online", () => this.again());
    addEventListener("pageshow", (e) => { if (e.persisted) this.again(); });
    line?.addEventListener("presence", () => { if (line.on) this.again(); this.tell("line"); });
  }
  stop() { this.running = false; this.held?.abort(); }
  /** Start over with another computer. */
  reset() { this.running = false; this.state = null; this.hash = 0; this.seq = null; this.rooms.clear(); this.briefs.clear(); this.id = null; this.online = true; this.running = true; this.loop(); }
  again() { this.fails = 0; this.nap?.(); this.held?.abort(); }

  /** Whether the computer itself is away, as the relay sees it. */
  get asleep() { return line?.on === false; }
  get since() { return line?.since; }

  /** Show what we last knew, for a page opened while the computer sleeps. */
  async recall() {
    if (!line || this.state) return;
    const v = await seen.get(line.pc.id, "state");
    if (!v || this.state) return;
    for (const [k, b] of (await seen.get(line.pc.id, "briefs")) || []) if (!this.briefs.has(k)) this.briefs.set(k, { ...b, sig: 0 });
    for (const r of (await seen.get(line.pc.id, "rooms")) || []) if (!this.rooms.has(r.id)) this.rooms.set(r.id, { ...r, started: null, ready: true });
    this.state = v; this.tell("state");
  }
  keep() {
    if (!line || this.keeping) return;
    this.keeping = setTimeout(() => {
      this.keeping = null;
      if (!this.state) return;
      seen.put(line.pc.id, "state", this.state);
      seen.put(line.pc.id, "briefs", [...this.briefs]);
      // The rooms opened last, and only their recent part.
      const last = [...this.rooms.values()].filter((r) => r.ready).slice(-6).map((r) => { const b = r.blocks.slice(-80); return { id: r.id, from: b[0]?.n ?? r.from, blocks: b, meta: r.meta, metaHash: 0, steps: r.steps }; });
      seen.put(line.pc.id, "rooms", last);
    }, 1500);
  }

  /** Show another room; its news arrives with the next answer. */
  open(id) {
    if (this.id === id) return;
    this.id = id;
    if (id && !this.rooms.has(id)) this.rooms.set(id, { id, from: 0, blocks: [], meta: null, metaHash: 0 });
    this.again();
  }

  async loop() {
    const mine = (this.turn = (this.turn || 0) + 1); this.fails = 0;
    while (this.running && this.turn === mine) {
      const held = (this.held = new AbortController()), limit = setTimeout(() => held.abort(), 45000);
      const r = this.room(), last = r?.blocks.at(-1);
      const have = { seq: this.seq, state: this.hash, room: this.id, meta: r?.metaHash || 0, from: r?.from || 0, sigs: r?.blocks.map((b) => b.sig) || [], tail: last?.kind === "says" || last?.kind === "thinks" ? last.text.length : 0, briefs: this.lists === false ? undefined : Object.fromEntries([...this.briefs].map(([k, b]) => [k, b.sig])), trace: r?.trace ? [r.trace.first, r.trace.pieces.map((p) => p.sig)] : [0, []] };
      const asked = this.id;
      try {
        const v = await post("/api/sync", have, held.signal);
        this.fails = 0;
        if (!this.online) { this.online = true; this.tell("line"); }
        this.take(v, asked);
      } catch (e) {
        if (e.status === 401) { this.running = false; this.tell("signedout"); }
        else if (!e.aborted) {
          this.fails++;
          if ((this.fails > 1 || e.asleep) && this.online) { this.online = false; this.tell("line"); }
          if (e.asleep) this.recall();
          // The relay says when the computer is back, so there is no need to keep knocking.
          await Promise.race([wait(e.asleep ? 25000 : Math.min(8000, 300 * 2 ** this.fails) * (.8 + Math.random() * .4)), new Promise((r) => { this.nap = r; })]);
        }
      } finally { clearTimeout(limit); }
    }
  }

  take(v, asked) {
    this.seq = v.seq; this.me = v.me; this.readonly = v.readonly;
    if (v.now) this.skew = v.now - Date.now();
    for (const [k, b] of Object.entries(v.briefs || {})) this.briefs.set(+k, { ...b.is, sig: b.sig });
    if (v.state) for (const k of this.briefs.keys()) if (!v.state.rooms.some((r) => r.id === k)) this.briefs.delete(k);
    if (v.state) {
      this.state = { ...v.state, browsers: v.browsers || [] }; this.hash = v.state_hash;
      this.tell("state");
      this.keep();
    } else if (v.briefs) { this.tell("briefs"); this.keep(); }
    if (v.gone) { this.rooms.delete(v.gone); if (this.id === v.gone) { this.id = null; if (this.lists === false) this.running = false; this.tell("gone", v.gone); } }
    const u = v.room, r = u && this.rooms.get(u.id);
    if (!r) return;
    if (u.fresh) { r.blocks = u.blocks; r.from = u.from; }
    else for (const b of u.blocks) {
      const i = b.n - r.from, had = r.blocks[i];
      if (b.add === undefined) { r.blocks[i] = b; continue; }
      const text = had && had.text.length === b.at ? had.text + b.add : "";
      // If the pieces do not add up, ask for the whole text next time.
      if (fingerprint(text) === b.check) r.blocks[i] = { ...had, text, sig: b.sig };
      else if (had) r.blocks[i] = { ...had, sig: 0, text: "" };
    }
    if (u.trace) {
      const old = r.trace || { first: 0, pieces: [] }, now = new Map(u.trace.pieces.map(([k, sig, rows]) => [k, { sig, rows }])), pieces = [];
      for (let k = u.trace.first; k < u.trace.count; k++) pieces.push(now.get(k) || old.pieces[k - old.first] || { sig: 0, rows: [] });
      r.trace = { first: u.trace.first, pieces };
      r.steps = pieces.flatMap((p) => p.rows).map(([n, k, ms, l, end, at, check, tests]) => ({ n, k, s: ms / 1000, ms, l, end, at, check: !!check, tests }));
    }
    if (u.meta) { r.meta = u.meta; r.metaHash = u.meta_hash; }
    r.started = u.elapsed == null ? null : performance.now() - u.elapsed * 1000;
    r.ready = true;
    this.tell("room", { id: u.id, fresh: u.fresh, asked });
    this.keep();
  }

  async earlier(id) {
    const r = this.rooms.get(id);
    if (!r?.from || r.loading) return false;
    r.loading = true;
    try {
      const v = await call(`/api/earlier/${id}?from=${r.from}`);
      r.blocks = [...v.blocks, ...r.blocks]; r.from = v.from;
      return true;
    } finally { r.loading = false; }
  }

  /** Ask kiln to do something, once. When the answer gets lost on the way the same request is made again under
      the same name, and kiln gives the answer it had instead of doing it twice. */
  async act(op, v = {}) {
    const body = { op, room: this.id, once: name(), ...v }, safe = (this.state?.pages || 0) >= 3;
    for (let i = 0; ; i++) {
      try { return await post("/api/action", body); }
      catch (e) {
        if (!safe || !e.offline || e.asleep) throw e;
        if (i >= 3) throw Object.assign(e, { unsure: true });
        await wait(400 * 2 ** i);
      }
    }
  }
  /** What one of the panels shows, for the open room. */
  page(page, v = {}) { return post("/api/page", { page, room: this.id, ...v }); }
  /** A file from the room's folder, whole. */
  async file(path, room = this.id) {
    const o = { method: "POST", body: JSON.stringify({ room, path }) };
    let r; try { r = line ? await line.fetch("/api/file", o) : await fetch("/api/file", { credentials: "same-origin", ...o }); } catch (e) { throw new Error(e.asleep ? "That works when your computer is awake." : "Can't reach your computer. Check that kiln is running."); }
    if (r.ok) return r.blob();
    throw new Error((await r.json().catch(() => ({}))).error || "That file could not be read.");
  }
  diff(id, turn) { return call(`/api/diff/${id}?turn=${turn ? 1 : 0}`); }
  pair(token) { return post("/api/pair", { token }); }
  signOut(id) { return post("/api/signout", { id }); }
  async upload(file) {
    const o = { method: "POST", body: file, headers: { "content-type": file.type || "application/octet-stream" } };
    try {
      return await call(`/api/upload?name=${encodeURIComponent(file.name || "attachment")}`, o);
    } catch (e) {
      if (e.status !== 404) throw e;
      // The hosted page and the kiln running on your computer may update at different times.
      if (file.size <= 10 * 1024 * 1024 && (/^image\/(png|jpeg|gif|webp)$/.test(file.type) || /\.(png|jpe?g|gif|webp)$/i.test(file.name))) {
        return { ...await call("/api/image", o), picture: true };
      }
      throw new Error("Update kiln on your computer to attach this file.");
    }
  }
}

/** A second line to the same computer, for the run that stands beside the first. The list of runs stays with the first. */
export class Beside extends Kiln {
  constructor(first) {
    super(); this.lists = false;
    const of = (k) => ({ get: () => first[k], set() {} });
    Object.defineProperties(this, { state: of("state"), hash: of("hash"), briefs: of("briefs"), rooms: of("rooms"), skew: of("skew"), readonly: of("readonly"), me: of("me") });
    addEventListener("online", () => this.again());
    document.addEventListener("visibilitychange", () => { if (!document.hidden) this.again(); });
  }
  open(id) {
    if (this.id === id) return;
    super.open(id);
    if (!id) { this.running = false; return; }
    if (!this.running) { this.running = true; this.loop(); }
  }
  keep() {}
  recall() {}
}
