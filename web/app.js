// kiln in a browser: rooms, conversations, answers and diffs, live from the computer that runs them.
import { Scene, SCENES, preload, still } from "./scene.js";
import { Land, LANDS } from "./land.js";
import mode from "./mode.js";
import { Kiln, fingerprint, name, use } from "./net.js";
import { Line, computers, pair as pairThrough } from "./relay.js";
import * as tools from "./tools.js";
import { Talk, clock, code, esc, files as parseDiff, icon } from "./talk.js";

const $ = (q, el = document) => el.querySelector(q);
const root = document.documentElement;
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const wide = matchMedia("(min-width: 960px)");
const kiln = new Kiln();
let line = null; // to the computer, when this page came from kiln.jpdz.app

/* ---- rooms as kiln knows them --------------------------------------------- */
const NAMES = { claude: "Claude Code", codex: "Codex", agy: "Antigravity", opencode: "OpenCode", cursor: "Cursor", copilot: "Copilot", grok: "Grok" };
const FORMS = { claude: "jar", codex: "cup", agy: "vase", opencode: "bowl", cursor: "vase", copilot: "bowl", grok: "jar" };
const nameOf = (a) => NAMES[a] || a[0].toUpperCase() + a.slice(1);
/** Four pieces, more agents than that: each agent always gets the same one. */
const form = (r) => FORMS[r.agent] || ["jar", "cup", "vase", "bowl"][[...r.agent].reduce((n, c) => n + c.charCodeAt(0), 0) % 4];
const rooms = () => kiln.state?.rooms || [];
const byId = (id) => rooms().find((r) => r.id === +id);
/** What its piece shows. A failed room has cooled; the words say what went wrong. */
const look = (r) => (r.state === "failed" ? "done" : r.state);
let current = null; // the room on screen

function ago(t) {
  const s = Date.now() / 1000 - t;
  if (!t || s < 45) return "just now";
  if (s < 3600) return `${Math.round(s / 60)} min ago`;
  if (s < 86400) return `${Math.round(s / 3600)} h ago`;
  const d = Math.round(s / 86400);
  return d === 1 ? "yesterday" : d < 30 ? `${d} days ago` : new Date(t * 1000).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

/* ---- light and place ------------------------------------------------------- */
const dark = () => root.dataset.theme === "dark";
const scenes = {};
const land = new Land($("#land"));
land.v.night = dark() ? 1 : 0;

/** As in the terminal: every room has a place of its own, until you choose one for all of them. */
const PAGE = { pair: "ember", rooms: "dusk", new: "dawn", devices: "dusk" };
let chosen = localStorage.getItem("kiln-place");
let place;
/** Yours if you picked one here, else what kiln itself shows for that room, down to the shape of its hills. */
function travel(key, ms) {
  const r = byId(key), name = chosen || (r ? kiln.state.place || r.place : PAGE[key]);
  place = LANDS.find((l) => l.name === name) || LANDS[0];
  frameSky();
  land.show(place, r ? r.seed / 1000 : .3, ms).then(() => { for (const s of Object.values(scenes)) daylight(s, 700); });
}
/** Put the horizon just under the shelf, so the land rises behind whatever stands on it. */
function frameSky() {
  const v = document.querySelector(".view.on .sky"), y = v ? v.getBoundingClientRect().height : innerHeight * .4;
  land.v.horizon = Math.min(.62, Math.max(wide.matches ? .30 : .27, Math.round((y / $("#land").clientHeight + .055) * 200) / 200));
}
const tintOf = (l) => { const c = [1, 3, 5].map((i) => parseInt(l.day[5].slice(i, i + 2), 16) / 255), m = Math.max(...c); return c.map((x) => .45 + .55 * (x / m) ** 1.6); };
function daylight(s, ms = 1100) {
  s.tint = place ? tintOf(place) : [1, 1, 1];
  s.to("day", (dark() ? .035 : 1.02) * (s.dim ?? 1), ms, "inOut"); s.to("moon", dark() ? 1.9 : 0, ms, "inOut");
  s.stale = true;
}
const CANVAS = { pair: "#pair .piece", rooms: "#group", room: "#room .piece", new: "#new .piece", home: "#devices .home" };
const scene = (id) => (scenes[id] ??= new Scene($(CANVAS[id])));
for (const b of document.querySelectorAll(".theme")) {
  b.onclick = () => theme(dark() ? "light" : "dark");
}
function theme(t) {
  root.dataset.theme = t;
  localStorage.setItem("kiln-theme", t);
  nightfall(1100);
}
function nightfall(ms) {
  $('meta[name="theme-color"]').content = dark() ? "#0C1220" : "#A6C8EA";
  land.dusk(dark() ? 1 : 0, ms);
  for (const s of Object.values(scenes)) daylight(s, ms);
  heat(ms);
}
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", (e) => {
  if (localStorage.getItem("kiln-theme")) return;
  root.dataset.theme = e.matches ? "dark" : "light";
  nightfall(1100);
});

/** Set every fire to match the rooms: the group on the first page, and the piece of the open room. */
function heat(ms) {
  const go = (s, key, want) => { const on = want && !kiln.asleep; return s.to(key, on ? (dark() ? .86 : 1) : 0, ms ?? (on ? 1500 : 3200), on ? "catch" : "cool"); };
  if (scenes.home?.def) go(scenes.home, "fire-kiln", true);
  if (scenes.rooms?.def) for (const f of ["jar", "cup", "vase", "bowl"]) {
    const mine = rooms().filter((r) => form(r) === f), asks = mine.some((r) => r.state === "approval"), hot = mine.some((r) => r.state === "working");
    if (f === "cup") { go(scenes.rooms, "fire-cup-approval", asks); go(scenes.rooms, "fire-cup-working", hot && !asks); }
    else go(scenes.rooms, `fire-${f}-working`, hot || asks);
    if (f === "bowl") scenes.rooms.to("glaze", mine.length ? 1 : 0, 1400);
  }
  $("#rooms .slab").classList.toggle("lit", rooms().some((r) => r.state === "working"));
  if (!current) return;
  const f = form(current), s = scenes.room;
  if (s?.def && s.name === f) {
    go(s, `fire-${f}-working`, current.state === "working"); go(s, `fire-${f}-approval`, current.state === "approval");
    s.to("glaze", f === "bowl" && current.state === "idle" ? 1 : 0, ms ?? 1400);
  }
  $("#room .slab").classList.toggle("lit", current.state === "working" && !kiln.asleep); land.working(current.state === "working" && !kiln.asleep);
}

/* ---- scenery ---------------------------------------------------------------- */
$("#places").innerHTML = `<h2>Scenery</h2><p>The same places as in the terminal.</p><button class="btn each" data-place="">As kiln shows them${icon("check")}</button><div class="grid">${LANDS.map((l) => `<button class="place" data-place="${l.name}"><span><img alt="" loading="lazy" src="lands/${l.name}-day.webp"><img alt="" loading="lazy" class="n" src="lands/${l.name}-night.webp"></span><b>${l.name[0].toUpperCase() + l.name.slice(1)}</b><small>${l.desc}</small></button>`).join("")}</div>`;
const mark = () => { for (const b of document.querySelectorAll("[data-place]")) b.setAttribute("aria-pressed", b.dataset.place === (chosen || "")); };
mark();
$("#places").onclick = (e) => {
  const b = e.target.closest("[data-place]");
  if (b) scenery(b.dataset.place);
};
function scenery(name) {
  chosen = name;
  chosen ? localStorage.setItem("kiln-place", chosen) : localStorage.removeItem("kiln-place");
  mark();
  travel(route.id || route.page);
}

/* ---- the room list -------------------------------------------------------- */
const thumb = (r) => `<span class="thumb" data-thumb="${r.id}">${["working", "approval", "done", "idle"].map((s) => `<img alt="" src="pieces/${form(r)}-${s}.webp" class="${s === look(r) ? "on" : ""}">`).join("")}</span>`;
function about(r) {
  const a = nameOf(r.agent), dir = many ? `, ${r.dir}` : "";
  if (kiln.asleep) return esc(`${a}${dir}, ${r.state === "working" ? "paused" : ago(r.updated)}`);
  if (r.state === "approval") return `<span class="need">${esc(a)} needs you</span>`;
  if (kiln.state.cards?.some((c) => c.room === r.id)) return `<span class="need">${esc(a)} has a question</span>`;
  if (r.state === "working") return `<span class="ember"></span>${esc(a + dir)}, working`;
  if (r.state === "failed") return `<span class="bad">${esc(a)} hit a problem</span>`;
  return esc(`${a}${dir}, ${r.state === "idle" ? "new" : ago(r.updated)}`);
}
let many = false, sought = "";
/** Needs you first, then working, then the latest. Side chats sit under their room; subagents only while they matter. */
function order() {
  const rank = { approval: 0, working: 1 }, all = rooms(), kids = (id) => all.filter((r) => r.parent === id && (!r.helper || ["approval", "working"].includes(r.state) || r.id === current?.id || current?.id === id));
  const own = (r) => Math.min(rank[r.state] ?? 2, ...kids(r.id).map((k) => rank[k.state] ?? 2));
  const top = all.filter((r) => !r.parent || !byId(r.parent)).sort((a, b) => own(a) - own(b) || b.updated - a.updated || b.id - a.id);
  const q = sought.toLowerCase();
  return top.flatMap((r) => [r, ...kids(r.id)]).filter((r) => !q || `${r.title} ${nameOf(r.agent)} ${r.dir} ${r.group || ""}`.toLowerCase().includes(q));
}
const rows = new Map();
function list() {
  if (!kiln.state) return;
  many = new Set(rooms().map((r) => r.dir)).size > 1;
  $("#find").hidden = rooms().length < 9;
  const now = order(), keep = new Set(now.map((r) => r.id)), box = $("#list");
  for (const [id, el] of rows) if (!keep.has(id)) { el.remove(); rows.delete(id); }
  $("#none")?.remove();
  now.forEach((r, i) => {
    let el = rows.get(r.id);
    if (!el || el.dataset.form !== form(r)) {
      const old = el;
      el = document.createElement("article");
      el.dataset.room = r.id; el.dataset.form = form(r);
      el.innerHTML = `<a href="#/room/${r.id}">${thumb(r)}<div><h2></h2><p></p></div></a>`;
      old?.remove(); rows.set(r.id, el);
    }
    el.className = `room ${{ approval: "needs", working: "works" }[r.state] || ""} ${r.parent ? "child" : ""} ${r.unread && r.id !== current?.id ? "unread" : ""} ${r.id === current?.id && wide.matches ? "here" : ""}`;
    el.title = r.title;
    const h = $("h2", el), p = $("p", el), t = about(r);
    if (h.textContent !== r.title) h.textContent = r.title;
    if (p.dataset.is !== t) { p.dataset.is = t; p.innerHTML = t; }
    for (const im of el.querySelectorAll(".thumb img")) im.classList.toggle("on", im.src.endsWith(`-${look(r)}.webp`));
    if (box.children[i] !== el) box.insertBefore(el, box.children[i] || null);
  });
  if (!now.length) box.insertAdjacentHTML("beforeend", `<div id="none"><p>${sought ? `No room matches \u201c${esc(sought)}\u201d.` : "No rooms yet. Start one and it opens in kiln too."}</p>${sought ? "" : `<a class="btn main" href="#/new">Start a chat</a>`}</div>`);
  $("#open") && ($("#open").textContent = `${rooms().length} ${rooms().length === 1 ? "room" : "rooms"} open`);
  for (const el of document.querySelectorAll(".computer")) el.textContent = kiln.state.computer;
  spots();
  const need = rooms().filter((r) => r.state === "approval").length;
  document.title = `${need ? `(${need}) ` : ""}${titled}`;
}
let titled = "kiln";
$("#find input").oninput = (e) => { sought = e.target.value.trim(); list(); };
setInterval(list, 30000); // "3 min ago" keeps moving

/** The pieces on the first page are doors too: each leads to the room of its agent that most wants you. */
const SPOTS = [["cup", .05, .55, .29, .89, .128, .55], ["vase", .23, .07, .46, .50, .344, .06], ["jar", .44, .36, .80, .88, .614, .36], ["bowl", .75, .70, .98, .86, .855, .70]];
$("#spots").innerHTML = SPOTS.map(() => `<a class="spot" tabindex="-1" aria-hidden="true"></a>`).join("");
function spots() {
  const c = $("#group"), w = c.offsetWidth, h = c.offsetHeight;
  if (!w) return;
  const box = c.getBoundingClientRect(), sky = c.parentElement.getBoundingClientRect(), x = box.left - sky.left, y = box.top - sky.top, all = order(), t = $("#tag");
  const asks = all.find((r) => r.state === "approval");
  SPOTS.forEach(([f, x0, y0, x1, y1, tx, ty], i) => {
    const a = $("#spots").children[i], r = all.find((r) => form(r) === f);
    a.hidden = !r; if (r) a.href = `#/room/${r.id}`;
    a.style.cssText = `left:${x + x0 * w}px;top:${y + y0 * h}px;width:${(x1 - x0) * w}px;height:${(y1 - y0) * h}px`;
    if (asks && form(asks) === f) { t.style.left = `${Math.min(sky.width - t.offsetWidth - 4, Math.max(4, x + tx * w - t.offsetWidth / 2))}px`; t.style.top = `${Math.max(4, y + ty * h - t.offsetHeight - 14)}px`; }
  });
  t.classList.toggle("off", !asks);
}
new ResizeObserver(spots).observe($("#group"));

/* ---- one room ------------------------------------------------------------- */
const pane = () => (wide.matches ? $("#scroll") : document.scrollingElement);
let stuck = true; // following the newest words, until you scroll up
const toEnd = (smooth) => { const el = pane(); el.scrollTo({ top: el.scrollHeight, behavior: smooth && !still.matches ? "smooth" : "instant" }); };
const follow = () => { if (stuck) toEnd(false); else $("#latest").hidden = false; };
const talk = new Talk($("#talk"), follow);
function scrolled() {
  if (!current) return;
  const el = pane(), left = el.scrollHeight - el.scrollTop - el.clientHeight;
  stuck = left < 90;
  if (stuck) $("#latest").hidden = true;
  land.scroll(Math.max(0, left) / -3);
  if (!wide.matches) $("#room .bar").classList.toggle("solid", scrollY > $("#room .sky").offsetHeight - 78);
}
addEventListener("scroll", scrolled, { passive: true }); $("#scroll").addEventListener("scroll", scrolled, { passive: true });
$("#latest").onclick = () => { stuck = true; toEnd(true); $("#latest").hidden = true; };
$("#older").onclick = async () => {
  const el = pane(), was = el.scrollHeight - el.scrollTop, r = kiln.room();
  try { await kiln.earlier(r.id); } catch (e) { return toast(e.message); }
  if (kiln.room() !== r) return;
  talk.clear(); talk.show(r, true); $("#older").hidden = !r.from;
  el.scrollTop = el.scrollHeight - was;
};

const openRoom = async (r) => {
  const same = current?.id === r.id;
  current = r;
  kiln.open(r.id);
  head();
  if (!same) {
    stuck = true; sent = null;
    $("#text").value = kept(`draft-${r.id}`) || ""; pics = []; drawPics(); slash.hide(); drawCards();
    const have = kiln.room();
    talk.clear(); $("#ask").replaceChildren(); $("#plan").replaceChildren(); $("#queue").replaceChildren(); $("#older").hidden = true; asked = "";
    if (have.ready) drawRoom(true); else $("#talk").innerHTML = `<div class="item loading" aria-label="Loading"><i></i><i></i><i></i></div>`;
    dropDiff();
  }
  composer();
  const s = scene("room"), quick = swift, f = form(r), sky = $("#room .sky");
  sky.style.setProperty("--foot", SCENES[f].foot); sky.style.setProperty("--wide", { jar: .50, cup: .46, vase: .36, bowl: .34 }[f]);
  if (s.room !== r.id) {
    s.room = r.id;
    if (s.def && s.name !== f) { delete s.canvas.dataset.ready; await wait(still.matches || quick ? 0 : 140); }
    if (s.room !== r.id) return;
    await s.load(f).catch(() => {});
    if (s.room !== r.id || !s.def) return;
    s.set({ [`fire-${f}-working`]: 0, [`fire-${f}-approval`]: 0, glaze: 0 });
    daylight(s, 0); heat(quick ? 0 : 900);
  } else heat();
};

function head() {
  const r = current, m = kiln.room(r.id)?.meta;
  $("#room-h").textContent = r.title;
  const s = kiln.asleep ? "Asleep" : { approval: "Waiting for you", working: m?.starting ? "Waking up" : "Working", failed: "Hit a problem", done: "Finished", idle: "Ready when you are" }[r.state];
  $("#room-dir").innerHTML = `<span class="live">${s}${r.state === "working" && kiln.room(r.id)?.started != null ? ` ${clock((performance.now() - kiln.room(r.id).started) / 1000)}` : ""}</span> <span class="where">${esc(m?.branch ? `${r.dir}, ${m.branch.replace(/^kiln\//, "")}` : r.dir)}</span>`;
  const key = r.id + s;
  if ($("#now").dataset.key !== key) { $("#now").dataset.key = key; $("#now").innerHTML = `<div class="swap"><b>${s}</b><time aria-live="off"></time></div>`; }
  const c = m?.changes;
  $("#todiff").hidden = r.helper; $("#todiff").href = `#/room/${r.id}/changes`;
  const t = c?.[0] ? `<span class="word-diff">Diff</span>${stat(c[1], c[2])}` : "Diff";
  if ($("#todiff").dataset.is !== t) { $("#todiff").dataset.is = t; $("#todiff").innerHTML = t; }
}
setInterval(() => {
  const r = kiln.room();
  if (current?.state !== "working" || r?.started == null || kiln.asleep) return;
  const t = clock((performance.now() - r.started) / 1000), el = $("#now time");
  if (el) el.textContent = t;
  $("#room-dir .live").textContent = `Working ${t}`;
}, 500);
const stat = (a, d) => `<span class="stat"><span class="plus">+${a}</span> <span class="minus">\u2212${d}</span></span>`;

function drawRoom(fresh) {
  const r = kiln.room();
  if (!r?.ready || r.id !== current?.id) return;
  if (sent && (r.blocks.some((b) => b?.n >= sent.from && b.kind === "user") || r.meta.queue.length > sent.queue)) { sent.el.remove(); sent = null; }
  talk.show(r, fresh);
  if (!r.blocks.length && !sent) $("#talk").innerHTML = `<p class="item empty">Tell ${esc(nameOf(current.agent))} what you'd like done.</p>`; else $("#talk .empty")?.remove();
  $("#talk .loading")?.remove();
  if (sent) $("#talk").append(sent.el);
  $("#older").hidden = !r.from;
  settleLeft();
  drawAsk(r.meta); drawPlan(r.meta); drawQueue(r.meta); drawDrive(r.meta); drawCards(); head(); composer(); drawAway();
  follow();
}

/* ---- questions ------------------------------------------------------------ */
let asked = "";
const nice = (s) => s[0].toUpperCase() + s.slice(1);
/** kiln's own words for each choice, made plain where they are known, with what "always" covers spelled out. */
function choice(c, permission) {
  const every = c.label.match(/^always (?:allow )?(\w+) here$/i);
  if (every) return { ...c, text: `Always allow ${every[1]} here`, fine: `Every ${every[1]} step in this room will then run without asking.`, rank: 3 };
  if (permission && /everything|full access/i.test(c.label)) return { ...c, text: nice(c.label), fine: "No more questions here: commands run and files change without asking.", rank: 4, sure: true };
  if (permission && /^always$/i.test(c.label)) return { ...c, text: "Always allow", fine: "The agent decides how much this covers.", rank: 3 };
  if (permission && c.allow) return { ...c, text: "Allow once", rank: 1 };
  if (permission && (c.key === "n" || /^(deny|no|reject|decline)/i.test(c.label))) return { ...c, text: nice(c.label), rank: 0 };
  return { ...c, text: nice(c.label), rank: 2 };
}
function drawAsk(m) {
  const q = m.asks[0], box = $("#ask"), key = q ? JSON.stringify([q, m.asks.length, kiln.readonly]) : "";
  $("#room").classList.toggle("asking", !!q);
  if (!q) $("#room").classList.remove("replying");
  if (key === asked) return;
  asked = key;
  const old = box.firstElementChild;
  if (old) { old.inert = true; old.classList.add("shut"); setTimeout(() => old.remove(), still.matches ? 0 : 520); }
  if (!q) return;
  const cs = q.choices.map((c) => choice(c, q.permission)), no = cs.find((c) => c.rank === 0), yes = cs.find((c) => c.rank === 1), rest = cs.filter((c) => c !== no && c !== yes);
  const btn = (c, k) => `<button class="btn ${k}" data-key="${esc(c.key)}">${esc(c.text)}<kbd>${esc(c.key.toUpperCase())}</kbd></button>`;
  const told = q.permission && q.detail.trim() && !q.detail.trim().includes("\n") && q.title.includes(q.detail.trim()); // the title only repeats the command
  const el = document.createElement("div");
  el.className = "fold card";
  el.innerHTML = `<div><div class="askcard"><h2>${esc(told ? `${nameOf(current.agent)} wants to run this` : nice(q.title))}${m.asks.length > 1 ? `<span class="of">1 of ${m.asks.length}</span>` : ""}</h2>${q.detail.trim() ? `<pre class="cmd" tabindex="0">${/^@@ /m.test(q.detail) ? code(q.detail) : esc(q.detail.trim())}</pre>` : ""}${kiln.readonly ? `<p>This link is view only. Answer in kiln.</p>` : yes || no ? `<div class="pair-btns">${no ? btn(no, "no") : ""}${yes ? btn(yes, "main") : ""}</div>` : ""}${kiln.readonly ? "" : yes || no ? `<button class="btn reply" data-reply>Reply instead</button>${rest.map((c) => `${btn(c, c.sure ? "quiet sure" : "quiet")}${c.fine ? `<p class="fine">${esc(c.fine)}</p>` : ""}`).join("")}` : `<div class="options">${cs.map((c) => btn(c, "option")).join("")}</div><button class="btn reply" data-reply>Reply instead</button>`}</div></div>`;
  el.q = q;
  box.append(el);
  navigator.vibrate?.(12);
}
async function answer(key) {
  const el = $("#ask .card:not(.shut)");
  if (!el || el.busy || kiln.readonly) return;
  if (kiln.asleep) return toast("You can answer when your computer is awake.");
  if (choice(el.q.choices.find((c) => c.key === key), el.q.permission).sure && !confirm(`Let ${nameOf(current.agent)} run commands and change files in this room without asking?`)) return;
  el.busy = true;
  $(`[data-key="${CSS.escape(key)}"]`, el)?.classList.add("chosen");
  for (const b of el.querySelectorAll("button")) b.disabled = true;
  try { await kiln.act("answer", { key, title: el.q.title, detail: fingerprint(el.q.detail) }); }
  catch (e) { toast(e.message); el.busy = false; for (const b of el.querySelectorAll("button")) { b.disabled = false; b.classList.remove("chosen"); } }
}
$("#ask").onclick = (e) => {
  if (e.target.closest("[data-reply]")) { $("#room").classList.add("replying"); $("#text").focus(); return; }
  const b = e.target.closest("[data-key]");
  if (b) answer(b.dataset.key);
};
addEventListener("keydown", (e) => { // the terminal's own keys
  if (e.metaKey || e.ctrlKey || e.altKey || e.target.closest("input, textarea, select, [popover]")) return;
  const el = $("#ask .card:not(.shut)");
  if (el && $("#room").classList.contains("on") && el.q.choices.some((c) => c.key === e.key)) { e.preventDefault(); answer(e.key); }
});

/* ---- plan and queue ------------------------------------------------------- */
function drawPlan(m) {
  const p = m.plan, box = $("#plan"), left = p.some(([, s]) => s < 2), key = JSON.stringify([p, m.busy, m.asks.length]);
  if (box.dataset.is === key) return;
  box.dataset.is = key;
  if (!p.length || (!left && !m.busy)) { box.replaceChildren(); return; }
  const done = p.filter(([, s]) => s === 2).length, was = $("details", box), open = left && (was?.dataset.shut ? false : true);
  const shut = was?.dataset.shut;
  box.innerHTML = `<details class="plan" ${open ? "open" : ""}><summary><b>Plan</b><span class="soft">${done} of ${p.length} done</span>${icon("down", "chev")}</summary><ol>${p.map(([t, s]) => `<li class="s${s}"><span class="mark">${s === 2 ? icon("check", "ok") : s === 1 && m.busy && !m.asks.length ? `<span class="arc"></span>` : `<span class="ring"></span>`}</span><span class="${s === 1 && m.busy && !m.asks.length ? "busy" : ""}">${esc(t)}</span></li>`).join("")}</ol></details>`;
  if (shut) box.firstChild.dataset.shut = 1;
  $("summary", box).onclick = () => { const d = box.firstChild; if (d.open) d.dataset.shut = 1; else delete d.dataset.shut; };
}
function drawQueue(m) {
  const key = JSON.stringify(m.queue), box = $("#queue");
  if (box.dataset.is === key) return;
  box.dataset.is = key;
  box.innerHTML = m.queue.map((q, i) => `<div class="next">${icon("clock")}<span>${esc(q.text)}</span><span class="soft">next</span>${kiln.readonly ? "" : `<button type="button" data-unqueue="${i}" aria-label="Take back this message">${icon("x")}</button>`}</div>`).join("");
}
/** A loop or goal that keeps this room going. */
function drawDrive(m) {
  const d = m.drive, box = $("#drive"), key = JSON.stringify([d, kiln.readonly]);
  if (box.dataset.is === key) return;
  box.dataset.is = key;
  const at = !d ? "" : d.paused ? "paused" : d.next ? `next at ${new Date(d.next * 1000).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}` : "";
  box.innerHTML = d ? `<div class="next">${icon("spark")}<span title="${esc(d.text)}">${d.kind === "loop" ? "Loop" : "Goal"}: ${esc(d.text)}</span><span class="soft">${[`${d.n} of ${d.of}`, at].filter(Boolean).join(", ")}</span>${kiln.readonly ? "" : `<button type="button" data-drive="${d.paused ? "resume" : "pause"}" aria-label="${d.paused ? "Resume" : "Pause"}">${icon(d.paused ? "play" : "pause")}</button><button type="button" data-drive="stop" aria-label="Stop the ${d.kind}">${icon("x")}</button>`}</div>` : "";
}
$("#drive").onclick = (e) => { const b = e.target.closest("[data-drive]"); if (b) tools.run(`/${kiln.room().meta.drive?.kind || "loop"} ${b.dataset.drive}`); };
/** Questions a standing agent left, in the room they came from. */
function drawCards() {
  const mine = (kiln.state?.cards || []).filter((c) => c.room === current?.id), box = $("#cards"), key = JSON.stringify([mine, kiln.readonly]);
  if (box.dataset.is === key) return;
  box.dataset.is = key;
  box.innerHTML = mine.map((c) => tools.cardHtml(c)).join("");
  if (mine.length) follow();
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
function composer() {
  const r = current, m = kiln.room(r.id)?.meta, busy = r.state === "working" || m?.busy, has = $("#text").value.trim() !== "" || pics.length > 0, stop = busy && !has && !m?.asks.length && !kiln.asleep;
  const gone = kiln.asleep && !kiln.readonly && !r.helper;
  const quiet = kiln.readonly ? "This link is view only." : r.helper ? "A subagent takes its work from its room." : "";
  $(".composer").classList.toggle("quiet", !!quiet); $("#say").inert = !!quiet;
  $("#go").classList.toggle("stop", stop); $("#go").disabled = (!stop && !has) || pics.some((p) => !p.path);
  $("#go").setAttribute("aria-label", stop ? `Stop ${nameOf(r.agent)}` : "Send");
  $("#attach").hidden = gone; if (gone && pics.length) { pics = []; drawPics(); }
  $("#text").placeholder = quiet || (gone ? "Write it now, it sends when your computer wakes" : "") || (busy ? (later() ? `Next for ${nameOf(r.agent)}` : `Steer ${nameOf(r.agent)}`) : `Message ${nameOf(r.agent)}`);
  $("#when").hidden = !busy || !has || gone; $("#when").textContent = later() ? "After this turn" : "Right away";
  $("#when").setAttribute("aria-label", `Send ${later() ? "after this turn" : "right away"}. Tap to change`);
  const a = kiln.state.agents.find((x) => x.id === r.agent), label = m?.model ? a?.models.find((x) => x.id === m.model)?.label || m.model : "Default model";
  $("#brain").innerHTML = `<span>${esc(label)}${m?.effort ? `, ${esc(m.effort)}` : ""}</span>${icon("down")}`; $("#brain").hidden = !a || !!quiet;
}
$("#when").onclick = () => { localStorage.setItem("kiln-when", later() ? "now" : "later"); composer(); $("#text").focus(); };
$("#say").onsubmit = async (e) => {
  e.preventDefault();
  const r = current, text = $("#text").value.trim(), images = pics.map((p) => p.path);
  if ($("#go").disabled) return;
  if (!text && !images.length) { $("#go").disabled = true; try { await kiln.act("stop"); } catch (err) { toast(err.message); } return composer(); }
  if (able() && !images.length && tools.isCommand(text)) {
    write(""); slash.hide();
    if (!(await tools.run(text)) && current?.id === r.id && !$("#text").value) write(text);
    return;
  }
  const once = name();
  if (kiln.asleep) return leave(r, text, once);
  const room = kiln.room(), was = pics;
  // Your words show at once; the real thing takes their place when kiln has them.
  const el = document.createElement("div");
  el.className = "item user new sending"; el.innerHTML = `${was.map((p) => `<img class="pic" alt="" src="${p.url}">`).join("")}<div class="me">${esc(text || "What is in this image?")}</div>`;
  sent = { el, from: room.from + room.blocks.length, queue: room.meta?.queue.length || 0 };
  $("#talk .empty")?.remove(); $("#talk").append(el);
  $("#text").value = ""; pics = []; drawPics(); localStorage.removeItem(`kiln-draft-${r.id}`);
  stuck = true; composer(); toEnd(true);
  try { await kiln.act(later() && room.meta?.busy ? "queue" : "send", { room: r.id, text, images, once }); }
  catch (err) {
    el.remove(); if (sent?.el === el) sent = null;
    // The computer went to sleep under it: hand the message to the relay, under the same name so it cannot arrive twice.
    if (err.asleep && line && !images.length) return leave(r, text, once);
    if (current === r || current?.id === r.id) { if (!$("#text").value) $("#text").value = text; pics = was; drawPics(); composer(); } else localStorage.setItem(`kiln-draft-${r.id}`, text);
    toast(err.message);
  }
};
$("#text").oninput = () => { const v = $("#text").value; v ? localStorage.setItem(`kiln-draft-${current.id}`, v) : localStorage.removeItem(`kiln-draft-${current.id}`); composer(); slash.look(); };
const slash = new tools.Slash($("#slash"), $("#text"));
/** Put words in the message box as if they had been typed. */
function write(text, focus) { $("#text").value = text; $("#text").dispatchEvent(new Event("input")); if (focus) { $("#text").focus(); $("#text").setSelectionRange(text.length, text.length); } }
$("#text").onkeydown = (e) => { if (slash.key(e)) { e.preventDefault(); return; } if (e.key === "Enter" && !e.shiftKey && !e.isComposing && matchMedia("(hover: hover)").matches) { e.preventDefault(); $("#say").requestSubmit(); } };
$("#attach").onclick = () => $("#pick").click();
$("#pick").onchange = (e) => { take([...e.target.files]); e.target.value = ""; };
$("#text").onpaste = (e) => { const f = [...e.clipboardData.files]; if (f.length) { e.preventDefault(); take(f); } };
$("#room").ondragover = (e) => { if ([...e.dataTransfer.types].includes("Files")) { e.preventDefault(); $("#say").classList.add("drop"); } };
$("#room").ondragleave = () => $("#say").classList.remove("drop");
$("#room").ondrop = (e) => { e.preventDefault(); $("#say").classList.remove("drop"); take([...e.dataTransfer.files]); };
async function take(list) {
  if (kiln.readonly || current.helper) return;
  for (const f of list.slice(0, 8 - pics.length)) {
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
  box.innerHTML = `${mine.map((m) => `<div class="next">${icon("clock")}<span>${esc(m.text)}</span><span class="soft">${away ? "waiting" : "sending"}</span>${away ? `<button type="button" data-unleave="${m.id}" aria-label="Take back this message">${icon("x")}</button>` : ""}</div>`).join("")}${away ? `<div class="asleep">${icon("moon")}<div><b>${esc(kiln.state.computer)} is asleep or offline${t}</b><p>${current?.state === "working" ? "Its work is paused and carries on when it wakes. " : ""}You can still read here. Messages you write now are encrypted and send when it's back.</p></div></div>` : ""}`;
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
  const m = kiln.room()?.meta, a = kiln.state.agents.find((x) => x.id === current.agent), one = a.models.find((x) => x.id === m?.model), levels = one?.efforts.length ? one.efforts : a.efforts, stopped = !m || m.busy || m.asks.length;
  const row = (id, t, on) => `<button class="opt" data-model="${esc(id)}" aria-pressed="${on}" ${stopped ? "disabled" : ""}>${esc(t)}${icon("check")}</button>`;
  $("#models").innerHTML = `${stopped ? `<p class="soft">You can switch once this turn ends.</p>` : ""}<h3>Effort</h3><div class="seg">${levels.map((l) => `<button data-effort="${esc(l)}" aria-pressed="${l === m?.effort}" ${stopped ? "disabled" : ""}>${esc(nice(l))}</button>`).join("")}</div><h3>Model</h3>${row("", "Default", !m?.model)}${a.models.map((x) => row(x.id, x.label, x.id === m?.model)).join("")}`;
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
  hang($("#menu"), $("#more"));
  $("#menu").innerHTML = `${m?.modes?.length ? `<p class="soft modes">On in this room: ${esc(m.modes.join(", "))}</p>` : ""}<button class="opt" data-do="rename" ${no}>Rename</button><button class="opt" data-do="auto" ${no}><span>Full access<small>${m?.auto ? "On: this room never asks before it acts" : "Off: kiln asks before risky steps"}</small></span></button><button class="opt no" data-do="archive" ${no}>Archive</button>`;
});
$("#menu").onclick = async (e) => {
  const w = e.target.closest("[data-do]")?.dataset.do, r = current, m = kiln.room()?.meta;
  if (!w) return;
  $("#menu").hidePopover();
  try {
    if (w === "rename") { const t = prompt("Room name", r.title); if (t?.trim()) await kiln.act("rename", { text: t }); }
    if (w === "auto") { if (!m.auto && !confirm(`Let ${nameOf(r.agent)} run commands and change files in this room without asking?`)) return; await kiln.act("auto", { on: !m.auto }); toast(m.auto ? "kiln will ask first again" : "Full access is on"); }
    if (w === "archive") { if (!confirm(`Archive \u201c${r.title}\u201d? You can bring it back from Archived.`)) return; mine = r.id; await kiln.act("archive"); go("#/rooms"); toast("Archived"); }
  } catch (err) { toast(err.message); }
};

/* ---- changes -------------------------------------------------------------- */
let FILES = [], shown = 0, split = false, diffFor = null, diffKey = "", turn = false, diffWait;
const LINES = 1200;
function dropDiff() { diffFor = null; diffKey = ""; FILES = []; $("#files").replaceChildren(); $("#which").replaceChildren(); $("#total").textContent = ""; $("#scope").hidden = true; blank("Reading changes"); }
function blank(s) { $("#site").classList.add("small"); $("#diff").className = "diff"; $("#diff").innerHTML = `<p class="none">${esc(s)}</p>`; }
/** Fetch when shown and when the room's changes moved, never on a timer. */
function wantDiff() {
  if (!$("#changes").classList.contains("on") || !current) return;
  const r = kiln.room(), key = JSON.stringify([current.id, turn, r?.meta?.changes, r?.meta?.busy]);
  if (key === diffKey) return;
  const first = diffFor !== current.id;
  diffKey = key; diffFor = current.id;
  clearTimeout(diffWait);
  diffWait = setTimeout(async () => {
    const id = current?.id, was = FILES[shown]?.f;
    let v;
    try { v = await kiln.diff(id, turn); } catch (e) { diffKey = ""; if (first) blank(kiln.asleep ? "Changes load when your computer wakes." : e.message); return; }
    if (current?.id !== id) return;
    $("#scope").hidden = !v.has_base; $("#scope").textContent = turn ? "Last turn" : "All changes"; $("#scope").setAttribute("aria-label", `Showing ${turn ? "the last turn" : "all changes"}. Tap to switch`);
    const now = parseDiff(v.diff);
    if (JSON.stringify(now) === JSON.stringify(FILES) && FILES.length) return;
    FILES = now;
    $("#ship").hidden = !able() || kiln.readonly || !!v.why;
    $("#total").innerHTML = FILES.length ? `${FILES.length} ${FILES.length === 1 ? "file" : "files"}, ${stat(FILES.reduce((n, f) => n + f.add, 0), FILES.reduce((n, f) => n + f.del, 0))}` : "";
    if (!FILES.length) { $("#files").replaceChildren(); $("#which").replaceChildren(); return blank(v.why || (turn ? "The last turn changed nothing." : "Nothing has changed since the last commit.")); }
    $("#site").classList.toggle("small", FILES.length < 2);
    $("#files").innerHTML = `<span class="slide"></span>` + FILES.map((f, i) => `<button data-file="${i}" title="${esc(f.f)}"><code><bdi>${esc(f.f)}</bdi></code>${f.how ? `<span class="how">${f.how}</span>` : ""}${stat(f.add, f.del)}</button>`).join("") + (v.cut ? `<p class="none">The rest of this diff is too long to show here.</p>` : "");
    const at = $("#diff").scrollTop, i = Math.max(0, FILES.findIndex((f) => f.f === was));
    file(i, FILES[i].f === was); if (FILES[i].f === was) $("#diff").scrollTop = at;
  }, first ? 0 : 600);
}
$("#ship").onsubmit = async (e) => { e.preventDefault(); const f = $("#ship-text"), t = f.value.trim(); if (!t) return f.focus(); if (await ship(e.submitter, `/commit ${t}`)) f.value = ""; };
$("#ship").onclick = (e) => { const b = e.target.closest("[data-ship]"); if (b) ship(b, `/${b.dataset.ship}`); };
async function ship(b, line) {
  for (const x of $("#ship").querySelectorAll("button")) x.disabled = true;
  try { return await tools.run(line); } finally { for (const x of $("#ship").querySelectorAll("button")) x.disabled = false; diffKey = ""; wantDiff(); }
}
$("#scope").onclick = () => { turn = !turn; wantDiff(); };
$("#which").onclick = () => $("#which").setAttribute("aria-expanded", String($("#which").getAttribute("aria-expanded") !== "true"));
function file(i, quiet, all) {
  const f = FILES[i], el = $("#diff"), lang = f.f.split(".").at(-1);
  if ($(".slide")) $(".slide").style.translate = `0 ${i * 40}px`;
  shown = i;
  $("#which").innerHTML = `<code><bdi>${esc(f.f)}</bdi></code>${stat(f.add, f.del)}${FILES.length > 1 ? `<span class="n">${i + 1} of ${FILES.length}</span>${icon("down", "chev")}` : ""}`; $("#which").disabled = FILES.length < 2; $("#which").setAttribute("aria-expanded", "false");
  for (const b of document.querySelectorAll("[data-file]")) b.setAttribute("aria-pressed", b.dataset.file === String(i));
  if (f.binary || !f.hunks.length) { el.className = "diff"; el.innerHTML = `<p class="none">${f.binary ? "A binary file. There are no lines to show." : f.how === "renamed" ? `Renamed from ${esc(f.was)}, otherwise the same.` : "Only its permissions changed."}</p>`; return; }
  const kind = (l) => (l[0] === "+" ? "a" : l[0] === "-" ? "d" : "");
  let total = 0, html = "";
  for (const h of f.hunks) {
    if (total > LINES && !all) break;
    const dent = Math.min(...h.lines.filter((l) => l.slice(1).trim()).map((l) => l.slice(1).search(/\S/)), 99) % 99;
    const text = (l) => { const c = l.slice(1 + dent).replace(/\t/g, "    "), at = Math.max(0, c.search(/\S/)); return `<i style="--in:${at}">${code(c.slice(at), lang)}</i>`; }; // wrapped lines hang from their own indent
    let o = h.o, n = h.n;
    if (h !== f.hunks[0] || h.at) html += `<p class="gap">${esc(h.at) || "\u22ef"}</p>`;
    const L = all ? h.lines : h.lines.slice(0, LINES - total + 1); total += h.lines.length;
    if (split) { // old on the left, new on the right, changed runs lined up
      const cell = (k, no, l) => (l === undefined ? `<span class="x"></span>`.repeat(3) : `<span class="${k && k + "x"}">${no}</span><span class="m ${k && k + "x"}">${k === "a" ? "+" : k === "d" ? "\u2212" : ""}</span><span class="${k && k + "x"}">${text(l)}</span>`);
      for (let k = 0; k < L.length;) {
        if (!kind(L[k])) { html += `<div>${cell("", o++, L[k])}${cell("", n++, L[k])}</div>`; k++; continue; }
        const del = [], add = [];
        while (k < L.length && kind(L[k])) (kind(L[k]) === "d" ? del : add).push(L[k++]);
        for (let m = 0; m < Math.max(del.length, add.length); m++) html += `<div>${cell("d", del[m] === undefined ? "" : o++, del[m])}${cell("a", add[m] === undefined ? "" : n++, add[m])}</div>`;
      }
    } else for (const l of L) { const k = kind(l); html += `<div class="${k}"><span>${k === "d" ? (o++, "") : (k || o++, n++)}</span><span>${k === "a" ? "+" : k === "d" ? "\u2212" : ""}</span><span>${text(l)}</span></div>`; }
  }
  if (total > LINES && !all) html += `<p class="none"><button class="btn" data-all>Show the whole file</button></p>`;
  el.className = `diff ${split ? "split" : ""}`; el.innerHTML = html;
  if (!quiet) { el.scrollTop = 0; el.animate(still.matches ? [] : [{ opacity: 0 }, { opacity: 1 }], { duration: 220, easing: "ease-out" }); }
}
$("#files").onclick = (e) => { const b = e.target.closest("[data-file]"); if (b) file(+b.dataset.file); };
$("#diff").onclick = (e) => { if (e.target.closest("[data-all]")) file(shown, true, true); };

/* ---- copying -------------------------------------------------------------- */
addEventListener("click", async (e) => {
  const more = e.target.closest(".more"); if (more) { more.previousElementSibling.classList.remove("long"); more.remove(); return; }
  const b = e.target.closest(".copy");
  if (!b) return;
  const item = b.closest(".item"), text = b.classList.contains("whole") ? [...talk.items.values()].find((i) => i.el === item)?.text : $("pre", b.closest(".code")).innerText;
  try { await navigator.clipboard.writeText(text); } catch { return toast("This browser only allows copying over https."); }
  const s = $("span", b), was = s.textContent; s.textContent = "Copied"; setTimeout(() => { s.textContent = was; }, 1400);
});

/* ---- new chat ------------------------------------------------------------- */
const PICK = [["jar", 14.7, "claude"], ["cup", 38.2, "codex"], ["vase", 61.7, "agy"], ["bowl", 85.3, "opencode"]];
let picked = "claude", built = "";
function drawNew() {
  const have = kiln.state.agents.map((a) => a.id), key = JSON.stringify([kiln.state.agents, kiln.state.git, kiln.readonly]);
  if (key === built) return;
  built = key;
  const others = have.filter((a) => !PICK.some((p) => p[2] === a)), text = $("#first")?.value || kept("draft-new") || "";
  if (!have.includes(picked)) picked = have.includes(kept("agent")) ? kept("agent") : have[0];
  $("#start").innerHTML = `<fieldset class="agents" id="agents"><legend class="sr">Agent</legend>${PICK.map(([f, x, a]) => `<label style="left:${x}%" ${have.includes(a) ? "" : `class="none" title="Not installed on ${esc(kiln.state.computer)}"`}><input type="radio" name="agent" value="${a}" ${have.includes(a) ? "" : "disabled"}><span>${nameOf(a)}</span></label>`).join("")}</fieldset>
    ${others.length ? `<div class="seg others" role="group" aria-label="More agents">${others.map((a) => `<button type="button" data-agent="${esc(a)}">${esc(nameOf(a))}</button>`).join("")}</div>` : ""}
    <textarea id="first" aria-label="First message"></textarea>
    <div class="set"><label class="field"><small>Model</small><select id="model"></select>${icon("down")}</label><label class="field"><small>Effort</small><select id="effort"></select>${icon("down")}</label></div>
    ${kiln.state.git ? `<label class="switch"><div><b>Own worktree</b><p>Changes in ${esc(kiln.state.dir)} stay separate until you merge.</p></div><input id="worktree" type="checkbox" role="switch" checked></label>` : ""}
    <button class="btn main" id="begin" disabled>Start chat</button>`;
  $("#first").value = text;
  $("#agents").onchange = (e) => pick(e.target.value);
  $("#first").oninput = () => { localStorage.setItem("kiln-draft-new", $("#first").value); $("#begin").disabled = !$("#first").value.trim() || kiln.readonly; };
  $("#model").onchange = levels;
  $("#first").oninput();
  pick(picked, 0);
}
function levels() {
  const a = kiln.state.agents.find((x) => x.id === picked), m = a?.models.find((x) => x.id === $("#model").value), l = m?.efforts.length ? m.efforts : a?.efforts || [];
  $("#effort").innerHTML = `<option value="">Default${m?.effort ? ` (${esc(m.effort)})` : ""}` + l.map((e) => `<option value="${esc(e)}">${esc(nice(e))}`).join("");
}
function pick(a, ms = 600) {
  if (!a) { $("#first").placeholder = "No coding agent is installed on this computer yet."; return; }
  picked = a; localStorage.setItem("kiln-agent", a);
  for (const [f, , id] of PICK) scenes.new?.to(`spot-${f}`, id === a ? (dark() ? 2.6 : 1.5) : 0, ms, "out");
  const on = $(`#agents input[value="${CSS.escape(a)}"]`); for (const i of document.querySelectorAll("#agents input")) i.checked = i === on;
  for (const b of document.querySelectorAll(".others button")) b.setAttribute("aria-pressed", b.dataset.agent === a);
  $("#model").innerHTML = `<option value="">Default` + kiln.state.agents.find((x) => x.id === a).models.map((m) => `<option value="${esc(m.id)}">${esc(m.label)}`).join("");
  levels();
  $("#first").placeholder = `What should ${nameOf(a)} do?`;
}
$("#start").onclick = (e) => { const b = e.target.closest("[data-agent]"); if (b) pick(b.dataset.agent); };
$("#start").onsubmit = async (e) => {
  e.preventDefault();
  const text = $("#first").value.trim(), b = $("#begin");
  if (!text || b.disabled) return;
  b.disabled = true; b.innerHTML = `<span class="arc"></span>Starting`;
  try {
    const v = await kiln.act("new", { agent: picked, model: $("#model").value, effort: $("#effort").value, worktree: $("#worktree")?.checked || false, text });
    $("#first").value = ""; localStorage.removeItem("kiln-draft-new");
    for (let i = 0; i < 80 && !byId(v.room); i++) await wait(50);
    go(`#/room/${v.room}`);
  } catch (err) { toast(err.message); }
  b.textContent = "Start chat"; $("#first").oninput();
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
  $("#pair-p").textContent = why || (token ? "This browser will be able to read your rooms, answer for you and start agents on your computer." : "Run /remote in kiln on your computer, then scan the code or paste its link.");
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
  const s = scenes.pair, b = $("#connect");
  b.disabled = true;
  try {
    if (mode === "relay") { const l = await pairThrough(place_, token); localStorage.setItem("kiln-computer", l.pc.id); line = l; use(l); } else await kiln.pair(token);
  } catch (e) { b.disabled = false; if (!e.offline && e.status !== 429) token = ""; return askPair(e.asleep ? "That computer is asleep or kiln is closed. Wake it, then connect." : e.why || e.message); }
  token = ""; b.disabled = false;
  first = false;
  kiln.start();
  $("#pair").classList.add("go"); $("#pair .slab").classList.add("lit"); $("#pair").inert = true; land.working(true);
  preload("rooms").catch(() => {});
  if (s?.def && !still.matches) {
    s.to("fire-kiln", 1.35, 1000, "catch");
    $("#flash").animate([{ opacity: 0, transform: "scale(.1)" }, { opacity: 1, transform: "scale(1)" }], { duration: 560, delay: 860, easing: "cubic-bezier(.55,0,.8,.5)", fill: "both" });
    await wait(1440);
  }
  for (let i = 0; i < 100 && !kiln.state; i++) await wait(50);
  go("#/rooms", false);
  if (!still.matches) $("#flash").animate([{ opacity: 1, transform: "none" }, { opacity: 0, transform: "none" }], { duration: 1000, delay: 80, easing: "cubic-bezier(.3,0,.3,1)", fill: "both" });
};

/* ---- devices -------------------------------------------------------------- */
let others = [];
async function drawDevices() {
  const s = kiln.state;
  if (line) others = (await computers.all()).filter((c) => c.id !== line.pc.id);
  if (route.page !== "devices" || !kiln.state) return;
  $("#devices-body").innerHTML = `<a class="device main" href="#/rooms"><span class="dot"></span><div><h2 class="computer">${esc(s.computer)}</h2><p>${kiln.asleep ? "Asleep or offline" : `Running kiln, <span id="open"></span>`}</p>${s.awake && !kiln.asleep ? `<p>${esc(s.awake.says)}</p>` : ""}</div>${icon("check")}</a>
    ${others.map((c) => `<button class="device" data-computer="${esc(c.id)}"><div><h3>${esc(c.name)}</h3><p>Tap to switch to it</p></div></button>`).join("")}
    <h2 class="sub">Signed-in browsers</h2>
    ${s.browsers.slice().sort((a, b) => (b.id === kiln.me) - (a.id === kiln.me) || b.seen - a.seen).map((b) => `<div class="device"><div><h3>${esc(b.name)}${b.id === kiln.me ? " (this one)" : ""}</h3><p>Signed in ${ago(b.created)}</p></div><button class="btn no" data-out="${esc(b.id)}">Sign out</button></div>`).join("")}
    <p class="soft add">To add another, run <code>/remote new</code> in kiln and open its link there. Each link works once.</p>`;
  list();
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
  $("#toast").textContent = s; $("#toast").classList.add("on");
  clearTimeout(toastTimer); toastTimer = setTimeout(() => $("#toast").classList.remove("on"), Math.max(3200, s.length * 60));
}

/* ---- the bench: what is open, and how wide ------------------------------- */
// Open by default where chat and code both fit; after that it is whatever you last chose.
const kept = (k) => localStorage.getItem(`kiln-${k}`);
const diffOpen = () => (kept("changes") ?? (innerWidth >= 1280 ? "open" : "shut")) === "open";
const tight = () => innerWidth < 1200 && $("#site").classList.contains("three"); // three full columns would not fit
const folded = () => tight() || (kept("rooms") ?? (innerWidth < 1560 && (diffOpen() || panel) && current ? "fold" : "full")) === "fold";
function bench() {
  const f = folded();
  $("#site").classList.toggle("folded", f); $("#narrow").disabled = tight();
  $("#narrow").setAttribute("aria-expanded", String(!f)); $("#narrow").setAttribute("aria-label", f ? "Show the room list" : "Fold the room list");
}
$("#narrow").onclick = () => { localStorage.setItem("kiln-rooms", folded() ? "full" : "fold"); bench(); };
function changes(open) { if (!tools.mayLeave()) return; panel = null; if (route.page === "tool" && current) { history.pushState(null, "", `#/room/${current.id}`); route = parse(); } localStorage.setItem("kiln-changes", open ? "open" : "shut"); if (route.page === "changes" && !open) go(`#/room/${route.id}`, false); show(route); if (open) $("#changes h1").focus({ preventScroll: true }); else $("#todiff").focus({ preventScroll: true }); }
$("#shut").onclick = () => changes(false);
const setDiff = (w) => { w ? $("#site").style.setProperty("--diff", `${Math.round(w)}px`) : $("#site").style.removeProperty("--diff"); w ? localStorage.setItem("kiln-diff", Math.round(w)) : localStorage.removeItem("kiln-diff"); };
if (kept("diff")) setDiff(+kept("diff"));
const span = () => { const pad = 48 + 16, side = $("#rooms").offsetWidth; return [380, innerWidth - side - 420 - pad]; };
const resize = (w) => { const [lo, hi] = span(); setDiff(Math.min(hi, Math.max(lo, w))); };
for (const grip of document.querySelectorAll(".grip")) {
const panelNow = grip.parentElement;
grip.onpointerdown = (e) => {
  e.preventDefault(); grip.setPointerCapture(e.pointerId); root.classList.add("dragging");
  let x = e.clientX, width = panelNow.offsetWidth;
  grip.onpointermove = (m) => { // panels are centred, so while there is spare room the edge moves half as far as the width
    const loose = $("#rooms").getBoundingClientRect().left > 18, dx = (x - m.clientX) * (loose ? 2 : 1);
    const [lo, hi] = span();
    x = m.clientX; width = Math.min(hi, Math.max(lo, width + dx)); setDiff(width);
  };
  grip.onpointerup = grip.onpointercancel = () => { grip.onpointermove = null; root.classList.remove("dragging"); };
};
grip.ondblclick = () => setDiff(0);
grip.onkeydown = (e) => { const d = { ArrowLeft: 40, ArrowRight: -40 }[e.key]; if (d) { e.preventDefault(); resize(panelNow.offsetWidth + d); } if (e.key === "Home") setDiff(0); };
}
new ResizeObserver(([e]) => { const now = e.contentRect.width >= 1080; if (now !== split) { split = now; if (FILES.length) file(shown); } }).observe($(".work"));
$("#text").addEventListener("focus", () => { if (!wide.matches) $("#room").classList.add("typing"); });
$("#text").addEventListener("blur", () => { $("#room").classList.remove("typing"); if (!$("#text").value.trim()) $("#room").classList.remove("replying"); slash.hide(); });

/* ---- pages ---------------------------------------------------------------- */
let route = { page: "", id: "" };
let panel = null; // the tool beside the chat on a wide screen; it stays while you move between rooms
function parse() {
  const [, page = "rooms", id = "", sub = "", arg = ""] = location.hash.split("/");
  if (page === "room" && tools.isTool(sub) && able()) { let a = ""; try { a = decodeURIComponent(arg); } catch {} return { page: "tool", id: byId(id) ? +id : "", tool: sub, arg: a }; }
  if (page === "room" && byId(id)) return { page: sub === "changes" ? "changes" : "room", id: +id };
  return ["rooms", "new", "devices"].includes(page) ? { page, id: "" } : { page: "rooms", id: "" };
}
let lastRoom = 0;
function show(r) {
  const was = route, { page, id } = r, big = wide.matches;
  route = r;
  $("#room").classList.remove("typing");
  if (page === "tool") panel = { tool: r.tool, arg: r.arg }; else if (!big || !["room", "rooms"].includes(page)) panel = null;
  const on = new Set([page]);
  let room = id && byId(id);
  if (big && page !== "pair") {
    on.add("rooms");
    // On a wide screen the list is never alone: beside it sits the room you were in, or the one that wants you.
    if (page === "rooms" || (page === "tool" && !room)) room = byId(lastRoom) || order()[0];
    if ((page === "rooms" || page === "tool") && !room) { on.add("new"); drawNew(); }
    if (room) { on.add("room"); !room.helper && (page === "changes" || diffOpen()) ? on.add("changes") : on.delete("changes"); }
    if (panel) { on.add("tool"); on.delete("changes"); }
  }
  for (const v of document.querySelectorAll(".view")) v.classList.toggle("on", on.has(v.id));
  $("#site").classList.toggle("in", page !== "pair"); $("#site").classList.toggle("three", (on.has("changes") || on.has("tool")) && big); $("#site").classList.toggle("tooled", on.has("tool"));
  if (big && on.has("tool")) $("#site").classList.add("small"); else if (on.has("changes") && FILES.length) $("#site").classList.toggle("small", FILES.length < 2);
  if (page === "pair") { $("#pair").classList.remove("go"); $("#pair .slab").classList.remove("lit"); $("#pair").inert = false; land.working(false); }
  if (room) { lastRoom = room.id; openRoom(room); $("#diff-back").href = `#/room/${room.id}`; wantDiff(); }
  else { if (current) { current = null; kiln.open(null); } land.working(false); }
  if (on.has("tool")) { $("#tool-back").href = room ? `#/room/${room.id}` : "#/rooms"; $("#tool-back").setAttribute("aria-label", room ? "Back to the room" : "Back to rooms"); tools.show(panel.tool, panel.arg, room?.id || 0); } else tools.hide();
  if (page === "new") drawNew();
  if (page === "devices") drawDevices();
  if (big && page === "rooms" && room) route = { page, id: room.id };
  list(); bench();
  travel(room ? room.id : page);
  titled = `${{ pair: "Connect", rooms: "Rooms", new: "New chat", devices: "Devices", tool: tools.titleOf(r.tool) }[page] || room.title} \u00b7 kiln`; list();
  if (page === "pair") document.title = titled;
  if (!big && (page !== was.page || id !== was.id)) scrollTo(0, 0);
  if (room && !big && page === "room") requestAnimationFrame(() => { if (stuck) toEnd(false); });
  if (was.page) $(`#${page} h1`)?.focus({ preventScroll: true });
  if (page !== "pair") lineIs(); else $("#line").hidden = true;
  lightUp(on);
}
async function lightUp(on) {
  const start = async (id, name, first) => {
    if (!on.has(id === "home" ? "devices" : id)) return;
    const s = scene(id);
    if (!s.def) { await s.load(name).catch(() => {}); if (!s.def) return; daylight(s, 0); first?.(s); }
    return s;
  };
  start("pair", "kiln").then((s) => { if (s) { s.set({ "fire-kiln": 0 }); s.to("fire-kiln", .30, 2200, "inOut", 300); } });
  start("rooms", "rooms", () => { heat(1500); spots(); });
  start("new", "pick", (s) => { s.dim = .66; daylight(s, 0); pick(picked, 800); });
  start("home", "kiln", () => heat());
}

/** The live piece itself crosses the page: out of its row onto the shelf, or home again. `cut` is its box in the row's picture. */
const CUT = { jar: [.135, .865, .854], cup: [.141, .859, .873], vase: [.301, .697, .842], bowl: [.131, .867, .84] };
/** The stone stays put; what is written on it settles in. */
function arrive(page, delay) {
  for (const el of $(".slab", page).children) el.animate(el.id === "scroll" || el.matches(".composer") ? [{ opacity: 0 }, { opacity: 1 }] : [{ opacity: 0, translate: "0 10px" }, { opacity: 1, translate: "0 0" }], { duration: 340, delay, easing: "cubic-bezier(.2,.9,.25,1)", fill: "backwards" });
}
const hero = $("#room .piece");
let flight = 0, swift = false;
async function fly(r, next, open) {
  const mine = ++flight, canvas = hero, thumb = () => $(`[data-thumb="${r.id}"]`), sky = $("#room .sky");
  if (canvas.parentElement !== sky) sky.append(canvas);
  canvas.getAnimations().forEach((a) => a.cancel()); canvas.style.cssText = "";
  for (const t of document.querySelectorAll(".thumb")) t.style.visibility = "";
  const small = open && thumb().getBoundingClientRect(), big = !open && canvas.getBoundingClientRect();
  const old = $(`#${open ? "rooms" : "room"}`), top = -scrollY;
  if (!open) { Object.assign(canvas.style, { position: "fixed", zIndex: 15, left: `${big.left}px`, top: `${big.top}px`, bottom: "auto", width: `${big.width}px`, height: `${big.height}px` }); document.body.append(canvas); }
  old.classList.add("leaving"); old.style.top = `${top}px`;
  swift = true; show(next); swift = false;
  old.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 90, easing: "ease-in", fill: "both" }).finished.then((a) => { old.classList.remove("leaving"); old.style.top = ""; a.cancel(); });
  const from = small || thumb().getBoundingClientRect(), to = big || canvas.getBoundingClientRect();
  const [x0, , x1, foot] = SCENES[form(r)].box, [a, b, f] = CUT[form(r)], k = from.width * (b - a) / (to.width * (x1 - x0));
  const at = `translate(${from.left + from.width * (a + b) / 2 - to.left - to.width * k / 2}px, ${from.top + from.height * f - to.top - to.height * foot * k}px) scale(${k})`;
  const page = $(`#${next.page}`);
  arrive(page, 80);
  sky.style.zIndex = 15;
  if (open) for (let i = 0; i < 24 && !(scenes.room.name === form(r) && "ready" in canvas.dataset); i++) await wait(20);
  if (mine !== flight) return;
  canvas.style.transformOrigin = "0 0"; canvas.style.transition = "none"; canvas.style.opacity = 1; canvas.style.zIndex = 15;
  if (thumb()) thumb().style.visibility = "hidden";
  await canvas.animate([{ transform: open ? at : "none" }, { transform: open ? "none" : at }], { duration: 560, easing: open ? "cubic-bezier(.25,.9,.2,1)" : "cubic-bezier(.4,.1,.15,1)", fill: "backwards" }).finished.catch(() => {});
  if (mine !== flight) return;
  if (canvas.parentElement !== sky) sky.append(canvas);
  canvas.style.cssText = ""; sky.style.zIndex = "";
  const t = thumb(); if (t) t.style.visibility = "";
}

let shownHash = "";
function go(hash, animate = true) {
  if (!kiln.state) return;
  if (hash !== shownHash && !tools.mayLeave()) { if (location.hash !== shownHash) history.pushState(null, "", shownHash || "#/rooms"); return; }
  if (location.hash !== hash) history.pushState(null, "", hash);
  shownHash = hash;
  const next = parse(), from = route;
  if (next.page === from.page && next.id === from.id && next.tool === from.tool && next.arg === from.arg && (next.page !== "tool" || panel)) return;
  if (!animate || still.matches || !from.page || from.page === "pair") return show(next);
  const pair = `${from.page}>${next.page}`;
  if (!wide.matches && scrollY < 160 && !$(".leaving") && (pair === "rooms>room" || pair === "room>rooms") && $(`[data-thumb="${next.id || from.id}"]`)) return fly(byId(next.id || from.id), next, next.page === "room");
  show(next);
  arrive($(`#${wide.matches && (next.page === "rooms" || next.page === "changes") ? "room" : next.page}`), 0);
}
addEventListener("click", (e) => {
  const a = e.target.closest('a[href^="#/"]');
  if (!a || e.metaKey || e.ctrlKey || e.shiftKey || e.button) return;
  e.preventDefault();
  if (a.id === "todiff" && wide.matches) return changes(!diffOpen() || !$("#changes").classList.contains("on"));
  go(a.getAttribute("href"));
});
const moved = () => { takeToken(); if (token) return askPair(); go(location.hash || "#/rooms"); };
addEventListener("popstate", moved); addEventListener("hashchange", moved);
const stowed = [...document.querySelectorAll("#rooms .bar > .round:not(#narrow)")];
const stow = () => (wide.matches ? $("#dock") : $("#rooms .bar")).append(...stowed); // by the thumb on a phone, out of the title's way on a desk
stow();
wide.addEventListener("change", () => { stow(); if (kiln.state) show(parse()); });
let sized;
addEventListener("resize", () => { clearTimeout(sized); sized = setTimeout(() => { bench(); if (route.page) travel(current?.id || route.page, 0); if (stuck && current) toEnd(false); }, 160); });
addEventListener("pointerover", (e) => {
  const r = byId(e.target.closest?.(".room")?.dataset.room);
  if (r) preload(form(r)).catch(() => {});
}, { passive: true });
const idle = () => new Promise((r) => (window.requestIdleCallback || setTimeout)(r));
async function warmUp() { // one at a time, in the gaps, once the first page has settled
  await wait(1200);
  if (navigator.connection?.saveData) return;
  for (const f of new Set(rooms().map(form))) { await idle(); await scene("room").warm(f).catch(() => {}); }
  await idle(); await scene("new").warm("pick").catch(() => {});
}

/* ---- the toolbox ---------------------------------------------------------- */
/** An older kiln knows nothing of the panels, so they stay out of sight. */
const able = () => kiln.state?.pages >= 1;
let kitFrom = null;
/** Hang a list under the button that opened it. On a phone it is a sheet from the bottom. */
function hang(el, from) {
  const b = from?.getBoundingClientRect(), w = el.id === "menu" ? 280 : 320;
  if (!wide.matches || !b?.width) { el.style.cssText = ""; return; }
  const down = b.top < innerHeight / 2;
  el.style.cssText = `right:auto;left:${Math.max(12, Math.min(innerWidth - w - 12, b.right - w))}px;${down ? `top:${b.bottom + 8}px;bottom:auto;max-height:${innerHeight - b.bottom - 24}px` : `top:auto;bottom:${innerHeight - b.top + 8}px`}`;
}
addEventListener("click", (e) => { const b = e.target.closest('[popovertarget="toolbox"]'); if (b) kitFrom = b; }, true);
$("#toolbox").addEventListener("beforetoggle", (e) => { if (e.newState !== "open") return; $("#toolbox").innerHTML = tools.menuHtml(!!current && !current.helper); hang($("#toolbox"), kitFrom || $("#kit-open")); });
$("#toolbox").onclick = (e) => { const b = e.target.closest("[data-tool]"); if (b) { $("#toolbox").hidePopover(); tools.pick(b.dataset.tool); } };
$("#tool-shut").onclick = () => { if (!tools.mayLeave()) return; panel = null; if (route.page === "tool") go(current ? `#/room/${current.id}` : "#/rooms", false); else show(route); };
const toolLink = (t, a = "") => `#/room/${current?.id || 0}/${t}${a ? `/${encodeURIComponent(a)}` : ""}`;
/** A room kiln has just made or brought back: wait for it to be on the list, then open it. */
async function enter(id) {
  if (!id) return;
  const from = shownHash;
  for (let i = 0; i < 100 && !byId(id); i++) await wait(50);
  if (shownHash !== from) return; // you have gone somewhere else meanwhile
  if (byId(id)) go(`#/room/${id}`); else toast("That room is taking a while to open. Look for it in the list.");
}
async function jump(id, n) {
  for (let i = 0; i < 160 && !(current?.id === id && kiln.room(id)?.ready); i++) await wait(50);
  const r = kiln.room(id);
  if (current?.id !== id || !r?.ready) return;
  const had = r.from;
  try { while (r.from > n && await kiln.earlier(id)); } catch (e) { return toast(e.message); }
  if (current?.id !== id) return;
  if (r.from !== had) { talk.clear(); talk.show(r, true); $("#older").hidden = !r.from; }
  const el = talk.find(n);
  if (!el) return;
  stuck = false; await wait(still.matches ? 0 : 60);
  el.scrollIntoView({ block: "center" }); el.classList.add("found"); setTimeout(() => el.classList.remove("found"), 2600);
}
tools.setup(kiln, {
  toast, go, able, ago, byId, nameOf, enter, jump, write, name, theme, link: toolLink,
  current: () => current, meta: () => kiln.room()?.meta, big: () => wide.matches,
  open: (t, a) => go(toolLink(t, a)),
  menu: () => { kitFrom = $("#kit-open"); $("#toolbox").showPopover(); },
  models: () => $("#models").showPopover(),
  closing: () => { mine = current?.id; },
  image: () => $("#attach").click(),
  send: () => $("#say").requestSubmit(),
  changes: () => { if (!current) return toast("Open a room first."); wide.matches ? changes(true) : go(`#/room/${current.id}/changes`); },
  async rename() { const t = prompt("Room name", current?.title); if (t?.trim()) await kiln.act("rename", { text: t }); },
  async copyLast() { const b = kiln.room()?.blocks.findLast((b) => b?.kind === "says"); if (!b) return toast("There is no reply to copy yet."); try { await navigator.clipboard.writeText(b.text); toast("Copied the last reply"); } catch { toast("This browser only allows copying over https."); } },
  scenery(a) {
    const names = LANDS.map((l) => l.name);
    if (!a) return $("#places").showPopover();
    if (a === "next") return scenery(names[(names.indexOf(place?.name) + 1) % names.length]);
    if (["mix", "auto", "on"].includes(a)) return scenery("");
    names.includes(a) ? scenery(a) : toast(a === "off" || a.startsWith("weather") ? "That one works only in kiln on your computer." : `The places are ${names.join(", ")}.`);
  },
  mention(path) { if (!current) return toast("Open a room first."); const was = $("#text").value.trimEnd(); if (!wide.matches) go(`#/room/${current.id}`); write(`${was ? `${was} ` : ""}${path} `, true); },
});
let heard = null;
function hearTools() {
  $("#quick").hidden = $("#kit-open").hidden = !able();
  if (!able()) return;
  const n = kiln.state.todos, note = kiln.state.note;
  $("#todos").hidden = !n; $("#todos").textContent = n;
  if (heard !== null && note && note.n !== heard) toast(note.text);
  heard = note?.n || 0;
  tools.news(); drawCards();
}

/* ---- live ----------------------------------------------------------------- */
let first = true;
kiln.addEventListener("state", () => {
  hearTools();
  if (line && line.pc.name !== kiln.state.computer) { line.pc.name = kiln.state.computer; computers.put(line.pc).catch(() => {}); }
  if (first) { first = false; shownHash = location.hash; show(parse()); warmUp(); return; }
  if (!route.page || route.page === "pair") return;
  if (current) {
    const r = byId(current.id);
    if (r) { const turned = r.state !== current.state; current = r; head(); composer(); if (turned) heat(); }
  } else if (wide.matches && route.page === "rooms" && rooms().length) show(parse());
  list(); heat();
  if (route.page === "new") drawNew();
  if (route.page === "devices") drawDevices();
});
kiln.addEventListener("room", (e) => { if (e.detail.id === current?.id) { drawRoom(e.detail.fresh); wantDiff(); } });
let mine = 0; // the room you are closing yourself
kiln.addEventListener("gone", (e) => { if (e.detail !== mine) toast("That room was closed in kiln."); current = null; go("#/rooms"); });
/** Away is not the same as lost: a sleeping computer keeps your messages waiting, so the page stays usable and says so. */
function lineIs() {
  const away = !kiln.online && kiln.asleep, el = $("#line");
  el.hidden = kiln.online || (away && !!kiln.state && route.page !== "devices" && !!current);
  el.innerHTML = away ? `${icon("moon")}${esc(kiln.state?.computer || "Your computer")} is asleep or offline` : `<span class="arc"></span>${kiln.fails > 4 ? "Still trying to reach your computer" : "Reconnecting to your computer"}`;
  root.classList.toggle("away", away);
  for (const d of document.querySelectorAll(".pill .dot, .device.main .dot")) { d.classList.toggle("lost", !kiln.online && !away); d.classList.toggle("asleep", away); }
  if (away !== wasAway) { wasAway = away; heat(); if (current) { head(); composer(); drawAway(); } if (route.page === "devices") drawDevices(); list(); if (!away && kiln.state) setTimeout(() => heat(), 400); }
}
let wasAway = false;
kiln.addEventListener("line", () => { lineIs(); if (kiln.online) { wantDiff(); talk.retry(); tools.refresh(); } });
setInterval(() => { if (!kiln.online) { lineIs(); drawAway(); } }, 5000);
kiln.addEventListener("signedout", async () => { const was = !!kiln.state; if (line) { await computers.drop(line.pc.id).catch(() => {}); line.drop(); line = null; use(null); if (await openLine()) return kiln.reset(); } kiln.state = null; kiln.hash = 0; kiln.seq = null; kiln.rooms.clear(); kiln.id = null; current = null; first = true; askPair(token ? "" : was ? "This browser was signed out. Run /remote in kiln for a new link." : ""); });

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
