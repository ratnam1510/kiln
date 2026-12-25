// kiln in a browser: every run drawn from what it did, the trace you can read, and the proof behind it,
// live from the computer that does the work.
import * as dots from "./dots.js";
import mode from "./mode.js";
import { Kiln, fingerprint, name, use } from "./net.js";
import { Line, computers, pair as pairThrough } from "./relay.js";
import * as tools from "./tools.js";
import { Talk, clock, code, doing, esc, files as parseDiff, guess, icon, short } from "./talk.js";

const { lamp, still, swap } = dots;
const $ = (q, el = document) => el.querySelector(q);
const root = document.documentElement;
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const wide = matchMedia("(min-width: 901px)");
const kept = (k) => localStorage.getItem(`kiln-${k}`);
const nice = (s) => (s ? s[0].toUpperCase() + s.slice(1) : "");
const plural = (n, w) => `${n} ${w}${n === 1 ? "" : "s"}`;
const count = (n) => n.toLocaleString("en-US");
const kiln = new Kiln();
let line = null; // to the computer, when this page came from kiln.jpdz.app

/* ---- runs as kiln knows them ---------------------------------------------- */
const NAMES = { claude: "Claude", codex: "Codex", agy: "Antigravity", opencode: "OpenCode", cursor: "Cursor", copilot: "Copilot", grok: "Grok" };
const nameOf = (a) => NAMES[a] || nice(a);
const rooms = () => kiln.state?.rooms || [];
/** A copy of the project is still that project: "kiln-t7" is kiln. */
const project = (r) => (brief(r)?.own ? r.dir.replace(/-t\d+(-\d+)?$/, "") : r.dir);
const byId = (id) => rooms().find((r) => r.id === +id);
const brief = (r) => kiln.briefs.get(r.id);
const works = (r) => r.state === "working" && !kiln.asleep;
let current = null; // the room on screen

function ago(t) {
  const s = Date.now() / 1000 - t;
  if (!t || s < 45) return "just now";
  if (s < 3600) return `${Math.round(s / 60)} min ago`;
  if (s < 86400) return `${Math.round(s / 3600)} h ago`;
  const d = Math.round(s / 86400);
  return d === 1 ? "yesterday" : d < 30 ? `${d} days ago` : new Date(t * 1000).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}
function since(t) {
  const s = Date.now() / 1000 - t;
  if (!t || s < 45) return "now";
  if (s < 3600) return `${Math.round(s / 60)}m`;
  if (s < 86400) return `${Math.round(s / 3600)}h`;
  return s < 6 * 86400 ? new Date(t * 1000).toLocaleDateString(undefined, { weekday: "short" }) : new Date(t * 1000).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}
const hour = (ms) => { const d = new Date(ms), today = new Date().toDateString() === d.toDateString(); return `${today ? "" : `${d.toLocaleDateString(undefined, { month: "short", day: "numeric" })}, `}${d.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}`; };

/** What a run is up to, in one mark and a few words. A finished run says what stands behind it. */
function standing(r) {
  const b = brief(r), card = kiln.state.cards?.some((c) => c.room === r.id);
  if (r.state === "approval") { const a = b?.ask; return { g: "ask", want: true, says: a && TESTS.test(a) ? "Wants to run the tests" : a ? (/^(run|edit|write|read|use|fetch|search|create|delete)\b/i.test(a) ? `Wants to ${a[0].toLowerCase()}${a.slice(1)}` : a) : `${nameOf(r.agent)} needs you` }; }
  if (card) return { g: "ask", want: true, says: "Has a question for you" };
  if (r.state === "working" && kiln.asleep) return { g: "idle", says: "Paused while your computer sleeps" };
  if (b?.circle) return { g: "stuck", want: true, says: `Same check failed ${b.circle} times` };
  if (r.state === "working") {
    if (b?.now) { const d = doing({ verb: b.now[0], detail: b.now[1] }); return { g: d.lamp, says: `${d.now}${d.what ? ` ${short(d.what).split("/").at(-1)}` : ""}` }; }
    return { g: "think", says: b?.says ? "Writing" : "Thinking" };
  }
  if (r.state === "failed") return { g: "bad", want: true, says: b?.error || "Hit a problem" };
  if (r.state === "idle") return { g: "idle", says: "Nothing asked yet" };
  if (!b) return { g: "idle", says: "Finished" };
  const p = b.proofs, bad = p.find((x) => x.end === 2 && !x.stale), t = p.find((x) => x.tests)?.tests;
  if (bad) return { g: "bad", says: bad.tests ? `${bad.tests[2]} of ${count(bad.tests[1])} tests fail` : `${bad.name} failed` };
  if (b.merged) return { g: "ok", says: "Merged" };
  if (b.proven) return { g: "ok", ready: b.edited && b.own, says: t ? `${count(t[1])} tests passed` : `${p.map((x) => x.name).join(" and ")} passed` };
  if (b.edited) return { g: "claim", says: p.some((x) => x.stale) ? "Changed after its last check" : p.length ? "Checked, no clear result" : "Says it's done. Nothing checked" };
  return { g: "claim", says: "Answered" };
}

/* ---- light and dark ------------------------------------------------------- */
const dark = () => root.dataset.theme === "dark";
function paintTheme() { $('meta[name="theme-color"]').content = dark() ? "#09090A" : "#F1F1F3"; dots.redraw(); }
function theme(t) { root.dataset.theme = t; localStorage.setItem("kiln-theme", t); paintTheme(); }
for (const b of document.querySelectorAll(".theme")) b.onclick = () => theme(dark() ? "light" : "dark");
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", (e) => { if (!kept("theme")) { root.dataset.theme = e.matches ? "dark" : "light"; paintTheme(); } });
paintTheme();
if (!/Mac|iPhone|iPad/.test(navigator.platform)) $(".cmdk").textContent = "Ctrl K";

/* ---- the list ------------------------------------------------------------- */
let many = false, titled = "kiln", unfolded = false;
const GROUPS = ["Needs you", "Ready to merge", "Working", "Finished", "Earlier"];
/** Runs by what they want from you. Side chats sit under their run; subagents only while they matter. */
function order() {
  const all = rooms(), kids = (id) => all.filter((r) => r.parent === id && (!r.helper || r.state === "working" || r.state === "approval" || r.id === current?.id)).sort((a, b) => b.updated - a.updated);
  const rank = (r, s) => (s.want ? 0 : s.ready ? 1 : works(r) ? 2 : 3);
  const top = all.filter((r) => !r.parent || !byId(r.parent)).map((r) => { const s = standing(r), own = kids(r.id), under = own.map((k) => [k, standing(k)]); return { r, s, under, g: Math.min(rank(r, s), ...under.map(([k, x]) => (x.want ? 0 : works(k) ? 2 : 3))) }; });
  top.sort((a, b) => a.g - b.g || b.r.updated - a.r.updated || b.r.id - a.r.id);
  let done = 0;
  for (const t of top) if (t.g === 3 && ++done > 6) t.g = 4;
  return top;
}
const rows = new Map(), heads = new Map();
function rowFor(r, s, child, small) {
  let el = rows.get(r.id);
  if (!el) {
    el = document.createElement("a"); el.href = `#/room/${r.id}`; el.dataset.room = r.id;
    el.innerHTML = `<span class="gl">${lamp(s.g)}</span><b></b><i class="num"></i><small></small><canvas class="tr" aria-hidden="true"></canvas>`;
    rows.set(r.id, el);
  }
  const b = brief(r), here = r.id === current?.id;
  el.className = `run ${s.want ? "want" : ""} ${child ? "child" : ""} ${small || child ? "small" : ""} ${here ? "on" : ""} ${r.unread && !here ? "unread" : ""}`;
  if (here) el.setAttribute("aria-current", "page"); else el.removeAttribute("aria-current");
  el.title = r.title;
  dots.light($("[data-g]", el), s.g);
  const put = (q, t) => { const e = $(q, el); if (e.textContent !== t) e.textContent = t; };
  put("b", r.title); put("i", works(r) ? "" : since(r.updated));
  put("small", child || !many ? s.says : `${s.says}, ${project(r)}`);
  const c = $("canvas.tr", el);
  if (b && c._sig !== b.sig) { c._sig = b.sig; const st = b.steps.map(([k, ms, l, end, check]) => ({ k, s: ms / 1000, l, end, check: !!check })); if (r.state === "approval") st.push({ k: "a", s: 6, l: 0, end: 1 }); dots.strip(c, st); }
  c.hidden = !b?.steps.length;
  return el;
}
let listed = "", placed = 0;
function list() {
  if (!kiln.state) return;
  many = new Set(rooms().filter((r) => !r.parent).map(project)).size > 1;
  const box = $("#list"), now = order(), want = [], seen = new Set();
  let last = -1;
  for (const t of now) {
    if (t.g === 4 && !unfolded && now.length > 14) { if (last !== 4) { last = 4; let b = heads.get("more"); if (!b) { b = Object.assign(document.createElement("button"), { className: "btn quiet earlier", type: "button" }); b.onclick = () => { unfolded = true; list(); }; heads.set("more", b); } b.textContent = `Show ${now.filter((x) => x.g === 4).length} earlier`; want.push(b); } if (t.r.id !== current?.id) continue; }
    else if (t.g !== last) { last = t.g; let h = heads.get(t.g); if (!h) { h = document.createElement("h2"); h.textContent = GROUPS[t.g]; heads.set(t.g, h); } want.push(h); }
    want.push(rowFor(t.r, t.s, false, t.g === 4)); seen.add(t.r.id);
    for (const [k, s] of t.under) { want.push(rowFor(k, s, true)); seen.add(k.id); }
  }
  for (const id of rows.keys()) if (!byId(id)) rows.delete(id);
  const key = want.map((e) => e.dataset.room || e.textContent).join();
  if (key !== listed) dots.glide(() => box.querySelectorAll(".run"), (e) => e.dataset.room, () => {
    const keep = new Set(want); for (const e of [...box.children]) if (!keep.has(e)) e.remove();
    want.forEach((e, i) => { if (box.children[i] !== e) box.insertBefore(e, box.children[i] || null); });
  });
  listed = key;
  if (current && placed !== current.id) { placed = current.id; rows.get(current.id)?.scrollIntoView({ block: "nearest" }); }
  if (!now.length) box.innerHTML = `<div class="none"><p>No runs yet. Start one and it opens in kiln too.</p><a class="btn main" href="#/new">Start a chat</a></div>`;
  for (const el of document.querySelectorAll(".computer")) el.textContent = kiln.state.computer.replace(/\.(local|lan)$/, "");
  const need = now.filter((t) => t.g === 0).length;
  $("#needs").hidden = !need; $("#needs").textContent = need;
  document.title = `${need ? `(${need}) ` : ""}${titled}`;
  dots.wake();
}
setInterval(list, 30000); // "3m" keeps moving

/* ---- one run -------------------------------------------------------------- */
const pane = $("#scroll");
let stuck = true; // following the newest step, until you scroll up
const toEnd = (smooth) => pane.scrollTo({ top: pane.scrollHeight, behavior: smooth && !still.matches ? "smooth" : "instant" });
const follow = () => { if (stuck) toEnd(false); else $("#latest").hidden = false; };
const talk = new Talk($("#talk"), follow, (ns, on, b) => {
  const st = kiln.room()?.shown || [], i = st.findIndex((s) => ns.includes(s.n));
  dots.pickOut($("#big"), on && i >= 0 ? i : null);
  if (on && b && doing(b).icon === "pencil") openFile(b.detail);
});
pane.addEventListener("scroll", () => { if (!current) return; stuck = pane.scrollHeight - pane.scrollTop - pane.clientHeight < 90; if (stuck) $("#latest").hidden = true; }, { passive: true });
new ResizeObserver(() => { if (stuck && current) toEnd(false); }).observe($("#talk").parentElement);
$("#latest").onclick = () => { stuck = true; toEnd(true); $("#latest").hidden = true; };
$("#older").onclick = async () => {
  const was = pane.scrollHeight - pane.scrollTop, r = kiln.room();
  try { await kiln.earlier(r.id); } catch (e) { return toast(e.message); }
  if (kiln.room() !== r) return;
  talk.clear(); talk.show(r, true); $("#older").hidden = !r.from;
  pane.scrollTop = pane.scrollHeight - was;
};

function openRoom(r) {
  const same = current?.id === r.id;
  current = r;
  kiln.open(r.id);
  if (!same) {
    placed = 0; stuck = true; sent = null; waved = 0;
    $("#text").value = kept(`draft-${r.id}`) || ""; pics = []; drawPics(); slash.hide();
    talk.clear(); for (const q of ["#ask", "#plan", "#queue", "#claim", "#drive", "#away", "#cards"]) { $(q).replaceChildren(); delete $(q).dataset.is; }
    $("#older").hidden = true; $("#latest").hidden = true; asked = ""; delete $("#facts").dataset.is; delete $("#proofs").dataset.is;
    if (kiln.room().ready) drawRoom(true); else { $("#talk").innerHTML = `<div class="loading" aria-label="Loading"><i></i><i></i><i></i></div>`; $("#shape").hidden = true; }
    dropDiff();
  }
  head(); composer(); drawCards(); drawProof();
}

function head() {
  const r = current, k = kiln.room(r.id), m = k?.meta;
  $("#room-h").textContent = $("#whose").textContent = r.title;
  const s = kiln.asleep ? "Asleep" : { approval: "Waits for you", working: m?.starting ? "Waking up" : "Working", failed: "Hit a problem", idle: "Ready when you are" }[r.state] || (standing(r).want || brief(r)?.proofs.length || brief(r)?.edited ? standing(r).says : "Finished");
  const [used, size] = m?.context || [], money = m?.spend >= .01 ? `$${m.spend.toFixed(2)}` : "";
  const bits = [`<b>${esc(nameOf(r.agent))}</b>`, `<span id="clock">${s}</span>`, money ? `<span title="At API list prices">${money}</span>` : "", size ? `<span>${Math.round(used / size * 100)}% of context</span>` : "", `<span class="dir">${icon(m?.own ? "branch" : "folder")}${esc(m?.branch ? `${project(r)}, ${m.branch}` : r.dir)}</span>`].filter(Boolean).join("");
  if ($("#facts").dataset.is !== bits) { $("#facts").dataset.is = bits; $("#facts").innerHTML = bits; }
  tick();
}
function tick() {
  const r = kiln.room(), el = $("#clock");
  if (current?.state === "working" && r?.started != null && !kiln.asleep && el) el.textContent = `Working ${clock((performance.now() - r.started) / 1000)}`;
}
setInterval(tick, 500);

/* ---- its shape ------------------------------------------------------------ */
let waved = 0;
function drawShape() {
  const r = kiln.room(), m = r.meta;
  // An older kiln keeps no trace: read what can be told from the steps this page holds.
  let st = r.steps || r.blocks.filter(Boolean).map(guess).filter(Boolean);
  if (m.busy && !m.asks.length && st.at(-1)?.k === "t" && !st.at(-1).ms) st = [...st.slice(0, -1), { ...st.at(-1), end: 0 }];
  if (m.asks.length) st = [...st, { k: "a", s: 3, ms: 0, l: 0, end: 1, n: -1 }];
  $("#k-ask").hidden = !m.asks.length;
  const key = st.map((s) => `${s.n}${s.ms}${s.l}${s.end}`).join(), big = $("#big");
  $("#shape").hidden = st.filter((s) => s.k !== "u").length < 2;
  const wave = waved !== r.id && !$("#shape").hidden;
  if (r.shapeKey !== key || wave) { r.shapeKey = key; r.shown = st; dots.strip(big, st, wave); }
  if (wave) waved = r.id;
  const first = st.find((s) => s.at); $("#began").textContent = first ? hour(first.at) : "";
}
const big = $("#big"), WORD = { r: "Looked", e: "Edited", x: "Ran", t: "Thought", a: "Waits for you", u: "You", o: "Step" };
/** Where the run is now, and the stretch that goes round in circles. */
big.onlaid = () => {
  const m = big._map, r = kiln.room(), x0 = big.offsetLeft; if (!m || !r?.meta) return;
  const end = Math.min(m.end, big.clientWidth), n = $("#nowline"), o = $("#round"), c = r.meta.circle;
  n.hidden = !r.meta.busy || m.from < m.over; n.style.left = `${x0 + end + 4}px`;
  const st = r.shown || [], a = c ? st.findIndex((s) => s.n === c.from) : -1, col = a < 0 ? -1 : m.K.findIndex((k) => k.to >= a) - m.from;
  o.hidden = a < 0; if (a >= 0) { const from = Math.max(0, col) * m.p, to = Math.min(end, (m.K.findLastIndex((k) => k.i <= st.findLastIndex((s) => s.n === c.to)) + 1 - m.from) * m.p); o.style.left = `${x0 + from}px`; o.style.width = `${Math.max(8, to - from)}px`; }
};
let hovering = null;
big.onpointermove = (e) => {
  if (drag) { const by = Math.round((e.clientX - drag.x) / (big._map?.p || 9)); if (by !== drag.by) { drag.moved = drag.moved || Math.abs(by) > 1; dots.pan(big, by - drag.by); drag.by = by; } return; }
  const x = e.clientX - big.getBoundingClientRect().left, q = dots.under(big, x), r = kiln.room(), tip = $("#tip");
  hovering = q; if (!q) return big.onpointerleave();
  const s = r.shown[q.i], more = q.to - q.i, b = r.blocks[s.n - r.from], d = b?.kind === "tool" ? doing(b) : null, ms = r.shown.slice(q.i, q.to + 1).reduce((n, x) => n + (x.ms || 0), 0);
  tip.textContent = more ? `${plural(more + 1, "step")} of ${s.k === "e" ? "editing" : "looking"}${ms >= 1000 ? `, ${clock(ms / 1000)}` : ""}`
    : [d ? `${s.end === 0 ? d.now : d.was}${d.what ? ` ${short(d.what).slice(0, 60)}` : ""}` : WORD[s.k], ms >= 1000 ? clock(ms / 1000) : "", s.end === 2 && s.k !== "r" ? "failed" : s.check && s.end === 1 ? "passed" : s.end === 3 ? "no clear result" : ""].filter(Boolean).join(", ");
  tip.classList.add("on"); const w = tip.offsetWidth / 2; tip.style.left = `${Math.min($("#shape").clientWidth - w - 6, Math.max(w + 6, x + big.offsetLeft))}px`;
  dots.pickOut(big, q.i);
};
big.onpointerleave = () => { hovering = null; $("#tip").classList.remove("on"); dots.pickOut(big, null); };
let drag = null;
big.onpointerdown = (e) => { if (big._map?.over) { drag = { x: e.clientX, by: 0 }; big.setPointerCapture(e.pointerId); } };
big.onpointerup = big.onpointercancel = () => { const d = drag; drag = null; if (d?.moved) big._held = performance.now(); };
big.addEventListener("wheel", (e) => { const d = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : 0; if (d && dots.pan(big, -d / 9)) e.preventDefault(); }, { passive: false });
big.onclick = (e) => { if (performance.now() - (big._held || 0) < 250) return; const q = dots.under(big, e.clientX - big.getBoundingClientRect().left), s = q && kiln.room().shown[q.i]; if (!s) return; s.k === "a" ? toEnd(true) : jump(current.id, s.n, true); };

const stat = (a, d) => `<span class="plus">+${count(a)}</span> <span class="minus">\u2212${count(d)}</span>`;
function drawRoom(fresh) {
  const r = kiln.room();
  if (!r?.ready || r.id !== current?.id) return;
  r.skew = kiln.skew;
  if (sent && (r.blocks.some((b) => b?.n >= sent.from && b.kind === "user") || r.meta.queue.length > sent.queue)) { sent.el.remove(); sent = null; }
  $("#talk .loading")?.remove();
  talk.show(r, fresh);
  if (!r.blocks.length && !sent) $("#talk").innerHTML = `<p class="empty">Tell ${esc(nameOf(current.agent))} what you'd like done.</p>`; else $("#talk .empty")?.remove();
  if (sent) $("#talk").append(sent.el);
  $("#older").hidden = !r.from;
  drawShape(); settleLeft();
  drawAsk(r.meta); drawPlan(r.meta); drawQueue(r.meta); drawDrive(r.meta); drawCards(); drawClaim(r.meta); drawProof(); head(); composer(); drawAway();
  follow(); dots.wake();
}

/* ---- a decision ----------------------------------------------------------- */
let asked = "";
const TESTS = /^[^|;&]*\b(cargo (test|nextest)|pytest|vitest|jest|(npm|pnpm|yarn|bun) (run )?test|go test|make test|swift test)\b/;
/** kiln's own words for each choice, made plain where they are known, with what "always" covers spelled out. */
function choice(c, permission) {
  const every = c.label.match(/^always (?:allow )?(\w+) here$/i);
  if (every) return { ...c, text: `Always allow ${every[1]} here`, fine: `Every ${every[1]} step in this room will then run without asking.`, rank: 3 };
  if (permission && /everything|full access/i.test(c.label)) return { ...c, text: nice(c.label), fine: "No more questions here: commands run and files change without asking.", rank: 4, sure: true };
  if (permission && /^always$/i.test(c.label)) return { ...c, text: "Always allow", fine: "The agent decides how much this covers.", rank: 3 };
  if (permission && c.allow) return { ...c, text: "Allow", rank: 1 };
  if (permission && (c.key === "n" || /^(deny|no|reject|decline)/i.test(c.label))) return { ...c, text: nice(c.label), rank: 0 };
  return { ...c, text: nice(c.label), rank: 2 };
}
const keyBtn = (c, k) => `<button type="button" class="btn ${k}" data-key="${esc(c.key)}" ${c.fine ? `title="${esc(c.fine)}"` : ""}>${esc(c.text)}<kbd>${esc(c.key.toUpperCase())}</kbd></button>`;
function sides(q) { const cs = q.choices.map((c) => choice(c, q.permission)), no = cs.find((c) => c.rank === 0), yes = cs.find((c) => c.rank === 1); return { cs, no, yes, rest: cs.filter((c) => c !== no && c !== yes) }; }
function drawAsk(m) {
  const q = m.asks[0], box = $("#ask"), key = q ? JSON.stringify([q, m.asks.length, kiln.readonly, kiln.asleep]) : "";
  if (key === asked) return;
  asked = key;
  const old = box.firstElementChild;
  // The answered card stays for a breath, then makes room for the step it became.
  if (old) { old.inert = true; old.classList.add("shut"); setTimeout(() => old.remove(), still.matches ? 0 : 420); }
  if (slash.open) slash.look();
  if (!q) return;
  const { cs, no, yes, rest } = sides(q), detail = q.detail.trim(), told = q.permission && detail && !detail.includes("\n") && q.title.includes(detail), run = told || /^(bash|run|shell|exec)/i.test(q.title), who = nameOf(current.agent);
  const title = run && TESTS.test(detail) ? `${who} wants to run the tests` : told || /^(bash|run|shell|exec)$/i.test(q.title) ? `${who} wants to run this` : q.permission && /^(run|edit|write|read|use|fetch|search|create|delete)\b/i.test(q.title) ? `${who} wants to ${q.title[0].toLowerCase()}${q.title.slice(1)}` : nice(q.title);
  const el = document.createElement("div");
  el.className = "fold card";
  el.innerHTML = `<div><div class="ask"><div class="head">${lamp("ask", 17)}<h2>${esc(title)}</h2>${m.asks.length > 1 ? `<span class="of">1 of ${m.asks.length}</span>` : ""}</div>
    ${detail ? `<pre class="cmd ${detail.includes("\n") ? "many" : ""}" tabindex="0">${run && !detail.includes("\n") ? "<span>$ </span>" : ""}${/^@@ /m.test(detail) ? code(detail) : esc(detail)}</pre>` : ""}
    ${q.permission ? `<dl><dt>Where</dt><dd>${m.own ? "Its own copy, " : ""}${esc(m.branch ? `${project(current)}, ${m.branch}` : current.dir)}</dd></dl>` : ""}
    ${kiln.readonly ? `<p class="fine">This link is view only. Answer in kiln.</p>` : yes || no ? `<div class="do">${yes ? keyBtn(yes, "main") : ""}${no ? keyBtn(no, "") : ""}<span class="gap"></span>${rest.filter((c) => c.rank < 4).map((c) => keyBtn(c, "quiet")).join("")}</div>` : `<div class="do stack">${cs.map((c) => keyBtn(c, "")).join("")}</div>`}</div></div>`;
  el.q = q;
  if (box.children.length) box.replaceChildren(el); else { box.append(el); if (old !== el) dots.grow(el, 380); }
  dots.wake(); if (navigator.userActivation?.hasBeenActive) navigator.vibrate?.(12);
}
async function answer(key) {
  const el = $("#ask .card:not(.shut)");
  if (!el || el.busy || kiln.readonly) return;
  if (kiln.asleep) return toast("You can answer when your computer is awake.");
  const c = choice(el.q.choices.find((c) => c.key === key), el.q.permission);
  if (c.sure && !confirm(`Let ${nameOf(current.agent)} run commands and change files in this room without asking?`)) return;
  el.busy = true;
  for (const b of el.querySelectorAll("button")) b.disabled = true;
  const yes = c.allow || c.rank >= 3; if (yes) { $(".ask", el).classList.add("calm"); dots.light($("[data-g]", el), "run"); }
  try { await kiln.act("answer", { key, title: el.q.title, detail: fingerprint(el.q.detail) }); }
  catch (e) { toast(e.message); el.busy = false; $(".ask", el).classList.remove("calm"); dots.light($("[data-g]", el), "ask"); for (const b of el.querySelectorAll("button")) b.disabled = false; }
}
document.addEventListener("click", (e) => { const b = e.target.closest("#ask [data-key], #slash [data-key]"); if (b) { if (b.closest("#slash")) { write(""); slash.hide(); } answer(b.dataset.key); } });

/** Finished, but is it true? Said where the words are, with the way to find out. */
function drawClaim(m) {
  const box = $("#claim"), c = m.circle && !kiln.asleep && hushed !== `${current.id}.${m.circle.to}` ? m.circle : null, stale = m.proofs?.some((p) => p.stale), open = !m.asks.length && !current.helper;
  const unproven = open && !m.busy && m.edited && !m.proven && !c && !m.proofs.some((p) => p.end === 2 && !p.stale) && kiln.room().blocks.at(-1)?.kind !== "user";
  const key = JSON.stringify([c, unproven, stale, m.proofs?.length, kiln.readonly, m.busy]);
  if (box.dataset.is === key) return;
  box.dataset.is = key;
  const others = kiln.state.agents.filter((a) => a.id !== current.agent);
  if (c && open) box.innerHTML = `<div class="ask circle"><div class="head">${lamp("stuck", 17)}<h2>The same check has failed ${c.times} times</h2></div><pre class="cmd"><span>$ </span>${esc(c.cmd.split("\n")[0])}</pre><p class="fine">Nothing passed in between. A hint from you often breaks the loop.</p>${kiln.readonly ? "" : `<div class="do"><button class="btn main" data-c="hint">Give it a hint</button>${m.busy ? `<button class="btn" data-c="stop">Stop it</button>` : ""}${others.length ? `<button class="btn" data-c="hand">Hand it to ${esc(nameOf(others[0].id))}</button>` : ""}<span class="gap"></span><button class="btn quiet" data-c="hush">Let it carry on</button></div>`}</div>`;
  else if (unproven) box.innerHTML = `<div class="claim">${lamp("claim", 13)}<p>${stale ? "The code changed after its last check." : m.proofs.length ? "A check ran, but its result isn't clear." : "This is what it says. Nothing was run to check it."}</p>${kiln.readonly ? "" : `<button class="btn" data-c="prove">Ask for proof</button>`}</div>`;
  else return box.replaceChildren();
  dots.grow(box.firstElementChild, 320); dots.wake(); follow();
}
let hushed = "";
const PROVE = "Run the checks that cover what you changed, and show me the result. If there are none, say so.";
$("#claim").onclick = async (e) => {
  const w = e.target.closest("[data-c]")?.dataset.c, m = kiln.room()?.meta; if (!w) return;
  try {
    if (w === "hint") return $("#text").focus();
    if (w === "stop") return await kiln.act("stop");
    if (w === "hush") { hushed = `${current.id}.${m.circle.to}`; return drawClaim(m); }
    if (w === "hand") return void tools.run(`/handoff ${kiln.state.agents.find((a) => a.id !== current.agent).id}`);
    if (w === "prove") await prove();
  } catch (err) { toast(err.message); }
};
const prove = () => kiln.act("send", { text: PROVE, images: [], once: name() }).then(() => { stuck = true; });

addEventListener("keydown", (e) => {
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k" && !e.altKey && kiln.state) { e.preventDefault(); return palette(); }
  if (e.metaKey || e.ctrlKey || e.altKey || e.target.closest("input, textarea, select, [popover], dialog") || !kiln.state || route.page === "pair") return;
  const el = $("#ask .card:not(.shut)"); // the terminal's own keys
  if (el && $("#room").checkVisibility() && el.q.choices.some((c) => c.key === e.key)) { e.preventDefault(); return answer(e.key); }
  if (e.key === "/" && current) { e.preventDefault(); $("#text").focus(); return write("/", true); }
  const d = { j: 1, k: -1 }[e.key], l = [...document.querySelectorAll("#list .run")]; if (!d || !l.length) return;
  const i = l.findIndex((x) => +x.dataset.room === current?.id); go(l[(i + d + l.length) % l.length].getAttribute("href"));
});

/* ---- plan, queue, loops --------------------------------------------------- */
function drawPlan(m) {
  const p = m.plan, box = $("#plan"), left = p.some(([, s]) => s < 2), on = m.busy && !m.asks.length, key = JSON.stringify([p, on]);
  if (box.dataset.is === key) return;
  box.dataset.is = key;
  if (!p.length || (!left && !m.busy)) { box.replaceChildren(); return; }
  const done = p.filter(([, s]) => s === 2).length, shut = $("details", box)?.dataset.shut;
  box.innerHTML = `<details class="plan" ${left && !shut ? "open" : ""}><summary><b>Plan</b><span class="soft num">${done} of ${p.length} done</span>${icon("down", "chev")}</summary><ol>${p.map(([t, s]) => `<li class="s${s}"><span class="ic">${s === 2 ? icon("check", "ok") : s === 1 ? lamp(on ? "run" : m.asks.length ? "ask" : "idle", 13) : `<span class="ring"></span>`}</span><span>${esc(t)}</span></li>`).join("")}</ol></details>`;
  if (shut) box.firstChild.dataset.shut = 1;
  $("summary", box).onclick = () => { const d = box.firstChild; if (d.open) d.dataset.shut = 1; else delete d.dataset.shut; };
}
function drawQueue(m) {
  const key = JSON.stringify([m.queue, kiln.readonly]), box = $("#queue");
  if (box.dataset.is === key) return;
  const n = box.children.length; box.dataset.is = key;
  box.innerHTML = m.queue.map((q, i) => `<div class="next">${icon("clock")}<span><i>Next:</i> ${esc(q.text)}</span>${kiln.readonly ? "" : `<button type="button" class="round" data-unqueue="${i}" aria-label="Take back this message">${icon("x")}</button>`}</div>`).join("");
  if (m.queue.length > n) dots.grow(box.lastElementChild, 300);
}
/** A loop or goal that keeps this room going. */
function drawDrive(m) {
  const d = m.drive, box = $("#drive"), key = JSON.stringify([d, kiln.readonly]);
  if (box.dataset.is === key) return;
  box.dataset.is = key;
  const at = !d ? "" : d.paused ? "paused" : d.next ? `next at ${new Date(d.next * 1000).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}` : "";
  box.innerHTML = d ? `<div class="next">${icon("bolt")}<span title="${esc(d.text)}"><i>${d.kind === "loop" ? "Loop" : "Goal"}:</i> ${esc(d.text)}</span><small class="num">${[`${d.n} of ${d.of}`, at].filter(Boolean).join(", ")}</small>${kiln.readonly ? "" : `<button type="button" class="round" data-drive="${d.paused ? "resume" : "pause"}" aria-label="${d.paused ? "Resume" : "Pause"}">${icon(d.paused ? "play" : "pause")}</button><button type="button" class="round" data-drive="stop" aria-label="Stop the ${d.kind}">${icon("x")}</button>`}</div>` : "";
}
$("#drive").onclick = (e) => { const b = e.target.closest("[data-drive]"); if (b) tools.run(`/${kiln.room().meta.drive?.kind || "loop"} ${b.dataset.drive}`); };
/** Questions a standing agent left, in the room they came from. */
function drawCards() {
  const mine = (kiln.state?.cards || []).filter((c) => c.room === current?.id), box = $("#cards"), key = JSON.stringify([mine, kiln.readonly]);
  if (box.dataset.is === key) return;
  box.dataset.is = key;
  box.innerHTML = mine.map((c) => tools.cardHtml(c)).join("");
  if (mine.length) { dots.wake(); follow(); }
}
$("#cards").onclick = (e) => { const b = e.target.closest("[data-card]"); if (b) tools.card(b); };
$("#queue").onclick = async (e) => {
  const b = e.target.closest("[data-unqueue]");
  if (!b) return;
  try { const v = await kiln.act("unqueue", { n: +b.dataset.unqueue }); if (!$("#text").value.trim()) $("#text").value = v.text; composer(); $("#text").focus(); }
  catch (err) { toast(err.message); }
};

/* ---- writing -------------------------------------------------------------- */
let pics = [], sent = null;
const later = () => kept("when") === "later";
function slideTo(el) { const on = $('[aria-pressed="true"]', el), s = $("s", el); if (on?.offsetWidth) { s.style.left = `${on.offsetLeft}px`; s.style.width = `${on.offsetWidth}px`; } }
function composer() {
  if (!current) return;
  const r = current, m = kiln.room(r.id)?.meta, busy = r.state === "working" || r.state === "approval" || m?.busy, has = $("#text").value.trim() !== "" || pics.length > 0, gone = kiln.asleep && !kiln.readonly && !r.helper;
  const quiet = kiln.readonly ? "This link is view only." : r.helper ? "A subagent takes its work from its room." : "";
  $(".composer").classList.toggle("quiet", !!quiet); $("#say").inert = !!quiet;
  $("#go").disabled = !has || pics.some((p) => !p.path);
  $("#stop").hidden = !busy || gone || !!quiet; $("#stop").setAttribute("aria-label", `Stop ${nameOf(r.agent)}`);
  $("#attach").hidden = gone; if (gone && pics.length) { pics = []; drawPics(); }
  const n = nameOf(r.agent);
  $("#text").placeholder = quiet || (gone ? "Write it now, it sends when your computer wakes" : busy ? (later() ? `What should ${n} do next?` : `Steer ${n} while it works`) : wide.matches ? `Tell ${n} something, or type / for commands` : `Tell ${n} something`);
  $("#when").hidden = !busy || gone || !!quiet;
  for (const b of document.querySelectorAll("[data-when]")) b.setAttribute("aria-pressed", String((b.dataset.when === "later") === later()));
  if (!$("#when").hidden) slideTo($("#when"));
  const a = kiln.state.agents.find((x) => x.id === r.agent), one = a?.models.find((x) => x.id === m?.model), brain = m ? `${one?.label || m.model || "Default model"}${m.effort ? `, ${m.effort}` : ""}` : "";
  if ($("#brain").textContent !== brain) $("#brain").innerHTML = `<span>${esc(brain)}</span>`; $("#brain").hidden = !a || !m || !!quiet;
  const acc = `${icon(m?.auto ? "bolt" : "shield")}<span>${m?.auto ? "Full access" : "Asks first"}</span>`; if ($("#access").dataset.is !== acc) { $("#access").dataset.is = acc; $("#access").innerHTML = acc; } $("#access").hidden = !m || !!quiet || gone;
}
$("#when").onclick = (e) => { const b = e.target.closest("[data-when]"); if (!b) return; localStorage.setItem("kiln-when", b.dataset.when); composer(); $("#text").focus(); };
$("#stop").onclick = async () => { $("#stop").disabled = true; try { await kiln.act("stop"); } catch (err) { toast(err.message); } $("#stop").disabled = false; composer(); };
$("#access").onclick = () => fullAccess().catch((e) => toast(e.message));
async function fullAccess() {
  const m = kiln.room()?.meta; if (!m) return;
  if (!m.auto && !confirm(`Let ${nameOf(current.agent)} run commands and change files in this room without asking?`)) return;
  await kiln.act("auto", { on: !m.auto }); toast(m.auto ? "kiln will ask first again" : "Full access is on");
}
$("#say").onsubmit = async (e) => {
  e.preventDefault();
  const r = current, text = $("#text").value.trim(), images = pics.map((p) => p.path);
  if ($("#go").disabled || (!text && !images.length)) return;
  if (able() && !images.length && tools.isCommand(text)) {
    write(""); slash.hide();
    if (!(await tools.run(text)) && current?.id === r.id && !$("#text").value) write(text);
    return;
  }
  const once = name();
  if (kiln.asleep) return leave(r, text, once);
  const room = kiln.room(), was = pics, next = later() && room.meta?.busy;
  // Your words show at once; the real thing takes their place when kiln has them.
  const el = document.createElement("div");
  el.className = "item user sending"; el.innerHTML = `<span class="ic">${icon("you")}</span><div class="body">${was.map((p) => `<img class="pic" alt="" src="${p.url}">`).join("")}<div class="me">${esc(text || "What is in this image?")}</div></div>`;
  sent = { el, from: room.from + room.blocks.length, queue: room.meta?.queue.length || 0 };
  $("#talk .empty")?.remove(); if (!next) { $("#talk").append(el); dots.grow(el, 300); }
  $("#text").value = ""; pics = []; drawPics(); localStorage.removeItem(`kiln-draft-${r.id}`);
  stuck = true; composer(); toEnd(true);
  try { await kiln.act(next ? "queue" : "send", { room: r.id, text, images, once }); }
  catch (err) {
    el.remove(); if (sent?.el === el) sent = null;
    // The computer went to sleep under it: hand the message to the relay, under the same name so it cannot arrive twice.
    if (err.asleep && line && !images.length) return leave(r, text, once);
    if (current?.id === r.id) { if (!$("#text").value) $("#text").value = text; pics = was; drawPics(); composer(); } else localStorage.setItem(`kiln-draft-${r.id}`, text);
    toast(err.message);
  }
};
$("#text").oninput = () => { if (!current) return; const v = $("#text").value; v ? localStorage.setItem(`kiln-draft-${current.id}`, v) : localStorage.removeItem(`kiln-draft-${current.id}`); composer(); slash.look(); };
/** While a decision waits, the list of commands keeps it in reach. */
const slash = new tools.Slash($("#slash"), $("#text"), () => {
  const q = kiln.room()?.meta?.asks[0]; if (!q || kiln.readonly) return "";
  const { yes, no } = sides(q);
  return yes || no ? `<div class="keep">${lamp("ask", 13)}<code>${esc((q.detail.trim() || q.title).split("\n")[0])}</code>${yes ? keyBtn(yes, "main") : ""}${no ? keyBtn(no, "") : ""}</div>` : "";
});
/** Put words in the message box as if they had been typed. */
function write(text, focus) { $("#text").value = text; $("#text").dispatchEvent(new Event("input")); if (focus) { $("#text").focus(); $("#text").setSelectionRange(text.length, text.length); } }
$("#text").onkeydown = (e) => { if (slash.key(e)) { e.preventDefault(); return; } if (e.key === "Escape") return $("#text").blur(); if (e.key === "Enter" && !e.shiftKey && !e.isComposing && matchMedia("(hover: hover)").matches) { e.preventDefault(); $("#say").requestSubmit(); } };
$("#attach").onclick = () => $("#pick").click();
$("#pick").onchange = (e) => { take([...e.target.files]); e.target.value = ""; };
$("#text").onpaste = (e) => { const f = [...e.clipboardData.files]; if (f.length) { e.preventDefault(); take(f); } };
$("#room").ondragover = (e) => { if ([...e.dataTransfer.types].includes("Files")) { e.preventDefault(); $("#say").classList.add("drop"); } };
$("#room").ondragleave = () => $("#say").classList.remove("drop");
$("#room").ondrop = (e) => { e.preventDefault(); $("#say").classList.remove("drop"); take([...e.dataTransfer.files]); };
async function take(files) {
  if (kiln.readonly || !current || current.helper) return;
  for (const f of files.slice(0, 8 - pics.length)) {
    if (!/^image\/(png|jpeg|gif|webp)$/.test(f.type)) { toast("kiln takes PNG, JPEG, GIF and WebP images here."); continue; }
    if (f.size > 10 * 1024 * 1024) { toast(`${f.name} is over 10 MB.`); continue; }
    const p = { url: URL.createObjectURL(f) };
    pics.push(p); drawPics(); composer();
    try { p.path = await kiln.image(f); } catch (e) { pics = pics.filter((x) => x !== p); toast(e.message); }
    drawPics(); composer();
  }
}
function drawPics() { $("#pics").innerHTML = pics.map((p, i) => `<span class="${p.path ? "" : "up"}"><img alt="Attached image ${i + 1}" src="${p.url}"><button type="button" data-drop="${i}" aria-label="Remove image">${icon("x")}</button></span>`).join(""); }
$("#pics").onclick = (e) => { const b = e.target.closest("[data-drop]"); if (b) { pics.splice(+b.dataset.drop, 1); drawPics(); composer(); } };
// Leaving the box moves the page. That waits until the tap that did it has landed, or it would miss its button.
let settling;
$("#text").addEventListener("focus", () => { clearTimeout(settling); root.classList.add("typing"); });
$("#text").addEventListener("blur", () => { settling = setTimeout(() => { root.classList.remove("typing"); slash.hide(); }, 220); });
for (const q of ["#go", "#stop", "#when", "#attach"]) $(q).addEventListener("mousedown", (e) => e.preventDefault()); // and the keyboard stays for the next line
// A phone's keyboard covers the page instead of shrinking it: follow what is left.
visualViewport?.addEventListener("resize", () => { root.style.setProperty("--h", `${visualViewport.height}px`); if (!wide.matches) scrollTo(0, 0); if (stuck && current) toEnd(false); });

/* ---- while the computer sleeps -------------------------------------------- */
const LEFT = "kiln-left";
const left = () => { try { return JSON.parse(localStorage.getItem(LEFT)) || []; } catch { return []; } };
const keepLeft = (v) => (v.length ? localStorage.setItem(LEFT, JSON.stringify(v)) : localStorage.removeItem(LEFT));
async function leave(r, text, id) {
  $("#go").disabled = true;
  try {
    const n = await line.leave(id, { room: r.id, text });
    keepLeft([...left(), { id, n, pc: line.pc.id, room: r.id, text, at: Date.now() }]);
    if ($("#text").value.trim() === text) $("#text").value = ""; localStorage.removeItem(`kiln-draft-${r.id}`);
  } catch (e) { toast(e.message); if (!$("#text").value.trim()) $("#text").value = text; }
  composer(); drawAway(); stuck = true; toEnd(true);
}
/** What is waiting, and for whom, under the conversation it belongs to. */
function drawAway() {
  const box = $("#away"), mine = left().filter((m) => m.pc === line?.pc.id && m.room === current?.id), away = kiln.asleep;
  const key = JSON.stringify([mine, away, away && Math.floor(Date.now() / 60000), current?.id]);
  if (box.dataset.is === key) return;
  box.dataset.is = key;
  if (!away && !mine.length) { box.replaceChildren(); return; }
  const t = kiln.since ? ` since ${new Date(kiln.since).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}` : "";
  box.innerHTML = `${mine.map((m) => `<div class="next">${icon("clock")}<span>${esc(m.text)}</span><small>${away ? "waiting" : "sending"}</small>${away ? `<button type="button" class="round" data-unleave="${m.id}" aria-label="Take back this message">${icon("x")}</button>` : ""}</div>`).join("")}${away ? `<div class="asleep">${icon("moon")}<div><b>${esc(kiln.state.computer)} is asleep or offline${t}</b><p>${current?.state === "working" ? "Its work is paused and carries on when it wakes. " : ""}You can still read here. Messages you write now are encrypted and send when it's back.</p></div></div>` : ""}`;
  follow();
}
$("#away").onclick = (e) => {
  const b = e.target.closest("[data-unleave]"), m = b && left().find((x) => x.id === b.dataset.unleave);
  if (!m) return;
  line.unleave(m.n); keepLeft(left().filter((x) => x !== m && x.id !== m.id));
  if (!$("#text").value.trim()) $("#text").value = m.text;
  drawAway(); composer();
};
/** Back again: kiln has taken the messages once their words are in the room or its queue. */
function settleLeft() {
  const r = kiln.room(), all = left();
  if (!r?.ready || kiln.asleep || !all.length) return;
  const said = r.blocks.filter((b) => b?.kind === "user").slice(-20).map((b) => b.text).concat(r.meta.queue.map((q) => q.text));
  const rest = all.filter((m) => !(m.pc === line?.pc.id && m.room === r.id && (said.some((s) => s.includes(m.text.slice(0, 400))) || (kiln.online && Date.now() - m.at > 7 * 86400e3))));
  if (rest.length !== all.length) keepLeft(rest);
  drawAway();
}

/* ---- model, and what else a room can do ----------------------------------- */
$("#models").addEventListener("beforetoggle", (e) => {
  if (e.newState !== "open") return;
  hang($("#models"), $("#brain"), 300);
  const m = kiln.room()?.meta, a = kiln.state.agents.find((x) => x.id === current.agent), one = a.models.find((x) => x.id === m?.model), levels = one?.efforts.length ? one.efforts : a.efforts, stopped = !m || m.busy || m.asks.length;
  const row = (id, t, on) => `<button class="opt" data-model="${esc(id)}" aria-pressed="${on}" ${stopped ? "disabled" : ""}>${esc(t)}${icon("check")}</button>`;
  $("#models").innerHTML = `${stopped ? `<p class="soft">You can switch once this turn ends.</p>` : ""}${levels.length ? `<h3>Effort</h3><div class="seg">${levels.map((l) => `<button data-effort="${esc(l)}" aria-pressed="${l === m?.effort}" ${stopped ? "disabled" : ""}>${esc(nice(l))}</button>`).join("")}</div>` : ""}<h3>Model</h3>${row("", "Default", !m?.model)}${a.models.map((x) => row(x.id, x.label, x.id === m?.model)).join("")}`;
});
$("#models").onclick = async (e) => {
  const b = e.target.closest("[data-model], [data-effort]"), m = kiln.room()?.meta;
  if (!b) return;
  $("#models").hidePopover();
  try { await kiln.act("model", b.dataset.effort ? { model: m.model || "", effort: b.dataset.effort } : { model: b.dataset.model, effort: null }); } catch (err) { toast(err.message); }
};
$("#menu").addEventListener("beforetoggle", (e) => {
  if (e.newState !== "open") return;
  const m = kiln.room()?.meta, no = kiln.readonly || current.helper ? "disabled" : "";
  hang($("#menu"), $("#more"), 260);
  $("#menu").innerHTML = `${m?.modes?.length ? `<p class="soft">On in this room: ${esc(m.modes.join(", "))}</p>` : ""}<button class="opt" data-do="rename" ${no}>Rename</button><button class="opt" data-do="auto" ${no}><span>Full access<small>${m?.auto ? "On: this room never asks before it acts" : "Off: kiln asks before risky steps"}</small></span></button>${able() ? `<button class="opt" data-do="export">Export as Markdown</button>` : ""}<button class="opt no" data-do="archive" ${no}>Archive</button>`;
});
$("#menu").onclick = async (e) => {
  const w = e.target.closest("[data-do]")?.dataset.do, r = current;
  if (!w) return;
  $("#menu").hidePopover();
  try {
    if (w === "rename") await rename();
    if (w === "auto") await fullAccess();
    if (w === "export") await tools.run("/export");
    if (w === "archive") { if (!confirm(`Archive \u201c${r.title}\u201d? You can bring it back from Archived.`)) return; mine = r.id; await kiln.act("archive"); go("#/rooms"); toast("Archived"); }
  } catch (err) { toast(err.message); }
};
async function rename() { const t = prompt("Room name", current?.title); if (t?.trim()) await kiln.act("rename", { text: t }); }

/* ---- proof ---------------------------------------------------------------- */
function drawProof() {
  const box = $("#proofs"), r = kiln.room(), m = r?.meta;
  if (!current || !m) return;
  if (!m.proofs) { box.hidden = true; $("#proof-h").parentElement.hidden = true; return; } // an older kiln keeps none
  box.hidden = $("#proof-h").parentElement.hidden = false;
  const min = Math.floor(Date.now() / 60000), key = JSON.stringify([m.proofs, m.proven, m.edited, m.busy, m.circle?.times, min, kiln.readonly]);
  if (box.dataset.is === key) return;
  box.dataset.is = key;
  const p = m.proofs, bad = p.filter((x) => x.end === 2 && !x.stale).length, old = p.filter((x) => x.stale).length, run = p.some((x) => x.end === 0);
  $("#proof-note").textContent = run ? "checking now" : bad ? "failing" : old ? (p.length > 1 ? `${old} of ${p.length} out of date` : "out of date") : p.length ? (m.proven ? "all current" : "no clear result") : m.busy ? "nothing checked yet" : m.edited ? "nothing was run" : "nothing to check yet";
  const row = (x) => {
    const g = x.end === 0 ? "run" : x.stale ? "ask" : { 1: "ok", 2: "bad", 3: "claim" }[x.end], t = x.tests;
    const what = x.end === 0 ? (t ? `${count(t[0])} of ${count(t[1])}` : "running") : x.end === 2 ? (t?.[2] ? `${count(t[2])} of ${count(t[1])} failed` : "failed") : x.end === 1 ? (t ? `${count(t[1])} passed` : "passed") : "no clear result";
    return `<button class="pf ${x.stale ? "stale" : { 1: "ok", 2: "bad" }[x.end] || ""}" data-n="${x.n}" title="${esc(x.cmd)}">${lamp(g, 14)}<span><b>${esc(x.name)}${x.stale ? ", before the last edit" : ""}</b><code>${esc(x.cmd.split("\n")[0])}</code></span><i class="num">${what}${x.at && x.end ? `<small>${ago(x.at / 1000)}</small>` : ""}</i></button>`;
  };
  const ask = !kiln.readonly && !current.helper && m.edited && !m.proven && !m.busy && !m.asks.length;
  box.innerHTML = `${p.map(row).join("") || (m.edited && !m.busy ? `<div class="pf"><span class="gl">${lamp("claim", 14)}</span><span>It says it's done. No test, build or lint backs that up.</span></div>` : "")}${ask ? `<button class="pf act" data-prove>${lamp("think", 14)}<span><b>${old || bad ? "Check again" : "Ask for proof"}</b></span><i>${esc(nameOf(current.agent))} runs what covers this change</i></button>` : ""}`;
  box.hidden = !box.innerHTML; dots.wake();
}
$("#proofs").onclick = (e) => { const b = e.target.closest("[data-n], [data-prove]"); if (!b) return; if (b.dataset.n) { if (!wide.matches) go(`#/room/${current.id}`); return jump(current.id, +b.dataset.n, true); } b.disabled = true; prove().catch((err) => { toast(err.message); b.disabled = false; }); };

/* ---- changes -------------------------------------------------------------- */
let FILES = [], GIT = null, opened = new Set(), diffFor = null, diffKey = "", turn = false, diffWait, cutOff = false, whyNone = "";
const LINES = 1200;
function dropDiff() { diffFor = null; diffKey = ""; FILES = []; GIT = null; opened = new Set(); whyNone = ""; $("#total").textContent = ""; $("#scope").hidden = true; $("#fin").hidden = true; $("#files").innerHTML = `<p class="none">Reading changes</p>`; wantDiff(); }
/** Fetch when shown and when the room's changes moved, never on a timer. */
function wantDiff(now) {
  if (!current || !$("#proof").checkVisibility()) return;
  const r = kiln.room(), key = JSON.stringify([current.id, turn, r?.meta?.changes, r?.meta?.busy]);
  if (key === diffKey && !now) return;
  const first = diffFor !== current.id;
  diffKey = key; diffFor = current.id;
  clearTimeout(diffWait);
  diffWait = setTimeout(async () => {
    const id = current?.id; let v;
    try { v = await kiln.diff(id, turn); } catch (e) { diffKey = ""; if (first) $("#files").innerHTML = `<p class="none">${esc(kiln.asleep ? "Changes load when your computer wakes." : e.message)}</p>`; return; }
    if (current?.id !== id) return;
    $("#scope").hidden = !v.has_base; $("#scope").textContent = turn ? "Last turn" : "All changes"; $("#scope").setAttribute("aria-label", `Showing ${turn ? "the last turn" : "all changes"}. Press to switch`);
    const F = parseDiff(v.diff), same = JSON.stringify(F) === JSON.stringify(FILES); GIT = v.git; cutOff = v.cut; whyNone = v.why || "";
    const before = new Map(FILES.map((f) => [f.f, JSON.stringify(f.hunks)])), some = FILES.length > 0;
    FILES = F; drawFin();
    if (same && F.length) return;
    if (!some && F.length && !opened.size) opened.add(F[0].f);
    drawFiles(some ? new Set(F.filter((f) => before.get(f.f) !== JSON.stringify(f.hunks)).map((f) => f.f)) : null);
  }, first || now ? 0 : 600);
}
$("#scope").onclick = () => { turn = !turn; wantDiff(); };
const shut = (f) => !opened.has(f.f);
function drawFiles(lit) {
  const box = $("#files"), at = box.scrollTop;
  $("#total").innerHTML = FILES.length ? stat(FILES.reduce((n, f) => n + f.add, 0), FILES.reduce((n, f) => n + f.del, 0)) : "";
  if (!FILES.length) { box.innerHTML = `<p class="none">${esc(whyNone || (turn ? "The last turn changed nothing." : "Nothing has changed since the last commit."))}</p>`; return; }
  box.innerHTML = FILES.map((f, i) => { const k = f.f.lastIndexOf("/") + 1; return `<section class="file"><button class="fr ${shut(f) ? "" : "on"}" data-file="${i}" aria-expanded="${!shut(f)}" title="${esc(f.f)}">${icon("down", "chev")}<code><s>${esc(f.f.slice(0, k))}</s><span>${esc(f.f.slice(k))}</span></code>${f.how ? `<small>${f.how}</small>` : ""}<span class="num">${stat(f.add, f.del)}</span></button>${shut(f) ? "" : `<div class="diff ${lit?.has(f.f) ? "lit" : ""}" tabindex="0">${diffOf(f)}</div>`}</section>`; }).join("") + (cutOff ? `<p class="none">The rest of this diff is too long to show here.</p>` : "");
  box.scrollTop = at;
}
/** Where a changed line really differs from the one it replaces: the part between what they share. */
function between(a, b) {
  let i = 0, j = 0; const n = Math.min(a.length, b.length);
  while (i < n && a[i] === b[i]) i++;
  while (j < n - i && a[a.length - 1 - j] === b[b.length - 1 - j]) j++;
  while (i > 0 && /\w/.test(a[i - 1]) && /\w/.test(a[i] || b[i] || "")) i--;
  while (j > 0 && /\w/.test(a[a.length - j]) && /\w/.test(a[a.length - j - 1] || b[b.length - j - 1] || "")) j--;
  return i + j > Math.max(a.length, b.length) * .35 ? [i, j] : null; // too different: the whole line is the change
}
function diffOf(f, all) {
  if (f.binary || !f.hunks.length) return `<p class="none">${f.binary ? "A binary file. There are no lines to show." : f.how === "renamed" ? `Renamed from ${esc(f.was)}, otherwise the same.` : f.how === "new" ? "A new, empty file." : "Only its permissions changed."}</p>`;
  const lang = f.f.split(".").at(-1); let total = 0, html = "";
  for (const h of f.hunks) {
    if (total > LINES && !all) break;
    let o = h.o, n = h.n;
    if (h !== f.hunks[0] || h.at) html += `<p class="gapline">${esc(h.at) || "\u22ef"}</p>`;
    const L = all ? h.lines : h.lines.slice(0, LINES - total + 1); total += h.lines.length;
    for (let k = 0; k < L.length;) {
      if (L[k][0] === " ") { html += lineOf("", n++, L[k].slice(1), lang); o++; k++; continue; }
      const del = [], add = [];
      while (k < L.length && L[k][0] !== " ") (L[k][0] === "-" ? del : add).push(L[k++].slice(1));
      const marks = del.length === add.length ? del.map((d, i) => between(d, add[i])) : [];
      del.forEach((t, i) => { html += lineOf("d", o++, t, lang, marks[i]); }); add.forEach((t, i) => { html += lineOf("a", n++, t, lang, marks[i]); });
    }
  }
  return html + (total > LINES && !all ? `<p class="none"><button class="btn" data-all="${esc(f.f)}">Show the whole file</button></p>` : "");
}
function lineOf(k, no, t, lang, m) {
  t = t.replace(/\t/g, "    ");
  const body = m ? `${code(t.slice(0, m[0]), lang)}<u>${code(t.slice(m[0], t.length - m[1]), lang)}</u>${code(t.slice(t.length - m[1]), lang)}` : code(t, lang);
  return `<div class="${k}"><span>${no}</span><span>${k === "a" ? "+" : k === "d" ? "\u2212" : ""}</span><span>${body || " "}</span></div>`;
}
$("#files").onclick = (e) => {
  const b = e.target.closest("[data-file]"), all = e.target.closest("[data-all]");
  if (all) { all.closest(".diff").innerHTML = diffOf(FILES.find((f) => f.f === all.dataset.all), true); return; }
  if (!b) return;
  const f = FILES[+b.dataset.file], on = shut(f); on ? opened.add(f.f) : opened.delete(f.f);
  drawFiles(); const s = $("#files").children[+b.dataset.file];
  if (on) { dots.grow($(".diff", s), 260); if (b.getBoundingClientRect().top > $("#files").getBoundingClientRect().bottom - 80) s.scrollIntoView({ block: "nearest" }); }
};
/** From a step that edited a file, to that file beside it. */
function openFile(detail) {
  if (!wide.matches || !$("#proof").checkVisibility()) return;
  const f = FILES.find((f) => detail && (detail.split("\n")[0].trim().endsWith(f.f) || f.f.endsWith(detail.split("\n")[0].trim())));
  if (!f) return;
  opened = new Set([f.f]); drawFiles(new Set([f.f]));
  $("#files").children[FILES.indexOf(f)].scrollIntoView({ block: "nearest", behavior: still.matches ? "instant" : "smooth" });
}

/* ---- finishing ------------------------------------------------------------ */
let shipping = false;
/** The next true step: commit what is loose, then merge a copy into the project, or push. */
function drawFin() {
  const box = $("#fin"), m = kiln.room()?.meta;
  if (!current || !m || kiln.readonly || current.helper || !able() || whyNone) { box.hidden = true; return; }
  const g = GIT || { dirty: FILES.length > 0 }, how = !m.proofs ? "" : m.proven ? "Every check is newer than the code." : !m.edited && !m.proofs.length ? "" : m.proofs.some((p) => p.end === 2 && !p.stale) ? "A check is failing." : m.proofs.some((p) => p.stale) ? "The code changed after the last check." : m.edited ? "No check backs this up." : "";
  const waits = m.busy || m.asks.length > 0, ready = m.proofs && m.proven, into = g.into || "the main branch";
  const more = `<button type="button" class="btn quiet" data-ship="push">Push</button><button type="button" class="btn quiet" data-ship="pr">Pull request</button>`;
  let html;
  if (waits && (g.dirty || g.ahead || m.asks.length)) html = `<p>${m.busy && !m.asks.length ? "Still working. You can finish this when it stops." : "Waiting for your answer."}</p>${m.asks.length && !wide.matches ? `<a class="btn main" href="#/room/${current.id}">Answer</a>` : ""}`;
  else if (g.dirty) html = `<form id="commit"><input id="ship-text" aria-label="Commit message" placeholder="What changed, in a few words" autocomplete="off">${g.own && ready && !g.main_dirty ? `<button class="btn" value="only">Commit</button><button class="btn main" value="merge">Commit and merge</button>` : `<button class="btn ${ready || !m.proofs ? "main" : ""}">Commit</button>`}</form><p>${how}${g.own && g.main_dirty ? ` ${esc(nice(into))} has uncommitted changes of its own, so this can't be merged yet.` : ""}</p>${g.own ? "" : more}`;
  else if (g.own && g.ahead) html = `<p>${g.main_dirty ? `${esc(nice(into))} has uncommitted changes of its own. Commit those first.` : `${plural(g.ahead, "commit")} to merge. ${how}`}</p><button type="button" class="btn" data-ship="back">Send back</button><button type="button" class="btn ${ready ? "main" : ""}" data-ship="merge" ${g.main_dirty ? "disabled" : ""}>${ready ? `Merge into ${esc(into)}` : "Merge anyway"}</button>${more}`;
  else if (g.own) html = m.edited === false && kiln.room().blocks.some((b) => b?.kind === "note" && /^merged /.test(b.text)) ? `<p class="good">${lamp("ok", 13)}Merged into ${esc(into)}.</p>` : "";
  else html = m.edited ? `<p>Everything is committed.</p>${more}` : "";
  const typed = $("#ship-text")?.value, focus = document.activeElement?.id === "ship-text";
  box.hidden = !html; if (box.dataset.is === html) return;
  box.dataset.is = html; box.innerHTML = html;
  if (typed && $("#ship-text")) $("#ship-text").value = typed; if (focus) $("#ship-text")?.focus();
  dots.wake();
}
$("#fin").addEventListener("submit", async (e) => { e.preventDefault(); const f = $("#ship-text"), t = f.value.trim(); if (!t) return f.focus(); const merge = e.submitter?.value === "merge"; if (await ship(async () => (await tools.run(`/commit ${t}`)) && (!merge || await mergeIn())) && $("#ship-text")) $("#ship-text").value = ""; });
$("#fin").onclick = async (e) => {
  const w = e.target.closest("[data-ship]")?.dataset.ship; if (!w) return;
  if (w === "back") { if (!wide.matches) go(`#/room/${current.id}`); $("#text").focus(); return toast(`Say what ${nameOf(current.agent)} should change.`); }
  if (w !== "merge") return ship(() => tools.run(`/${w}`));
  const m = kiln.room().meta, into = GIT.into || "the main branch";
  if (!m.proven && !confirm(`Merge ${GIT.branch} into ${into}? ${m.proofs?.length ? "Its checks don't cover the latest code." : "Nothing was run to check it."}`)) return;
  await ship(mergeIn);
};
async function mergeIn() { try { const v = await kiln.act("merge", { text: GIT.path }); toast(nice(v.said)); if (!still.matches) $("#proofs").animate([{ boxShadow: "0 0 0 1px var(--ok)" }, { boxShadow: "0 0 0 1px transparent" }], { duration: 1400 }); return true; } catch (err) { toast(err.message); return false; } }
async function ship(f) {
  if (shipping) return false;
  shipping = true; for (const x of $("#fin").querySelectorAll("button")) x.disabled = true;
  try { return await f(); } finally { shipping = false; for (const x of $("#fin").querySelectorAll("button")) x.disabled = false; delete $("#fin").dataset.is; wantDiff(true); }
}

/* ---- copying -------------------------------------------------------------- */
addEventListener("click", async (e) => {
  const more = e.target.closest(".more"); if (more) { more.previousElementSibling.classList.remove("long"); more.remove(); return; }
  const b = e.target.closest(".copy");
  if (!b) return;
  const item = b.closest(".item"), text = b.classList.contains("whole") ? [...talk.items.values()].find((i) => i.el === item)?.text : $("pre", b.closest(".code")).innerText;
  try { await navigator.clipboard.writeText(text); } catch { return toast("This browser only allows copying over https."); }
  const s = $("span", b), was = s.textContent; s.textContent = "Copied"; setTimeout(() => { s.textContent = was; }, 1400);
});

/* ---- find anything -------------------------------------------------------- */
let hits = [], at = 0, asksFor = 0;
async function palette() {
  if ($("#pal").open) return $("#pal").close();
  $("#pal").showModal(); $("#pal-q").value = ""; found();
}
$("#find").onclick = palette;
async function found() {
  const q = $("#pal-q").value.trim(), l = q.toLowerCase().replace(/^\//, ""), mine = ++asksFor, has = (s) => !l || s.toLowerCase().includes(l), slashed = q.startsWith("/");
  const runs = slashed ? [] : order().flatMap((t) => [t, ...t.under.map(([r, s]) => ({ r, s }))]).filter(({ r }) => has(`${r.title} ${nameOf(r.agent)} ${r.dir} ${r.group || ""}`)).slice(0, l ? 12 : 5).map(({ r, s }) => ({ in: "Runs", mark: lamp(s.g), name: r.title, about: s.says, hot: s.want, go: () => go(`#/room/${r.id}`) }));
  const files = slashed || !current ? [] : FILES.filter((f) => has(f.f)).slice(0, l ? 8 : 3).map((f) => ({ in: "Changed files", mark: icon("pencil"), name: f.f, about: `+${f.add} \u2212${f.del}`, go: () => { changes(true); opened = new Set([f.f]); drawFiles(new Set([f.f])); $("#files").children[FILES.indexOf(f)]?.scrollIntoView({ block: "nearest" }); } }));
  const things = [{ name: "New chat", about: "Start an agent on something", mark: icon("plus"), go: () => go("#/new") }, ...(able() ? tools.list(!!current && !current.helper).map((t) => ({ name: t.title, about: t.about, mark: icon(t.icon), go: () => tools.pick(t.id) })) : []), { name: "Devices", about: "Computers and signed-in browsers", mark: icon("globe"), go: () => go("#/devices") }].filter((t) => !slashed && has(`${t.name} ${t.about}`)).slice(0, l ? 8 : 6).map((t) => ({ in: "Go to", ...t }));
  const draw = (cmds) => {
    hits = [...runs, ...files, ...(slashed || l ? [...cmds, ...things] : [...things, ...cmds])];
    if (l && !slashed && able() && !kiln.asleep) hits.push({ in: "Everywhere", mark: icon("lens"), name: `Search every conversation for \u201c${q}\u201d`, about: "", go: () => go(`#/room/${current?.id || 0}/search/${encodeURIComponent(q)}`) });
    at = 0;
    $("#pal-list").innerHTML = hits.map((h, i) => `${h.in !== hits[i - 1]?.in ? `<h3>${h.in}</h3>` : ""}<button role="option" id="hit-${i}" data-hit="${i}" tabindex="-1">${h.mark}<span>${esc(h.name)}</span><i class="${h.hot ? "hot" : ""}">${esc(h.about)}</i></button>`).join("") || `<p class="none">Nothing here matches \u201c${esc(q)}\u201d.</p>`;
    $("#pal-list").scrollTop = 0; markHit(); dots.wake();
  };
  draw([]);
  if (!able() || kiln.asleep || kiln.readonly) return;
  const cmds = await tools.known().catch(() => []);
  if (mine === asksFor && $("#pal").open) draw(cmds.filter((c) => (l || slashed) && has(`${c.name} ${c.alias} ${c.about}`)).sort((a, b) => b.name.startsWith(l) - a.name.startsWith(l)).slice(0, slashed ? 60 : 7).map((c) => ({ in: "Commands", mark: icon("prompt"), name: `/${c.name}`, about: c.about, go: () => { if (!current) return tools.run(`/${c.name}`); if (!wide.matches) go(`#/room/${current.id}`); if (c.args) write(`/${c.name} `, true); else tools.run(`/${c.name}`); } })));
}
function markHit() { for (const b of $("#pal-list").querySelectorAll("[data-hit]")) { const on = +b.dataset.hit === at; b.setAttribute("aria-selected", on); if (on) b.scrollIntoView({ block: "nearest" }); } $("#pal-q").setAttribute("aria-activedescendant", `hit-${at}`); }
$("#pal-q").oninput = found;
$("#pal").onkeydown = (e) => { const d = { ArrowDown: 1, ArrowUp: -1 }[e.key]; if (d && hits.length) { e.preventDefault(); at = (at + d + hits.length) % hits.length; markHit(); } if (e.key === "Enter" && !e.isComposing) { e.preventDefault(); choose(at); } };
$("#pal").onclick = (e) => { const b = e.target.closest("[data-hit]"); if (b) choose(+b.dataset.hit); else if (e.target.id === "pal") $("#pal").close(); };
$("#pal-list").onpointermove = (e) => { const b = e.target.closest("[data-hit]"); if (b && +b.dataset.hit !== at) { at = +b.dataset.hit; for (const x of $("#pal-list").querySelectorAll("[data-hit]")) x.setAttribute("aria-selected", x === b); } };
function choose(i) { const h = hits[i]; if (!h) return; $("#pal").close(); h.go(); }

/* ---- new chat ------------------------------------------------------------- */
let picked = "claude", built = "";
function drawNew() {
  const have = kiln.state.agents.map((a) => a.id), key = JSON.stringify([kiln.state.agents, kiln.state.git, kiln.readonly]);
  if (key === built) return;
  built = key; $("#new h1").textContent = `New chat in ${kiln.state.dir}`;
  const text = $("#first")?.value || kept("draft-new") || "";
  if (!have.includes(picked)) picked = have.includes(kept("agent")) ? kept("agent") : have[0];
  $("#start").innerHTML = `${have.length ? `<div class="agents" role="radiogroup" aria-label="Agent">${have.map((a) => `<button type="button" role="radio" data-agent="${esc(a)}">${lamp("idle", 15)}${esc(nameOf(a))}</button>`).join("")}</div>` : ""}
    <div class="slab"><textarea id="first" aria-label="First message"></textarea><div class="set"><label class="field"><small>Model</small><select id="model"></select>${icon("down")}</label><label class="field"><small>Effort</small><select id="effort"></select>${icon("down")}</label><span class="gap"></span><button class="btn main" id="begin" disabled>Start</button></div></div>
    ${kiln.state.git ? `<label class="switch"><div><b>Its own copy</b><p>Changes to ${esc(kiln.state.dir)} stay apart until you merge them.</p></div><input id="worktree" type="checkbox" role="switch" checked></label>` : ""}`;
  $("#first").value = text;
  $("#first").oninput = () => { localStorage.setItem("kiln-draft-new", $("#first").value); $("#begin").disabled = !$("#first").value.trim() || kiln.readonly; };
  $("#first").onkeydown = (e) => { if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) $("#start").requestSubmit(); };
  $("#model").onchange = levels;
  $("#first").oninput();
  pick(picked);
}
function levels() {
  const a = kiln.state.agents.find((x) => x.id === picked), m = a?.models.find((x) => x.id === $("#model").value), l = m?.efforts.length ? m.efforts : a?.efforts || [];
  $("#effort").innerHTML = `<option value="">${m?.effort ? `${esc(nice(m.effort))} effort` : "Default effort"}` + l.map((e) => `<option value="${esc(e)}">${esc(nice(e))}`).join("");
}
function pick(a) {
  if (!a) { $("#first").placeholder = "No coding agent is installed on this computer yet."; return; }
  picked = a; localStorage.setItem("kiln-agent", a);
  for (const b of document.querySelectorAll("#start [data-agent]")) { const on = b.dataset.agent === a; b.setAttribute("aria-checked", on); dots.light($("canvas", b), on ? "claim" : "idle"); }
  $("#model").innerHTML = `<option value="">Default model` + kiln.state.agents.find((x) => x.id === a).models.map((m) => `<option value="${esc(m.id)}">${esc(m.label)}`).join("");
  levels();
  $("#first").placeholder = `What should ${nameOf(a)} do?`;
  dots.wake();
}
$("#start").onclick = (e) => { const b = e.target.closest("[data-agent]"); if (b) pick(b.dataset.agent); };
$("#start").onsubmit = async (e) => {
  e.preventDefault();
  const text = $("#first").value.trim(), b = $("#begin");
  if (!text || b.disabled) return;
  b.disabled = true; b.textContent = "Starting";
  const on = $(`#start [data-agent="${CSS.escape(picked)}"] canvas`); dots.light(on, "run");
  try {
    const v = await kiln.act("new", { agent: picked, model: $("#model").value, effort: $("#effort").value, worktree: $("#worktree")?.checked || false, text });
    $("#first").value = ""; localStorage.removeItem("kiln-draft-new"); built = "";
    for (let i = 0; i < 80 && !byId(v.room); i++) await wait(50);
    go(`#/room/${v.room}`);
  } catch (err) { toast(err.message); }
  if (built) { b.textContent = "Start"; dots.light(on, "claim"); $("#first").oninput(); }
};

/* ---- pair ----------------------------------------------------------------- */
let token = "", place_ = "";
/** The secret leaves the address bar at once, so it is not kept in history or shared by accident. */
function takeToken() {
  const m = location.hash.match(/^#pair=([\w-]+)$/), k = location.hash.match(/^#kiln=([\w-]{22})\.([\w-]+)$/);
  if (m) token = m[1];
  if (k) [, place_, token] = k;
  if (m || k) history.replaceState(null, "", location.pathname);
}
takeToken();
function askPair(why) {
  $("#connect").hidden = !token; $("#paste").hidden = !!token;
  $("#pair-h").textContent = token ? "Open kiln here" : "Connect to kiln";
  $("#pair-p").textContent = why || (token ? "This browser will be able to read your runs, answer for you and start agents on your computer." : "Run /remote in kiln on your computer, then scan the code or paste its link.");
  dots.light($("#pair-mark"), token ? "ask" : "think");
  show({ page: "pair", id: "" });
}
$("#paste").onsubmit = (e) => {
  e.preventDefault();
  let u; try { u = new URL($("#link").value.trim()); } catch {}
  if (!/^#(pair=|kiln=)[\w.-]{20,}$/.test(u?.hash || "")) return toast("That isn't a kiln link. Copy the whole thing, including the long code after #.");
  if (u.origin !== location.origin) { location.href = u.href; return; }
  history.replaceState(null, "", u.hash); takeToken(); askPair();
};
$("#connect").onclick = async () => {
  const b = $("#connect"), m = $("#pair-mark");
  b.disabled = true; dots.light(m, "run");
  try {
    if (mode === "relay") { const l = await pairThrough(place_, token); localStorage.setItem("kiln-computer", l.pc.id); line = l; use(l); } else await kiln.pair(token);
  } catch (e) { b.disabled = false; if (!e.offline && e.status !== 429) token = ""; return askPair(e.asleep ? "That computer is asleep or kiln is closed. Wake it, then connect." : e.why || e.message); }
  token = ""; b.disabled = false;
  first = false;
  kiln.start();
  dots.light(m, "ok");
  if (!still.matches) await wait(620);
  for (let i = 0; i < 100 && !kiln.state; i++) await wait(50);
  go("#/rooms", false);
  if (!still.matches) $("#app").animate([{ opacity: 0, transform: "scale(.985)", filter: "blur(6px)" }, { opacity: 1, transform: "none", filter: "none" }], { duration: 520, easing: "cubic-bezier(.22,1,.36,1)" });
};

/* ---- devices -------------------------------------------------------------- */
let others = [];
async function drawDevices() {
  const s = kiln.state;
  if (line) others = (await computers.all()).filter((c) => c.id !== line.pc.id);
  if (route.page !== "devices" || !kiln.state) return;
  $("#devices-body").innerHTML = `<div class="device">${lamp(kiln.asleep ? "idle" : "ok", 17)}<div><h2>${esc(s.computer)}</h2><p>${kiln.asleep ? "Asleep or offline" : `Running kiln, ${plural(rooms().length, "room")} open`}</p>${s.awake && !kiln.asleep ? `<p>${esc(s.awake.says)}</p>` : ""}</div></div>
    ${others.map((c) => `<button class="device" data-computer="${esc(c.id)}">${lamp("idle", 17)}<div><h2>${esc(c.name)}</h2><p>Switch to it</p></div></button>`).join("")}
    <h2 class="sub">Signed-in browsers</h2>
    ${s.browsers.slice().sort((a, b) => (b.id === kiln.me) - (a.id === kiln.me) || b.seen - a.seen).map((b) => `<div class="device"><div><h3>${esc(b.name)}${b.id === kiln.me ? " (this one)" : ""}</h3><p>Signed in ${ago(b.created)}</p></div><button class="btn no" data-out="${esc(b.id)}">Sign out</button></div>`).join("")}
    <p class="soft">To add another, run <code>/remote new</code> in kiln and open its link there. Each link works once.</p>`;
  dots.wake();
}
$("#devices-body").onclick = async (e) => {
  const c = e.target.closest("[data-computer]");
  if (c) { localStorage.setItem("kiln-computer", c.dataset.computer); location.hash = "#/rooms"; return location.reload(); }
  const b = e.target.closest("[data-out]");
  if (!b) return;
  if (kiln.asleep) return toast("You can sign browsers out when your computer is awake.");
  b.disabled = true;
  try { await kiln.signOut(b.dataset.out); } catch (err) { b.disabled = false; toast(err.message); }
};

let toastTimer;
function toast(s) {
  if (!s) return;
  $("#toast").textContent = s; $("#toast").classList.add("on");
  clearTimeout(toastTimer); toastTimer = setTimeout(() => $("#toast").classList.remove("on"), Math.max(3200, s.length * 60));
}

/* ---- the panel on the right ----------------------------------------------- */
const proofOpen = () => (kept("changes") ?? (innerWidth >= 1080 ? "open" : "shut")) === "open";
function changes(open) {
  if (!tools.mayLeave()) return;
  if (!wide.matches) return go(current ? `#/room/${current.id}${open ? "/changes" : ""}` : "#/rooms");
  panel = null; localStorage.setItem("kiln-changes", open ? "open" : "shut");
  if (route.page === "tool" || (route.page === "changes" && !open)) { history.pushState(null, "", current ? `#/room/${current.id}` : "#/rooms"); shownHash = location.hash; route = parse(); }
  show(route); $(open ? "#proof-h" : "#todiff").focus({ preventScroll: true });
}
$("#shut").onclick = () => changes(false);
$("#todiff").onclick = () => changes(!$("#proof").classList.contains("on"));
const setSide = (w) => { w ? $("#app").style.setProperty("--side", `${Math.round(w)}px`) : $("#app").style.removeProperty("--side"); w ? localStorage.setItem("kiln-side", Math.round(w)) : localStorage.removeItem("kiln-side"); dots.redraw(); };
if (+kept("side")) setSide(+kept("side"));
const grip = $(".grip"), span = () => [340, Math.max(340, innerWidth - $("#rooms").offsetWidth - 400)], resize = (w) => { const [lo, hi] = span(); setSide(Math.min(hi, Math.max(lo, w))); };
grip.onpointerdown = (e) => {
  e.preventDefault(); grip.setPointerCapture(e.pointerId); root.classList.add("dragging");
  const x = e.clientX, w = $("#right").offsetWidth;
  grip.onpointermove = (m) => resize(w + x - m.clientX);
  grip.onpointerup = grip.onpointercancel = () => { grip.onpointermove = null; root.classList.remove("dragging"); };
};
grip.ondblclick = () => setSide(0);
grip.onkeydown = (e) => { const d = { ArrowLeft: 40, ArrowRight: -40 }[e.key]; if (d) { e.preventDefault(); resize($("#right").offsetWidth + d); } if (e.key === "Home") setSide(0); };

/* ---- pages ---------------------------------------------------------------- */
let route = { page: "", id: "" };
let panel = null; // the tool beside the chat on a wide screen; it stays while you move between rooms
let lastRoom = 0;
function parse() {
  const [, page = "rooms", id = "", sub = "", arg = ""] = location.hash.split("/");
  if (page === "room" && tools.isTool(sub) && able()) { let a = ""; try { a = decodeURIComponent(arg); } catch {} return { page: "tool", id: byId(id) ? +id : "", tool: sub, arg: a }; }
  if (page === "room" && byId(id)) return { page: sub === "changes" ? "changes" : "room", id: +id };
  return ["rooms", "new", "devices"].includes(page) ? { page, id: "" } : { page: "rooms", id: "" };
}
function show(r) {
  const was = route, { page } = r, big = wide.matches, pairing = page === "pair";
  route = r;
  $("#pair").hidden = !pairing; $("#app").hidden = pairing;
  if (pairing) { titled = "Connect \u00b7 kiln"; document.title = titled; $("#line").hidden = true; dots.redraw(); return; }
  if (page === "tool") panel = { tool: r.tool, arg: r.arg }; else if (!big || !["room", "rooms"].includes(page)) panel = null;
  let room = r.id && byId(r.id);
  // On a wide screen the list is never alone: beside it is the run you were in, or the one that wants you.
  if (!room && (page === "tool" || (big && page === "rooms"))) room = byId(lastRoom) || (big ? order()[0]?.r : null);
  const mid = page === "new" || page === "devices" ? page : room ? "room" : big ? "new" : "", right = panel ? "tool" : mid === "room" && !room.helper && (page === "changes" || (big && proofOpen())) ? "proof" : "";
  for (const v of document.querySelectorAll(".view")) v.classList.toggle("on", v.id === mid || v.id === right);
  $("#app").classList.toggle("three", !!right);
  $("#app").dataset.v = page === "rooms" ? "runs" : page === "tool" || page === "changes" ? "proof" : "trace";
  $("#todiff").setAttribute("aria-pressed", String(right === "proof")); $("#todiff").hidden = !!room?.helper;
  if (room) { lastRoom = room.id; openRoom(room); wantDiff(); } else if (current) { current = null; kiln.open(null); }
  if (right === "tool") tools.show(panel.tool, panel.arg, room?.id || 0); else tools.hide();
  if (mid === "new") drawNew();
  if (mid === "devices") drawDevices();
  if (big && page === "rooms" && room) route = { page, id: room.id };
  tabs();
  titled = `${{ rooms: room && big ? room.title : "Runs", new: "New chat", devices: "Devices", tool: tools.titleOf(r.tool) }[page] || room.title} \u00b7 kiln`;
  list();
  if (room && stuck) requestAnimationFrame(() => { if (stuck) toEnd(false); });
  if (was.page && (was.page !== page || was.id !== r.id) && !big) $(`.view.on h1, .view.on h2`)?.focus({ preventScroll: true });
  if (page === "new" && big && !kiln.readonly) $("#first")?.focus({ preventScroll: true });
  lineIs(); dots.redraw();
}
function tabs() {
  const v = $("#app").dataset.v, id = current?.id || (byId(lastRoom) ? lastRoom : "");
  for (const t of document.querySelectorAll("#tabs a")) {
    const k = t.dataset.tab; t.toggleAttribute("aria-current", k === v);
    if (k === "trace") t.href = id ? `#/room/${id}` : "#/new"; if (k === "proof") { t.href = id ? `#/room/${id}/changes` : "#/rooms"; t.classList.toggle("off", !id); }
  }
}

let shownHash = "";
function go(hash, animate = true) {
  const from = route;
  if (from.page === "tool" && hash !== shownHash && !tools.mayLeave()) { if (location.hash !== shownHash) history.pushState(null, "", shownHash); return; }
  if (location.hash !== hash) history.pushState(null, "", hash);
  shownHash = location.hash;
  const next = parse(), key = (r) => `${r.page}${r.page === "rooms" && wide.matches ? "" : r.id}${r.tool || ""}${r.arg || ""}`;
  if (from.page && key(from) === key(next) && (next.page !== "tool" || panel)) return;
  show(next);
  if (!animate || still.matches || !from.page) return;
  if (!wide.matches) { const n = ["runs", "trace", "proof"], a = n.indexOf({ rooms: "runs", tool: "proof", changes: "proof" }[from.page] || "trace"), b = n.indexOf($("#app").dataset.v), el = [$("#rooms"), $("#middle"), $("#right")][b]; if (a !== b) el.animate([{ opacity: 0, transform: `translateX(${b > a ? 22 : -22}px)` }, { opacity: 1, transform: "none" }], { duration: 260, easing: "cubic-bezier(.22,1,.36,1)" }); return; }
  if (from.id !== next.id || from.page === "new" || next.page === "new" || next.page === "devices") $("#middle").animate([{ opacity: .2, filter: "blur(5px)" }, { opacity: 1, filter: "none" }], { duration: 220 });
}
addEventListener("click", (e) => {
  const a = e.target.closest('a[href^="#/"]');
  if (!a || e.metaKey || e.ctrlKey || e.shiftKey || e.button) return;
  e.preventDefault();
  if (!a.classList.contains("off")) go(a.getAttribute("href"));
});
const moved = () => { takeToken(); if (token) return askPair(); if (kiln.state) go(location.hash || "#/rooms"); };
addEventListener("popstate", moved); addEventListener("hashchange", moved);
wide.addEventListener("change", () => { if (kiln.state) show(parse()); });

/* ---- the toolbox ---------------------------------------------------------- */
/** An older kiln knows nothing of the panels, so they stay out of sight. */
const able = () => kiln.state?.pages >= 1;
let kitFrom = null;
/** Hang a list beside the button that opened it. On a phone it is a sheet from the bottom. */
function hang(el, from, w = 300) {
  const b = from?.getBoundingClientRect();
  if (!wide.matches || !b?.width) { el.style.cssText = ""; return; }
  const down = b.top < innerHeight / 2;
  el.style.cssText = `right:auto;width:${w}px;left:${Math.max(12, Math.min(innerWidth - w - 12, b.left + b.width / 2 > innerWidth / 2 ? b.right - w : b.left))}px;${down ? `top:${b.bottom + 8}px;bottom:auto;max-height:${innerHeight - b.bottom - 24}px` : `top:auto;bottom:${innerHeight - b.top + 8}px;max-height:${b.top - 24}px`}`;
}
addEventListener("click", (e) => { const b = e.target.closest('[popovertarget="toolbox"]'); if (b) kitFrom = b; }, true);
$("#toolbox").addEventListener("beforetoggle", (e) => { if (e.newState !== "open") return; $("#toolbox").innerHTML = tools.menuHtml(!!current && !current.helper); hang($("#toolbox"), kitFrom, 312); });
$("#toolbox").onclick = (e) => { const b = e.target.closest("[data-tool]"); if (b) { $("#toolbox").hidePopover(); tools.pick(b.dataset.tool); } };
$("#tool-shut").onclick = () => { if (!tools.mayLeave()) return; panel = null; if (route.page === "tool") { route = { page: "" }; go(current ? `#/room/${current.id}` : "#/rooms", false); } else show(route); };
const toolLink = (t, a = "") => `#/room/${current?.id || 0}/${t}${a ? `/${encodeURIComponent(a)}` : ""}`;
/** A room kiln has just made or brought back: wait for it to be on the list, then open it. */
async function enter(id) {
  if (!id) return;
  const from = shownHash;
  for (let i = 0; i < 100 && !byId(id); i++) await wait(50);
  if (shownHash !== from) return; // you have gone somewhere else meanwhile
  if (byId(id)) go(`#/room/${id}`); else toast("That room is taking a while to open. Look for it in the list.");
}
async function jump(id, n, open) {
  for (let i = 0; i < 160 && !(current?.id === id && kiln.room(id)?.ready); i++) await wait(50);
  const r = kiln.room(id);
  if (current?.id !== id || !r?.ready) return;
  const had = r.from;
  try { while (r.from > n && await kiln.earlier(id)); } catch (e) { return toast(e.message); }
  if (current?.id !== id) return;
  if (r.from !== had) { talk.clear(); talk.show(r, true); $("#older").hidden = !r.from; }
  const el = open ? talk.reveal(n) : talk.find(n);
  if (!el) return;
  stuck = false; await wait(still.matches ? 0 : 60);
  el.scrollIntoView({ block: "center", behavior: open && !still.matches && r.from === had ? "smooth" : "instant" }); el.classList.add("found"); setTimeout(() => el.classList.remove("found"), 2400);
}
tools.setup(kiln, {
  toast, go, able, ago, byId, nameOf, enter, jump, write, name, theme, link: toolLink, rename,
  current: () => current, meta: () => kiln.room()?.meta, big: () => wide.matches,
  open: (t, a) => go(toolLink(t, a)),
  menu: () => { kitFrom = $("#quick [popovertarget]"); $("#toolbox").showPopover(); },
  models: () => $("#models").showPopover(),
  closing: () => { mine = current?.id; },
  image: () => $("#attach").click(),
  send: () => $("#say").requestSubmit(),
  changes: () => { if (!current) return toast("Open a room first."); changes(true); },
  async copyLast() { const b = kiln.room()?.blocks.findLast((b) => b?.kind === "says"); if (!b) return toast("There is no reply to copy yet."); try { await navigator.clipboard.writeText(b.text); toast("Copied the last reply"); } catch { toast("This browser only allows copying over https."); } },
  mention(path) { if (!current) return toast("Open a room first."); const was = $("#text").value.trimEnd(); if (!wide.matches) go(`#/room/${current.id}`); write(`${was ? `${was} ` : ""}${path} `, true); },
});
let heard = null;
function hearTools() {
  $("#quick").hidden = !able();
  if (!able()) return;
  const n = kiln.state.todos, note = kiln.state.note;
  $("#todos").textContent = n ? `${n} to do` : "Todo";
  if (heard !== null && note && note.n !== heard) toast(note.text);
  heard = note?.n || 0;
  tools.news(); drawCards();
}

/* ---- live ----------------------------------------------------------------- */
let first = true;
kiln.addEventListener("state", () => {
  dots.skewBy(kiln.skew);
  hearTools();
  if (line && line.pc.name !== kiln.state.computer) { line.pc.name = kiln.state.computer; computers.put(line.pc).catch(() => {}); }
  if (first) { first = false; shownHash = location.hash; show(parse()); return; }
  if (!route.page || route.page === "pair") return;
  if (current) { const r = byId(current.id); if (r) { current = r; head(); composer(); } }
  else if (wide.matches && route.page === "rooms" && rooms().length) show(parse());
  list();
  if ($("#new").classList.contains("on")) drawNew();
  if (route.page === "devices") drawDevices();
});
kiln.addEventListener("briefs", () => { if (route.page && route.page !== "pair") { list(); if (current) head(); } });
kiln.addEventListener("room", (e) => { if (e.detail.id === current?.id) { drawRoom(e.detail.fresh); drawFin(); wantDiff(); } });
let mine = 0; // the room you are closing yourself
kiln.addEventListener("gone", (e) => { if (e.detail !== mine) toast("That room was closed in kiln."); current = null; if (lastRoom === e.detail) lastRoom = 0; if (location.hash !== "#/rooms") history.pushState(null, "", "#/rooms"); shownHash = location.hash; show(parse()); });
/** Away is not the same as lost: a sleeping computer keeps your messages waiting, so the page stays usable and says so. */
let wasAway = false;
function lineIs() {
  const away = !kiln.online && kiln.asleep, el = $("#line");
  el.hidden = kiln.online || (away && !!kiln.state && route.page !== "devices" && !!current);
  const says = away ? `${icon("moon")}${esc(kiln.state?.computer || "Your computer")} is asleep or offline` : `${lamp("stuck", 13)}${kiln.fails > 4 ? "Still trying to reach your computer" : "Reconnecting to your computer"}`;
  if (el.dataset.is !== says) { el.dataset.is = says; el.innerHTML = says; dots.wake(); }
  root.classList.toggle("away", away);
  $("#pc .dot").classList.toggle("lost", !kiln.online && !away); $("#pc .dot").classList.toggle("asleep", away);
  if (away !== wasAway) { wasAway = away; if (current) { head(); composer(); drawAway(); } if (route.page === "devices") drawDevices(); list(); dots.redraw(); }
}
kiln.addEventListener("line", () => { lineIs(); if (kiln.online) { wantDiff(); talk.retry(); tools.refresh(); } });
setInterval(() => { if (!kiln.online && kiln.state) { lineIs(); drawAway(); } drawProof(); }, 5000);
kiln.addEventListener("signedout", async () => { const was = !!kiln.state; if (line) { await computers.drop(line.pc.id).catch(() => {}); line.drop(); line = null; use(null); if (await openLine()) return kiln.reset(); } kiln.state = null; kiln.hash = 0; kiln.seq = null; kiln.rooms.clear(); kiln.briefs.clear(); kiln.id = null; current = null; first = true; rows.clear(); heads.clear(); listed = ""; $("#list").replaceChildren(); askPair(token ? "" : was ? "This browser was signed out. Run /remote in kiln for a new link." : ""); });

/** Pick up the computer used last, or any other this browser is signed in to. */
async function openLine() {
  const all = await computers.all(), pc = all.find((c) => c.id === localStorage.getItem("kiln-computer")) || all[0];
  if (!pc) return false;
  line = new Line(pc); use(line);
  return true;
}
(async () => {
  if (mode === "relay" && !token && !(await openLine())) return askPair();
  if (token) return askPair();
  kiln.start();
  if (line) wait(900).then(() => { if (!kiln.state && kiln.asleep) kiln.recall(); });
})();
