// Everything in kiln beside the conversation: slash commands, todos, search, files, git, usage and the
// rest. Each panel asks kiln for its contents when it opens and again when something it shows changed.
import { glide, lamp, still, wake } from "./dots.js";
import { code, esc, files as parseDiff, icon, markdown } from "./talk.js";

const $ = (q, el = document) => el.querySelector(q);
const plural = (n, w) => `${n} ${w}${n === 1 ? "" : "s"}`;
const nice = (s) => (s ? s[0].toUpperCase() + s.slice(1) : "");
const enc = encodeURIComponent;
const size = (n) => (n == null ? "" : n < 1024 ? `${n} B` : n < 1048576 ? `${Math.round(n / 1024)} KB` : `${(n / 1048576).toFixed(1)} MB`);

let K, X; // the line to kiln, and what the page lends us (see `setup`)

/* ---- commands ------------------------------------------------------------- */
const only = (what) => () => X.toast(`${what} only in kiln on your computer.`);
/** Commands with a place of their own on this page. The rest run in kiln, in the open room. */
const HERE = {
  folder: () => X.open("folders"),
  image: () => X.image(),
  split: () => X.beside(),
  open: () => X.menu(),
  copy: () => X.copyLast(),
  diff: () => X.changes(),
  files: (a) => (a ? X.open("file", a) : X.open("files")),
  cost: () => X.open("usage"),
  welcome: () => X.go("#/new"),
  import: () => X.open("import"),
  export: (a) => save(a === "json"),
  stop: () => X.near().act("stop"),
  day: () => X.theme("light"),
  night: () => X.theme("dark"),
  scene: only("Landscapes show"),
  video: only("Videos play"),
  preview: only("Live previews open"),
  mac: only("The Mac VM opens"),
  remote: () => X.go("#/devices"),
  devices: () => X.go("#/devices"),
  help: () => X.open("commands"),
  quit: only("You can quit"),
  archived: () => X.open("archived"),
  search: (a) => X.open("search", a),
  worktrees: () => X.open("worktrees"),
  graph: () => X.open("graph"),
};
/** What these open when nothing follows them. With words after them they run in kiln. */
const BARE = {
  todo: () => X.open("todo"),
  agent: () => X.open("agents"),
  connect: () => X.open("links"),
  model: () => X.models(),
  effort: () => X.models(),
  new: () => X.go("#/new"),
  rename: () => X.rename(),
};

let commands = null;
export async function known() {
  if (commands && Date.now() - commands.at < 60000) return commands.rows;
  const was = commands?.rows;
  try { commands = { rows: (await K.page("commands")).rows, at: Date.now() }; } catch (e) { if (!was) throw e; }
  return commands?.rows || was;
}
const named = (word) => commands?.rows.find((c) => c.name === word || (c.alias && c.alias === word));

/** Whether what is typed is a command, rather than a message that happens to start with a slash, like a path. */
export const isCommand = (text) => /^\/[\w-]+(\s|$)/.test(text);

/** Run a line that starts with a slash. Resolves true when it is done with, so the box can be cleared. */
export async function run(text) {
  if (K.readonly) { X.toast("This link is view only."); return false; }
  if (K.asleep) { X.toast("Commands work when your computer is awake."); return false; }
  try {
    await known();
    const [, word, rest] = text.match(/^\/([\w-]*)\s*([\s\S]*)$/), c = named(word) || (HERE[word] ? { name: word, args: "" } : null), r = rest.trim(), m = X.meta();
    if (!c) { X.toast(`There is no /${word} command. Type / to see them all.`); return false; }
    const own = HERE[c.name] || (!r && BARE[c.name]);
    if (own && !c.own) { await own(r); return true; }
    let sure = false;
    if (c.name === "delete") { if (!confirm(`Delete \u201c${X.current()?.title}\u201d and its whole history? This can't be undone. Archive keeps it.`)) return false; sure = true; }
    if (c.name === "update" && r === "now") { if (!confirm("Update kiln on your computer now? It has to be restarted there afterwards.")) return false; sure = true; }
    if (c.name === "auto" && !m?.auto && !confirm("Let the agent run commands and change files in this room without asking?")) return false;
    if (c.args.startsWith("<") && !r) { X.write(`/${c.name} `); X.toast(`/${c.name} ${c.args}`); return false; }
    if (c.name === "close" || c.name === "delete") X.closing();
    const v = await X.near().act("slash", { text, sure, once: X.name() });
    if (v.update && confirm(`${v.said} Update now? kiln has to be restarted on your computer afterwards.`)) { X.toast((await X.near().act("slash", { text: "/update now", sure: true })).said); return true; }
    if (v.said) X.toast(plain(v.said));
    if (v.left) X.go("#/rooms"); else if (v.room) await X.enter(v.room);
    return true;
  } catch (e) { X.toast(e.message); return false; }
}
/** The terminal's own words, without its keys. */
const plain = (s) => nice(s.replace(/\s*\u00b7\s*\/archived brings (it|them) back/, "").replace(/\s\u00b7\s/g, ", "));

async function save(json) {
  const v = await X.near().page("export", { json });
  download(new Blob([v.text], { type: "text/plain" }), v.name);
}
function download(blob, name) {
  const a = Object.assign(document.createElement("a"), { href: URL.createObjectURL(blob), download: name });
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 30000);
}

/** The list that opens over the message box after a slash. */
export class Slash {
  constructor(box, text, keep) {
    this.box = box; this.text = text; this.keep = keep; this.at = 0; this.rows = []; this.turn = 0;
    box.onmousedown = (e) => e.preventDefault(); // the message box keeps the cursor
    box.onclick = (e) => { const b = e.target.closest("[data-i]"); if (b) this.take(+b.dataset.i, true); };
    text.setAttribute("aria-controls", box.id); text.setAttribute("aria-autocomplete", "list");
  }
  get open() { return !this.box.hidden; }
  hide(hush) { this.turn++; this.box.hidden = true; this.rows = []; this.text.removeAttribute("aria-activedescendant"); this.text.setAttribute("aria-expanded", "false"); if (hush) this.hushed = this.text.value; }
  async look() {
    const v = this.text.value, mine = ++this.turn;
    if (!v.startsWith("/") || v.includes("\n") || v === this.hushed || K.readonly || K.asleep || !X.able() || !(/^\/[\w-]*$/.test(v) || isCommand(v))) return this.hide();
    this.hushed = null;
    let rows;
    try {
      const all = await known();
      if (v.includes(" ")) {
        await new Promise((r) => setTimeout(r, 90));
        if (mine !== this.turn) return;
        const c = named(v.slice(1).split(" ")[0]);
        rows = c ? (await X.near().page("complete", { text: v })).rows.map((r) => ({ ...r, more: !r.run })) : [];
        if (!rows.length && c?.args && v.endsWith(" ") && v.trim().split(" ").length === 1) rows = [{ name: `/${c.name}`, args: c.args, about: c.about, hint: true }];
      } else {
        const q = v.slice(1).toLowerCase(), rank = (c) => (c.name === q || c.alias === q ? 0 : c.name.startsWith(q) ? 1 : c.name.includes(q) ? 2 : q.length > 2 && c.about.toLowerCase().includes(q) ? 3 : 9);
        rows = all.map((c) => [rank(c), c]).filter(([n]) => n < 9).sort((a, b) => a[0] - b[0]).map(([, c]) => ({ name: `/${c.name}`, args: c.args, about: c.about, to: c.args.startsWith("<") ? `/${c.name} ` : `/${c.name}`, more: c.args.startsWith("<") }));
      }
    } catch { rows = []; }
    if (mine !== this.turn) return;
    this.rows = rows; this.at = 0; this.of = v;
    if (!rows.length) return this.hide();
    this.box.innerHTML = (this.keep?.() || "") + rows.map((r, i) => `<div role="option" class="cmdrow ${r.hint ? "hint" : ""}" id="slash-${i}" ${r.hint ? "" : `data-i="${i}"`}><b>${esc(r.name)}</b>${r.args ? `<i>${esc(r.args)}</i>` : ""}<span>${esc(r.about)}</span></div>`).join("");
    this.box.hidden = false; this.box.scrollTop = 0; wake(); this.text.setAttribute("aria-expanded", "true");
    this.mark();
  }
  mark() {
    for (const [i, el] of [...this.box.querySelectorAll("[role=option]")].entries()) { el.setAttribute("aria-selected", i === this.at); if (i === this.at) el.scrollIntoView({ block: "nearest" }); }
    this.text.setAttribute("aria-activedescendant", `slash-${this.at}`);
  }
  /** Put a row in the box, and run it when it needs nothing more. */
  take(i, go) {
    const r = this.rows[i];
    if (!r || r.hint) return;
    X.write(r.to);
    if (go && !r.more) { this.hide(true); X.send(); } else this.look();
  }
  /** Whether the key was for the list. */
  key(e) {
    if (!this.open || e.isComposing) return false;
    const n = this.rows.length, d = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (d) { this.at = (this.at + d + n) % n; this.mark(); return true; }
    if (e.key === "Escape") { this.hide(true); return true; }
    if (this.rows[this.at].hint) return false;
    // Over a slow line the list can be a word behind. It must not answer for words it has not seen.
    if (this.of !== this.text.value) { if (e.key === "Tab") return true; this.hide(true); return false; }
    if (e.key === "Tab" && !e.shiftKey) { this.take(this.at, false); return true; }
    if (e.key === "Enter" && !e.shiftKey) {
      // Words of your own after a command are yours: only a bare command or a half-typed one is completed.
      if (this.text.value.includes(" ") && this.at === 0 && !this.text.value.endsWith(" ") && !this.rows[0].to.endsWith(this.text.value.split(" ").at(-1)) && this.rows[0].more) return false;
      this.take(this.at, true); return true;
    }
    return false;
  }
}

/* ---- the panels ------------------------------------------------------------ */
/** A panel keeps to the room it was opened for, whichever run you turn to meanwhile. */
const L = { act: (op, v) => K.act(op, { room, ...v }), page: (p, v) => K.page(p, { room, ...v }), file: (p) => K.file(p, room) };
const link = (t, a = "") => `#/room/${room || 0}/${t}${a ? `/${encodeURIComponent(a)}` : ""}`;
const hour = (t) => new Date(t * 1000).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
function when(t) {
  const d = new Date(t * 1000), day = (x) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime(), n = Math.round((day(d) - day(new Date())) / 86400e3);
  return n === 0 ? hour(t) : n === 1 ? `tomorrow, ${hour(t)}` : n === -1 ? `yesterday, ${hour(t)}` : `${d.toLocaleDateString([], { month: "short", day: "numeric" })}, ${hour(t)}`;
}
const seg = (name, all, on) => `<div class="seg" role="group">${all.map(([v, t]) => `<button type="button" data-${name}="${esc(v)}" aria-pressed="${String(v) === String(on)}">${esc(t)}</button>`).join("")}</div>`;
const none = (s) => `<p class="none">${esc(s)}</p>`;
const lens = (label) => `<label class="field-row">${icon("lens")}<input type="search" id="tool-q" aria-label="${label}" placeholder="${label}" value="${esc(q)}" autocomplete="off"></label>`;
const guard = () => K.readonly;
let q = "", all = false, days = 30, docs = false, raw = false, editing = null, form = false, pageN = 0;

const TOOLS = {
  todo: {
    title: "Todo", icon: "todo-list", about: "Your list and reminders",
    bar: () => `${guard() ? "" : `<form id="add" class="add"><input id="add-text" aria-label="New todo" placeholder="Add a todo, or \u201ccall Sam @3pm\u201d" autocomplete="off" maxlength="500"><button class="btn main">Add</button></form>`}${seg("all", [[false, "This project"], [true, "Everything"]], all)}`,
    load: () => L.page("todo", { all }),
    note: (v) => { const n = v.rows.filter((t) => !t.done).length; return n ? `${n} open` : ""; },
    draw(v) {
      const row = (t) => {
        const late = t.due && !t.done && t.due * 1000 < Date.now();
        return `<li class="todo ${t.done ? "did" : ""}" data-id="${t.id}"><button role="checkbox" class="tick" aria-checked="${t.done}" aria-label="${esc(t.text)}" ${guard() ? "disabled" : ""}>${icon("check")}</button><button class="what" ${guard() ? "disabled" : ""} title="Edit"><span>${esc(t.text)}</span>${t.due || all ? `<small class="${late ? "late" : ""}">${[all ? esc(t.project) : "", t.due ? `${icon("clock")}${late ? "was due " : ""}${esc(when(t.due))}` : ""].filter(Boolean).join(" ")}</small>` : ""}</button>${guard() ? "" : `<button class="round bare drop" aria-label="Delete this todo">${icon("x")}</button>`}</li>`;
      };
      const open = v.rows.filter((t) => !t.done), done = v.rows.filter((t) => t.done);
      return `${open.length ? `<ul class="list">${open.map(row).join("")}</ul>` : none(done.length ? "All done." : all ? "Nothing on any list yet." : `Nothing to do in ${v.project} yet. Agents can add things here too.`)}${done.length ? `<details class="done"><summary>${plural(done.length, "finished item")}${icon("down", "chev")}</summary><ul class="list">${done.map(row).join("")}</ul></details>` : ""}`;
    },
    async click(e, v) {
      const li = e.target.closest(".todo"); if (!li) return;
      const id = +li.dataset.id, t = v.rows.find((x) => x.id === id);
      if (e.target.closest(".tick")) { li.classList.toggle("did"); e.target.closest(".tick").setAttribute("aria-checked", String(!t.done)); await L.act("todo_done", { id }); return refresh(300); }
      if (e.target.closest(".drop")) { await L.act("todo_drop", { id }); X.toast("Deleted"); return refresh(); }
      if (e.target.closest(".what") && !$("input", li)) {
        const b = $(".what", li), f = document.createElement("input");
        f.className = "edit"; f.value = t.text; f.maxLength = 500; f.setAttribute("aria-label", "Edit todo; add @time to change its reminder");
        b.replaceWith(f); f.focus(); hold = true;
        const end = async (keep) => { if (!hold) return; hold = false; if (keep && f.value.trim() && f.value.trim() !== t.text) try { await L.act("todo_edit", { id, text: f.value }); } catch (err) { X.toast(err.message); } refresh(); };
        f.onblur = () => end(true); f.onkeydown = (k) => { if (k.isComposing) return; if (k.key === "Enter") end(true); if (k.key === "Escape") { k.stopPropagation(); end(false); } };
      }
    },
    async submit() { const f = $("#add-text"), text = f.value.trim(); if (!text) return; f.value = ""; try { await L.act("todo_add", { text }); } catch (e) { f.value = text; throw e; } refresh(); },
  },

  search: {
    title: "Search", icon: "lens", about: "Every conversation, archived ones too",
    bar: () => lens("Search every conversation"),
    load: () => (q.trim() ? L.page("search", { text: q.trim() }) : Promise.resolve({ rows: null })),
    note: (v) => (v.rows?.length ? (v.rows.length >= 60 ? "First 60" : plural(v.rows.length, "match").replace("matchs", "matches")) : ""),
    draw(v) {
      if (!v.rows) return none("Finds words in what you said, what agents answered and what they ran.");
      if (!v.rows.length) return none(`Nothing matches \u201c${q.trim()}\u201d.`);
      const mark = (s) => { const i = s.toLowerCase().indexOf(q.trim().toLowerCase()); return i < 0 ? esc(s) : `${esc(s.slice(0, i))}<mark>${esc(s.slice(i, i + q.trim().length))}</mark>${esc(s.slice(i + q.trim().length))}`; };
      const who = { user: "You", tool: "Step", thinking: "Thought", notice: "kiln", error: "Problem", image: "Image" };
      return `<ul class="list">${v.rows.map((h, i) => `<li><button class="row" data-hit="${i}"><span class="grow"><b>${esc(h.in ? `${h.in}, ${h.title}` : h.title || `Room ${h.room}`)}</b><small class="snip"><i>${esc(who[h.kind] || X.nameOf(h.agent))}</i> ${mark(h.text)}</small></span>${h.archived ? `<span class="tag">Archived</span>` : ""}</button></li>`).join("")}</ul>`;
    },
    async click(e, v) {
      const b = e.target.closest("[data-hit]"); if (!b) return;
      const h = v.rows[+b.dataset.hit];
      if (!X.byId(h.room)) { if (guard()) return X.toast("This link is view only, so it can't bring back archived rooms."); await L.act("found", { id: h.room, n: h.n, archived: h.archived, parent: h.parent }); }
      await X.enter(h.room); X.jump(h.room, h.n);
    },
  },

  files: {
    title: "Files", icon: "file", about: "Browse and edit this project", hide: guard,
    bar: () => `${seg("docs", [[false, "Folders"], [true, "Documents"]], docs)}${docs ? "" : crumbs(arg, false)}`,
    load: () => (docs ? L.page("docs") : L.page("files", { text: arg })),
    draw(v) {
      if (docs) return v.rows.length ? `<ul class="list">${v.rows.map((d) => `<li><a class="row" href="${link("file", d.path)}">${icon("file")}<span class="grow"><b>${esc(d.path.split("/").at(-1))}</b>${d.path.includes("/") ? `<small>${esc(d.path.split("/").slice(0, -1).join("/"))}</small>` : ""}</span><small>${size(d.size)}</small></a></li>`).join("")}</ul>` : none("No PDFs, books, Office files or notes in this project.");
      if (!v.rows.length) return none("This folder is empty.");
      return `<ul class="list">${v.rows.map((f) => { const p = arg ? `${arg}/${f.name}` : f.name; return `<li>${f.link ? `<span class="row soft" title="A link to somewhere else">${icon("file")}<span class="grow">${esc(f.name)}</span></span>` : `<a class="row" href="${link(f.folder ? "files" : "file", p)}">${icon(f.folder ? "folder" : "file", f.folder ? "blue" : "")}<span class="grow">${esc(f.name)}</span><small>${size(f.size)}</small></a>`}</li>`; }).join("")}</ul>${v.cut ? none("Only the first 2,000 are shown.") : ""}`;
    },
  },

  file: {
    title: "File", hidden: true, still: true,
    bar: () => crumbs(arg, true),
    load: () => L.page("file", { text: arg, n: pageN, raw }),
    note: (v) => size(v.size),
    draw(v) {
      const name = arg.split("/").at(-1), can = v.kind === "text" && !v.cut && v.was != null, page = /\.x?html?$/i.test(name);
      const does = `<div class="does">${editing != null ? `<button class="btn main" data-do="save">Save</button><button class="btn" data-do="cancel">Cancel</button>` : `${can ? `<button class="btn" data-do="edit">Edit</button>` : ""}${v.md || page ? seg("raw", [[false, "Read"], [true, "Source"]], raw) : ""}<button class="btn" data-do="get">Save to this device</button>${v.kind === "text" || v.kind === "doc" ? `<button class="btn" data-do="quote">Mention in chat</button>` : ""}`}</div>`;
      if (editing != null) return `${does}<textarea class="src" id="edit" spellcheck="false" autocapitalize="off" autocomplete="off" aria-label="Contents of ${esc(name)}"></textarea>`;
      if (v.kind === "picture") return `${does}<div class="shown"><img alt="${esc(name)}" id="shown"></div>`;
      if (v.kind === "other") return `${does}${none("This kind of file can't be shown here. You can save it to this device.")}`;
      if (v.kind === "doc") return `${does}<article class="prose doc">${markdown(v.text) || none("This page has no text.")}</article>${v.cut ? none("The rest of this page is too long to show here.") : ""}${v.pages > 1 ? `<nav class="pages"><button class="btn" data-page="-1" ${v.n ? "" : "disabled"}>Previous</button><span>${v.n + 1} of ${v.pages}</span><button class="btn" data-page="1" ${v.n + 1 < v.pages ? "" : "disabled"}>Next</button></nav>` : ""}`;
      if (v.md && !raw) return `${does}<article class="prose doc">${markdown(v.text)}</article>`;
      const lines = v.text.replace(/\n$/, "").split("\n"), lang = name.includes(".") ? name.split(".").at(-1) : name.toLowerCase();
      return `${does}<div class="source" tabindex="0"><pre class="nums" aria-hidden="true">${lines.map((_, i) => i + 1).join("\n")}</pre><pre><code>${lines.length > 6000 ? esc(v.text) : code(v.text, lang)}</code></pre></div>${v.cut ? none("Only the start of this file is shown. Save it to this device for the rest.") : ""}`;
    },
    drawn(v) {
      if (editing != null) { const t = $("#edit"); t.value = editing; t.oninput = () => { editing = t.value; hold = true; }; t.onkeydown = (e) => { if ((e.metaKey || e.ctrlKey) && e.key === "s") { e.preventDefault(); $("[data-do=save]").click(); } }; if (!$("#tool-body").contains(document.activeElement)) t.focus({ preventScroll: true }); }
      if (v.kind === "picture") L.file(arg).then((b) => { const i = $("#shown"); if (i) { i.src = URL.createObjectURL(b); i.onload = () => URL.revokeObjectURL(i.src); } }).catch((e) => X.toast(e.message));
    },
    async click(e, v) {
      const p = e.target.closest("[data-page]"), w = e.target.closest("[data-do]")?.dataset.do;
      if (p) { pageN = v.n + +p.dataset.page; await refresh(); $("#tool-body").scrollTop = 0; if (!X.big()) scrollTo(0, 0); return; }
      if (w === "edit") { editing = v.text; hold = true; return paint(); }
      if (w === "cancel") { if (editing !== v.text && !confirm("Throw away your changes?")) return; editing = null; hold = false; return paint(); }
      if (w === "save") { const body = editing, r = await L.act("write", { text: arg, body, was: v.was }); v.text = body; v.was = r.was; editing = null; hold = false; X.toast("Saved"); return paint(); }
      if (w === "get") return download(await L.file(arg), arg.split("/").at(-1));
      if (w === "quote") X.mention(arg);
    },
  },

  changes: { title: "Changes", icon: "pencil", about: "Read, commit and push the diff", go: () => X.changes(), room: true },

  worktrees: {
    title: "Worktrees", icon: "branch", about: "Merge or clear each room's checkout",
    load: () => L.page("worktrees"),
    note: (v) => (v.rows.length ? plural(v.rows.length, "worktree") : ""),
    draw(v) {
      if (v.why) return none(v.why);
      const into = v.main?.branch || "the main branch", tidy = v.rows.some((w) => w.state === "left over");
      return `${v.main ? `<p class="lead">Merging goes into <b>${esc(into)}</b>${v.main.dirty ? `, which has uncommitted changes. Commit those first.` : "."}</p>` : ""}${v.rows.length ? `<ul class="list cards">${v.rows.map((w, i) => `<li class="card-row"><div class="grow"><b>${esc(w.title || w.branch || w.path.split("/").at(-1))}</b><small>${esc([w.branch && w.title ? w.branch : "", nice(w.state), w.gone ? "folder is missing" : "", w.ahead ? `${plural(w.ahead, "commit")} to merge` : "nothing to merge", w.behind ? `${w.behind} behind` : "", w.dirty ? "uncommitted changes" : ""].filter(Boolean).join(", "))}</small></div><div class="does">${w.room ? `<button class="btn" data-w="open" data-i="${i}">Open</button>` : ""}${guard() ? "" : `${w.ahead && w.branch ? `<button class="btn" data-w="merge" data-i="${i}" ${v.main?.dirty ? "disabled" : ""}>Merge</button>` : ""}<button class="btn no" data-w="drop" data-i="${i}">Remove</button>`}</div></li>`).join("")}</ul>` : none("No worktrees. Rooms that start in their own copy of the project show up here.")}${tidy && !guard() ? `<button class="btn wide" data-w="prune">Clear the left-over ones</button>` : ""}`;
    },
    async click(e, v) {
      const b = e.target.closest("[data-w]"); if (!b) return;
      const w = v.rows[+b.dataset.i], k = b.dataset.w;
      if (k === "open") return w.state === "archived" ? X.enter((await L.act("restore", { id: w.room })).room) : X.enter(w.room);
      if (k === "merge" && !confirm(`Merge ${w.branch} into ${v.main?.branch || "the main branch"}?${w.dirty ? " Its uncommitted changes are not included." : ""}`)) return;
      if (k === "drop" && !confirm(`Remove this worktree?${w.dirty ? " Its uncommitted changes will be lost." : ""}${w.ahead ? ` ${plural(w.ahead, "commit")} not merged yet stay on ${w.branch}.` : ""}`)) return;
      if (k === "prune" && !confirm("Remove worktrees that no longer belong to a room? Any with unsaved or unmerged work are kept.")) return;
      b.disabled = true;
      try { X.toast(nice((await L.act({ merge: "merge", drop: "unworktree", prune: "prune" }[k], { text: w?.path || "" })).said)); } finally { b.disabled = false; refresh(); }
    },
  },

  graph: {
    title: "Git graph", icon: "graph", about: "Commits and branches",
    bar: () => (arg ? "" : seg("all", [[false, "This branch"], [true, "Every branch"]], all)),
    load: () => (arg ? L.page("commit", { text: arg === "now" ? "" : arg }) : L.page("graph", { all })),
    note: (v) => (arg && v.hash ? v.hash.slice(0, 7) : ""),
    draw(v) {
      if (arg) return `<a class="btn quiet backlink" href="${link("graph")}">${icon("back")}All commits</a><div class="commit"><h2>${esc(v.subject)}</h2><p class="soft">${esc(v.author)}, ${esc(when(v.at))}</p>${v.body.trim() ? `<p class="body">${esc(v.body.trim())}</p>` : ""}</div>${diffHtml(v.diff)}${v.cut ? none("The rest of this diff is too long to show here.") : ""}`;
      if (!v.rows.length) return none("No commits yet.");
      const H = 26, W = 9, hue = (c) => `var(--g${c % 6})`, dirs = { "\u2502": "ud", "\u2500": "lr", "\u256d": "dr", "\u256e": "dl", "\u2570": "ur", "\u256f": "ul", "\u251c": "udr", "\u2524": "udl", "\u253c": "udlr", "\u2534": "ulr", "\u252c": "dlr" };
      const wide = Math.min(24, Math.max(...v.rows.map((r) => Math.max(r.lines.length, r.under.length)))) * W;
      const draw = (cells, y, up) => cells.map(([ch, c], i) => {
        const x = i * W + W / 2, m = y + H / 2, d = dirs[ch] || ("\u25cf\u25c9\u25c6\u25cb".includes(ch) ? (up?.[i] && /[du]/.test(dirs[up[i][0]] || "") ? "ud" : "d") : "");
        const curve = d.length === 2 && d !== "ud" && d !== "lr";
        const end = { u: [x, y], d: [x, y + H], l: [x - W / 2, m], r: [x + W / 2, m] };
        if (curve) return `<path stroke="${hue(c)}" d="M${end[d[0]]}Q${x} ${m} ${end[d[1]]}"/>`;
        return [...d].map((k) => `<path stroke="${hue(c)}" d="M${x} ${m}L${end[k]}"/>`).join("");
      }).join("");
      const dot = (cells) => cells.map(([ch, c], i) => ("\u25cf\u25c9\u25c6\u25cb".includes(ch) ? `<circle cx="${i * W + W / 2}" cy="${H / 2}" r="${ch === "\u25c9" ? 5 : 4}" stroke="${hue(c)}" fill="${ch === "\u25cf" || ch === "\u25c6" ? hue(c) : "var(--pane)"}"/>` : "")).join("");
      let up = null;
      return `<ul class="list graph">${v.rows.map((r) => { const under = r.under.length ? r.under : r.lines.map(([ch, c]) => [ch === "\u2502" ? ch : " ", c]), first = !up, svg = `${draw(r.lines, 0, first ? null : up)}${draw(under, H)}${dot(r.lines)}`; up = under; return `<li><a class="row" href="${link("graph", r.hash || "now")}"><svg width="${wide}" height="${H * 2}" viewBox="0 0 ${wide} ${H * 2}" fill="none" stroke-width="2" aria-hidden="true">${svg}</svg><span class="grow"><b>${r.refs.slice(0, 4).map((f) => `<span class="ref ${f.kind} ${f.here ? "here" : ""}">${esc(f.name)}</span>`).join("")}${esc(r.subject)}</b><small>${r.loose ? "Not committed yet" : `${esc(r.author)}, ${esc(X.ago(r.at))}, <code>${esc(r.short)}</code>`}</small></span></a></li>`; }).join("")}</ul>${v.rows.length >= 200 ? none("The latest 200 commits.") : ""}`;
    },
  },

  usage: {
    title: "Usage", icon: "chart", about: "Spend by day, agent and model",
    bar: () => `${seg("days", [[1, "Today"], [7, "7 days"], [30, "30 days"], [0, "All"]], days)}${seg("all", [[false, "This project"], [true, "Everything"]], all)}`,
    load: () => L.page("usage", { n: days, all }),
    draw(v) {
      const top = Math.max(...v.daily, .01), first = Date.now() - (v.daily.length - 1) * 86400e3, day = (i) => new Date(first + i * 86400e3).toLocaleDateString([], { month: "short", day: "numeric" });
      const by = (t, rows) => (rows.length ? `<h2>${t}</h2><ul class="bars">${rows.map((r) => `<li><span>${esc(r.name)}</span><b>${esc(r.money)}</b><small>${esc(r.tokens)} tokens</small><i style="--w:${(r.cost / Math.max(rows[0].cost, .0001) * 100).toFixed(1)}%"></i></li>`).join("")}</ul>` : "");
      return `<div class="total"><b>${esc(v.total.money)}</b><span>${esc(v.total.tokens)} tokens ${all ? "everywhere" : `in ${esc(v.project)}`}</span></div>${v.daily.length > 1 ? `<div class="days" role="img" aria-label="Spend per day, highest $${top.toFixed(2)}">${v.daily.map((c, i) => `<i style="--h:${(c / top * 100).toFixed(1)}%" title="${esc(day(i))}: $${c.toFixed(2)}"></i>`).join("")}</div><div class="axis"><span>${esc(day(0))}</span><span>Today</span></div>` : ""}${by("Agents", v.agents)}${by("Models", v.models)}${by("Projects", v.projects)}<p class="fine">At API list prices. A subscription isn't billed per token.</p>`;
    },
  },

  agents: {
    title: "Standing agents", icon: "clock", about: "Agents that check on a schedule",
    load: () => L.page("agents"),
    draw(v) {
      const make = guard() ? "" : form ? `<form id="add" class="stack"><textarea id="watch" rows="3" aria-label="What to watch" placeholder="What should it check? For example: watch CI on main and tell me when it breaks"></textarea><div class="set"><label class="field"><small>How often</small><select id="every">${["15m", "30m", "1h", "2h", "6h", "1d"].map((x) => `<option value="${x}" ${x === "1h" ? "selected" : ""}>${{ m: "Every " + parseInt(x) + " minutes", h: x === "1h" ? "Every hour" : "Every " + parseInt(x) + " hours", d: "Every day" }[x.at(-1)]}`).join("")}</select>${icon("down")}</label><label class="field"><small>Agent</small><select id="who">${K.state.agents.map((a) => `<option value="${esc(a.id)}">${esc(X.nameOf(a.id))}`).join("")}</select>${icon("down")}</label></div><div class="does"><button class="btn main">Start</button><button type="button" class="btn" data-a="shut">Cancel</button></div></form>` : `<div class="does lead"><button class="btn main" data-a="form">New standing agent</button><button class="btn" data-a="fixer">Start a fixer</button></div>`;
      return `${v.cards.length ? `<h2>Waiting for you</h2>${v.cards.map((c) => cardHtml(c, X.byId(c.room)?.title)).join("")}` : ""}${v.rows.length ? `<ul class="list cards">${v.rows.map((a, i) => `<li class="card-row"><div class="grow"><b>${esc(a.title.replace(/^\u27f3 /, ""))}</b><small>${esc([X.nameOf(a.agent), `every ${a.every}`, a.busy ? "checking now" : "", a.paused ? "paused" : a.busy ? "" : `next ${when(a.next)}`, `${a.runs} of ${a.budget} runs today`, a.autopilot ? "autopilot on" : ""].filter(Boolean).join(", "))}</small>${a.note ? `<small>Last time: ${esc(a.note)}</small>` : ""}</div><div class="does"><a class="btn" href="#/room/${a.room}">Open</a>${guard() ? "" : `<button class="btn" data-a="run" data-i="${i}" ${a.busy ? "disabled" : ""}>Check now</button><button class="btn" data-a="${a.paused ? "resume" : "pause"}" data-i="${i}">${a.paused ? "Resume" : "Pause"}</button><button class="btn" data-a="autopilot" data-i="${i}">Autopilot ${a.autopilot ? "off" : "on"}</button><button class="btn no" data-a="stop" data-i="${i}">Stop</button>`}</div></li>`).join("")}</ul>` : none("A standing agent wakes on a schedule, checks on something, and asks you only when there is a decision to make.")}${make}`;
    },
    async click(e, v) {
      const b = e.target.closest("[data-a]"), c = e.target.closest("[data-card]"); if (c) return card(c);
      if (!b) return; const w = b.dataset.a;
      if (w === "form" || w === "shut") { form = w === "form"; hold = form; paint(); $("#watch")?.focus(); return; }
      if (w === "fixer") { if (confirm("Start an agent that looks for failing tests and red CI every 2 hours, in its own worktree? It asks before each change.")) return run("/agent fixer"); return; }
      const a = v.rows[+b.dataset.i];
      if (w === "stop" && !confirm("Stop this standing agent? Its room stays as a normal chat.")) return;
      if (w === "autopilot" && !a.autopilot && !confirm("Let it edit its own worktree, run checks, file issues and open pull requests without asking?")) return;
      const r = await L.act("slash", { room: a.room, text: `/agent ${w}` }); if (r.said) X.toast(plain(r.said)); refresh();
    },
    async submit() { const text = $("#watch").value.trim(); if (!text) return X.toast("Say what it should check."); form = false; hold = false; if (!(await run(`/agent every ${$("#every").value} ${$("#who").value} ${text.replace(/\s+/g, " ")}`))) { form = hold = true; } },
  },

  folders: {
    title: "Folders", icon: "folder", about: "Group your rooms",
    bar: () => (guard() ? "" : `<form id="add" class="add"><input id="add-text" aria-label="New folder" placeholder="New folder" autocomplete="off" maxlength="80"><button class="btn main">Create</button></form>`),
    load: () => L.page("folders"),
    draw(v) {
      const r = X.byId(room);
      return `${r ? `<p class="lead">${v.at == null ? `<b>${esc(r.title)}</b> isn't in a folder.` : `<b>${esc(r.title)}</b> is in ${esc(v.rows.find((f) => f.id === v.at)?.name || "a folder")}.`}</p>` : ""}${v.rows.length ? `<ul class="list cards">${v.rows.map((f) => `<li class="card-row"><div class="grow"><b>${esc(f.name)}</b><small>${esc([plural(f.rooms, "room"), f.dir].filter(Boolean).join(", "))}</small></div>${guard() ? "" : `<div class="does">${r ? `<button class="btn" data-f="${v.at === f.id ? "out" : "in"}" data-id="${f.id}">${v.at === f.id ? "Take this room out" : "Put this room here"}</button>` : ""}<button class="btn no" data-f="drop" data-id="${f.id}">Remove</button></div>`}</li>`).join("")}</ul>` : none("No folders yet. They group rooms in kiln's list; nothing moves on disk.")}`;
    },
    async click(e) {
      const b = e.target.closest("[data-f]"); if (!b) return; const id = +b.dataset.id, w = b.dataset.f;
      if (w === "drop") { if (!confirm("Remove this folder? The rooms in it are kept.")) return; await L.act("folder_drop", { id }); } else await L.act("folder_move", { id: w === "in" ? id : null });
      refresh();
    },
    async submit() { const f = $("#add-text"), text = f.value.trim(); if (!text) return; await L.act("folder_new", { text }); f.value = ""; refresh(); },
  },

  archived: {
    title: "Archived", icon: "box", about: "Bring a room back",
    bar: () => lens("Find an archived room"),
    load: () => L.page("archived"),
    note: (v) => (v.rows.length ? plural(v.rows.length, "room") : ""),
    draw(v) { const want = q.trim().toLowerCase(), rows = v.rows.filter((r) => !want || `${r.title} ${r.agent}`.toLowerCase().includes(want)); return rows.length ? `<ul class="list">${rows.map((r) => `<li class="card-row flat"><div class="grow"><b>${esc(r.title || "Untitled")}</b><small>${esc(X.nameOf(r.agent))}, ${esc(X.ago(r.at))}</small></div>${guard() ? "" : `<button class="btn" data-back="${r.id}">Bring back</button>`}</li>`).join("")}</ul>` : none(want ? "No archived room matches." : "Nothing is archived."); },
    async click(e) { const b = e.target.closest("[data-back]"); if (!b) return; b.disabled = true; try { await X.enter((await L.act("restore", { id: +b.dataset.back })).room); } finally { b.disabled = false; } },
    local: true,
  },

  import: {
    title: "Import a session", icon: "down", about: "Carry on something begun outside kiln", hide: guard,
    bar: () => lens("Find a session"),
    load: () => L.page("imports"),
    draw(v) { const want = q.trim().toLowerCase(), rows = v.rows.filter((r) => !want || `${r.title} ${r.agent}`.toLowerCase().includes(want)); return rows.length ? `<ul class="list">${rows.map((r) => `<li><button class="row" data-s="${esc(r.id)}"><span class="grow"><b>${esc(r.title || "Untitled")}</b><small>${esc(X.nameOf(r.agent))}, ${esc(X.ago(r.at))}</small></span>${r.room ? `<span class="tag">Open</span>` : ""}</button></li>`).join("")}</ul>` : none(want ? "No session matches." : "No agent sessions were found for this project."); },
    async click(e, v) { const b = e.target.closest("[data-s]"); if (!b) return; const s = v.rows.find((r) => r.id === b.dataset.s); await X.enter(s.room || (await L.act("import", { text: s.id })).room); },
    local: true,
  },

  links: {
    title: "Connections", icon: "globe", about: "GitHub, Linear, Slack and MCP", hide: guard,
    load: () => L.page("links"),
    draw(v) {
      const row = (name, on, what, more = "") => `<li class="card-row"><span class="dot ${on ? "" : "asleep"}"></span><div class="grow"><b>${name}</b><small>${what}</small></div>${more}</li>`;
      const there = (s) => `Run <code>/connect ${s}</code> in kiln on your computer`;
      return `<ul class="list cards">${row("GitHub", v.github.length, v.github.length ? esc(`Signed in as ${v.github.join(", ")}${v.repo ? `, using ${v.repo}` : ""}`) : there("github"))}${row("Linear", v.linear, v.linear ? esc(v.team ? `Issues go to team ${v.team}` : "Connected, no team chosen yet") : there("linear"), v.linear ? `<div class="does"><button class="btn" data-l="team">Change team</button><button class="btn no" data-l="linear">Disconnect</button></div>` : "")}${row("Slack", v.slack, v.slack ? esc(v.slack === "bot" ? `Posts go to ${v.channel || "no channel yet"}` : "Connected by webhook") : there("slack"), v.slack ? `<div class="does">${v.slack === "bot" ? `<button class="btn" data-l="channel">Change channel</button>` : ""}<button class="btn no" data-l="slack">Disconnect</button></div>` : "")}</ul><p class="fine">Keys are only ever typed on your computer, so they never pass through this page.</p>${v.mcp.length ? `<h2>MCP servers</h2><ul class="list cards">${v.mcp.map((m, i) => `<li class="card-row"><label class="switch"><div><b>${esc(m.name)}</b><p>${m.on ? "Agents can use it" : "Off in kiln"}</p></div><input type="checkbox" role="switch" data-mcp="${i}" ${m.on ? "checked" : ""}></label></li>`).join("")}</ul>` : ""}`;
    },
    async click(e, v) {
      const m = e.target.closest("[data-mcp]"), b = e.target.closest("[data-l]"); let text;
      if (m) text = `/connect mcp ${v.mcp[+m.dataset.mcp].name}`;
      else if (!b) return;
      else if (b.dataset.l === "team") { const t = prompt("Linear team key, like ENG"); if (!t?.trim()) return; text = `/connect linear team ${t.trim()}`; }
      else if (b.dataset.l === "channel") { const t = prompt("Slack channel, like #eng"); if (!t?.trim()) return; text = `/connect slack channel ${t.trim()}`; }
      else { if (!confirm(`Disconnect ${nice(b.dataset.l)}? Its key is removed from your computer.`)) return; text = `/connect ${b.dataset.l} off`; }
      const r = await L.act("slash", { text }); if (r.said) X.toast(plain(r.said)); refresh(400);
    },
  },

  commands: {
    title: "Commands", icon: "prompt", about: "Everything you can type after a slash",
    bar: () => lens("Find a command"),
    load: async () => ({ rows: await known() }),
    draw(v) { const want = q.trim().toLowerCase(), rows = v.rows.filter((c) => !want || `${c.name} ${c.alias} ${c.about}`.toLowerCase().includes(want)); return rows.length ? `<ul class="list">${rows.map((c) => `<li><button class="row" data-c="${esc(c.name)}" ${guard() ? "disabled" : ""}><span class="grow"><b>/${esc(c.name)} <i>${esc(c.args)}</i></b><small>${esc(nice(c.about))}</small></span></button></li>`).join("")}</ul>` : none("No command matches."); },
    async click(e) { const b = e.target.closest("[data-c]"); if (!b) return; const r = X.current(); if (!r) return X.toast("Open a room first."); if (!X.big()) X.go(`#/room/${r.id}`); X.write(`/${b.dataset.c} `, true); },
    local: true,
  },
};

const crumbs = (path, file) => { const p = path ? path.split("/") : []; return `<nav class="crumbs" aria-label="Folder"><a href="${link("files")}">${esc(X.byId(room)?.dir || K.state?.dir || "Project")}</a>${p.map((s, i) => (i === p.length - 1 && file ? `<b>${esc(s)}</b>` : `<a href="${link("files", p.slice(0, i + 1).join("/"))}">${esc(s)}</a>`)).join("")}</nav>`; };

function diffHtml(text) {
  const F = parseDiff(text); let total = 0;
  if (!F.length) return none("No files changed.");
  return F.map((f, i) => {
    const lang = f.f.split(".").at(-1); let body = "";
    for (const h of f.hunks) {
      if (total > 4000) break;
      let o = h.o, n = h.n; total += h.lines.length;
      body += `<p class="gapline">${esc(h.at) || "\u22ef"}</p>${h.lines.map((l) => { const k = l[0] === "+" ? "a" : l[0] === "-" ? "d" : ""; return `<div class="${k}"><span>${k === "d" ? (o++, "") : (k || o++, n++)}</span><span>${k === "a" ? "+" : k === "d" ? "\u2212" : ""}</span><span>${code(l.slice(1), lang) || " "}</span></div>`; }).join("")}`;
    }
    return `<details class="fdiff" ${F.length < 8 || i < 3 ? "open" : ""}><summary><code><bdi>${esc(f.f)}</bdi></code>${f.how ? `<span class="how">${f.how}</span>` : ""}<span class="stat"><span class="plus">+${f.add}</span> <span class="minus">\u2212${f.del}</span></span>${icon("down", "chev")}</summary>${body ? `<pre class="diff">${body}</pre>` : none(f.binary ? "A binary file." : f.hunks.length ? "Too long to show here." : "No lines changed.")}</details>`;
  }).join("");
}

/* ---- questions agents leave for you --------------------------------------- */
export const cardHtml = (c, from) => `<div class="ask qcard" data-k="${c.id}" data-q="${c.id}">${from ? `<p class="from">${esc(from)}</p>` : ""}<div class="head">${lamp("ask", 17)}<h2>${esc(c.question)}</h2></div>${c.facts.length ? `<ul>${c.facts.map((f) => `<li>${esc(f)}</li>`).join("")}</ul>` : ""}${c.recommend ? `<p class="fine"><b>It suggests:</b> ${esc(c.recommend)}</p>` : ""}${K.readonly ? "" : `<div class="do"><button class="btn main" data-card="yes" data-id="${c.id}">Yes</button><button class="btn" data-card="no" data-id="${c.id}">No</button><span class="gap"></span><button class="btn quiet" data-card="own" data-id="${c.id}">Answer in words</button><button class="btn quiet" data-card="later" data-id="${c.id}">Later</button></div>`}</div>`;
export async function card(b) {
  if (K.asleep) return X.toast("You can answer when your computer is awake.");
  let text = b.dataset.card;
  if (text === "own") { text = prompt("Your answer"); if (!text?.trim()) return; }
  for (const x of b.closest(".qcard").querySelectorAll("button")) x.disabled = true;
  try { await L.act("card", { id: +b.dataset.id, text }); X.toast(text === "later" ? "It will ask again in 3 hours" : "Answered"); } catch (e) { X.toast(e.message); }
  refresh(200);
}

/* ---- showing one ---------------------------------------------------------- */
let tool = "", arg = "", room = null, data = null, turn = 0, hold = false, timer, about = "";
export const isTool = (t) => t in TOOLS && !TOOLS[t].go;
export const titleOf = (t) => TOOLS[t]?.title || "";
/** Leaving a half-made edit asks first. */
export const mayLeave = () => { if (editing == null || editing === data?.text) return true; if (!confirm("Leave without saving your changes?")) return false; editing = null; hold = false; return true; };

export function show(t, a, r) {
  const same = t === tool && a === arg && r === room;
  if (same && data) return refresh();
  if (t !== tool) { q = ""; form = false; all = false; }
  if (t === "search" && a) { q = a; a = ""; }
  if (t !== "file" || a !== arg) { editing = null; raw = false; pageN = 0; }
  tool = t; arg = a; room = r; data = null; hold = false; about = "";
  const T = TOOLS[t];
  $("#tool-h").textContent = t === "file" ? arg.split("/").at(-1) : T.title; $("#tool-note").textContent = "";
  bar();
  $("#tool-body").innerHTML = `<div class="loading" aria-label="Loading"><i></i><i></i><i></i></div>`; $("#tool-body").scrollTop = 0;
  if (X.big()) $("#tool-q, #add-text")?.focus({ preventScroll: true });
  return refresh();
}
export function hide() { tool = ""; arg = ""; data = null; turn++; hold = false; editing = null; }
function bar() { $("#tool-bar").innerHTML = TOOLS[tool].bar?.() || ""; $("#tool-bar").hidden = !$("#tool-bar").innerHTML; }

/** Ask again and redraw, unless you are in the middle of typing something into it. */
export async function refresh(after = 0) {
  if (!tool) return;
  const mine = ++turn, T = TOOLS[tool];
  if (after) { await new Promise((r) => setTimeout(r, after)); if (mine !== turn) return; }
  try {
    const v = await T.load();
    if (mine !== turn || (hold && data)) return;
    data = v; paint();
  } catch (e) {
    if (mine !== turn) return;
    if (!data || !e.offline) $("#tool-body").innerHTML = none(K.asleep ? "This loads when your computer wakes." : e.message);
  }
}
function paint() {
  const T = TOOLS[tool], el = $("#tool-body"), html = T.draw(data);
  $("#tool-note").textContent = T.note?.(data) || "";
  if (html === about && editing == null) return;
  const at = el.scrollTop, open = $("details.done", el)?.open;
  // The first look settles in; after that, only what changed moves.
  if (about && el.dataset.tool === tool) glide(el, "li", (e) => e.dataset.id || e.querySelector("b")?.textContent || e.textContent, () => { el.innerHTML = html; });
  else { el.innerHTML = html; if (!still.matches) for (const [i, e] of [...el.children].slice(0, 6).entries()) e.animate([{ opacity: 0, transform: "translateY(8px)", filter: "blur(3px)" }, { opacity: 1, transform: "none", filter: "none" }], { duration: 320, delay: i * 35, easing: "cubic-bezier(.22,1,.36,1)", fill: "backwards" }); }
  about = html; el.dataset.tool = tool; el.scrollTop = at;
  if (open) $("details.done", el).open = true;
  T.drawn?.(data);
}
const report = (e) => X.toast(e.message);

export function menuHtml(hasRoom) {
  const n = K.state?.todos || 0, cards = K.state?.cards?.length || 0;
  return Object.entries(TOOLS).filter(([, t]) => !t.hidden && !t.hide?.() && (!t.room || hasRoom)).map(([k, t]) => `<button class="opt tool" data-tool="${k}">${icon(t.icon)}<span>${t.title}<small>${t.about}</small></span>${k === "todo" && n ? `<b class="count">${n}</b>` : k === "agents" && cards ? `<b class="count hot">${cards}</b>` : ""}</button>`).join("");
}
/** The panels there are, for the finder. */
export const list = (hasRoom) => Object.entries(TOOLS).filter(([, t]) => !t.hidden && !t.hide?.() && (!t.room || hasRoom)).map(([id, t]) => ({ id, title: t.title, about: t.about, icon: t.icon }));
export const pick = (t) => (TOOLS[t].go ? TOOLS[t].go() : X.open(t));

/** Something in kiln changed: only the panels that show such things look again. */
let seen = "";
export function news() {
  const s = K.state, now = JSON.stringify([s.todos, s.cards, s.note?.n, tool === "agents" || tool === "worktrees" || tool === "folders" ? s.rooms.map((r) => [r.id, r.state, r.group]) : 0]);
  if (now === seen) return; const first = !seen; seen = now;
  if (!first && ["todo", "agents", "worktrees", "folders"].includes(tool)) refresh(120);
}

export function setup(kiln, page) {
  K = kiln; X = page;
  $("#tool-body").onclick = (e) => { if (data) Promise.resolve(TOOLS[tool].click?.(e, data)).catch(report); };
  $("#tool-body").addEventListener("click", (e) => {
    const b = e.target.closest("[data-raw]"); if (!b) return;
    raw = b.dataset.raw === "true"; TOOLS[tool].still && /\.x?html?$/i.test(arg) ? refresh() : paint();
  });
  $("#tool-bar").onclick = (e) => {
    const b = e.target.closest("[data-all], [data-days], [data-docs]"); if (!b) return;
    if (b.dataset.all) all = b.dataset.all === "true"; if (b.dataset.days) days = +b.dataset.days; if (b.dataset.docs) docs = b.dataset.docs === "true";
    const typed = $("#add-text")?.value; bar(); if (typed) $("#add-text").value = typed;
    data = null; refresh();
  };
  $("#tool-bar").oninput = (e) => { if (e.target.id !== "tool-q") return; q = e.target.value; if (TOOLS[tool].local) { if (data) paint(); return; } clearTimeout(timer); timer = setTimeout(() => refresh(), 220); };
  $("#tool").addEventListener("submit", (e) => { e.preventDefault(); if (K.asleep) return X.toast("That works when your computer is awake."); Promise.resolve(TOOLS[tool].submit?.()).catch(report); });
  addEventListener("beforeunload", (e) => { if (editing != null && editing !== data?.text) e.preventDefault(); });
}
