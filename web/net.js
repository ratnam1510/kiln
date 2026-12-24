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
  reset() { this.running = false; this.state = null; this.hash = 0; this.seq = null; this.rooms.clear(); this.id = null; this.online = true; this.running = true; this.loop(); }
  again() { this.fails = 0; this.nap?.(); this.held?.abort(); }

  /** Whether the computer itself is away, as the relay sees it. */
  get asleep() { return line?.on === false; }
  get since() { return line?.since; }

  /** Show what we last knew, for a page opened while the computer sleeps. */
  async recall() {
    if (!line || this.state) return;
    const v = await seen.get(line.pc.id, "state");
    if (!v || this.state) return;
    for (const r of (await seen.get(line.pc.id, "rooms")) || []) if (!this.rooms.has(r.id)) this.rooms.set(r.id, { ...r, started: null, ready: true });
    this.state = v; this.tell("state");
  }
  keep() {
    if (!line || this.keeping) return;
    this.keeping = setTimeout(() => {
      this.keeping = null;
      if (!this.state) return;
      seen.put(line.pc.id, "state", this.state);
      // The rooms opened last, and only their recent part.
      const last = [...this.rooms.values()].filter((r) => r.ready).slice(-6).map((r) => { const b = r.blocks.slice(-80); return { id: r.id, from: b[0]?.n ?? r.from, blocks: b, meta: r.meta, metaHash: 0 }; });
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
    this.fails = 0;
    while (this.running) {
      const held = (this.held = new AbortController()), limit = setTimeout(() => held.abort(), 45000);
      const r = this.room(), last = r?.blocks.at(-1);
      const have = { seq: this.seq, state: this.hash, room: this.id, meta: r?.metaHash || 0, from: r?.from || 0, sigs: r?.blocks.map((b) => b.sig) || [], tail: last?.kind === "says" || last?.kind === "thinks" ? last.text.length : 0 };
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
    if (v.state) {
      this.state = { ...v.state, browsers: v.browsers || [] }; this.hash = v.state_hash;
      this.tell("state");
      this.keep();
    }
    if (v.gone) { this.rooms.delete(v.gone); if (this.id === v.gone) { this.id = null; this.tell("gone", v.gone); } }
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

  act(op, v = {}) { return post("/api/action", { op, room: this.id, ...v }); }
  /** What one of the panels shows, for the open room. */
  page(page, v = {}) { return post("/api/page", { page, room: this.id, ...v }); }
  /** A file from the room's folder, whole. */
  async file(path) {
    const o = { method: "POST", body: JSON.stringify({ room: this.id, path }) };
    let r; try { r = line ? await line.fetch("/api/file", o) : await fetch("/api/file", { credentials: "same-origin", ...o }); } catch (e) { throw new Error(e.asleep ? "That works when your computer is awake." : "Can't reach your computer. Check that kiln is running."); }
    if (r.ok) return r.blob();
    throw new Error((await r.json().catch(() => ({}))).error || "That file could not be read.");
  }
  diff(id, turn) { return call(`/api/diff/${id}?turn=${turn ? 1 : 0}`); }
  pair(token) { return post("/api/pair", { token }); }
  signOut(id) { return post("/api/signout", { id }); }
  image(file) { return call("/api/image", { method: "POST", body: file, headers: { "content-type": file.type || "application/octet-stream" } }).then((v) => v.path); }
}
