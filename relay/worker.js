// kiln.jpdz.app: the website's files, and a relay that joins a browser to the computer running kiln.
//
// Both sides dial in here, so neither needs an open port. What they say to each other is encrypted end to
// end with a key made at pairing; this code sees sizes and times, never words. While the computer sleeps
// the relay keeps messages (still sealed) and hands them over when it is back.
//
// Binary frames belong to the two ends. Text frames are for the relay itself.
import { DurableObject } from "cloudflare:workers";

const FRAME = 512 * 1024;            // the ends split anything larger
const PEERS = 24;
const MAIL = 60, MAIL_SIZE = 64 * 1024, MAIL_DAYS = 7;
const FORGET_DAYS = 90;              // a computer that never comes back is forgotten
const ALIVE = 32_000;                // the host says "p" every 15 s; two misses and it is asleep

const refuse = (status, text) => new Response(text, { status });
const hash = async (s) => [...new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(s)))].map((b) => b.toString(16).padStart(2, "0")).join("");

export default {
  async fetch(req, env) {
    const url = new URL(req.url);
    if (url.pathname === "/mode.js") return new Response("export default \"relay\";\n", { headers: { "content-type": "text/javascript; charset=utf-8", "cache-control": "no-cache", "x-content-type-options": "nosniff" } });
    const m = url.pathname.match(/^\/r\/([\w-]{22})\/(host|peer)$/);
    if (!m) return env.ASSETS.fetch(req);
    if (req.headers.get("upgrade")?.toLowerCase() !== "websocket") return refuse(426, "expected a websocket");
    if (m[2] === "peer" && req.headers.get("origin") !== url.origin) return refuse(403, "wrong origin");
    const from = req.headers.get("cf-connecting-ip") || "local";
    if (env.KNOCK && !(await env.KNOCK.limit({ key: `${m[2]}:${from}` })).success) return refuse(429, "slow down");
    return env.COMPUTER.get(env.COMPUTER.idFromName(m[1])).fetch(req);
  },
};

export class Computer extends DurableObject {
  constructor(ctx, env) {
    super(ctx, env);
    this.sql = ctx.storage.sql;
    this.sql.exec("CREATE TABLE IF NOT EXISTS kv(k TEXT PRIMARY KEY, v TEXT) WITHOUT ROWID; CREATE TABLE IF NOT EXISTS mail(n INTEGER PRIMARY KEY AUTOINCREMENT, d TEXT NOT NULL, at INTEGER NOT NULL)");
    // Answered without waking this object, so a quiet connection costs nothing.
    ctx.setWebSocketAutoResponse(new WebSocketRequestResponsePair("p", "q"));
  }
  get(k) { return this.sql.exec("SELECT v FROM kv WHERE k = ?", k).toArray()[0]?.v; }
  set(k, v) { this.sql.exec("INSERT INTO kv VALUES(?, ?) ON CONFLICT(k) DO UPDATE SET v = excluded.v", k, String(v)); }

  host() {
    for (const ws of this.ctx.getWebSockets("host")) {
      const seen = Math.max(this.ctx.getWebSocketAutoResponseTimestamp(ws)?.getTime() || 0, ws.deserializeAttachment()?.at || 0);
      if (Date.now() - seen < ALIVE) return ws;
    }
    return null;
  }
  say(ws, v) { try { ws.send(JSON.stringify(v)); } catch {} }
  presence() {
    const on = !!this.host(), v = { t: "host", on, since: on ? null : +this.get("left") || null };
    for (const ws of this.ctx.getWebSockets("peer")) this.say(ws, v);
  }

  async fetch(req) {
    const side = new URL(req.url).pathname.endsWith("/host") ? "host" : "peer", now = Date.now();
    if (side === "host") {
      const key = (req.headers.get("authorization") || "").replace(/^Bearer /, "");
      if (key.length < 40) return refuse(401, "no key");
      const h = await hash(key), known = this.get("host");
      if (known && known !== h) return refuse(403, "another computer has this address");
      if (!known) this.set("host", h);
      this.set("seen", now);
      await this.ctx.storage.setAlarm(now + 86400_000);
    } else {
      if (!this.get("host")) return refuse(404, "no such computer");
      if (this.ctx.getWebSockets("peer").length >= PEERS) return refuse(429, "too many browsers");
    }
    const { 0: client, 1: server } = new WebSocketPair();
    this.ctx.acceptWebSocket(server, [side]);
    if (side === "host") {
      for (const old of this.ctx.getWebSockets("host")) if (old !== server) old.close(4000, "replaced");
      server.serializeAttachment({ side, at: now });
      for (const p of this.ctx.getWebSockets("peer")) this.say(server, { t: "peer", c: p.deserializeAttachment().c });
      for (const r of this.sql.exec("SELECT n, d FROM mail ORDER BY n")) this.say(server, { t: "mail", n: r.n, d: r.d });
      this.presence();
    } else {
      const c = (+this.get("next") || 0) % 0xfffffff0 + 1;
      this.set("next", c);
      server.serializeAttachment({ side, at: now, c });
      const host = this.host();
      this.say(server, { t: "host", on: !!host, since: host ? null : +this.get("left") || null });
      if (host) this.say(host, { t: "peer", c });
    }
    return new Response(null, { status: 101, webSocket: client });
  }

  async webSocketMessage(ws, m) {
    const me = ws.deserializeAttachment();
    if ((typeof m === "string" ? m.length : m.byteLength) > FRAME) return ws.close(1009, "too large");
    if (typeof m !== "string") {
      if (me.side === "host") {
        // [connection number, 4 bytes][frame]
        if (m.byteLength < 5) return;
        const c = new DataView(m).getUint32(0);
        const to = this.ctx.getWebSockets("peer").find((p) => p.deserializeAttachment().c === c);
        try { to?.send(m.slice(4)); } catch {}
        return;
      }
      const host = this.host();
      if (!host) return this.say(ws, { t: "host", on: false, since: +this.get("left") || null });
      const out = new Uint8Array(m.byteLength + 4);
      new DataView(out.buffer).setUint32(0, me.c); out.set(new Uint8Array(m), 4);
      try { host.send(out); } catch {}
      return;
    }
    let v; try { v = JSON.parse(m); } catch { return; }
    if (me.side === "host") {
      if (v.t === "got") this.sql.exec("DELETE FROM mail WHERE n = ?", +v.n);
      if (v.t === "kick") this.ctx.getWebSockets("peer").find((p) => p.deserializeAttachment().c === v.c)?.close(4001, "not known");
      if (v.t === "bye") this.leave(ws);
      return;
    }
    if (v.t === "host?") { const on = !!this.host(); this.say(ws, { t: "host", on, since: on ? null : +this.get("left") || null }); }
    if (v.t === "mail" && typeof v.d === "string") {
      const { c } = this.sql.exec("SELECT COUNT(*) c FROM mail").one();
      if (v.d.length > MAIL_SIZE) return this.say(ws, { t: "refused", id: v.id, why: "That message is too long to hold until your computer wakes." });
      if (c >= MAIL) return this.say(ws, { t: "refused", id: v.id, why: "Too many messages are already waiting for your computer." });
      const { n } = this.sql.exec("INSERT INTO mail(d, at) VALUES(?, ?) RETURNING n", v.d, Date.now()).one();
      this.say(ws, { t: "held", id: v.id, n });
      const host = this.host();
      if (host) this.say(host, { t: "mail", n, d: v.d });
    }
    if (v.t === "unmail") { this.sql.exec("DELETE FROM mail WHERE n = ?", +v.n); this.say(ws, { t: "unheld", id: v.id }); }
  }

  leave(ws) {
    this.set("left", Date.now());
    ws.serializeAttachment({ side: "host", at: 0 });
    try { ws.close(1000, "bye"); } catch {}
    this.presence();
  }
  webSocketClose(ws) {
    const me = ws.deserializeAttachment();
    if (me?.side === "peer") { const h = this.host(); if (h) this.say(h, { t: "gone", c: me.c }); return; }
    if (me?.at === 0) return;
    if (!this.ctx.getWebSockets("host").some((o) => o !== ws && this.host() === o)) { this.set("left", Date.now()); ws.serializeAttachment({ side: "host", at: 0 }); this.presence(); }
  }
  webSocketError(ws) { this.webSocketClose(ws); }

  async alarm() {
    const now = Date.now();
    if (this.host()) this.set("seen", now);
    this.sql.exec("DELETE FROM mail WHERE at < ?", now - MAIL_DAYS * 86400_000);
    if (now - (+this.get("seen") || 0) > FORGET_DAYS * 86400_000) { for (const w of this.ctx.getWebSockets()) w.close(1000, "forgotten"); return this.ctx.storage.deleteAll(); }
    await this.ctx.storage.setAlarm(now + 86400_000);
  }
}
