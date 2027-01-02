// kiln in a browser: every run drawn from what it did, the trace you can read, and the proof behind it,
// live from the computer that does the work.
import * as dots from "./dots.js";
import mode from "./mode.js";
import { Beside, Kiln, fingerprint, name, use } from "./net.js";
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
/** Day and night spread from the button you pressed. */
for (const b of document.querySelectorAll(".theme")) b.onclick = () => {
  const to = dark() ? "light" : "dark"; if (still.matches || !document.startViewTransition) return theme(to);
  const r = b.getBoundingClientRect(), x = r.x + r.width / 2, y = r.y + r.height / 2, far = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
  root.classList.add("dawn"); const t = document.startViewTransition(() => theme(to));
  t.ready.then(() => root.animate({ clipPath: [`circle(0 at ${x}px ${y}px)`, `circle(${far}px at ${x}px ${y}px)`] }, { duration: 560, easing: "cubic-bezier(.4,0,.2,1)", pseudoElement: "::view-transition-new(root)" })).catch(() => {});
  t.finished.finally(() => root.classList.remove("dawn"));
};
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", (e) => { if (!kept("theme")) { root.dataset.theme = e.matches ? "dark" : "light"; paintTheme(); } });
paintTheme();
if (!/Mac|iPhone|iPad/.test(navigator.platform)) $(".cmdk").textContent = "Ctrl K";

/* ---- the list ------------------------------------------------------------- */
let titled = "kiln";
/** Runs by what they want from you. Side chats sit under their run; subagents only while they matter. */
function order() {
  const all = rooms(), kids = (id) => all.filter((r) => r.parent === id && (!r.helper || r.state === "working" || r.state === "approval" || r.id === main.current?.id)).sort((a, b) => b.updated - a.updated);
  const rank = (r, s) => (s.want ? 0 : s.ready ? 1 : works(r) ? 2 : 3);
  const top = all.filter((r) => !r.parent || !byId(r.parent)).map((r) => { const s = standing(r), own = kids(r.id), under = own.map((k) => [k, standing(k)]); return { r, s, under, g: Math.min(rank(r, s), ...under.map(([k, x]) => (x.want ? 0 : works(k) ? 2 : 3))) }; });
  for (const t of top) if (!t.s.want && t.under.some(([, x]) => x.want)) t.s = { ...t.s, want: true, says: t.under.find(([, x]) => x.want)[0].helper ? "A subagent needs you" : "Its side chat needs you" };
  top.sort((a, b) => a.g - b.g || b.r.updated - a.r.updated || b.r.id - a.r.id);
  return top;
}
const rows = new Map(), sections = new Map();
function rowFor(r, s, child, small, where) {
  let el = rows.get(r.id);
  if (!el) {
    el = document.createElement("a"); el.href = `#/room/${r.id}`; el.dataset.room = r.id;
    el.innerHTML = `<span class="gl">${lamp(s.g)}</span><b></b><i class="num"></i><small></small><canvas class="tr" aria-hidden="true"></canvas><span class="round besides" data-beside title="Open beside">${icon("columns")}</span>`; el.draggable = true;
    rows.set(r.id, el);
  }
  const b = brief(r), here = r.id === main.current?.id, near = r.id === twin.current?.id;
  const fresh = !el.met && listed; el.met = true;
  el.className = `run ${fresh ? "new" : ""} ${s.want ? "want" : ""} ${child ? "child" : ""} ${small || child ? "small" : ""} ${here ? "on" : ""} ${near ? "also" : ""} ${r.unread && !here && !near ? "unread" : ""}`;
  if (here) el.setAttribute("aria-current", "page"); else el.removeAttribute("aria-current");
  el.title = r.title;
  // One call when it turns to you, not a light that keeps blinking.
  if (s.want && el.want === false && !here && !near && !still.matches) el.animate([{ backgroundColor: "var(--lit)", boxShadow: "inset 0 0 0 1px var(--hotd)" }, { offset: .35, backgroundColor: "var(--lit)", boxShadow: "inset 0 0 0 1px var(--hotd)" }, {}], { duration: 1700, easing: "ease-out" });
  el.want = !!s.want;
  dots.light($("[data-g]", el), s.g);
  const put = (q, t) => { const e = $(q, el); if (e.textContent !== t) e.textContent = t; };
  put("b", r.title); put("i", works(r) ? "" : since(r.updated));
  put("small", where ? `${s.says}, ${where}` : s.says);
  const c = $("canvas.tr", el);
  if (b && c._sig !== b.sig) { c._sig = b.sig; const st = stepsOf(b); if (r.state === "approval") st.push({ k: "a", s: 6, l: 0, end: 1 }); dots.strip(c, st); }
  c.hidden = !b?.steps.length;
  return el;
}
const stepsOf = (b) => b.steps.map(([k, ms, l, end, check]) => ({ k, s: ms / 1000, l, end, check: !!check }));
let listed = "", placed = 0, ordering = null, prefKey = "", prefs = {};
const projectScope = () => line?.pc.id || "local";
function projectPrefs() {
  const key = `kiln-project-folders-${projectScope()}`;
  if (key !== prefKey) {
    prefKey = key;
    try { prefs = JSON.parse(localStorage.getItem(key)) || {}; } catch { prefs = {}; }
    prefs = { order: Array.isArray(prefs.order) ? prefs.order : [], open: { ...prefs.open } };
    ordering = null;
  }
  return prefs;
}
function saveProjects() { try { localStorage.setItem(prefKey, JSON.stringify(prefs)); } catch {} }

function projectGroups(now) {
  const groups = new Map((kiln.state.projects || []).map((p) => [p.id, { ...p, target: true, runs: [] }]));
  for (const t of now) {
    const label = project(t.r) || "Other chats", id = t.r.project || `older:${label}`;
    if (!groups.has(id)) groups.set(id, { id, name: label, runs: [] });
    groups.get(id).runs.push(t);
  }
  const order = new Map(projectPrefs().order.map((id, i) => [id, i]));
  return [...groups.values()].sort((a, b) =>
    (order.get(a.id) ?? order.size) - (order.get(b.id) ?? order.size) ||
    (a.runs[0]?.g ?? 4) - (b.runs[0]?.g ?? 4) ||
    (b.runs[0]?.r.updated ?? 0) - (a.runs[0]?.r.updated ?? 0) || a.name.localeCompare(b.name));
}

function placeRows(parent, want) {
  const keep = new Set(want);
  for (const el of [...parent.children]) if (!keep.has(el) && !el._ghost) el.remove();
  want.forEach((el, i) => { if (parent.children[i] !== el) parent.insertBefore(el, parent.children[i] || null); });
}

function shiftProject(from, to, after) {
  const order = [...$("#list").children].filter((e) => e.dataset.project && !e._ghost).map((e) => e.dataset.project);
  if (from === to || !order.includes(from) || !order.includes(to)) return;
  order.splice(order.indexOf(from), 1);
  order.splice(order.indexOf(to) + Number(after), 0, from);
  const focus = document.activeElement;
  projectPrefs().order = order;
  saveProjects(); list();
  if (focus instanceof HTMLElement && $("#list").contains(focus)) focus.focus({ preventScroll: true });
}

function projectSection(g, open, rail, duplicate, before, after) {
  let el = sections.get(g.id);
  if (!el) {
    el = document.createElement("section");
    el.className = "project-group"; el.dataset.project = g.id;
    el.innerHTML = `<div class="project-head"><button type="button" class="project-toggle">${icon("down", "disclosure")}${icon("folder")}<span class="project-name"></span><span class="project-count"></span></button><a class="round project-new">${icon("plus")}</a><button class="round project-grip" type="button" draggable="true">${icon("dots")}</button></div><div class="project-move" hidden><button type="button" data-move="-1">${icon("up")} Move up</button><button type="button" data-move="1">${icon("up", "down")} Move down</button></div><div class="project-chats"></div>`;
    $(".project-chats", el).id = `project-chats-${sections.size}-${name()}`;
    $(".project-toggle", el).setAttribute("aria-controls", $(".project-chats", el).id);
    sections.set(g.id, el);
  }
  const toggle = $(".project-toggle", el), label = duplicate && g.parent ? `${g.name} · ${g.parent}` : g.name;
  $(".project-name", el).textContent = label;
  $(".project-count", el).textContent = String(g.runs.length);
  toggle.title = label;
  toggle.setAttribute("aria-expanded", String(open || rail));
  $(".project-chats", el).hidden = !open && !rail;
  const add = $(".project-new", el);
  add.hidden = kiln.readonly || !g.target || !g.available;
  add.href = `#/new/${encodeURIComponent(g.id)}`;
  add.title = `New chat in ${label}`; add.setAttribute("aria-label", add.title);
  const grip = $(".project-grip", el), move = $(".project-move", el);
  grip.hidden = before === undefined && after === undefined;
  grip.title = `Reorder ${label}`; grip.setAttribute("aria-label", grip.title);
  grip.setAttribute("aria-expanded", String(ordering === g.id));
  move.hidden = ordering !== g.id;
  $('[data-move="-1"]', el).disabled = before === undefined;
  $('[data-move="1"]', el).disabled = after === undefined;
  if (!open && !rail) return el;
  const want = g.runs.flatMap((t, i) => [rowFor(t.r, t.s, false, t.g === 3 && i >= 8), ...t.under.map(([k, s]) => rowFor(k, s, true, true))]);
  const body = $(".project-chats", el), key = want.map((e) => e.dataset.room).join();
  if (body.dataset.rooms !== key || want.some((e) => e.parentNode !== body)) {
    body.dataset.rooms = key;
    placeRows(body, want);
  }
  return el;
}

/** Whatever waits on you stands above the folders, from every project, until you have answered it. */
let needs = null;
function needSection(waiting, many) {
  if (!needs) { needs = document.createElement("section"); needs.className = "needs-you"; needs.innerHTML = `<h2>Needs you</h2><div></div>`; }
  const want = waiting.flatMap((t) => [rowFor(t.r, t.s, false, false, many && project(t.r)), ...t.under.map(([k, s]) => rowFor(k, s, true, true))]);
  const body = needs.lastElementChild, key = want.map((e) => e.dataset.room).join();
  if (body.dataset.rooms !== key || want.some((e) => e.parentNode !== body)) { body.dataset.rooms = key; placeRows(body, want); }
  return needs;
}

function list() {
  if (!kiln.state) return;
  const box = $("#list"), now = order(), waiting = now.filter((t) => t.g === 0), groups = projectGroups(now.filter((t) => t.g !== 0)), settings = projectPrefs();
  const rail = $("#app").classList.contains("rail"), activeId = main.current?.id, changed = !!activeId && placed !== activeId;
  const has = (g, id) => g.runs.some((t) => t.r.id === id || t.under.some(([r]) => r.id === id));
  const names = new Map();
  for (const g of groups) names.set(g.name, (names.get(g.name) || 0) + 1);
  const want = groups.map((g, i) => {
    if (changed && has(g, activeId)) settings.open[g.id] = true;
    const open = settings.open[g.id] ?? (has(g, activeId) || has(g, twin.current?.id) || (!activeId && i === 0));
    return projectSection(g, open, rail, names.get(g.name) > 1, groups[i - 1], groups[i + 1]);
  });
  if (waiting.length) want.unshift(needSection(waiting, groups.length > 1));
  for (const id of rows.keys()) if (!byId(id)) rows.delete(id);
  const ids = new Set(groups.map((g) => g.id));
  for (const id of sections.keys()) if (!ids.has(id)) sections.delete(id);
  if (!want.length) {
    if (listed !== "empty") box.innerHTML = `<div class="none"><p>No runs yet. Start one and it opens in kiln too.</p><a class="btn main" href="#/new">Start a chat</a></div>`;
    listed = "empty";
  } else {
    const key = JSON.stringify([waiting.length > 0, groups.map((g) => g.id)]);
    if (key !== listed) dots.glide(box, ":scope > [data-project]", (e) => e.dataset.project, () => placeRows(box, want));
    listed = key;
  }
  if (changed) { placed = activeId; rows.get(activeId)?.scrollIntoView({ block: "nearest" }); }
  for (const el of document.querySelectorAll(".computer")) el.textContent = kiln.state.computer.replace(/\.(local|lan)$/, "");
  const need = now.filter((t) => t.g === 0).length;
  const badge = $("#needs"); if (need > +badge.textContent && !still.matches) badge.animate([{ transform: "scale(1.7)" }, { transform: "none" }], { duration: 480, easing: "cubic-bezier(.3,1.5,.5,1)" });
  badge.hidden = !need; badge.textContent = need || "";
  document.title = `${need ? `(${need}) ` : ""}${titled}`;
  dots.wake();
}
const foldersList = $("#list");
foldersList.addEventListener("click", (e) => {
  const section = e.target.closest(".project-group"), button = e.target.closest("button");
  if (!section || !button || section._ghost) return;
  const id = section.dataset.project;
  if (button.matches(".project-toggle")) {
    projectPrefs().open[id] = button.getAttribute("aria-expanded") !== "true";
    saveProjects(); list();
  } else if (button.matches(".project-grip")) {
    ordering = ordering === id ? null : id;
    list();
  } else if (button.dataset.move) {
    const delta = Number(button.dataset.move);
    const peers = [...foldersList.children].filter((el) => el.dataset.project && !el._ghost);
    const to = peers[peers.indexOf(section) + delta];
    if (to) shiftProject(id, to.dataset.project, delta > 0);
  }
});

const PROJECT_DRAG = "application/x-kiln-project";
let draggedProject = null, landing = null;
function clearProjectDrop() { landing?.classList.remove("drop-before", "drop-after"); landing = null; }
foldersList.addEventListener("dragstart", (e) => {
  const grip = e.target.closest(".project-grip");
  if (!grip) return;
  draggedProject = grip.closest(".project-group").dataset.project;
  e.dataTransfer.setData(PROJECT_DRAG, draggedProject);
  e.dataTransfer.effectAllowed = "move";
});
const projectDrop = (e) => {
  if (!draggedProject || !e.dataTransfer.types.includes(PROJECT_DRAG)) return null;
  const target = e.target.closest(".project-group");
  if (!target || target._ghost || target.dataset.project === draggedProject) return null;
  const r = $(".project-head", target).getBoundingClientRect();
  return { target, after: e.clientY >= r.top + r.height / 2 };
};
foldersList.addEventListener("dragover", (e) => {
  if (!draggedProject) return;
  clearProjectDrop();
  const hit = projectDrop(e);
  if (!hit) return;
  e.preventDefault(); e.dataTransfer.dropEffect = "move";
  landing = hit.target; landing.classList.add(hit.after ? "drop-after" : "drop-before");
});
foldersList.addEventListener("dragleave", (e) => { if (!foldersList.contains(e.relatedTarget)) clearProjectDrop(); });
foldersList.addEventListener("drop", (e) => {
  const hit = projectDrop(e);
  clearProjectDrop();
  if (hit) { e.preventDefault(); shiftProject(draggedProject, hit.target.dataset.project, hit.after); }
  draggedProject = null;
});
foldersList.addEventListener("dragend", () => { draggedProject = null; clearProjectDrop(); });
setInterval(list, 30000); // "3m" keeps moving

/* ---- shared by both panes -------------------------------------------------- */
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
const stat = (a, d) => `<span class="plus">+${count(a)}</span> <span class="minus">\u2212${count(d)}</span>`;
const later = () => kept("when") === "later";
function slideTo(el) { const on = $('[aria-pressed="true"]', el), s = $("s", el); if (on?.offsetWidth) { s.style.left = `${on.offsetLeft}px`; s.style.width = `${on.offsetWidth}px`; } }
const LEFT = "kiln-left";
const left = () => { try { return JSON.parse(localStorage.getItem(LEFT)) || []; } catch { return []; } };
const keepLeft = (v) => (v.length ? localStorage.setItem(LEFT, JSON.stringify(v)) : localStorage.removeItem(LEFT));
/* ---- a run on the page ----------------------------------------------------- */
let active = null; // the pane you are in: proof, tools and keys belong to it
/** Everything that shows one run: its shape, its trace and its message box. There are two, so two can be watched at once.
    The second is a copy whose ids became classes ("#text" is ".p-text" there); `$` in here finds either. */
function Pane(el, kiln, twin) {
const outer = (q) => document.querySelector(q), $ = (q, from = el) => from.querySelector(twin ? q.replace(/#([a-z][\w-]*)/g, ".p-$1") : q);
const P = { el, kiln, $, get current() { return current; }, room: () => kiln.room(), run: (text) => { active = P; return tools.run(text); } };
let current = null; // the room it shows
/* ---- one run -------------------------------------------------------------- */
const view = $("#scroll");
let stuck = true; // following the newest step, until you scroll up
/** Keep to the end by gliding there, so a new line lifts the page instead of jolting it. Touching the page lets go. */
let riding = 0, pin = null;
function ride() {
  if (riding) return pin?.(); let last = performance.now();
  const after = () => { const l = []; for (let n = $("#talk").nextElementSibling; n; n = n.nextElementSibling) if (n.offsetHeight) l.push(n); return l; };
  // What stands under the reply holds still on the screen while the words above it move up.
  const hold = (gap) => { for (const n of after()) n.style.translate = gap > .5 ? `0 ${-Math.min(gap, 56)}px` : ""; };
  pin = () => hold(view.scrollHeight - view.clientHeight - view.scrollTop);
  const f = (now) => { const end = view.scrollHeight - view.clientHeight, gap = end - view.scrollTop, dt = Math.min(50, now - last); last = now; if (!stuck || !current) { hold(0); return (riding = 0); } if (gap < 1) { view.scrollTop = end; hold(0); return (riding = 0); } view.scrollTop += Math.max(1, gap * (1 - Math.exp(-dt / 70))); hold(end - view.scrollTop); riding = requestAnimationFrame(f); };
  f(last);
}
const letGo = () => { if (!riding) return; cancelAnimationFrame(riding); riding = 0; for (let n = $("#talk").nextElementSibling; n; n = n.nextElementSibling) n.style.translate = ""; };
const toEnd = (smooth) => { const gap = view.scrollHeight - view.clientHeight - view.scrollTop; if (!smooth || still.matches || document.hidden || gap > view.clientHeight * 2.5) { letGo(); view.scrollTop = view.scrollHeight; } else ride(); };
const follow = () => { if (stuck) toEnd(true); else $("#latest").hidden = false; };
for (const w of ["wheel", "touchstart", "pointerdown", "keydown"]) view.addEventListener(w, letGo, { passive: true });
const talk = new Talk($("#talk"), $("#mind"), follow, (ns, on, b) => {
  const st = kiln.room()?.shown || [], i = st.findIndex((s) => ns.includes(s.n));
  dots.pickOut($("#big"), on && i >= 0 ? i : null);
  if (on && b && doing(b).icon === "pencil" && P === active) openFile(b.detail);
});
view.addEventListener("scroll", () => { if (!current || riding) return; stuck = view.scrollHeight - view.scrollTop - view.clientHeight < 90; if (stuck) $("#latest").hidden = true; }, { passive: true });
let tallWas = 0;
new ResizeObserver(() => { if (stuck && current) toEnd(true); }).observe($("#talk").parentElement); new ResizeObserver(() => { if (stuck && current) toEnd(false); }).observe(view);
// While it all still fits, a new line of the reply eases down what stands under it.
new ResizeObserver(([e]) => { const h = e.contentRect.height, d = h - tallWas; tallWas = h; if (d < 12 || d > 90 || still.matches || !current || view.scrollHeight > view.clientHeight + 2) return; for (let n = $("#talk").nextElementSibling; n; n = n.nextElementSibling) if (n.offsetHeight) n.animate([{ transform: `translateY(${-d}px)` }, { transform: "none" }], { duration: 200, easing: "cubic-bezier(.22,1,.36,1)" }); }).observe($("#talk"));
// Pointing at a step picks it out in the shape above.
$("#talk").addEventListener("pointerover", (e) => { const n = talk.under(e.target); if (n === null) return; const st = kiln.room()?.shown || []; dots.pickOut(big, n.length ? (st.findIndex((s) => n.includes(s.n)) + 1 || null) && st.findIndex((s) => n.includes(s.n)) : null); });
$("#talk").addEventListener("pointerleave", () => dots.pickOut(big, null));
$("#latest").onclick = () => { stuck = true; toEnd(true); $("#latest").hidden = true; };
$("#older").onclick = async () => {
  const was = view.scrollHeight - view.scrollTop, r = kiln.room();
  try { await kiln.earlier(r.id); } catch (e) { return toast(e.message); }
  if (kiln.room() !== r) return;
  talk.clear(); talk.show(r, true); $("#older").hidden = !r.from;
  view.scrollTop = view.scrollHeight - was;
};

const openRoom = (r) => dots.quietly(() => openIt(r));
function openIt(r) {
  const same = current?.id === r.id;
  current = r;
  kiln.open(r.id);
  if (!same) {
    placed = 0; stuck = true; everyone = false; sent = null; waved = 0;
    $("#text").value = kept(`draft-${r.id}`) || ""; pics = drafts.get(r.id) || []; drawPics(); slash.hide();
    talk.clear(); for (const q of ["#ask", "#plan", "#queue", "#claim", "#drive", "#away", "#cards"]) { $(q).replaceChildren(); delete $(q).dataset.is; }
    $("#older").hidden = true; $("#latest").hidden = true; asked = ""; delete $("#facts").dataset.is; delete $("#lanes").dataset.is;
    if (kiln.room().ready) drawRoom(true); else { $("#talk").innerHTML = `<div class="loading" aria-label="Loading"><i></i><i></i><i></i></div>`; $("#shape").hidden = true; }
    if (P === active) { delete outer("#proofs").dataset.is; dropDiff(); }
  }
  head(); composer(); drawCards(); lanes(); if (P === active) drawProof();
}

function head() {
  const r = current, k = kiln.room(r.id), m = k?.meta;
  const h1 = $("#room-h"), title = esc(r.title); if (h1.of === r.id && h1._to !== title) swap(h1, title); else if (h1.of !== r.id) { h1.textContent = r.title; h1._to = title; h1.of = r.id; } if (P === active) outer("#whose").textContent = r.title;
  const s = kiln.asleep ? "Asleep" : { approval: "Waits for you", working: m?.starting ? "Waking up" : "Working", failed: "Hit a problem", idle: "Ready when you are" }[r.state] || (standing(r).want || brief(r)?.proofs.length || brief(r)?.edited ? standing(r).says : "Finished");
  const [used, size] = m?.context || [], money = m?.spend >= .01 ? `$${m.spend.toFixed(2)}` : "";
  const bits = [`<b>${esc(nameOf(r.agent))}</b>`, `<span class="clock">${s}</span>`, money ? `<span title="At API list prices">${money}</span>` : "", size ? `<span>${Math.round(used / size * 100)}% of context</span>` : "", `<span class="dir">${icon(m?.own ? "branch" : "folder")}${esc(m?.branch ? `${project(r)}, ${m.branch}` : r.dir)}</span>`].filter(Boolean).join("");
  if ($("#facts").dataset.is !== bits) { const turned = $("#facts").dataset.is && $("#facts").state !== r.state; $("#facts").dataset.is = bits; $("#facts").innerHTML = bits; $("#facts").state = r.state; if (turned && !still.matches) $(".clock").animate([{ opacity: 0, transform: "translateY(5px)", filter: "blur(3px)" }, { opacity: 1, transform: "none", filter: "none" }], { duration: 320, easing: "cubic-bezier(.22,1,.36,1)" }); }
  tick();
}
function tick() {
  const r = kiln.room(), el = $(".clock");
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
  const small = st.filter((s) => s.k !== "u").length < 2; if ($("#shape").hidden !== small) small ? ($("#shape").hidden = true) : dots.tween($("#shape"), () => { $("#shape").hidden = false; }, 380);
  const good = m.proven && m.edited; if (good && r.good === false) { dots.cheer(big); dots.cheer(rows.get(r.id)?.querySelector("canvas.tr")); } r.good = !!good;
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

const drawRoom = (fresh) => (fresh ? dots.quietly(() => drawIt(true)) : drawIt(false));
function drawIt(fresh) {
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
  drawAsk(r.meta); drawPlan(r.meta); drawQueue(r.meta); drawDrive(r.meta); drawCards(); drawClaim(r.meta); if (P === active) drawProof(); head(); composer(); drawAway();
  follow(); dots.wake();
}

/* ---- a decision ----------------------------------------------------------- */
let asked = "";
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
  // Several waiting at once can be read together and allowed together, each still answered as itself.
  const each = m.asks.map((a) => ({ a, yes: sides(a).yes })), all = m.asks.length > 1 && each.every((x) => x.a.permission && x.yes);
  const el = document.createElement("div");
  el.className = "fold card";
  el.innerHTML = `<div><div class="ask"><div class="head">${lamp("ask", 17)}<h2>${esc(title)}</h2>${m.asks.length > 1 ? `<span class="of">1 of ${m.asks.length}</span>` : ""}</div>
    ${detail ? `<pre class="cmd ${detail.includes("\n") ? "many" : ""}" tabindex="0">${run && !detail.includes("\n") ? "<span>$ </span>" : ""}${/^@@ /m.test(detail) ? code(detail) : esc(detail)}</pre>` : ""}
    ${q.permission ? `<dl><dt>Where</dt><dd>${m.own ? "Its own copy, " : ""}${esc(m.branch ? `${project(current)}, ${m.branch}` : current.dir)}</dd></dl>` : ""}
    ${all ? `<ol class="rest" aria-label="Also waiting">${m.asks.slice(1).map((a) => `<li><code>${esc((a.detail.trim() || a.title).split("\n")[0])}</code></li>`).join("")}</ol>` : ""}
    ${kiln.readonly ? `<p class="fine">This link is view only. Answer in kiln.</p>` : yes || no ? `<div class="do">${yes ? keyBtn(yes, "main") : ""}${no ? keyBtn(no, "") : ""}${all ? `<button type="button" class="btn" data-every>Allow all ${m.asks.length}</button>` : ""}<span class="gap"></span>${rest.filter((c) => c.rank < 4).map((c) => keyBtn(c, "quiet")).join("")}</div>` : `<div class="do stack">${cs.map((c) => keyBtn(c, "")).join("")}</div>`}</div></div>`;
  el.q = q; el.each = each;
  if (box.children.length) box.replaceChildren(el); else { box.append(el); if (old !== el) dots.grow(el, 380); }
  dots.wake(); if (navigator.userActivation?.hasBeenActive) navigator.vibrate?.(12);
}
/** Your words leave the box and land in the trace. */
function fly(e, from) {
  const to = e.getBoundingClientRect(); if (still.matches || !to.width) return;
  e.animate([{ transform: `translate(${from.x + 17 - to.x - 14}px, ${from.y + 13 - to.y - 8}px)`, background: "transparent", boxShadow: "none" }, { transform: "none" }], { duration: 460, easing: "cubic-bezier(.3,1.25,.4,1)" });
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
async function allowAll() {
  const c = $("#ask .card:not(.shut)"); if (!c || c.busy || kiln.asleep) return;
  c.busy = true; for (const b of c.querySelectorAll("button")) b.disabled = true;
  try { for (const { a, yes } of c.each) await kiln.act("answer", { key: yes.key, title: a.title, detail: fingerprint(a.detail) }); } catch (e) { toast(e.message); asked = ""; if (kiln.room()?.meta) drawAsk(kiln.room().meta); }
}
el.addEventListener("click", (e) => { if (e.target.closest("[data-every]")) return allowAll(); const b = e.target.closest("[data-key]"); if (b) { if (b.closest(".keep")) { write(""); slash.hide(); } answer(b.dataset.key); } });

/** Finished, but is it true? Said where the words are, with the way to find out. */
function drawClaim(m) {
  const box = $("#claim"), c = m.circle && !kiln.asleep && hushed !== `${current.id}.${m.circle.to}` ? m.circle : null, stale = m.proofs?.some((p) => p.stale), open = !m.asks.length && !current.helper;
  const unproven = open && !m.busy && m.edited && !m.proven && !c && !m.proofs.some((p) => p.end === 2 && !p.stale) && kiln.room().blocks.at(-1)?.kind !== "user";
  const key = JSON.stringify([c, unproven, stale, m.proofs?.length, kiln.readonly, m.busy]);
  if (box.dataset.is === key) return;
  box.dataset.is = key;
  const others = kiln.state.agents.filter((a) => a.id !== current.agent);
  if (c && open) dots.patch(box, `<div class="ask circle" data-k="circle"><div class="head">${lamp("stuck", 17)}<h2>The same check has failed ${c.times} times</h2></div><pre class="cmd"><span>$ </span>${esc(c.cmd.split("\n")[0])}</pre><p class="fine">Nothing passed in between. A hint from you often breaks the loop.</p>${kiln.readonly ? "" : `<div class="do"><button class="btn main" data-c="hint">Give it a hint</button>${m.busy ? `<button class="btn" data-c="stop">Stop it</button>` : ""}${others.length ? `<button class="btn" data-c="hand">Hand it to ${esc(nameOf(others[0].id))}</button>` : ""}<span class="gap"></span><button class="btn quiet" data-c="hush">Let it carry on</button></div>`}</div>`);
  else if (unproven) dots.patch(box, `<div class="claim" data-k="claim">${lamp("claim", 13)}<p>${stale ? "The code changed after its last check." : m.proofs.length ? "A check ran, but its result isn't clear." : "This is what it says. Nothing was run to check it."}</p>${kiln.readonly ? "" : `<button class="btn" data-c="prove">Ask for proof</button>`}</div>`);
  else return dots.patch(box, "");
  follow();
}
let hushed = "";
const PROVE = "Run the checks that cover what you changed, and show me the result. If there are none, say so.";
$("#claim").onclick = async (e) => {
  const w = e.target.closest("[data-c]")?.dataset.c, m = kiln.room()?.meta; if (!w) return;
  try {
    if (w === "hint") return $("#text").focus();
    if (w === "stop") return await halt();
    if (w === "hush") { hushed = `${current.id}.${m.circle.to}`; return drawClaim(m); }
    if (w === "hand") return void P.run(`/handoff ${kiln.state.agents.find((a) => a.id !== current.agent).id}`);
    if (w === "prove") await prove();
  } catch (err) { toast(err.message); }
};
const prove = () => kiln.act("send", { text: PROVE, images: [], once: name() }).then(() => { stuck = true; });

/* ---- plan, queue, loops --------------------------------------------------- */
function drawPlan(m) {
  const p = m.plan, box = $("#plan"), left = p.some(([, s]) => s < 2), on = m.busy && !m.asks.length, key = JSON.stringify([p, on]);
  if (box.dataset.is === key) return;
  box.dataset.is = key;
  if (!p.length || (!left && !m.busy)) return dots.patch(box, "");
  const done = p.filter(([, s]) => s === 2).length, now = p.find(([, s]) => s === 1) || p.find(([, s]) => s === 0);
  dots.patch(box, `<details class="plan" data-k="plan"><summary><span class="pips">${p.map(([, s]) => `<i class="s${s}"></i>`).join("")}</span><b>${esc(now ? now[0] : "All done")}</b><span class="soft num">${done} of ${p.length}</span>${icon("down", "chev")}</summary><ol>${p.map(([t, s]) => `<li class="s${s}"><span class="ic">${s === 2 ? icon("check", "ok") : s === 1 ? lamp(on ? "run" : m.asks.length ? "ask" : "idle", 13) : `<span class="ring"></span>`}</span><span>${esc(t)}</span></li>`).join("")}</ol></details>`);
}
function drawQueue(m) {
  const held = m.busy ? 0 : m.held || 0, key = JSON.stringify([m.queue, held, kiln.readonly]), box = $("#queue");
  if (box.dataset.is === key) return;
  box.dataset.is = key; const seen = {};
  dots.patch(box, m.queue.map((q, i) => `<div class="next ${i < held ? "held" : ""}" data-k="${fingerprint(q.text)}.${(seen[q.text] = (seen[q.text] || 0) + 1)}">${icon(i < held ? "pause" : "clock")}<span><i>${i < held ? "On hold:" : "Next:"}</i> ${esc(q.text)}</span>${kiln.readonly ? "" : `${i === 0 && held ? `<button type="button" class="btn" data-release>${held > 1 ? "Send them" : "Send it"}</button>` : ""}<button type="button" class="round" data-unqueue="${i}" aria-label="Take back this message">${icon("x")}</button>`}</div>`).join(""));
}
/** A loop or goal that keeps this room going. */
function drawDrive(m) {
  const d = m.drive, box = $("#drive"), key = JSON.stringify([d, kiln.readonly]);
  if (box.dataset.is === key) return;
  box.dataset.is = key;
  const at = !d ? "" : d.paused ? "paused" : d.next ? `next at ${new Date(d.next * 1000).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}` : "";
  dots.patch(box, d ? `<div class="next" data-k="drive">${icon("bolt")}<span title="${esc(d.text)}"><i>${d.kind === "loop" ? "Loop" : "Goal"}:</i> ${esc(d.text)}</span><small class="num">${[`${d.n} of ${d.of}`, at].filter(Boolean).join(", ")}</small>${kiln.readonly ? "" : `<button type="button" class="round" data-drive="${d.paused ? "resume" : "pause"}" aria-label="${d.paused ? "Resume" : "Pause"}">${icon(d.paused ? "play" : "pause")}</button><button type="button" class="round" data-drive="stop" aria-label="Stop the ${d.kind}">${icon("x")}</button>`}</div>` : "");
}
$("#drive").onclick = (e) => { const b = e.target.closest("[data-drive]"); if (b) P.run(`/${kiln.room().meta.drive?.kind || "loop"} ${b.dataset.drive}`); };
/** Questions a standing agent left, in the room they came from. */
function drawCards() {
  const mine = (kiln.state?.cards || []).filter((c) => c.room === current?.id), box = $("#cards"), key = JSON.stringify([mine, kiln.readonly]);
  if (box.dataset.is === key) return;
  box.dataset.is = key;
  dots.patch(box, mine.map((c) => tools.cardHtml(c)).join(""));
  if (mine.length) follow();
}
$("#cards").onclick = (e) => { const b = e.target.closest("[data-card]"); if (b) tools.card(b); };
$("#queue").onclick = async (e) => {
  const go = e.target.closest("[data-release]"); if (go) { go.disabled = true; return kiln.act("release").catch((err) => { toast(err.message); go.disabled = false; }); }
  const b = e.target.closest("[data-unqueue]");
  if (!b) return;
  try { const v = await kiln.act("unqueue", { n: +b.dataset.unqueue }); if (!$("#text").value.trim()) $("#text").value = v.text; composer(); $("#text").focus(); }
  catch (err) { toast(err.message); }
};

/* ---- writing -------------------------------------------------------------- */
const loadUnsure = () => { try { const u = JSON.parse(localStorage.getItem("kiln-unsure") || "null"); return u && Date.now() - u.at < 9e5 ? u : null; } catch { return null; } };
const setUnsure = (u) => { unsure = u; try { u ? localStorage.setItem("kiln-unsure", JSON.stringify(u)) : localStorage.removeItem("kiln-unsure"); } catch {} };
const MAX_FILES = 8, MAX_FILE_BYTES = 25 * 1024 * 1024;
const drafts = new Map();
let pics = [], sent = null, unsure = loadUnsure();
function composer() {
  if (!current) return;
  const r = current, m = kiln.room(r.id)?.meta, busy = r.state === "working" || r.state === "approval" || m?.busy, has = $("#text").value.trim() !== "" || pics.length > 0, gone = kiln.asleep && !kiln.readonly && !r.helper;
  const quiet = kiln.readonly ? "This link is view only." : r.helper ? "A subagent takes its work from its room." : "";
  $(".composer").classList.toggle("quiet", !!quiet); $("#say").inert = !!quiet;
  $("#go").disabled = !has || pics.length > MAX_FILES || pics.some((p) => !p.path) || (gone && pics.length > 0);
  $("#aside").hidden = !able() || kiln.readonly || r.helper || !!r.parent || kiln.asleep; const up = r.parent && byId(r.parent); $("#from").hidden = !up || (twin && main.current?.id === up.id); if (up) { $("#from").href = `#/room/${up.id}`; $("#from").lastChild.textContent = up.title; }
  $("#stop").hidden = !busy || gone || !!quiet; $("#stop").setAttribute("aria-label", `Stop ${nameOf(r.agent)}`);
  $("#attach").hidden = gone;
  const n = nameOf(r.agent);
  $("#text").placeholder = quiet || (gone ? (pics.length ? "Attachments send when your computer is awake and you press Send" : "Write it now, it sends when your computer wakes") : busy ? (later() ? `What should ${n} do next?` : `Steer ${n} while it works`) : wide.matches ? `Tell ${n} something, or type / for commands` : `Tell ${n} something`);
  $("#when").hidden = !busy || gone || !!quiet;
  for (const b of el.querySelectorAll("[data-when]")) b.setAttribute("aria-pressed", String((b.dataset.when === "later") === later()));
  if (!$("#when").hidden) slideTo($("#when"));
  const brain = m ? `${modelName(r.agent, m.model)}${m.effort ? `, ${m.effort}` : ""}` : "";
  if ($("#brain").textContent !== brain) $("#brain").innerHTML = `<span>${esc(brain)}</span>`; $("#brain").hidden = !choices(r).length || !m || !!quiet;
  const acc = `${icon(m?.auto ? "bolt" : "shield")}<span>${m?.auto ? "Full access" : "Asks first"}</span>`; if ($("#access").dataset.is !== acc) { $("#access").dataset.is = acc; $("#access").innerHTML = acc; } $("#access").hidden = !m || !!quiet || gone;
}
$("#when").onclick = (e) => { const b = e.target.closest("[data-when]"); if (!b) return; localStorage.setItem("kiln-when", b.dataset.when); composer(); $("#text").focus(); };
/** Stop the turn on screen, and only that one: over a slow line the next may have begun. */
async function halt() {
  const m = kiln.room()?.meta, n = m?.queue.length;
  try { const v = await kiln.act("stop", { turn: m?.turn }); if (v.late) toast("That turn had already ended."); else if (n && m.held !== undefined) toast(`${n === 1 ? "Your queued message is" : "Your queued messages are"} on hold. Send ${n === 1 ? "it" : "them"} on when you're ready.`); } catch (err) { toast(err.message); }
}
$("#stop").onclick = async () => { $("#stop").disabled = true; await halt(); $("#stop").disabled = false; composer(); };
$("#access").onclick = () => fullAccess(P).catch((e) => toast(e.message));
$("#say").onsubmit = async (e) => {
  e.preventDefault();
  const r = current, text = $("#text").value.trim(), images = pics.map((p) => p.path);
  if ($("#go").disabled || (!text && !images.length)) return;
  if (able() && !images.length && tools.isCommand(text)) {
    write(""); slash.hide();
    if (!(await P.run(text)) && current?.id === r.id && !$("#text").value) write(text);
    return;
  }
  // The same words again after a lost answer go under the same name, so they cannot arrive twice (even after reload).
  const live = unsure && Date.now() - unsure.at < 9e5 ? unsure : null;
  const again = live?.text === text && live.room === r.id && JSON.stringify(live.images || []) === JSON.stringify(images);
  const once = again ? live.once : name();
  if (kiln.asleep) return images.length ? toast("Wait for your computer to wake before sending attachments.") : leave(r, text, once);
  const room = kiln.room(), was = pics, next = later() && room.meta?.busy;
  // Your words show at once; the real thing takes their place when kiln has them.
  const el = document.createElement("div");
  const fallback = was.every((p) => p.picture)
    ? (was.length === 1 ? "What is in this image?" : "What is in these images?")
    : (was.length === 1 ? "Please review this attachment." : "Please review these attachments.");
  el.className = "item user sending"; el.innerHTML = `<span class="ic">${icon("you")}</span><div class="body">${was.map((p) => p.url ? `<img class="pic" alt="${esc(p.name)}" src="${p.url}">` : `<span class="chip">${icon("clip")}${esc(p.name)}</span>`).join("")}<div class="me">${esc(text || fallback)}</div></div>`;
  sent = { el, from: room.from + room.blocks.length, queue: room.meta?.queue.length || 0 };
  $("#talk .empty")?.remove(); const from = $("#text").getBoundingClientRect(); if (!next && !again) $("#talk").append(el);
  $("#text").value = ""; drafts.delete(r.id); pics = []; drawPics(); localStorage.removeItem(`kiln-draft-${r.id}`);
  stuck = true; composer(); toEnd(false); if (!next && !again) fly($(".me", el), from);
  try {
    await kiln.act(next ? "queue" : "send", { room: r.id, text, images, once });
    setUnsure(null);
    for (const p of was) if (p.url) URL.revokeObjectURL(p.url);
  }
  catch (err) {
    if (err.unsure) { setUnsure({ text, images, room: r.id, once, at: Date.now() }); err.message = "No answer from your computer. Your message may have arrived; sending it again will not send it twice."; }
    el.remove(); if (sent?.el === el) sent = null;
    // The computer went to sleep under it: hand the message to the relay, under the same name so it cannot arrive twice.
    if (err.asleep && line && !images.length) return leave(r, text, once);
    const draft = drafts.get(r.id) || [];
    draft.unshift(...was);
    if (draft.length) drafts.set(r.id, draft);
    if (current?.id === r.id) {
      if (!$("#text").value) $("#text").value = text;
      pics = draft; drawPics(); composer();
    } else if (!kept(`draft-${r.id}`)) localStorage.setItem(`kiln-draft-${r.id}`, text);
    toast(err.message);
  }
};
/** You began to write: a sleeping agent gets up now, not when you send. It is told only that, never your words. */
const woke = new Map();
function wake(v) {
  const r = current, m = kiln.room(r.id)?.meta; if (!v.trim() || v.startsWith("/") || !m || m.busy || r.helper || kiln.readonly || kiln.asleep || Date.now() - (woke.get(r.id) || 0) < 6e4) return;
  woke.set(r.id, Date.now()); kiln.act("wake", { room: r.id }).catch(() => {}); // an older kiln does not know it
}
$("#text").oninput = () => { if (!current) return; const v = $("#text").value; v ? localStorage.setItem(`kiln-draft-${current.id}`, v) : localStorage.removeItem(`kiln-draft-${current.id}`); composer(); slash.look(); wake(v); };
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
el.ondragover = (e) => { if ([...e.dataTransfer.types].includes("Files")) { e.preventDefault(); $("#say").classList.add("drop"); } };
el.ondragleave = () => $("#say").classList.remove("drop");
el.ondrop = (e) => { e.preventDefault(); $("#say").classList.remove("drop"); take([...e.dataTransfer.files]); };
async function take(files) {
  if (kiln.readonly || !current || current.helper || !files.length) return;
  if (kiln.asleep) return toast("Attach files when your computer is awake.");
  const id = current.id, draft = pics, pending = [];
  for (const file of files) {
    if (draft.length >= MAX_FILES) { toast("Attach up to 8 files per message."); break; }
    if (file.size > MAX_FILE_BYTES) { toast(file.name + " is over 25 MiB."); continue; }
    const p = { name: file.name || "attachment", size: file.size };
    draft.push(p);
    pending.push([p, file]);
  }
  if (!pending.length) return;
  drafts.set(id, draft);
  drawPics(); composer();
  for (const [p, file] of pending) {
    if (!draft.includes(p)) continue;
    try {
      const v = await kiln.upload(file);
      if (!draft.includes(p)) continue;
      p.path = v.path; p.picture = v.picture;
      if (p.picture && (/^image\/(png|jpeg|gif|webp)$/.test(file.type) || /\.(png|jpe?g|gif|webp)$/i.test(file.name))) p.url = URL.createObjectURL(file);
    } catch (e) {
      const at = draft.indexOf(p);
      if (at !== -1) { draft.splice(at, 1); toast(p.name + ": " + e.message); }
    }
    if (current?.id === id) { drawPics(); composer(); }
  }
  if (!draft.length && drafts.get(id) === draft) drafts.delete(id);
}
function drawPics() {
  $("#pics").innerHTML = pics.map((p, i) => {
    const size = p.size >= 1048576 ? (p.size / 1048576).toFixed(1) + " MiB" : Math.ceil(p.size / 1024) + " KB";
    return `<div class="attach-card" title="${esc(p.name)}">${p.url ? `<img alt="" src="${p.url}">` : icon("file")}<div><b>${esc(p.name)}</b><small>${p.path ? size : "Uploading…"}</small></div><button type="button" data-drop="${i}" aria-label="Remove ${esc(p.name)}">${icon("x")}</button></div>`;
  }).join("");
}
$("#pics").onclick = (e) => {
  const b = e.target.closest("[data-drop]"); if (!b) return;
  const [p] = pics.splice(+b.dataset.drop, 1);
  if (p?.url) URL.revokeObjectURL(p.url);
  if (!pics.length) drafts.delete(current.id);
  drawPics(); composer();
};
// Leaving the box moves the page. That waits until the tap that did it has landed, or it would miss its button.
let settling;
$("#text").addEventListener("focus", () => { clearTimeout(settling); root.classList.add("typing"); });
$("#text").addEventListener("blur", () => { settling = setTimeout(() => { root.classList.remove("typing"); slash.hide(); }, 220); });
for (const q of ["#go", "#stop", "#when", "#attach"]) $(q).addEventListener("mousedown", (e) => e.preventDefault()); // and the keyboard stays for the next line
/* ---- while the computer sleeps -------------------------------------------- */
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
  if (!away && !mine.length) return dots.patch(box, "");
  const t = kiln.since ? ` since ${new Date(kiln.since).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}` : "";
  dots.patch(box, `${mine.map((m) => `<div class="next" data-k="${m.id}">${icon("clock")}<span>${esc(m.text)}</span><small>${away ? "waiting" : "sending"}</small>${away ? `<button type="button" class="round" data-unleave="${m.id}" aria-label="Take back this message">${icon("x")}</button>` : ""}</div>`).join("")}${away ? `<div class="asleep" data-k="asleep">${icon("moon")}<div><b>${esc(kiln.state.computer)} is asleep or offline${t}</b><p>${current?.state === "working" ? "Its work is paused and carries on when it wakes. " : ""}You can still read here. Messages you write now are encrypted and send when it's back.</p></div></div>` : ""}`);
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

/** Go to a block, bringing in what came before it when it is not here yet. */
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

/* ---- what runs beside it --------------------------------------------------- */
let everyone = false;
/** Side chats and subagents branch off a run: one line each, drawing itself, a press away from standing beside it. */
function lanes() {
  const box = $("#lanes"), r = current; if (!r) return;
  const all = rooms().filter((x) => x.parent === r.id).sort((a, b) => a.id - b.id), live = all.filter((x) => !x.helper || x.state === "working" || x.state === "approval"), rest = all.length - live.length, show = everyone ? all : live;
  const key = JSON.stringify([show.map((x) => [x.id, x.title, x.state, standing(x), other(P)?.current?.id === x.id]), rest, everyone]);
  if (box.dataset.is !== key) {
    box.dataset.is = key; const had = new Map([...box.querySelectorAll("[data-lane]")].map((e) => [e.dataset.lane, e]));
    const list = show.map((x) => {
      const s = standing(x); let e = had.get(String(x.id));
      if (!e) { e = document.createElement("button"); e.type = "button"; e.dataset.lane = x.id; e.innerHTML = `<i class="fork"></i>${lamp(s.g, 13)}<b></b><canvas class="tr" aria-hidden="true"></canvas><small></small>`; if (box.childElementCount) e.classList.add("new"); }
      const back = e.state === "working" && x.state !== "working" && x.state !== "approval"; e.state = x.state; if (back) dots.cheer(e.children[3]); e.className = `lane ${back ? "back" : ""} ${s.want ? "want" : ""} ${other(P)?.current?.id === x.id ? "on" : ""} ${had.has(String(x.id)) ? "" : "new"}`; e.title = `Open beside: ${x.title}`;
      e.children[2].textContent = x.title; e.lastChild.textContent = s.says; dots.light(e.children[1], s.g); return e;
    });
    if (rest) { const b = Object.assign(document.createElement("button"), { type: "button", className: "lane more-lanes", textContent: everyone ? "Hide finished subagents" : `${plural(rest, "finished subagent")}` }); b.dataset.rest = 1; list.push(b); }
    box.replaceChildren(...list); box.hidden = !list.length;
  }
  for (const e of box.querySelectorAll("[data-lane]")) { const b = kiln.briefs.get(+e.dataset.lane), c = e.children[3]; const ask = b?.ask ? 1 : 0; if (b && c._sig !== b.sig) { c._sig = b.sig; dots.strip(c, ask ? [...stepsOf(b), { k: "a", s: 6, l: 0, end: 1 }] : stepsOf(b)); } }
}
$("#lanes").onclick = (e) => { const b = e.target.closest("[data-lane]"); if (b) return beside(+b.dataset.lane); if (e.target.closest("[data-rest]")) { everyone = !everyone; lanes(); } };
$("#aside").onclick = () => { active = P; tools.run("/side"); };

return Object.assign(P, {
  open: openRoom, drawRoom, head, composer, lanes, drawAway, drawCards, talk, jump, write, answer, asks: () => $("#ask .card:not(.shut)"), end: () => { if (stuck && current) toEnd(false); }, stick: () => { stuck = true; },
  refresh() { const r = current && byId(current.id); if (r) { current = r; head(); composer(); lanes(); } },
  close() { if (!current) return; current = null; kiln.open(null); },
  forget() { current = null; },
});
}

async function fullAccess(p = active) {
  const m = p.room()?.meta; if (!m) return;
  if (!m.auto && !confirm(`Let ${nameOf(p.current.agent)} run commands and change files in this room without asking?`)) return;
  await p.kiln.act("auto", { on: !m.auto }); toast(m.auto ? "kiln will ask first again" : "Full access is on");
}
/* ---- model, and what else a room can do ----------------------------------- */
/** Every agent's models in one list, for the open room or for a new chat. */
let seek = "", only = "", modelsAre = "", looked = 0;
const agentOf = (id) => kiln.state.agents.find((a) => a.id === id);
const modelOf = (a, id) => agentOf(a)?.models.find((m) => m.id === id);
const modelName = (a, id) => modelOf(a, id)?.label || id || "Default model";
/** An older kiln can only change the model within the room's own agent. */
const choices = (r = active.current) => { const own = r?.agent || picked; return kiln.state.agents.filter((a) => a.id === own || !r || kiln.state.switch).sort((a, b) => (b.id === own) - (a.id === own)); };
function modelList() {
  const m = active.room()?.meta, now = active.current ? { agent: active.current.agent, model: m?.model || "" } : { agent: picked, model: newModel }, stopped = !!active.current && (!m || m.busy || m.asks.length > 0), off = stopped ? "disabled" : "";
  const words = seek.toLowerCase().split(/\s+/).filter(Boolean), all = choices();
  if (!all.some((a) => a.id === only)) only = "";
  const groups = all.filter((a) => !only || a.id === only).map((a) => {
    const rows = a.models.map((x) => [x.id, x.label]), on = (id) => a.id === now.agent && (id === now.model || (!now.model && id === "default"));
    if (!rows.some(([id]) => id === "default")) rows.unshift(["", "Default"]);
    if (a.id === now.agent && now.model && !modelOf(a.id, now.model)) rows.unshift([now.model, now.model]);
    const found = rows.filter(([id, label]) => { const t = `${nameOf(a.id)} ${a.id} ${label} ${id}`.toLowerCase(); return words.every((w) => t.includes(w)); });
    const note = a.signed_out ? "Not signed in on your computer" : a.loading && !a.models.length ? "Loading models" : "";
    return found.length ? `<section aria-label="${esc(nameOf(a.id))}"><h3>${esc(nameOf(a.id))}${note ? `<span>${note}</span>` : ""}</h3>${found.map(([id, label]) => `<button type="button" class="opt" data-of="${esc(a.id)}" data-model="${esc(id)}" aria-pressed="${on(id)}" ${off}><span>${esc(label)}</span>${icon("check")}</button>`).join("")}</section>` : "";
  }).join("");
  const mine = agentOf(now.agent), one = modelOf(now.agent, now.model || "default"), levels = one?.efforts.length ? one.efforts : mine?.efforts || [];
  return {
    note: stopped ? "You can switch once this turn ends." : "",
    who: all.length > 1 ? [["", "All"], ...all.map((a) => [a.id, nameOf(a.id)])].map(([id, t]) => `<button type="button" data-only="${esc(id)}" aria-pressed="${id === only}">${esc(t)}</button>`).join("") : "",
    list: groups || `<p class="none">No model matches \u201c${esc(seek)}\u201d.</p>`,
    effort: active.current && levels.length ? `<h3>Effort for ${esc(modelName(now.agent, now.model))}</h3><div class="seg">${levels.map((l) => `<button type="button" data-effort="${esc(l)}" aria-pressed="${l === m?.effort}" ${off}>${esc(nice(l))}</button>`).join("")}</div>` : "",
  };
}
function drawModels() {
  const v = modelList(), is = JSON.stringify(v);
  if (is === modelsAre) return;
  modelsAre = is;
  $("#models-note").textContent = v.note; $("#models-note").hidden = !v.note;
  $("#models-who").innerHTML = v.who; $("#models-who").hidden = !v.who;
  const at = $("#models-list").scrollTop; $("#models-list").innerHTML = v.list; $("#models-list").scrollTop = at;
  $("#models-effort").innerHTML = v.effort; $("#models-effort").hidden = !v.effort;
}
$("#models").addEventListener("beforetoggle", (e) => {
  if (e.newState !== "open") return;
  hang($("#models"), active.current ? active.$("#brain") : $("#model"), 360);
  seek = only = modelsAre = "";
  $("#models").innerHTML = `<label class="field-row">${icon("lens")}<input type="search" id="models-q" aria-label="Search models" placeholder="Search models" autocomplete="off"></label><p id="models-note" class="soft"></p><div id="models-who" class="seg" role="group" aria-label="Agent"></div><div id="models-list"></div><div id="models-effort"></div>`;
  $("#models-q").oninput = (x) => { seek = x.target.value.trim(); drawModels(); $("#models-list").scrollTop = 0; };
  drawModels();
  // The lists are what each agent last said it has. Ask again now and then, and whenever one is missing.
  if (kiln.state.switch && !kiln.readonly && !kiln.asleep && (Date.now() - looked > 300000 || kiln.state.agents.some((a) => !a.models.length && !a.loading && !a.signed_out && Date.now() - looked > 20000))) { looked = Date.now(); active.kiln.act("models").catch(() => { looked = 0; }); }
});
$("#models").addEventListener("toggle", (e) => {
  if (e.newState !== "open") return;
  if (wide.matches) $("#models-q").focus();
  const on = $('#models-list [aria-pressed="true"]'), box = $("#models-list"); if (on) box.scrollTop += on.getBoundingClientRect().top - box.getBoundingClientRect().top - box.clientHeight / 2;
});
$("#models").onkeydown = (e) => {
  const rows = [...$("#models-list").querySelectorAll(".opt:not(:disabled)")], i = rows.indexOf(document.activeElement), typing = e.target.id === "models-q";
  if (e.key === "Enter" && typing) { e.preventDefault(); if (seek) rows[0]?.click(); }
  if ((e.key === "ArrowDown" || e.key === "ArrowUp") && (typing || i >= 0)) { e.preventDefault(); const to = i + (e.key === "ArrowDown" ? 1 : -1); (to < 0 ? $("#models-q") : rows[Math.min(to, rows.length - 1)])?.focus(); }
};
$("#models").onclick = async (e) => {
  const b = e.target.closest("[data-model], [data-effort], [data-only]"), m = active.room()?.meta;
  if (!b) return;
  if (b.dataset.only !== undefined) { only = b.dataset.only; drawModels(); $("#models-list").scrollTop = 0; $(`#models-who [data-only="${CSS.escape(only)}"]`)?.focus(); return; }
  $("#models").hidePopover();
  const { of, model, effort } = b.dataset;
  if (!active.current) return pick(of, model);
  if (b.getAttribute("aria-pressed") === "true") return;
  try { await active.kiln.act("model", effort ? { model: m.model || "", effort } : { agent: of, model, effort: null }); } catch (err) { toast(err.message); }
};
$("#menu").addEventListener("beforetoggle", (e) => {
  if (e.newState !== "open") return;
  const m = active.room()?.meta, no = kiln.readonly || active.current.helper ? "disabled" : "";
  hang($("#menu"), active.$("#more"), 260);
  $("#menu").innerHTML = `${m?.modes?.length ? `<p class="soft">On in this room: ${esc(m.modes.join(", "))}</p>` : ""}<button class="opt" data-do="rename" ${no}>Rename</button><button class="opt" data-do="auto" ${no}><span>Full access<small>${m?.auto ? "On: this room never asks before it acts" : "Off: kiln asks before risky steps"}</small></span></button>${able() ? `<button class="opt" data-do="export">Export as Markdown</button>` : ""}<button class="opt no" data-do="archive" ${no}>Archive</button>`;
});
$("#menu").onclick = async (e) => {
  const w = e.target.closest("[data-do]")?.dataset.do, r = active.current;
  if (!w) return;
  $("#menu").hidePopover();
  try {
    if (w === "rename") await rename();
    if (w === "auto") await fullAccess();
    if (w === "export") await tools.run("/export");
    if (w === "archive") { if (!confirm(`Archive \u201c${r.title}\u201d? You can bring it back from Archived.`)) return; mine = r.id; await active.kiln.act("archive"); away("#/rooms"); toast("Archived"); }
  } catch (err) { toast(err.message); }
};
async function rename() { const t = prompt("Room name", active.current?.title); if (t?.trim()) await active.kiln.act("rename", { text: t }); }

/* ---- proof ---------------------------------------------------------------- */
function drawProof() {
  const box = $("#proofs"), r = active.room(), m = r?.meta;
  if (!active.current || !m) return;
  if (box.of !== active.current.id) { box.of = active.current.id; box.replaceChildren(); delete box.dataset.is; return dots.quietly(drawProof); }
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
    return `<button data-k="${esc(x.name)}" class="pf ${x.stale ? "stale" : { 1: "ok", 2: "bad" }[x.end] || ""}" data-n="${x.n}" title="${esc(x.cmd)}">${lamp(g, 14)}<span><b>${esc(x.name)}${x.stale ? ", before the last edit" : ""}</b><code>${esc(x.cmd.split("\n")[0])}</code></span><i class="num">${what}${x.at && x.end ? `<small>${ago(x.at / 1000)}</small>` : ""}</i></button>`;
  };
  const ask = !kiln.readonly && !active.current.helper && m.edited && !m.proven && !m.busy && !m.asks.length;
  const html = `${p.map(row).join("") || (m.edited && !m.busy ? `<div class="pf" data-k="none"><span class="gl">${lamp("claim", 14)}</span><span>It says it's done. No test, build or lint backs that up.</span></div>` : "")}${ask ? `<button class="pf act" data-k="act" data-prove>${lamp("think", 14)}<span><b>${old || bad ? "Check again" : "Ask for proof"}</b></span><i>${esc(nameOf(active.current.agent))} runs what covers this change</i></button>` : ""}`;
  if (html) { box.hidden = false; dots.patch(box, html); } else if (!box.hidden) dots.tween(box, () => { box.replaceChildren(); box.hidden = true; });
}
$("#proofs").onclick = (e) => { const b = e.target.closest("[data-n], [data-prove]"); if (!b) return; if (b.dataset.n) { if (!wide.matches) go(`#/room/${active.current.id}`); return active.jump(active.current.id, +b.dataset.n, true); } b.disabled = true; prove().catch((err) => { toast(err.message); b.disabled = false; }); };

/* ---- changes -------------------------------------------------------------- */
let FILES = [], GIT = null, opened = new Set(), diffFor = null, diffKey = "", turn = false, diffWait, cutOff = false, whyNone = "";
const LINES = 1200;
function dropDiff() { diffFor = null; diffKey = ""; FILES = []; GIT = null; opened = new Set(); whyNone = ""; $("#total").textContent = ""; $("#scope").hidden = true; $("#fin").hidden = true; $("#files").innerHTML = `<p class="none">Reading changes</p>`; wantDiff(); }
/** Fetch when shown and when the room's changes moved, never on a timer. */
function wantDiff(now) {
  if (!active.current || !$("#proof").checkVisibility()) return;
  const r = active.room(), key = JSON.stringify([active.current.id, turn, r?.meta?.changes, r?.meta?.busy]);
  if (key === diffKey && !now) return;
  const first = diffFor !== active.current.id;
  diffKey = key; diffFor = active.current.id;
  clearTimeout(diffWait);
  diffWait = setTimeout(async () => {
    const id = active.current?.id; let v;
    try { v = await active.kiln.diff(id, turn); } catch (e) { diffKey = ""; if (first) $("#files").innerHTML = `<p class="none">${esc(kiln.asleep ? "Changes load when your computer wakes." : e.message)}</p>`; return; }
    if (active.current?.id !== id) return;
    $("#scope").hidden = !v.has_base; $("#scope").textContent = turn ? "Last turn" : "All changes"; $("#scope").setAttribute("aria-label", `Showing ${turn ? "the last turn" : "all changes"}. Press to switch`);
    const F = parseDiff(v.diff), same = JSON.stringify(F) === JSON.stringify(FILES); GIT = v.git; cutOff = v.cut; whyNone = v.why || "";
    const before = new Map(FILES.map((f) => [f.f, JSON.stringify(f.hunks)])), some = FILES.length > 0;
    FILES = F; drawFin();
    if (same && F.length) return;
    if (!some && F.length && !opened.size) opened.add(F[0].f);
    const draw = () => drawFiles(some ? new Set(F.filter((f) => before.get(f.f) !== JSON.stringify(f.hunks)).map((f) => f.f)) : null); first ? dots.quietly(draw) : draw();
  }, first || now ? 0 : 600);
}
$("#scope").onclick = () => { turn = !turn; wantDiff(); };
const shut = (f) => !opened.has(f.f);
function drawFiles(lit) {
  const box = $("#files"), at = box.scrollTop;
  $("#total").innerHTML === "" || !lit ? 0 : $("#total").animate(still.matches ? [] : [{ opacity: .2, transform: "translateY(3px)" }, { opacity: 1, transform: "none" }], { duration: 260 });
  $("#total").innerHTML = FILES.length ? stat(FILES.reduce((n, f) => n + f.add, 0), FILES.reduce((n, f) => n + f.del, 0)) : "";
  if (!FILES.length) { box.innerHTML = `<p class="none">${esc(whyNone || (turn ? "The last turn changed nothing." : "Nothing has changed since the last commit."))}</p>`; return; }
  dots.patch(box, FILES.map((f, i) => { const k = f.f.lastIndexOf("/") + 1; return `<section class="file" data-k="${esc(f.f)}" data-fold><button class="fr ${shut(f) ? "" : "on"}" data-file="${i}" aria-expanded="${!shut(f)}" title="${esc(f.f)}">${icon("down", "chev")}<code><s>${esc(f.f.slice(0, k))}</s><span>${esc(f.f.slice(k))}</span></code>${f.how ? `<small>${f.how}</small>` : ""}<span class="num">${stat(f.add, f.del)}</span></button>${shut(f) ? "" : `<div class="diff ${lit?.has(f.f) ? "lit" : ""}" tabindex="0">${diffOf(f)}</div>`}</section>`; }).join("") + (cutOff ? `<p class="none">The rest of this diff is too long to show here.</p>` : ""));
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
  drawFiles(); const s = dots.staying($("#files"))[+b.dataset.file];
  if (on) { if (b.getBoundingClientRect().top > $("#files").getBoundingClientRect().bottom - 80) s.scrollIntoView({ block: "nearest" }); }
};
/** From a step that edited a file, to that file beside it. */
function openFile(detail) {
  if (!wide.matches || !$("#proof").checkVisibility()) return;
  const f = FILES.find((f) => detail && (detail.split("\n")[0].trim().endsWith(f.f) || f.f.endsWith(detail.split("\n")[0].trim())));
  if (!f) return;
  opened = new Set([f.f]); drawFiles(new Set([f.f]));
  dots.staying($("#files"))[FILES.indexOf(f)].scrollIntoView({ block: "nearest", behavior: still.matches ? "instant" : "smooth" });
}

/* ---- finishing ------------------------------------------------------------ */
let shipping = false;
/** The next true step: commit what is loose, then merge a copy into the project, or push. */
function drawFin() {
  const box = $("#fin"), m = active.room()?.meta;
  if (!active.current || !m || kiln.readonly || active.current.helper || !able() || whyNone) { box.hidden = true; return; }
  const g = GIT || { dirty: FILES.length > 0 }, how = !m.proofs ? "" : m.proven ? "Every check is newer than the code." : !m.edited && !m.proofs.length ? "" : m.proofs.some((p) => p.end === 2 && !p.stale) ? "A check is failing." : m.proofs.some((p) => p.stale) ? "The code changed after the last check." : m.edited ? "No check backs this up." : "";
  const waits = m.busy || m.asks.length > 0, ready = m.proofs && m.proven, into = g.into || "the main branch";
  const more = `<button type="button" class="btn quiet" data-ship="push">Push</button><button type="button" class="btn quiet" data-ship="pr">Pull request</button>`;
  let html;
  if (waits && (g.dirty || g.ahead || m.asks.length)) html = `<p>${m.busy && !m.asks.length ? "Still working. You can finish this when it stops." : "Waiting for your answer."}</p>${m.asks.length && !wide.matches ? `<a class="btn main" href="#/room/${active.current.id}">Answer</a>` : ""}`;
  else if (g.dirty) html = `<form id="commit"><input id="ship-text" aria-label="Commit message" placeholder="What changed, in a few words" autocomplete="off">${g.own && ready && !g.main_dirty ? `<button class="btn" value="only">Commit</button><button class="btn main" value="merge">Commit and merge</button>` : `<button class="btn ${ready || !m.proofs ? "main" : ""}">Commit</button>`}</form><p>${how}${g.own && g.main_dirty ? ` ${esc(nice(into))} has uncommitted changes of its own, so this can't be merged yet.` : ""}</p>${g.own ? "" : more}`;
  else if (g.own && g.ahead) html = `<p>${g.main_dirty ? `${esc(nice(into))} has uncommitted changes of its own. Commit those first.` : `${plural(g.ahead, "commit")} to merge. ${how}`}</p><button type="button" class="btn" data-ship="back">Send back</button><button type="button" class="btn ${ready ? "main" : ""}" data-ship="merge" ${g.main_dirty ? "disabled" : ""}>${ready ? `Merge into ${esc(into)}` : "Merge anyway"}</button>${more}`;
  else if (g.own) html = m.edited === false && active.room().blocks.some((b) => b?.kind === "note" && /^merged /.test(b.text)) ? `<p class="good">${lamp("ok", 13)}Merged into ${esc(into)}.</p>` : "";
  else html = m.edited ? `<p>Everything is committed.</p>${more}` : "";
  const typed = $("#ship-text")?.value, focus = document.activeElement?.id === "ship-text";
  if (box.dataset.is === html && box.hidden === !html) return;
  box.dataset.is = html; (box.of === active.current.id ? dots.tween : (b, f) => f())(box, () => { box.hidden = !html; if (html) box.innerHTML = html; }); box.of = active.current.id;
  if (typed && $("#ship-text")) $("#ship-text").value = typed; if (focus) $("#ship-text")?.focus();
  dots.wake();
}
$("#fin").addEventListener("submit", async (e) => { e.preventDefault(); const f = $("#ship-text"), t = f.value.trim(); if (!t) return f.focus(); const merge = e.submitter?.value === "merge"; if (await ship(async () => (await tools.run(`/commit ${t}`)) && (!merge || await mergeIn())) && $("#ship-text")) $("#ship-text").value = ""; });
$("#fin").onclick = async (e) => {
  const w = e.target.closest("[data-ship]")?.dataset.ship; if (!w) return;
  if (w === "back") { if (!wide.matches) go(`#/room/${active.current.id}`); active.$("#text").focus(); return toast(`Say what ${nameOf(active.current.agent)} should change.`); }
  if (w !== "merge") return ship(() => tools.run(`/${w}`));
  const m = active.room().meta, into = GIT.into || "the main branch";
  if (!m.proven && !confirm(`Merge ${GIT.branch} into ${into}? ${m.proofs?.length ? "Its checks don't cover the latest code." : "Nothing was run to check it."}`)) return;
  await ship(mergeIn);
};
async function mergeIn() { try { const v = await active.kiln.act("merge", { text: GIT.path }); toast(nice(v.said)); dots.cheer(active.$("#big")); dots.cheer(rows.get(active.current?.id)?.querySelector("canvas.tr")); return true; } catch (err) { toast(err.message); return false; } }
async function ship(f) {
  if (shipping) return false;
  shipping = true; for (const x of $("#fin").querySelectorAll("button")) x.disabled = true;
  try { return await f(); } finally { shipping = false; for (const x of $("#fin").querySelectorAll("button")) x.disabled = false; delete $("#fin").dataset.is; wantDiff(true); }
}

/* ---- copying -------------------------------------------------------------- */
/** Browsers keep their clipboard for https and this computer. Over `/remote lan` the older way still works. */
async function toClipboard(text) {
  try { await navigator.clipboard.writeText(text); return true; } catch {}
  const t = Object.assign(document.createElement("textarea"), { value: text, readOnly: true }), had = document.activeElement;
  t.style.cssText = "position:fixed;top:0;left:0;opacity:0;font-size:16px"; document.body.append(t); t.focus({ preventScroll: true }); t.setSelectionRange(0, text.length);
  let ok = false; try { ok = document.execCommand("copy"); } catch {}
  t.remove(); had?.focus?.({ preventScroll: true });
  return ok;
}
addEventListener("click", async (e) => {
  const more = e.target.closest(".more"); if (more) { more.previousElementSibling.classList.remove("long"); more.remove(); return; }
  const b = e.target.closest(".copy");
  if (!b) return;
  const item = b.closest(".item"), text = b.classList.contains("whole") ? [...main.talk.items.values(), ...twin.talk.items.values()].find((i) => i.el === item)?.text : $("pre", b.closest(".code")).innerText;
  if (!(await toClipboard(text))) return toast("This browser would not copy. Select the text and copy it yourself.");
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
  const runs = slashed ? [] : order().flatMap((t) => [t, ...t.under.map(([r, s]) => ({ r, s }))]).filter(({ r }) => has(`${r.title} ${nameOf(r.agent)} ${r.dir} ${r.group || ""}`)).slice(0, l ? 12 : 5).map(({ r, s }) => ({ in: "Runs", mark: lamp(s.g), name: r.title, about: s.says, hot: s.want, go: (side) => (side ? beside(r.id) : go(`#/room/${r.id}`)) }));
  const files = slashed || !active.current ? [] : FILES.filter((f) => has(f.f)).slice(0, l ? 8 : 3).map((f) => ({ in: "Changed files", mark: icon("pencil"), name: f.f, about: `+${f.add} \u2212${f.del}`, go: () => { changes(true); opened = new Set([f.f]); drawFiles(new Set([f.f])); dots.staying($("#files"))[FILES.indexOf(f)]?.scrollIntoView({ block: "nearest" }); } }));
  const things = [{ name: "New chat", about: "Start an agent on something", mark: icon("plus"), go: () => go("#/new") }, ...(able() ? tools.list(!!active.current && !active.current.helper).map((t) => ({ name: t.title, about: t.about, mark: icon(t.icon), go: () => tools.pick(t.id) })) : []), { name: "Devices", about: "Computers and signed-in browsers", mark: icon("globe"), go: () => go("#/devices") }].filter((t) => !slashed && has(`${t.name} ${t.about}`)).slice(0, l ? 8 : 6).map((t) => ({ in: "Go to", ...t }));
  const draw = (cmds) => {
    hits = [...runs, ...files, ...(slashed || l ? [...cmds, ...things] : [...things, ...cmds])];
    if (l && !slashed && able() && !kiln.asleep) hits.push({ in: "Everywhere", mark: icon("lens"), name: `Search every conversation for \u201c${q}\u201d`, about: "", go: () => go(`#/room/${active.current?.id || 0}/search/${encodeURIComponent(q)}`) });
    at = 0;
    $("#pal-list").innerHTML = hits.map((h, i) => `${h.in !== hits[i - 1]?.in ? `<h3>${h.in}</h3>` : ""}<button role="option" id="hit-${i}" data-hit="${i}" tabindex="-1">${h.mark}<span>${esc(h.name)}</span><i class="${h.hot ? "hot" : ""}">${esc(h.about)}</i></button>`).join("") || `<p class="none">Nothing here matches \u201c${esc(q)}\u201d.</p>`;
    $("#pal-list").scrollTop = 0; markHit(); dots.wake();
  };
  draw([]);
  if (!able() || kiln.asleep || kiln.readonly) return;
  const cmds = await tools.known().catch(() => []);
  if (mine === asksFor && $("#pal").open) draw(cmds.filter((c) => (l || slashed) && has(`${c.name} ${c.alias} ${c.about}`)).sort((a, b) => b.name.startsWith(l) - a.name.startsWith(l)).slice(0, slashed ? 60 : 7).map((c) => ({ in: "Commands", mark: icon("prompt"), name: `/${c.name}`, about: c.about, go: () => { if (!active.current) return tools.run(`/${c.name}`); if (!wide.matches) go(`#/room/${active.current.id}`); if (c.args) active.write(`/${c.name} `, true); else tools.run(`/${c.name}`); } })));
}
function markHit() { for (const b of $("#pal-list").querySelectorAll("[data-hit]")) { const on = +b.dataset.hit === at; b.setAttribute("aria-selected", on); if (on) b.scrollIntoView({ block: "nearest" }); } $("#pal-q").setAttribute("aria-activedescendant", `hit-${at}`); }
$("#pal-q").oninput = found;
$("#pal").onkeydown = (e) => { const d = { ArrowDown: 1, ArrowUp: -1 }[e.key]; if (d && hits.length) { e.preventDefault(); at = (at + d + hits.length) % hits.length; markHit(); } if (e.key === "Enter" && !e.isComposing) { e.preventDefault(); choose(at, e.shiftKey); } };
$("#pal").onclick = (e) => { const b = e.target.closest("[data-hit]"); if (b) choose(+b.dataset.hit); else if (e.target.id === "pal") $("#pal").close(); };
$("#pal-list").onpointermove = (e) => { const b = e.target.closest("[data-hit]"); if (b && +b.dataset.hit !== at) { at = +b.dataset.hit; for (const x of $("#pal-list").querySelectorAll("[data-hit]")) x.setAttribute("aria-selected", x === b); } };
function choose(i, side) { const h = hits[i]; if (!h) return; $("#pal").close(); h.go(side); }

/* ---- new chat ------------------------------------------------------------- */
let picked = "claude", newModel = "", built = "";
const newDraft = () => route.project ? `draft-new-${projectScope()}-${route.project}` : "draft-new";
function drawNew() {
  const target = kiln.state.projects?.find((p) => p.id === route.project);
  const dir = target?.name || kiln.state.dir;
  const allow = !kiln.readonly && (!route.project || !!target?.available);
  const git = route.project ? target?.git && allow : kiln.state.git;
  const have = kiln.state.agents.map((a) => a.id), key = JSON.stringify([have, route.project, git, dir, allow]);
  if (key === built) return levels();
  built = key; $("#new h1").textContent = route.project && !target ? "Project unavailable" : `New chat in ${dir}`;
  const draft = newDraft(), text = kept(draft) || "";
  if (!have.includes(picked)) picked = have.includes(kept("agent")) ? kept("agent") : have[0];
  $("#start").innerHTML = `${have.length ? `<div class="agents" role="radiogroup" aria-label="Agent">${have.map((a) => `<button type="button" role="radio" data-agent="${esc(a)}">${lamp("idle", 15)}${esc(nameOf(a))}</button>`).join("")}</div>` : ""}
    <div class="slab"><textarea id="first" aria-label="First message"></textarea><div class="set"><button type="button" class="chipbtn" id="model" popovertarget="models" aria-label="Model"></button><label class="field"><small>Effort</small><select id="effort"></select>${icon("down")}</label><span class="gap"></span><button class="btn main" id="begin" disabled>Start</button></div></div>
    ${git ? `<label class="switch"><div><b>Its own copy</b><p>Changes to ${esc(dir)} stay apart until you merge them.</p></div><input id="worktree" type="checkbox" role="switch" checked></label>` : ""}
    ${route.project && !target?.available ? `<p class="soft">This project's directory is unavailable. Choose another project from Runs.</p>` : ""}`;
  $("#first").value = text;
  $("#first").oninput = () => { localStorage.setItem(`kiln-${draft}`, $("#first").value); $("#begin").disabled = !$("#first").value.trim() || !allow; };
  $("#first").onkeydown = (e) => { if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) $("#start").requestSubmit(); };
  $("#first").oninput();
  pick(picked, newModel);
}
function levels() {
  const a = agentOf(picked), m = modelOf(picked, newModel || "default"), l = m?.efforts.length ? m.efforts : a?.efforts || [], name = modelName(picked, newModel), box = $("#effort"), was = box.value;
  $("#model").hidden = !a; $("#model").innerHTML = `<span>${esc(name)}</span>${icon("down")}`; $("#model").setAttribute("aria-label", `Model: ${name}`);
  const html = `<option value="">${m?.effort ? `${esc(nice(m.effort))} effort` : "Default effort"}` + l.map((e) => `<option value="${esc(e)}">${esc(nice(e))}`).join("");
  if (box.dataset.is !== html) { box.dataset.is = html; box.innerHTML = html; box.value = l.includes(was) ? was : ""; }
}
function pick(a, model = "") {
  if (!a) { $("#first").placeholder = "No coding agent is installed on this computer yet."; return; }
  picked = a; newModel = model; localStorage.setItem("kiln-agent", a);
  for (const b of document.querySelectorAll("#start [data-agent]")) { const on = b.dataset.agent === a; b.setAttribute("aria-checked", on); dots.light($("canvas", b), on ? "claim" : "idle"); }
  levels();
  $("#first").placeholder = `What should ${nameOf(a)} do?`;
  dots.wake();
}
$("#start").onclick = (e) => { const b = e.target.closest("[data-agent]"); if (b && b.dataset.agent !== picked) pick(b.dataset.agent); };
$("#start").onsubmit = async (e) => {
  e.preventDefault();
  const text = $("#first").value.trim(), b = $("#begin"), draft = newDraft(), project = route.project, here = () => route.page === "new" && route.project === project;
  if (!text || b.disabled) return;
  b.disabled = true; b.textContent = "Starting";
  const on = $(`#start [data-agent="${CSS.escape(picked)}"] canvas`); dots.light(on, "run");
  try {
    const v = await kiln.act("new", { agent: picked, model: newModel, effort: $("#effort").value, worktree: $("#worktree")?.checked || false, text, project });
    localStorage.removeItem(`kiln-${draft}`);
    if (!here()) return;
    $("#first").value = ""; built = "";
    for (let i = 0; i < 80 && !byId(v.room); i++) await wait(50);
    if (here()) go(`#/room/${v.room}`);
  } catch (err) { toast(err.message); }
  if (built && $("#begin") === b) { b.textContent = "Start"; dots.light(on, "claim"); $("#first").oninput(); }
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
  let u; try { u = new URL($("#link").value.replace(/\s+/g, "")); } catch {} // a terminal may have broken it over two lines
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

/* ---- side by side ---------------------------------------------------------- */
/** The copy of the run view that stands beside the first. */
const second = $("#room").cloneNode(true);
for (const e of [second, ...second.querySelectorAll("[id]")]) { e.classList.add(`p-${e.id}`); e.removeAttribute("id"); }
second.id = "beside"; second.setAttribute("aria-label", "Beside it"); $(".p-slash", second).id = "slash-2";
$("#middle").after(second);
const main = Pane($("#room"), kiln, false), twin = Pane(second, new Beside(kiln), true);
active = main;
const other = (p) => (p === main ? (twin.current ? twin : null) : main);
/** Each run remembers what stood beside it. */
const mates = () => { try { return JSON.parse(kept("mates")) || {}; } catch { return {}; } };
function mate(id, to) { const m = mates(); if (to === undefined) return m[id]; if (to) { delete m[id]; m[id] = to; } else delete m[id]; localStorage.setItem("kiln-mates", JSON.stringify(Object.fromEntries(Object.entries(m).slice(-40)))); }
function beside(id) {
  const r = byId(id); if (!r) return;
  if (!wide.matches || !main.current || route.page === "new" || route.page === "devices") return go(`#/room/${id}`);
  if (twin.current?.id === r.id) return unpair();
  if (main.current.id === r.id) return focusOn(main);
  mate(main.current.id, r.id);
  morph(() => { show({ ...route, page: route.page === "tool" ? "tool" : "room", id: main.current.id }); focusOn(twin); if (!kiln.readonly && !r.helper) twin.$("#text").focus({ preventScroll: true }); });
}
function unpair() {
  if (!main.current) return;
  const id = main.current.id; mate(id, 0);
  if (route.page === "room" && +route.id !== id) { history.replaceState(null, "", `#/room/${id}`); shownHash = location.hash; }
  morph(() => { focusOn(main); show({ ...route, id }); });
}
function focusOn(p) {
  if (active === p || (p === twin && !twin.current)) return;
  active = p; whose();
  if (!p.current) return;
  delete $("#proofs").dataset.is; dropDiff(); drawProof(); drawFin();
}
function whose() {
  for (const p of [main, twin]) p.el.classList.toggle("active", p === active);
  $("#whose").textContent = active.current?.title || ""; $("#todiff").setAttribute("aria-pressed", String($("#proof").classList.contains("on")));
}
for (const p of [main, twin]) for (const w of ["pointerdown", "focusin"]) p.el.addEventListener(w, () => { if (twin.current) focusOn(p); }, true);
twin.$("#leave").onclick = unpair;
twin.$("#alone").onclick = () => go(`#/room/${twin.current.id}/alone`);
main.$("#leave").remove(); main.$("#alone").remove(); twin.$("#todiff").remove();
/** Panes that come, go and trade places glide there; without that ability they simply change. */
let morphing = 0;
function morph(f) {
  if (still.matches || !document.startViewTransition || document.hidden) return f();
  morphing++; root.classList.add("morphing");
  const t = document.startViewTransition(() => { try { f(); } finally { morphing--; } });
  t.ready.catch(() => {}); t.finished.finally(() => { if (!morphing) root.classList.remove("morphing"); });
}
// Drag a run from the list onto the page to stand it beside the one that is open.
const DRAG = "application/x-kiln-room", carries = (e) => [...e.dataTransfer.types].includes(DRAG) && main.current && wide.matches;
$("#list").addEventListener("dragstart", (e) => { const r = e.target.closest?.(".run"); if (!r) return; e.dataTransfer.setData(DRAG, r.dataset.room); e.dataTransfer.effectAllowed = "move"; });
$("#app").addEventListener("dragover", (e) => { if (!carries(e) || e.target.closest("#rooms")) return $("#app").classList.remove("dropping"); e.preventDefault(); $("#app").classList.add("dropping"); });
for (const w of ["dragend", "drop"]) addEventListener(w, () => $("#app").classList.remove("dropping"));
$("#app").addEventListener("drop", (e) => { if (!carries(e) || e.target.closest("#rooms")) return; e.preventDefault(); const id = +e.dataTransfer.getData(DRAG); if (id && id !== main.current.id && id !== twin.current?.id) beside(id); });
$("#list").addEventListener("click", (e) => { const b = e.target.closest("[data-beside]"); if (b || (e.altKey && e.target.closest(".run"))) { e.preventDefault(); e.stopPropagation(); beside(+(b || e.target).closest(".run").dataset.room); } }, true);

/* ---- the panel on the right ----------------------------------------------- */
/** With two runs open the proof waits to be asked for, unless there is room for all of it. */
const spare = () => (twin.current ? ["changes-two", 1700] : ["changes", 1080]);
const proofOpen = (two) => { const [k, w] = two ? ["changes-two", 1700] : ["changes", 1080]; return (kept(k) ?? (innerWidth >= w ? "open" : "shut")) === "open"; };
function changes(open) {
  if (!tools.mayLeave()) return;
  const r = active.current;
  if (!wide.matches) return go(r ? `#/room/${r.id}${open ? "/changes" : ""}` : "#/rooms");
  panel = null; localStorage.setItem(`kiln-${spare()[0]}`, open ? "open" : "shut");
  if (route.page === "tool" || (route.page === "changes" && !open)) { history.pushState(null, "", main.current ? `#/room/${main.current.id}` : "#/rooms"); shownHash = location.hash; route = parse(); }
  morph(() => { show(route); $(open ? "#proof-h" : "#todiff").focus({ preventScroll: true }); });
}
$("#shut").onclick = () => changes(false);
$("#todiff").onclick = () => changes(!$("#proof").classList.contains("on"));
/** A divider: drag it, use the arrows, or double-click to put it back. */
function divider(grip, key, now, span, sign) {
  const set = (w) => { w ? $("#app").style.setProperty(`--${key}`, `${Math.round(w)}px`) : $("#app").style.removeProperty(`--${key}`); w ? localStorage.setItem(`kiln-${key}`, Math.round(w)) : localStorage.removeItem(`kiln-${key}`); dots.redraw(); };
  const to = (w) => { const [lo, hi] = span(); set(Math.min(hi, Math.max(lo, w))); };
  if (+kept(key)) set(+kept(key));
  grip.onpointerdown = (e) => {
    e.preventDefault(); grip.setPointerCapture(e.pointerId); root.classList.add("dragging");
    const x = e.clientX, w = now();
    grip.onpointermove = (m) => to(w + (m.clientX - x) * sign);
    grip.onpointerup = grip.onpointercancel = () => { grip.onpointermove = null; root.classList.remove("dragging"); };
  };
  grip.ondblclick = () => set(0);
  grip.onkeydown = (e) => { const d = { ArrowLeft: -40, ArrowRight: 40 }[e.key]; if (d) { e.preventDefault(); to(now() + d * sign); } if (e.key === "Home") set(0); };
}
const room4 = () => innerWidth - $("#rooms").offsetWidth;
divider($("#right .grip"), "side", () => $("#right").offsetWidth, () => [340, Math.max(340, room4() - (twin.current ? 720 : 400))], -1);
const seam = document.createElement("div"); seam.className = "grip"; seam.tabIndex = 0;
for (const [k, v] of Object.entries({ role: "separator", "aria-orientation": "vertical", "aria-label": "Divide the two runs" })) seam.setAttribute(k, v);
second.prepend(seam);
divider(seam, "twin", () => second.offsetWidth, () => [340, Math.max(340, room4() - $("#right").offsetWidth - 340)], -1);

/* ---- pages ---------------------------------------------------------------- */
let route = { page: "", id: "" };
let panel = null; // the tool beside the chat on a wide screen; it stays while you move between rooms
let lastRoom = 0, solo = 0;
function parse() {
  const [, page = "rooms", id = "", sub = "", arg = ""] = location.hash.split("/");
  if (page === "room" && tools.isTool(sub) && able()) { let a = ""; try { a = decodeURIComponent(arg); } catch {} return { page: "tool", id: byId(id) ? +id : "", tool: sub, arg: a }; }
  if (page === "room" && byId(id)) return { page: sub === "changes" ? "changes" : "room", id: +id, alone: sub === "alone" };
  if (page === "new") return { page, id: "", project: id || undefined };
  return ["rooms", "devices"].includes(page) ? { page, id: "" } : { page: "rooms", id: "" };
}
/** Which runs a place shows: a side chat stands beside the run it came from, unless you asked for it alone. */
function cast(r) {
  const big = wide.matches; let room = r.id && byId(r.id), pal = null, lead = false;
  // On a wide screen the list is never alone: beside it is the run you were in, or the one that wants you.
  if (!room && (r.page === "tool" || (big && r.page === "rooms"))) room = byId(lastRoom) || (big ? order()[0]?.r : null);
  if (!room || !big) return { room, pal };
  const up = room.parent && byId(room.parent);
  if (up && !r.alone && solo !== room.id) { pal = room; room = up; lead = r.page !== "rooms"; } else pal = byId(mate(room.id));
  return { room, pal: pal?.id === room.id ? null : pal, lead };
}
function show(r) {
  const was = route, { page } = r, big = wide.matches, pairing = page === "pair";
  route = r;
  $("#pair").hidden = !pairing; $("#app").hidden = pairing;
  if (pairing) { titled = "Connect \u00b7 kiln"; document.title = titled; $("#line").hidden = true; dots.redraw(); return; }
  if (page === "tool") panel = { tool: r.tool, arg: r.arg }; else if (!big || !["room", "rooms"].includes(page)) panel = null;
  if (r.alone) solo = r.id; else if (page === "room") solo = 0;
  let { room, pal, lead } = cast(r);
  const mid = page === "new" || page === "devices" ? page : room ? "room" : big ? "new" : ""; if (mid !== "room") pal = null;
  if (lead) mate(room.id, pal.id);
  if (!pal) active = main; else if (lead && twin.current?.id !== pal.id) active = twin;
  const right = panel ? "tool" : mid === "room" && !(active === twin ? pal : room).helper && (page === "changes" || (big && proofOpen(!!pal))) ? "proof" : "";
  for (const v of document.querySelectorAll(".view")) v.classList.toggle("on", v.id === mid || v.id === right || (v === second && !!pal));
  $("#app").classList.toggle("three", !!right); $("#app").classList.toggle("two", !!pal); rail();
  $("#app").dataset.v = page === "rooms" ? "runs" : page === "tool" || page === "changes" ? "proof" : "trace";
  $("#todiff").setAttribute("aria-pressed", String(right === "proof")); $("#todiff").hidden = !!room?.helper;
  const keep = active;
  if (room) { lastRoom = room.id; main.open(room); } else main.close();
  const beforePal = twin.current?.id; if (pal) twin.open(pal); else twin.close();
  if (beforePal && pal && beforePal !== pal.id && !still.matches) second.animate([{ opacity: 0, filter: "blur(6px)" }, { opacity: 1, filter: "none" }], { duration: 280, easing: GLIDE });
  active = keep; whose(); main.lanes(); if (room) wantDiff();
  if (right === "tool") tools.show(panel.tool, panel.arg, active.current?.id || 0); else tools.hide();
  if (mid === "new") drawNew();
  if (mid === "devices") drawDevices();
  if (big && page === "rooms" && room) route = { page, id: room.id };
  tabs();
  titled = `${{ rooms: room && big ? room.title : "Runs", new: "New chat", devices: "Devices", tool: tools.titleOf(r.tool) }[page] || room.title} \u00b7 kiln`;
  list();
  requestAnimationFrame(() => { main.end(); twin.end(); });
  if (was.page && (was.page !== page || was.id !== r.id) && !big) $(`.view.on h1, .view.on h2`)?.focus({ preventScroll: true });
  if (page === "new" && big && !kiln.readonly) $("#first")?.focus({ preventScroll: true });
  lineIs(); dots.redraw();
}
/** When the runs need the width, the list narrows to its lamps. */
function rail() { const a = $("#app").classList; a.toggle("rail", wide.matches && a.contains("two") && innerWidth < (a.contains("three") ? 1640 : 1240)); }
addEventListener("resize", () => {
  const was = $("#app").classList.contains("rail");
  rail();
  if (was !== $("#app").classList.contains("rail")) list();
});
function tabs() {
  const v = $("#app").dataset.v, id = main.current?.id || (byId(lastRoom) ? lastRoom : ""), n = ["runs", "trace", "proof"].indexOf(v);
  $("#tabs").style.setProperty("--at", n);
  for (const t of document.querySelectorAll("#tabs a")) {
    const k = t.dataset.tab; t.toggleAttribute("aria-current", k === v);
    if (k === "trace") t.href = id ? `#/room/${id}` : "#/new"; if (k === "proof") { t.href = id ? `#/room/${id}/changes` : "#/rooms"; t.classList.toggle("off", !id); }
  }
}

let shownHash = "";
const GLIDE = "cubic-bezier(.22,1,.36,1)";
function go(hash, animate = true) {
  const from = route;
  if (from.page === "tool" && hash !== shownHash && !tools.mayLeave()) { if (location.hash !== shownHash) history.pushState(null, "", shownHash); return; }
  if (location.hash !== hash) history.pushState(null, "", hash);
  shownHash = location.hash;
  const next = parse(), key = (r) => `${r.page}${r.page === "rooms" && wide.matches ? "" : r.id}${r.tool || ""}${r.arg || ""}${r.alone || ""}${r.project || ""}`;
  if (!morphing && from.page && key(from) === key(next) && (next.page !== "tool" || panel)) { if (next.page === "room" && twin.current) focusOn(twin.current.id === next.id ? twin : main); return; }
  if (animate && wide.matches && from.page && from.page !== "pair" && next.page !== "new" && next.page !== "devices" && !!cast(next).pal !== !!twin.current) return morph(() => show(next));
  const was = main.current?.id; show(next);
  if (!animate || still.matches || !from.page) return;
  if (!wide.matches) { const n = ["runs", "trace", "proof"], a = n.indexOf({ rooms: "runs", tool: "proof", changes: "proof" }[from.page] || "trace"), b = n.indexOf($("#app").dataset.v), el = [$("#rooms"), $("#middle"), $("#right")][b]; if (a !== b) el.animate([{ opacity: 0, transform: `translateX(${b > a ? 34 : -34}px)` }, { opacity: 1, transform: "none" }], { duration: 300, easing: GLIDE }); return; }
  if (was !== main.current?.id || from.page === "new" || next.page === "new" || next.page === "devices") $("#middle").animate([{ opacity: 0, filter: "blur(6px)", transform: "translateY(6px)" }, { opacity: 1, filter: "none", transform: "none" }], { duration: 300, easing: GLIDE });
}
addEventListener("click", (e) => {
  const a = e.target.closest('a[href^="#/"]');
  if (!a || e.metaKey || e.ctrlKey || e.shiftKey || e.button || e.defaultPrevented) return;
  e.preventDefault();
  if (!a.classList.contains("off")) go(a.getAttribute("href"));
});
const moved = () => { takeToken(); if (token) return askPair(); if (kiln.state) go(location.hash || "#/rooms"); };
addEventListener("popstate", moved); addEventListener("hashchange", moved);
wide.addEventListener("change", () => { if (kiln.state) show(parse()); });
// On a phone the three places are also a swipe apart, except over something that scrolls sideways itself.
let touch = null;
$("#app").addEventListener("touchstart", (e) => { const t = e.touches[0]; touch = e.touches.length === 1 && !wide.matches && !e.target.closest("textarea, input, select, canvas.tr, .lanes") ? { x: t.clientX, y: t.clientY, at: Date.now(), over: e.target } : null; }, { passive: true });
$("#app").addEventListener("touchmove", (e) => {
  const s = touch, t = e.touches[0]; if (!s || still.matches) return; const dx = t.clientX - s.x, dy = t.clientY - s.y;
  if (!s.way && Math.hypot(dx, dy) > 10) { s.way = Math.abs(dx) > Math.abs(dy) * 1.6 ? "x" : "y"; for (let n = s.over; s.way === "x" && n && n.id !== "app"; n = n.parentElement) if (n.scrollWidth > n.clientWidth + 4 && /auto|scroll/.test(getComputedStyle(n).overflowX)) s.way = "y"; }
  if (s.way !== "x") return; s.page ||= { runs: $("#rooms"), trace: $("#middle"), proof: $("#right") }[$("#app").dataset.v];
  s.page.style.transform = `translateX(${dx * .45}px)`; s.page.style.opacity = 1 - Math.min(.35, Math.abs(dx) / 900); s.dx = dx;
}, { passive: true });
const drop = (s) => { if (!s?.page) return; const p = s.page, at = s.dx * .45; p.style.transform = p.style.opacity = ""; p.animate([{ transform: `translateX(${at}px)` }, { transform: "none" }], { duration: 340, easing: GLIDE }); };
$("#app").addEventListener("touchcancel", () => { drop(touch); touch = null; }, { passive: true });
$("#app").addEventListener("touchend", (e) => {
  const t = e.changedTouches[0], s = touch; touch = null; drop(s); if (!s || Date.now() - s.at > 600 || getSelection().toString()) return;
  const dx = t.clientX - s.x, dy = t.clientY - s.y; if (Math.abs(dx) < 64 || Math.abs(dx) < Math.abs(dy) * 2) return;
  for (let n = s.over; n && n.id !== "app"; n = n.parentElement) if (n.scrollWidth > n.clientWidth + 4 && /auto|scroll/.test(getComputedStyle(n).overflowX)) return;
  const all = [...document.querySelectorAll("#tabs a")], i = all.findIndex((a) => a.hasAttribute("aria-current")), a = all[i + (dx < 0 ? 1 : -1)]; if (a && !a.classList.contains("off")) go(a.getAttribute("href"));
}, { passive: true });

addEventListener("keydown", (e) => {
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k" && !e.altKey && kiln.state) { e.preventDefault(); return palette(); }
  if (e.metaKey || e.ctrlKey || e.altKey || e.target.closest("input, textarea, select, [popover], dialog") || !kiln.state || route.page === "pair") return;
  const el = active.asks(); // the terminal's own keys, for the run you are in
  if (el && active.el.checkVisibility() && el.q.choices.some((c) => c.key === e.key)) { e.preventDefault(); return active.answer(e.key); }
  if (e.key === "/" && active.current) { e.preventDefault(); active.$("#text").focus(); return active.write("/", true); }
  if ((e.key === "h" || e.key === "l") && twin.current) { focusOn(e.key === "h" ? main : twin); return active.$("#room-h").focus({ preventScroll: true }); }
  const d = { j: 1, k: -1 }[e.key], l = [...document.querySelectorAll("#list .run")]; if (!d || !l.length) return;
  const i = l.findIndex((x) => +x.dataset.room === main.current?.id); go(l[(i + d + l.length) % l.length].getAttribute("href"));
});
// A phone's keyboard covers the page instead of shrinking it: follow what is left.
visualViewport?.addEventListener("resize", () => { root.style.setProperty("--h", `${visualViewport.height}px`); if (!wide.matches) scrollTo(0, 0); main.end(); twin.end(); });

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
$("#toolbox").addEventListener("beforetoggle", (e) => { if (e.newState !== "open") return; $("#toolbox").innerHTML = tools.menuHtml(!!active.current && !active.current.helper); hang($("#toolbox"), kitFrom, 312); });
$("#toolbox").onclick = (e) => { const b = e.target.closest("[data-tool]"); if (b) { $("#toolbox").hidePopover(); tools.pick(b.dataset.tool); } };
$("#tool-shut").onclick = () => { if (!tools.mayLeave()) return; panel = null; if (route.page === "tool") { route = { page: "" }; go(main.current ? `#/room/${main.current.id}` : "#/rooms", false); } else show(route); };
const toolLink = (t, a = "") => `#/room/${active.current?.id || 0}/${t}${a ? `/${encodeURIComponent(a)}` : ""}`;
/** A room kiln has just made or brought back: wait for it to be on the list, then open it. */
async function enter(id) {
  if (!id) return;
  const from = shownHash;
  for (let i = 0; i < 100 && !byId(id); i++) await wait(50);
  if (shownHash !== from) return; // you have gone somewhere else meanwhile
  if (byId(id)) { go(`#/room/${id}`); await wait(60); if (twin.current?.id === id && !kiln.readonly) twin.$("#text").focus({ preventScroll: true }); } else toast("That room is taking a while to open. Look for it in the list.");
}
/** Leaving the side chat you are in closes its pane; leaving the run goes back to the list. */
const away = (h) => (h === "#/rooms" && active === twin ? unpair() : go(h));
tools.setup(kiln, {
  toast, go: away, able, ago, byId, nameOf, enter, name, theme, link: toolLink, rename,
  jump: (id, n, open) => (twin.current?.id === id ? twin : main).jump(id, n, open), write: (t, f) => active.write(t, f),
  near: () => active.kiln, beside: () => { if (!main.current) return toast("Open a room first."); if (twin.current) return unpair(); palette(); toast("Pick a run and press \u21e7\u21b5 to open it beside this one."); },
  current: () => active.current, meta: () => active.room()?.meta, big: () => wide.matches,
  open: (t, a) => go(toolLink(t, a)),
  menu: () => { kitFrom = $("#quick [popovertarget]"); $("#toolbox").showPopover(); },
  models: () => $("#models").showPopover(),
  closing: () => { mine = active.current?.id; },
  image: () => active.$("#attach").click(),
  send: () => active.$("#say").requestSubmit(),
  changes: () => { if (!active.current) return toast("Open a room first."); changes(true); },
  async copyLast() { const b = active.room()?.blocks.findLast((b) => b?.kind === "says"); if (!b) return toast("There is no reply to copy yet."); toast((await toClipboard(b.text)) ? "Copied the last reply" : "This browser would not copy. Select the text and copy it yourself."); },
  mention(path) { if (!active.current) return toast("Open a room first."); const was = active.$("#text").value.trimEnd(); if (!wide.matches) go(`#/room/${active.current.id}`); active.write(`${was ? `${was} ` : ""}${path} `, true); },
});
let heard = null, toldUpdate = "";
function drawUpdate() {
  const box = $("#update"), u = kiln.state?.update;
  const dismissed = u && sessionStorage.getItem("kiln-update-dismissed") === u.version;
  if (!u || dismissed) { box.hidden = true; box.dataset.is = ""; return; }
  if (toldUpdate !== u.version && !u.updating) {
    toldUpdate = u.version;
    if (!first || !wide.matches) toast(`kiln v${u.version} is available. Open the sidebar to update.`);
  }
  const key = JSON.stringify([u.version, !!u.updating, kiln.readonly]);
  if (box.dataset.is === key) return;
  box.dataset.is = key;
  box.hidden = false;
  box.innerHTML = `<svg class="i" style="color:var(--hot)"><use href="#up"/></svg><span><b>v${esc(u.version)}</b> ${u.updating ? "updating…" : kiln.readonly ? "in kiln" : "available"}</span>${kiln.readonly || u.updating ? "" : `<button type="button" class="btn main" data-update>Update</button>`}<button type="button" class="round" data-update-hide aria-label="Dismiss update notice"><svg class="i"><use href="#x"/></svg></button>`;
}
$("#update").onclick = async (e) => {
  if (e.target.closest("[data-update-hide]")) {
    const v = kiln.state?.update?.version;
    if (v) sessionStorage.setItem("kiln-update-dismissed", v);
    drawUpdate();
    return;
  }
  const b = e.target.closest("[data-update]");
  if (!b || !kiln.state?.update) return;
  const v = kiln.state.update.version;
  if (!confirm(`Update kiln to v${v} on your computer now? It has to be restarted there afterwards.`)) return;
  b.disabled = true;
  kiln.state.update.updating = true;
  drawUpdate();
  try { const r = await active.kiln.act("slash", { text: "/update now", sure: true }); toast(r.said || `Updating kiln to v${v}…`); }
  catch (err) { toast(err.message); kiln.state.update.updating = false; drawUpdate(); }
};
function hearTools() {
  drawUpdate();
  $("#quick").hidden = !able();
  if (!able()) return;
  const n = kiln.state.todos, note = kiln.state.note;
  $("#todos").textContent = n ? `${n} to do` : "Todo";
  if (heard !== null && note && note.n !== heard) toast(note.text);
  heard = note?.n || 0;
  tools.news(); main.drawCards(); twin.drawCards();
}

/* ---- live ----------------------------------------------------------------- */
let first = true;
kiln.addEventListener("state", () => {
  dots.skewBy(kiln.skew);
  hearTools();
  if (line && line.pc.name !== kiln.state.computer) { line.pc.name = kiln.state.computer; computers.put(line.pc).catch(() => {}); }
  if (first) { first = false; shownHash = location.hash; show(parse()); return; }
  if (!route.page || route.page === "pair") return;
  if (main.current) { main.refresh(); if (twin.current) byId(twin.current.id) ? twin.refresh() : unpair(); whose(); }
  else if (wide.matches && route.page === "rooms" && rooms().length) show(parse());
  list();
  if ($("#new").classList.contains("on")) drawNew();
  if ($("#models").matches(":popover-open")) drawModels();
  if (route.page === "devices") drawDevices();
});
kiln.addEventListener("briefs", () => { if (route.page && route.page !== "pair") { list(); for (const p of [main, twin]) if (p.current) { p.head(); p.lanes(); } } });
for (const p of [main, twin]) p.kiln.addEventListener("room", (e) => { if (e.detail.id === p.current?.id) { p.drawRoom(e.detail.fresh); if (p === active) { drawFin(); wantDiff(); if ($("#models").matches(":popover-open")) drawModels(); } } });
twin.kiln.addEventListener("gone", () => { if (twin.current) unpair(); });
let mine = 0; // the room you are closing yourself
kiln.addEventListener("gone", (e) => { if (e.detail !== mine) toast("That room was closed in kiln."); main.forget(); if (lastRoom === e.detail) lastRoom = 0; if (location.hash !== "#/rooms") history.pushState(null, "", "#/rooms"); shownHash = location.hash; show(parse()); });
/** Away is not the same as lost: a sleeping computer keeps your messages waiting, so the page stays usable and says so. */
let wasAway = false;
function lineIs() {
  const away = !kiln.online && kiln.asleep, el = $("#line");
  el.hidden = kiln.online || (away && !!kiln.state && route.page !== "devices" && !!main.current);
  const says = away ? `${icon("moon")}${esc(kiln.state?.computer || "Your computer")} is asleep or offline` : `${lamp("stuck", 13)}${kiln.fails > 4 ? "Still trying to reach your computer" : "Reconnecting to your computer"}`;
  if (el.dataset.is !== says) { el.dataset.is = says; el.innerHTML = says; dots.wake(); }
  root.classList.toggle("away", away);
  $("#pc .dot").classList.toggle("lost", !kiln.online && !away); $("#pc .dot").classList.toggle("asleep", away);
  if (away !== wasAway) { if (wasAway) for (const c of document.querySelectorAll("canvas.tr")) if (c.offsetParent) dots.wave(c); wasAway = away; for (const p of [main, twin]) if (p.current) { p.head(); p.composer(); p.drawAway(); } if (route.page === "devices") drawDevices(); list(); dots.redraw(); }
}
kiln.addEventListener("line", () => { lineIs(); if (kiln.online) { wantDiff(); main.talk.retry(); twin.talk.retry(); if (twin.current) twin.kiln.again(); tools.refresh(); } });
setInterval(() => { if (!kiln.online && kiln.state) { lineIs(); for (const p of [main, twin]) if (p.current) p.drawAway(); } drawProof(); }, 5000);
kiln.addEventListener("signedout", async () => { const was = !!kiln.state; if (line) { await computers.drop(line.pc.id).catch(() => {}); line.drop(); line = null; use(null); if (await openLine()) return kiln.reset(); } kiln.state = null; kiln.hash = 0; kiln.seq = null; kiln.rooms.clear(); kiln.briefs.clear(); kiln.id = null; main.forget(); twin.close(); first = true; rows.clear(); sections.clear(); placed = 0; listed = ""; $("#list").replaceChildren(); askPair(token ? "" : was ? "This browser was signed out. Run /remote in kiln for a new link." : ""); });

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
