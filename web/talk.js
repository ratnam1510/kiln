// The conversation: Markdown, replies that arrive a few words at a time, and the trace of what the
// agent thought and did, open while it works and folded to one line when it is done.
import { still } from "./scene.js";
import { picture } from "./net.js";

export const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
export const icon = (n, c = "") => `<svg class="i ${c}"><use href="#${n}"/></svg>`;
export const clock = (s) => (s < 60 ? `${Math.max(0, Math.floor(s))}s` : s < 3600 ? `${Math.floor(s / 60)}m ${Math.floor(s % 60)}s` : `${Math.floor(s / 3600)}h ${Math.floor(s / 60) % 60}m`);
/** Nine dots that take turns: something is happening, and it is not stuck. */
export const dots = `<span class="dots" aria-hidden="true">${"<i></i>".repeat(9)}</span>`;

/* ---- code and Markdown ---------------------------------------------------- */
const WORDS = new Set("as async await break case catch class const continue def default del do elif else enum except export extends false finally fn for from func function if impl import in interface let loop match mod move mut new nil none None not null or package pass pub raise ref return self Self static struct super switch this throw trait true try type typeof undefined unsafe use var void where while with yield and True False".split(" "));
const HASHES = new Set(["py", "python", "sh", "bash", "zsh", "shell", "toml", "yaml", "yml", "rb", "ruby", "console", "dockerfile", "make", "r"]);
/** One pass, so nothing inside a string or comment is coloured twice. Everything is escaped. */
export function code(src, lang = "") {
  const hash = HASHES.has(lang.toLowerCase());
  const re = /(\/\/[^\n]*|\/\*[\s\S]*?\*\/|#[^\n]*)|("(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|`(?:\\.|[^`\\])*`)|\b(\d[\w.]*)\b|([A-Za-z_]\w*)(?=(\s*\()?)/g;
  let out = "", at = 0;
  for (const m of src.matchAll(re)) {
    const [t, note, str, num, word, called] = m;
    let k = "";
    if (note) k = note[0] === "#" && !hash ? "" : "cm"; else if (str) k = "st"; else if (num) k = "nu"; else if (WORDS.has(word)) k = "kw"; else if (called !== undefined) k = "fn";
    if (!k && note) continue;
    out += esc(src.slice(at, m.index)) + (k ? `<span class="${k}">${esc(t)}</span>` : esc(t));
    at = m.index + t.length;
  }
  return out + esc(src.slice(at));
}

function inline(s) {
  const kept = [], keep = (h) => `\u0002${kept.push(h) - 1}\u0003`;
  s = s.replace(/[\u0002\u0003]/g, "");
  s = s.replace(/(`+)([\s\S]*?[^`])\1(?!`)/g, (_, _t, c) => keep(`<code>${esc(c.trim())}</code>`));
  s = s.replace(/\[([^\]\n]+)\]\(([^()\s]*(?:\([^()\s]*\)[^()\s]*)*)\)/g, (m, t, u) => { const h = web(u); return h ? keep(`<a href="${esc(h)}" target="_blank" rel="noopener noreferrer">${esc(t)}</a>`) : t; });
  s = s.replace(/\bhttps?:\/\/[^\s<>"')\]]+[^\s<>"')\].,;:!?]/g, (u) => keep(`<a href="${esc(u)}" target="_blank" rel="noopener noreferrer">${esc(u.replace(/^https?:\/\//, ""))}</a>`));
  s = esc(s).replace(/\*\*(\S(?:[\s\S]*?\S)?)\*\*/g, "<strong>$1</strong>").replace(/(^|[\s(])[*_](\S(?:[^*_\n]*\S)?)[*_](?=[\s).,;:!?]|$)/g, "$1<em>$2</em>").replace(/~~(\S[\s\S]*?)~~/g, "<del>$1</del>");
  for (let i = 0; i < 3 && s.includes("\u0002"); i++) s = s.replace(/\u0002(\d+)\u0003/g, (_, i) => kept[i]);
  return s;
}
/** Only web addresses become links; a file path in a reply is not a page here. */
function web(u) { try { const p = new URL(u); return /^(https?|mailto):$/.test(p.protocol) ? p.href : ""; } catch { return ""; } }

export function markdown(src) {
  const L = src.replace(/\r\n?/g, "\n").split("\n"), out = [];
  const list = /^(\s*)([-*+]|\d{1,9}[.)])\s+(.*)$/;
  const starts = (l) => /^\s*(```|~~~)|^#{1,6}\s|^\s*>|^\s*(?:-{3,}|\*{3,}|_{3,})\s*$/.test(l) || list.test(l);
  for (let i = 0; i < L.length;) {
    const l = L[i]; let m;
    if (!l.trim()) { i++; continue; }
    if ((m = l.match(/^\s*(```+|~~~+)\s*([\w.+#-]*)/))) {
      const body = []; i++;
      while (i < L.length && !L[i].trim().startsWith(m[1])) body.push(L[i++]);
      i++;
      out.push(`<div class="code"><header><span>${esc(m[2])}</span><button class="copy" type="button">${icon("copy")}<span>Copy</span></button></header><pre tabindex="0"><code>${code(body.join("\n"), m[2])}</code></pre></div>`);
    } else if ((m = l.match(/^(#{1,6})\s+(.*?)\s*#*$/))) { out.push(`<h${Math.min(6, m[1].length + 2)}>${inline(m[2])}</h${Math.min(6, m[1].length + 2)}>`); i++; }
    else if (/^\s*(?:-{3,}|\*{3,}|_{3,})\s*$/.test(l)) { out.push("<hr>"); i++; }
    else if (/^\s*>/.test(l)) { const q = []; while (i < L.length && /^\s*>/.test(L[i])) q.push(L[i++].replace(/^\s*>\s?/, "")); out.push(`<blockquote>${markdown(q.join("\n"))}</blockquote>`); }
    else if (l.includes("|") && /^\s*\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)*\|?\s*$/.test(L[i + 1] || "") && L[i + 1].includes("-")) {
      const row = (r) => r.trim().replace(/^\||\|$/g, "").split(/(?<!\\)\|/).map((c) => inline(c.trim().replace(/\\\|/g, "|")));
      const head = row(l), rows = []; i += 2;
      while (i < L.length && L[i].includes("|") && L[i].trim()) rows.push(row(L[i++]));
      out.push(`<div class="table" tabindex="0"><table><thead><tr>${head.map((c) => `<th>${c}</th>`).join("")}</tr></thead><tbody>${rows.map((r) => `<tr>${head.map((_, k) => `<td>${r[k] ?? ""}</td>`).join("")}</tr>`).join("")}</tbody></table></div>`);
    } else if ((m = l.match(list))) {
      const base = m[1].length, ordered = /\d/.test(m[2]), items = [];
      while (i < L.length) {
        const k = L[i].match(list);
        if (k && k[1].length <= base + 1) { if (/\d/.test(k[2]) !== ordered) break; items.push([k[3]]); i++; }
        else if (!L[i].trim()) { if (list.test(L[i + 1] || "") || /^\s{2,}\S/.test(L[i + 1] || "")) { items.at(-1).push(""); i++; } else break; }
        else if (/^\s{2,}/.test(L[i]) || k) { items.at(-1).push(L[i].replace(new RegExp(`^\\s{0,${base + (ordered ? 3 : 2)}}`), "")); i++; }
        else if (!starts(L[i])) { items.at(-1).push(L[i].trim()); i++; }
        else break;
      }
      const from = ordered ? parseInt(m[2]) : 1;
      out.push(`<${ordered ? "ol" : "ul"}${from !== 1 ? ` start="${from}"` : ""}>${items.map((t) => {
        const task = t[0].match(/^\[([ xX])\]\s+(.*)$/); if (task) t[0] = task[2];
        const deep = t.length > 1 && t.slice(1).some((x) => !x || starts(x));
        return `<li${task ? ` class="task ${task[1] === " " ? "" : "did"}"` : ""}>${deep ? `${inline(t[0])}${markdown(t.slice(1).join("\n"))}` : inline(t.join(" "))}</li>`;
      }).join("")}</${ordered ? "ol" : "ul"}>`);
    } else { const p = [l]; i++; while (i < L.length && L[i].trim() && !starts(L[i])) p.push(L[i++]); out.push(`<p>${p.map(inline).join("<br>")}</p>`); }
  }
  return out.join("");
}

/** What can be drawn of a passage that stops mid-way: no raw table rows, and no lone ** or ` waiting for its partner. */
function whole(s, open) {
  if (!open) return s;
  const L = s.split("\n"), last = L.length - 1;
  let t = last; while (t >= 0 && /^\s*\|/.test(L[t])) t--;
  if (t < last) { const rows = L.slice(t + 1), ready = rows.length > 2 && /^[\s|:-]+$/.test(rows[1]); L.splice(ready ? last : t + 1); return L.join("\n"); }
  if ((s.match(/^\s*(```|~~~)/gm) || []).length % 2) return s;
  let l = L[last].replace(/(\*{1,2}|`+|\[[^\]]*|\[[^\]]*\]\([^)]*)$/, "");
  if ((l.match(/`/g) || []).length % 2) l += "`"; else if ((l.match(/\*\*/g) || []).length % 2) l += "**";
  L[last] = l;
  return L.join("\n");
}

/* ---- a reply being written ------------------------------------------------ */
const FADE = 420;
/** Text arrives in bursts; this lets it out evenly, always catching up within a moment, with each new word fading in. */
class Stream {
  constructor(el, text) { this.el = el; this.text = text; this.shown = 0; this.settled = 0; this.born = []; this.head = document.createElement("div"); this.tail = document.createElement("div"); this.head.style.display = this.tail.style.display = "contents"; el.replaceChildren(this.head, this.tail); this.last = performance.now(); this.tick = this.tick.bind(this); this.wake(); }
  add(text) { if (!text.startsWith(this.text.slice(0, this.shown))) { this.shown = this.settled = 0; this.head.replaceChildren(); this.born = []; } this.text = text; this.wake(); }
  end() { this.over = true; this.wake(); }
  wake() { if (!this.raf) { this.last = performance.now(); this.raf = requestAnimationFrame(this.tick); } }
  tick(now) {
    this.raf = 0;
    const left = this.text.length - this.shown, dt = Math.min(.1, (now - this.last) / 1000);
    if (left > 0) {
      let to = this.shown + Math.max(1, Math.ceil(dt * Math.max(70, left / (this.over ? .22 : .45))));
      to = document.hidden || still.matches ? this.text.length : Math.min(this.text.length, to);
      while (to < this.text.length && /\S/.test(this.text[to]) && to - this.shown < 24) to++;       // whole words
      this.shown = to;
    } else if (!this.born.length || now - this.born.at(-1) > FADE) {
      if (this.over) { this.el.innerHTML = markdown(this.text); this.el.classList.remove("writing"); this.done?.(); }
      return;
    }
    this.last = now;
    this.draw(now);
    this.moved?.();
    this.raf = requestAnimationFrame(this.tick);
  }
  draw(now) {
    const text = this.text.slice(0, this.shown);
    // Finished paragraphs are drawn once and left alone. A blank line inside a code block does not finish it.
    let cut = this.settled, fence = false, at = this.settled;
    for (const l of text.slice(this.settled).split("\n")) { if (/^\s*(```|~~~)/.test(l)) fence = !fence; at += l.length + 1; if (!l.trim() && !fence && !/^\s*([-*+]|\d+[.)])\s/.test(text.slice(at).split("\n")[0] || "-  x")) cut = Math.min(at, text.length); }
    if (cut > this.settled) { this.head.insertAdjacentHTML("beforeend", markdown(text.slice(this.settled, cut))); this.settled = cut; this.born = []; }
    this.tail.innerHTML = markdown(whole(text.slice(this.settled), this.shown < this.text.length || !this.over));
    let n = 0;
    const walk = document.createTreeWalker(this.tail, NodeFilter.SHOW_TEXT, { acceptNode: (t) => (t.parentElement.closest(".code") ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT) }), nodes = [];
    while (walk.nextNode()) nodes.push(walk.currentNode);
    for (const t of nodes) {
      const parts = t.data.split(/(?<=\s)(?=\S)/), first = n; n += parts.length;
      while (this.born.length < n) this.born.push(now);
      if (now - this.born[n - 1] > FADE || still.matches) continue;
      const f = document.createDocumentFragment();
      parts.forEach((w, k) => { const age = now - this.born[first + k]; if (age > FADE) return f.append(w); const i = document.createElement("i"); i.className = "word"; i.style.animationDelay = `${-age}ms`; i.textContent = w; f.append(i); });
      t.replaceWith(f);
    }
  }
}

/* ---- what the agent did --------------------------------------------------- */
const DOING = [
  [/^(read|open|view|cat|load|doc read|read file)/i, "Reading", "Read", "file"],
  [/^(edit|write|search replace|create|apply|patch|multi ?edit|str replace)/i, "Editing", "Edited", "pencil"],
  [/^(grep|glob|search|find|ls|list|web search|codebase)/i, "Searching", "Searched", "lens"],
  [/^(fetch|web|browse|chrome|navigate)/i, "Browsing", "Browsed", "globe"],
  [/^(bash|run|exec|shell|python|command|terminal)/i, "Running", "Ran", "prompt"],
  [/^(subagent|agent|task)/i, "Handing off", "Handed off", "side"],
  [/^(plan|todo)/i, "Planning", "Planned", "check"],
];
function doing(b) {
  const verb = b.verb || "step", hit = DOING.find(([re]) => re.test(verb));
  let what = (b.detail || "").split("\n")[0].trim();
  if (what === "{}" || what === "[]") what = "";
  if (!hit && verb.startsWith("file ")) return { now: "Working on", was: "Used", icon: "file", what: verb.slice(5) };
  if (!hit && /[ /&|]/.test(verb) && (!what || verb.startsWith(what.slice(0, 20)))) return { now: "Running", was: "Ran", icon: "prompt", what: what || verb };
  if (hit) return { now: hit[1], was: hit[2], icon: hit[3], what };
  const name = verb[0].toUpperCase() + verb.slice(1);
  return { now: name, was: name, icon: "spark", what };
}
/** A path keeps its end, which is the part that tells files apart. */
const short = (s) => (/^[~./\w@-]+\/[\w@.-]+$/.test(s) && s.length > 38 ? `…/${s.split("/").slice(-2).join("/")}` : s.length > 160 ? `${s.slice(0, 160)}…` : s);

const plural = (n, w) => `${n} ${w}${n === 1 ? "" : "s"}`;

export class Talk {
  constructor(el, moved) { this.el = el; this.moved = moved; this.items = new Map(); this.hand = new Map(); this.timer = setInterval(() => this.time(), 500); }

  clear() { this.items.clear(); this.el.replaceChildren(); this.live = null; }

  /** Bring the page in line with the room. Only what changed is touched, so nothing you opened closes and nothing jumps. */
  show(room, fresh) {
    if (this.room !== room) { this.clear(); this.room = room; this.hand = room.hand ||= new Map(); fresh = true; }
    const busy = !!room.meta?.busy && !room.meta?.asks.length, groups = [];
    for (const b of room.blocks) {
      if (!b) continue;
      const last = groups.at(-1);
      if (b.kind === "image" && last?.kind === "user") { last.blocks.push(b); continue; }
      if (b.kind === "tool" || b.kind === "thinks") { if (last?.kind === "trace") last.blocks.push(b); else groups.push({ kind: "trace", key: `t${b.n}`, blocks: [b] }); continue; }
      if (b.kind === "note" && last?.kind === "trace") { last.blocks.push(b); continue; }
      groups.push({ kind: b.kind, key: `${b.kind[0]}${b.n}`, blocks: [b] });
    }
    const end = groups.at(-1);
    // While words are arriving they are the sign of life. If they pause, say what is going on.
    if (end?.kind === "says" && end.blocks[0].text.length !== room.grewTo) { room.grewTo = end.blocks[0].text.length; room.grew = performance.now(); }
    this.pausing = busy && end?.kind === "says" && performance.now() - room.grew < 1600;
    if (busy && end?.kind !== "trace" && !this.pausing) groups.push({ kind: "wait", key: "wait", blocks: [] });
    const keep = new Set(groups.map((g) => g.key));
    for (const [k, it] of this.items) if (!keep.has(k)) { it.stream && (it.stream.over = true); it.el.remove(); this.items.delete(k); }
    let prev = null;
    groups.forEach((g, i) => {
      const live = busy && i === groups.length - 1 && g.kind !== "wait", writing = busy && g.kind === "says" && i >= groups.length - 2;
      const sig = g.blocks.map((b) => b.sig).join() + live + writing;
      let it = this.items.get(g.key);
      if (!it) {
        it = { el: document.createElement("div"), kind: g.kind, since: performance.now() };
        it.el.className = `item ${g.kind}${fresh ? "" : " new"}`;
        this.items.set(g.key, it);
      }
      const at = prev ? prev.nextSibling : this.el.firstChild;
      if (at !== it.el) this.el.insertBefore(it.el, at);
      prev = it.el;
      if (it.sig !== sig) { it.sig = sig; this[g.kind](it, g, { live, writing, fresh }); }
    });
    this.live = busy ? this.items.get(end?.kind === "trace" ? end.key : "wait") : null;
    this.time();
  }

  /** The words of one block, opened if they were folded away. */
  find(n) {
    for (const [k, it] of this.items) {
      if (it.rows?.has(n)) { this.fold(it, k, true, true); return it.rows.get(n).el; }
      if (+k.slice(1) === n) return it.el;
    }
  }

  user(it, g) {
    const [b, ...pics] = g.blocks;
    it.el.innerHTML = `${pics.map((p) => (p.picture ? `<img class="pic" alt="${esc(p.name)}" data-n="${p.n}">` : `<span class="chip">${icon("clip")}${esc(p.name)}</span>`)).join("")}<div class="me">${esc(b.text)}</div>`;
    this.pictures(it);
    const me = it.el.querySelector(".me");
    if (b.text.length > 900 || b.text.split("\n").length > 14) { me.classList.add("long"); me.insertAdjacentHTML("afterend", `<button class="more" type="button">Show all</button>`); }
  }
  image(it, g) { it.el.innerHTML = `<img class="pic" alt="${esc(g.blocks[0].name)}" data-n="${g.blocks[0].n}">`; this.pictures(it); }
  pictures(it) { for (const i of it.el.querySelectorAll("img[data-n]")) picture(this.room.id, i.dataset.n).then((u) => { i.src = u; i.onload = () => this.moved?.(); }, (e) => { if (e?.offline || e?.asleep) { const c = Object.assign(document.createElement("span"), { className: "chip later", textContent: "Image loads when your computer wakes" }); c.dataset.n = i.dataset.n; c.dataset.name = i.alt; i.replaceWith(c); return; } i.replaceWith(Object.assign(document.createElement("span"), { className: "chip", textContent: "This image is no longer there" })); }); }
  /** The line is back: fetch what could not be fetched. */
  retry() { for (const it of this.items.values()) { const l = it.el.querySelectorAll(".later"); for (const c of l) { const i = Object.assign(new Image(), { className: "pic", alt: c.dataset.name }); i.dataset.n = c.dataset.n; c.replaceWith(i); } if (l.length) this.pictures(it); } }
  says(it, g, { writing, fresh }) {
    const text = (it.text = g.blocks[0].text);
    if (it.stream && !it.stream.gone) { it.stream.add(text); if (!writing) it.stream.end(); return; }
    // Words you were not here for are simply there.
    if (!writing || (fresh && text.length > 400)) { it.el.innerHTML = `<div class="prose">${markdown(text)}</div>${this.tools()}`; it.el.classList.remove("writing"); if (writing) { this.join(it, text); } return; }
    this.join(it, "");
    it.stream.add(text);
  }
  join(it, text) {
    it.el.innerHTML = `<div class="prose writing"></div>${this.tools()}`;
    const s = (it.stream = new Stream(it.el.firstChild, text));
    s.shown = text.length; if (text) { s.born = [0]; }
    s.moved = this.moved;
    s.done = () => { s.gone = true; it.el.classList.add("told"); this.moved?.(); };
  }
  tools() { return `<div class="after"><button class="copy whole" type="button" aria-label="Copy reply">${icon("copy")}<span>Copy</span></button></div>`; }
  note(it, g) { it.el.innerHTML = `<p>${esc(g.blocks[0].text)}</p>`; }
  error(it, g) { it.el.innerHTML = `<p>${icon("alert")}<span>${esc(g.blocks[0].text)}</span></p>`; it.el.setAttribute("role", "alert"); }
  wait(it) { it.el.innerHTML = `<div class="head">${dots}<span class="busy">${this.room.meta.starting ? "Waking up" : "Thinking"}</span><time></time></div>`; }

  trace(it, g, { live, fresh }) {
    const key = g.key, steps = g.blocks.filter((b) => b.kind !== "note");
    if (!it.rows) {
      it.el.innerHTML = `<button class="head" type="button" aria-expanded="false"></button><div class="fold shut"><div><ol></ol></div></div>`;
      it.rows = new Map();
      it.el.firstChild.onclick = () => this.fold(it, key, it.fold.classList.contains("shut"), true);
      it.fold = it.el.lastChild;
      if (live) this.fold(it, key, true);
      else if (this.hand.has(key)) this.fold(it, key, this.hand.get(key));
    }
    const ol = it.el.querySelector("ol");
    g.blocks.forEach((b, i) => {
      let row = it.rows.get(b.n);
      const now = live && i === g.blocks.length - 1, sig = b.sig + String(now);
      if (!row) { row = { el: document.createElement("li") }; row.el.className = fresh ? "" : "new"; ol.append(row.el); it.rows.set(b.n, row); }
      if (row.sig === sig) return;
      row.sig = sig;
      this.step(row, b, now);
    });
    // The header says what is happening, then what happened.
    const head = it.el.firstChild, tools = steps.filter((b) => b.kind === "tool"), cur = steps.at(-1), bad = tools.filter((b) => b.state === "failed").length;
    if (live) {
      it.wasLive = true;
      const d = cur?.kind === "tool" && cur.state === "running" ? doing(cur) : null, label = d ? `${d.now}${d.what ? ` ${short(d.what).slice(0, 60)}` : ""}` : cur?.kind === "tool" ? "Thinking it over" : "Thinking";
      if (it.label !== label) { it.label = label; head.innerHTML = `${dots}<span class="busy swap">${esc(label)}</span><time></time>${icon("down", "chev")}`; }
    } else {
      const took = it.wasLive ? (performance.now() - it.since) / 1000 : 0, s = took > 1 ? ` for ${clock(took)}` : "";
      const kinds = {}; for (const b of tools) { const d = doing(b); (kinds[d.was] ||= [d.icon, 0])[1]++; }
      const text = tools.length ? `Worked${s}` : `Thought${s || " it through"}`;
      head.innerHTML = `${icon(tools.length ? "check" : "spark", tools.length ? "ok" : "")}<span>${text}</span><span class="sum">${tools.length ? plural(tools.length, "step") : ""}${bad ? `, <b>${bad} failed</b>` : ""}</span><span class="kinds">${Object.values(kinds).slice(0, 4).map(([i, n]) => `<span>${icon(i)}${n}</span>`).join("")}</span>${icon("down", "chev")}`;
      it.label = "";
      if (it.wasLive && !this.hand.has(key)) { clearTimeout(it.shut); it.shut = setTimeout(() => { if (!this.hand.has(key)) this.fold(it, key, false); }, still.matches ? 0 : 700); }
    }
  }
  fold(it, key, open, byHand) {
    if (byHand) this.hand.set(key, open);
    it.fold.classList.toggle("shut", !open); it.fold.inert = !open;
    it.el.firstChild.setAttribute("aria-expanded", open);
  }
  step(row, b, now) {
    const el = row.el;
    if (b.kind === "note") { el.className = "aside"; el.innerHTML = `<p>${esc(b.text)}</p>`; return; }
    if (b.kind === "thinks") {
      el.className = `thought ${now ? "now" : ""}`;
      const t = b.text.trim();
      if (!row.p) { el.innerHTML = `<span class="mark">${icon("spark")}</span><div class="prose"></div>`; row.p = el.lastChild; row.p.onclick = () => { if (!getSelection().toString()) row.p.classList.toggle("all"); }; }
      row.p.innerHTML = markdown(t);
      if (now) row.p.scrollTop = row.p.scrollHeight;
      return;
    }
    const d = doing(b), run = b.state === "running", out = (b.output || "").replace(/\s+$/, ""), more = out || b.detail?.includes("\n") || b.detail?.length > 60;
    const open = row.box?.open;
    el.className = `did ${b.state}`;
    const line = `<span class="mark">${run ? `<span class="arc"></span>` : b.state === "failed" ? icon("x", "bad") : icon("check", "ok")}</span><span class="verb">${run ? d.now : d.was}</span>${d.what ? `<code class="chip" title="${esc(d.what)}">${esc(short(d.what))}</code>` : ""}`;
    // While a command runs, its last lines are worth seeing without asking.
    if (run && out) { el.innerHTML = `<div class="line">${line}</div><pre class="peek">${esc(out.split("\n").slice(-4).join("\n"))}</pre>`; row.box = null; return; }
    if (!more) { el.innerHTML = `<div class="line">${line}</div>`; row.box = null; return; }
    const tail = out.split("\n").slice(-60).join("\n");
    if (!row.box) { el.innerHTML = `<details><summary class="line"></summary><div class="io"></div></details>`; row.box = el.firstChild; row.box.open = !!open; }
    row.box.firstChild.innerHTML = line + icon("down", "chev");
    row.box.lastChild.innerHTML = `${b.detail && (b.detail.includes("\n") || b.detail.length > 60) ? `<pre class="in">${esc(b.detail)}</pre>` : ""}${tail ? `<pre>${/^@@ /m.test(tail) ? patch(tail) : esc(tail)}</pre>` : run ? "" : `<p class="soft">No output</p>`}`;
  }
  time() {
    if (this.pausing && performance.now() - this.room.grew > 1600) return this.show(this.room, false);
    if (!this.live) return;
    const t = this.live.el.querySelector("time"), s = this.room.started == null ? 0 : (performance.now() - this.room.started) / 1000;
    if (t && s >= 1) t.textContent = clock(s);
  }
}
const patch = (s) => s.split("\n").map((l) => `<span class="${l[0] === "+" ? "a" : l[0] === "-" ? "d" : l.startsWith("@@") ? "at" : ""}">${esc(l) || " "}</span>`).join("\n");

/* ---- a diff, file by file ------------------------------------------------- */
export function files(text) {
  const out = []; let f = null, h = null;
  const name = (s) => { s = s.replace(/\t.*$/, ""); if (s[0] === '"') { try { s = JSON.parse(s); } catch {} } return s.replace(/^[ab]\//, ""); };
  for (const l of text.split("\n")) {
    if (l.startsWith("diff --git ")) { f = { f: name(l.slice(11).split(" b/").at(-1)), add: 0, del: 0, hunks: [], how: "" }; h = null; out.push(f); continue; }
    if (!f) continue;
    const m = l.match(/^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@ ?(.*)$/);
    if (m) { h = { o: +m[1], n: +m[2], at: m[3], lines: [] }; f.hunks.push(h); continue; }
    if (h && /^[ +\-\\]/.test(l)) { if (l[0] === "\\") continue; h.lines.push(l); if (l[0] === "+") f.add++; else if (l[0] === "-") f.del++; continue; }
    if (h && l === "") continue;
    if (l.startsWith("+++ ") && !l.endsWith("/dev/null")) f.f = name(l.slice(4));
    else if (l.startsWith("new file")) f.how = "new"; else if (l.startsWith("deleted file")) f.how = "deleted"; else if (l.startsWith("rename from ")) { f.how = "renamed"; f.was = l.slice(12); } else if (l.startsWith("Binary files") || l.startsWith("GIT binary")) f.binary = true;
  }
  return out;
}
