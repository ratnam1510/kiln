// The conversation: Markdown, replies that arrive a few words at a time, and between them what the
// agent did, one line for each step with the fact that came of it.
import { CHART, field, grow, lamp, lie, light, mood, settle, share, still, stir, strip, swap, thought, tween, unfold, wake, warm } from "./dots.js";
import { picture } from "./net.js";

export const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
export const icon = (n, c = "") => `<svg class="i ${c}"><use href="#${n}"/></svg>`;
export const clock = (s) => (s < 60 ? `${Math.max(0, Math.floor(s))}s` : s < 3600 ? `${Math.floor(s / 60)}m ${Math.floor(s % 60)}s` : `${Math.floor(s / 3600)}h ${Math.floor(s / 60) % 60}m`);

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
  [/^(read|open|view|cat|load|doc)\b/i, "Reading", "Read", "file", "read", "files"],
  [/^(edit|write|search[ _]replace|create|apply|patch|multi ?edit|str[ _]replace)/i, "Editing", "Edited", "pencil", "edit", "files"],
  [/^(grep|glob|search|find|ls|rg|list|web search|codebase)/i, "Searching", "Searched", "lens", "read", "places"],
  [/^(fetch|web|browse|chrome|navigate)/i, "Browsing", "Browsed", "globe", "read", "pages"],
  [/^(bash|run|exec|shell|python|command|terminal)/i, "Running", "Ran", "prompt", "run", "commands"],
  [/^(subagent|agent|task|hand)/i, "Handing off", "Handed off", "side", "run", "tasks"],
  [/^(plan|todo|add todo|tick)/i, "Planning", "Planned", "check", "think", "things"],
];
export function doing(b) {
  const verb = b.verb || "step", hit = DOING.find(([re]) => re.test(verb));
  let what = (b.detail || "").split("\n")[0].trim();
  if (what === "{}" || what === "[]") what = "";
  if (!hit && verb.startsWith("file ")) return { now: "Reading", was: "Read", icon: "file", lamp: "read", many: "files", what: verb.slice(5) };
  if (!hit && /[ /&|]/.test(verb) && (!what || verb.startsWith(what.slice(0, 20)))) return { now: "Running", was: "Ran", icon: "prompt", lamp: "run", many: "commands", what: what || verb };
  if (hit) return { now: hit[1], was: hit[2], icon: hit[3], lamp: hit[4], many: hit[5], what };
  const name = verb[0].toUpperCase() + verb.slice(1);
  return { now: name, was: name, icon: "spark", lamp: "run", many: "steps", what };
}
/** A path keeps its end, which is the part that tells files apart. */
export const short = (s) => (/^[~./\w@-]+\/[\w@.-]+$/.test(s) && s.length > 46 ? `…/${s.split("/").slice(-2).join("/")}` : s.length > 160 ? `${s.slice(0, 160)}…` : s);
const path = (s) => { s = short(s); const i = /^[~.…/\w@-]+\/[\w@.-]+$/.test(s) ? s.lastIndexOf("/") + 1 : 0; return `${i ? `<s>${esc(s.slice(0, i))}</s>` : ""}${esc(s.slice(i))}`; };
const plural = (n, w) => `${n} ${w}${n === 1 ? "" : "s"}`;
const count = (n) => n.toLocaleString("en-US");
const patched = (b) => { if (!/^@@ /m.test(b.output || "")) return null; let add = 0, del = 0; for (const l of b.output.split("\n")) { if (l[0] === "+" && !l.startsWith("+++")) add++; else if (l[0] === "-" && !l.startsWith("---")) del++; } return { add, del }; };

/** What kind of step a block is, for a kiln that does not say. */
export function guess(b) {
  if (b.kind === "user") return { n: b.n, k: "u", s: 0, ms: 0, l: 0, end: 1 };
  if (b.kind === "thinks") return { n: b.n, k: "t", s: 0, ms: 0, l: 0, end: 1 };
  if (b.kind !== "tool") return null;
  const d = doing(b), p = patched(b), k = d.icon === "pencil" ? "e" : d.icon === "prompt" ? "x" : ["file", "lens", "globe"].includes(d.icon) ? "r" : "o";
  return { n: b.n, k, s: 0, ms: 0, l: p ? p.add + p.del : 0, end: { running: 0, ok: 1, failed: 2 }[b.state] };
}

/** The terminal signs off with a flourish ("Brewed for 9s"). Here it is just how long it took. */
const plain = (s) => s.replace(/^[A-Z]?[a-z]+(?:-[a-z]+)? for ([\d.hms ]+?)(?: \u00b7 ~?([\d.,]+k?) tok(?:ens)?)?$/, (_, t, n) => `Took ${t}${n ? `, about ${n} tokens` : ""}`);

/** A side chat's first message carries, for the agent, what its run was about. You only wrote the rest. */
const own = (s) => (/^This side chat hangs off the room "/.test(s) && s.includes("\n\n") ? s.slice(s.indexOf("\n\n") + 2) : s);

/** A timing sign-off can close a turn even when the next prompt is already running. */
function finalReplies(groups, settled) {
  const finals = new Set();
  let reply = null;
  for (const g of groups) {
    if (g.kind === "says") {
      if (g.blocks[0].text.trim()) reply = g.key;
      continue;
    }
    for (const b of g.blocks) {
      if (b.kind === "note" && plain(b.text) !== b.text) {
        if (reply) finals.add(reply);
        reply = null;
      } else if (b.kind === "user" || b.kind === "tool" || b.kind === "thinks" || b.kind === "error" ||
                 (b.kind === "note" && /^(interrupted|stopped)\b/i.test(b.text))) {
        reply = null;
      }
    }
  }
  if (settled && reply) finals.add(reply);
  return finals;
}

export class Talk {
  /** `moved`: the page grew. `chosen(n, on)`: a step was opened or closed. */
  constructor(el, mind, moved, chosen) {
    this.el = el; this.mind = mind; this.moved = moved; this.chosen = chosen; this.items = new Map(); this.hand = new Map(); this.timer = setInterval(() => this.time(), 500);
    mind.innerHTML = `<div class="mind"><span class="ic">${lamp("think")}</span><div><p><span class="now"></span><i class="num"></i></p><canvas class="mf" aria-hidden="true"></canvas><small></small></div></div>`;
    this.watched = new Set(); this.settled = new Set();
    [this.word, this.tock, this.field, this.line] = [mind.querySelector(".now"), mind.querySelector("i.num"), mind.querySelector("canvas.mf"), mind.querySelector("small")];
    this.field.addEventListener("gone", () => { if (!this.live && !this.leaving) this.rest(); });
  }

  clear() { this.items.clear(); this.el.replaceChildren(); this.live = null; this.rest(); }
  rest() { this.mind.hidden = true; this.field._m = null; this.heard = null; this.line.textContent = ""; this.line._to = ""; }
  info(n) { return this.room.at?.get(n); }

  /** Bring the page in line with the room. Only what changed is touched, so nothing you opened closes and nothing jumps. */
  show(room, fresh) {
    if (this.room !== room) { this.clear(); this.room = room; this.hand = room.hand ||= new Map(); fresh = true; }
    if (room.atOf !== room.steps) { room.atOf = room.steps; room.at = new Map((room.steps || []).map((s) => [s.n, s])); }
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
    const settled = !!room.meta && !room.meta.busy && !room.meta.starting && !room.meta.asks?.length;
    const finals = finalReplies(groups, settled);
    const turn = groups.findLastIndex((g) => g.kind === "user"), keep = new Set(groups.map((g) => g.key));
    for (const [k, it] of this.items) if (!keep.has(k)) { it.stream && (it.stream.over = true); it.el.remove(); this.items.delete(k); }
    let prev = null;
    groups.forEach((g, i) => {
      const live = busy && i === groups.length - 1, writing = busy && g.kind === "says" && i >= groups.length - 2, old = i < turn;
      const sig = g.blocks.map((b) => { const s = this.info(b.n); return `${b.sig}${s ? `.${s.ms}.${s.l}.${s.end}` : ""}`; }).join() + live + writing + old;
      let it = this.items.get(g.key);
      if (!it) {
        it = { el: document.createElement("div"), kind: g.kind, since: performance.now() };
        it.el.className = `item ${g.kind}${fresh ? "" : " new"}`;
        this.items.set(g.key, it);
      }
      const at = prev ? prev.nextSibling : this.el.firstChild;
      if (at !== it.el) this.el.insertBefore(it.el, at);
      prev = it.el;
      const born = !it.sig; if (it.sig !== sig) { it.sig = sig; this[g.kind](it, g, { live, writing, fresh, old }); }
      if (g.kind === "says") it.el.classList.toggle("final-answer", finals.has(g.key));
      if (born && !fresh && (g.kind === "note" || g.kind === "error" || g.kind === "image" || g.kind === "says")) grow(it.el, g.kind === "says" ? 180 : 300);
    });
    this.live = busy;
    this.muse(room, end, busy);
    this.time(); wake();
  }

  /** What it is doing right now, at the end of the trace: one field that stays put and changes its mood. */
  muse(room, end, busy) {
    if (!busy) {
      if (this.mind.hidden || this.leaving) return;
      const h = this.mind.offsetHeight; this.line.textContent = "";
      if (!settle(this.field) || !h) return this.rest();
      this.leaving = this.mind.animate([{ height: `${h}px`, opacity: 1 }, { height: `${h}px`, opacity: 1, offset: .55 }, { height: "0px", opacity: 0 }], { duration: 620, easing: "cubic-bezier(.22,1,.36,1)" }); this.leaving.onfinish = this.leaving.oncancel = () => { this.leaving = null; if (!this.live) this.rest(); };
      return;
    }
    this.leaving?.cancel(); this.leaving = null;
    const b = end?.blocks.at(-1), tool = b?.kind === "tool" && b.state === "running", d = tool && doing(b), how = room.meta.starting ? "wake" : tool ? { think: "think", read: "read", edit: "edit" }[d.lamp] || "run" : b?.kind === "says" && this.pausing ? "write" : "think";
    const s = tool && this.info(b.n), usual = tool && how === "run" ? this.usual(room, b) : 0, fresh = this.mind.hidden;
    if (fresh) { this.mind.hidden = false; grow(this.mind, 360); }
    mood(this.field, how, usual, s?.at || 0); light(this.mind.querySelector("canvas[data-g]"), { wake: "idle", write: "edit" }[how] || how);
    const word = `<b>${{ wake: "Waking up", think: "Thinking", write: "Writing" }[how] || d.now}</b>${tool && d.what ? ` <code>${path(d.what)}</code>` : ""}`; if (this.word._to !== word) fresh ? (this.word._to = this.word.innerHTML = word) : swap(this.word, word);
    // The last whole thought, one at a time.
    let line = "";
    if (b?.kind === "thinks") {
      const had = this.heard?.n === b.n ? this.heard.len : 0, all = b.text.replace(/[*_`#>]+/g, "").replace(/\s+/g, " ").trim(), whole = all.match(/\S.*?[.!?]+(?=\s|$)/g);
      line = (whole?.at(-1) || "").trim(); if (line.length > 190) line = `${line.slice(0, 188)}\u2026`;
      if (b.text.length > had) stir(this.field, Math.min(.5, (b.text.length - had) / 160), (whole?.length || 0) > (this.heard?.n === b.n ? this.heard.whole : 0));
      this.heard = { n: b.n, len: b.text.length, whole: whole?.length || 0 };
    } else if (usual) line = `Took ${clock(usual / 1000)} last time`;
    else if (how === "write") stir(this.field, .2);
    this.began = how === "wake" ? 0 : this.info(b?.n)?.at || 0;
    if (tool && how === "run" && !line) line = (b.output || "").trimEnd().split("\n").at(-1).slice(0, 160);
    this.say(line);
  }
  /** How long this very command took when it last ran, if that is long enough to matter. */
  usual(room, b) {
    for (let i = room.blocks.length - 1; i >= 0; i--) { const x = room.blocks[i]; if (x && x !== b && x.n < b.n && x.kind === "tool" && x.verb === b.verb && x.detail === b.detail && x.state !== "running") { const ms = this.info(x.n)?.ms || 0; return ms >= 2500 ? ms : 0; } }
    return 0;
  }
  /** Lines change no faster than they can be read. */
  say(line) {
    this.next = line; if (this.saying) return;
    const put = () => { const now = this.next; if (now !== (this.line._to || "")) { swap(this.line, esc(now)); this.saying = setTimeout(() => { this.saying = 0; if (this.live && this.next !== this.line._to) put(); }, 1500); } };
    put();
  }

  /** The place of one block, opened if it was folded away. */
  find(n) {
    if (this.live && !this.mind.hidden && this.room.blocks.at(-1)?.n === n && this.watched.has(n)) return this.mind;
    for (const [k, it] of this.items) {
      const e = it.rows && [...it.rows.values()].find((e) => e.of.some((b) => b.n === n));
      if (e) { this.fold(it, k, true, true); if (e.subs) { this.open(e, true); return e.subs.get(n)?.el || e.el; } return e.el; }
      if (!it.rows && (+k.slice(1) === n || it.pics?.includes(n))) return it.el;
    }
  }
  /** The blocks behind something on the page: `null` when it is only the space between. */
  under(t) { const el = t.closest?.(".step"); if (!el) return t.closest?.(".item") ? [] : null; for (const it of this.items.values()) for (const e of it.rows?.values() || []) { if (e.el === el) return e.of.map((b) => b.n); for (const [n, x] of e.subs || []) if (x.el === el) return [n]; } return []; }
  /** Open the details of a step, as if it had been pressed. */
  reveal(n) {
    const el = this.find(n); if (!el) return null;
    for (const it of this.items.values()) for (const e of it.rows?.values() || []) for (const x of e.subs ? [e, ...e.subs.values()] : [e]) if (x.el === el && !x.shown) this.open(x, true);
    return el;
  }

  user(it, g) {
    const [b, ...pics] = g.blocks;
    it.pics = pics.map((p) => p.n);
    it.el.innerHTML = `<span class="ic">${icon("you")}</span><div class="body">${pics.map((p) => (p.picture ? `<img class="pic" alt="${esc(p.name)}" data-n="${p.n}">` : `<span class="chip">${icon("clip")}${esc(p.name)}</span>`)).join("")}<div class="me">${esc(own(b.text))}</div></div>`;
    this.pictures(it);
    const me = it.el.querySelector(".me");
    if (b.text.length > 900 || b.text.split("\n").length > 14) { me.classList.add("long"); me.insertAdjacentHTML("afterend", `<button class="more" type="button">Show all</button>`); }
  }
  image(it, g) {
    const b = g.blocks[0];
    if (b.video) {
      it.el.innerHTML = `<span class="ic">${icon("play")}</span><div class="body"><video class="pic" controls playsinline preload="metadata" aria-label="${esc(b.name)}" src="/api/image/${this.room.id}?n=${b.n}"></video></div>`;
      return;
    }
    if (!b.picture) {
      it.el.innerHTML = `<span class="ic">${icon("clip")}</span><div class="body"><span class="chip">${icon("clip")}${esc(b.name)}</span></div>`;
      return;
    }
    it.el.innerHTML = `<span class="ic">${icon("clip")}</span><div class="body"><img class="pic" alt="${esc(b.name)}" data-n="${b.n}"></div>`;
    this.pictures(it);
  }
  pictures(it) { for (const i of it.el.querySelectorAll("img[data-n]")) picture(this.room.id, i.dataset.n).then((u) => { i.src = u; i.onload = () => this.moved?.(); }, (e) => { if (e?.offline || e?.asleep) { const c = Object.assign(document.createElement("span"), { className: "chip later", textContent: "Image loads when your computer wakes" }); c.dataset.n = i.dataset.n; c.dataset.name = i.alt; i.replaceWith(c); return; } i.replaceWith(Object.assign(document.createElement("span"), { className: "chip", textContent: "This image is no longer there" })); }); }
  /** The line is back: fetch what could not be fetched. */
  retry() { for (const it of this.items.values()) { const l = it.el.querySelectorAll(".later"); for (const c of l) { const i = Object.assign(new Image(), { className: "pic", alt: c.dataset.name }); i.dataset.n = c.dataset.n; c.replaceWith(i); } if (l.length) this.pictures(it); } }
  says(it, g, { writing, fresh }) {
    const text = (it.text = g.blocks[0].text);
    if (it.stream && !it.stream.gone) { it.stream.add(text); if (!writing) it.stream.end(); return; }
    // Words you were not here for are simply there.
    if (!writing || (fresh && text.length > 400)) { it.el.innerHTML = this.said(`<div class="prose">${markdown(text)}</div>`); if (writing) this.join(it, text); return; }
    this.join(it, "");
    it.stream.add(text);
  }
  said(prose) { return `<span class="ic"><i class="pip"></i></span><div class="body"><div class="answer-label">${icon("check")} Final answer</div>${prose}<div class="after"><button class="copy whole" type="button" aria-label="Copy reply">${icon("copy")}<span>Copy</span></button></div></div>`; }
  join(it, text) {
    it.el.innerHTML = this.said(`<div class="prose writing"></div>`);
    const s = (it.stream = new Stream(it.el.querySelector(".prose"), text));
    s.shown = text.length; if (text) { s.born = [0]; }
    s.moved = this.moved;
    s.done = () => { s.gone = true; it.el.classList.add("told"); this.moved?.(); };
  }
  note(it, g) { it.el.innerHTML = `<span class="ic">${/^merged /.test(g.blocks[0].text) ? icon("branch") : `<i class="pip faint"></i>`}</span><p class="body">${esc(plain(g.blocks[0].text))}</p>`; it.el.classList.toggle("done", /^merged /.test(g.blocks[0].text)); }
  error(it, g) { it.el.innerHTML = `<span class="ic">${icon("alert")}</span><p class="body">${esc(g.blocks[0].text)}</p>`; it.el.setAttribute("role", "alert"); }

  /* A stretch of work. Looking and thinking in a row are one line; every edit and command has its own. */
  trace(it, g, { live, fresh, old }) {
    const key = g.key, runs = [];
    for (const b of g.blocks) {
      if (live && b === g.blocks.at(-1) && (b.kind === "thinks" || b.state === "running")) { this.watched.add(b.n); continue; } // the field below is this step, until it is finished
      const last = runs.at(-1), k = this.info(b.n)?.k, quiet = b.kind === "thinks" || (b.kind === "tool" && (k ? k === "r" : ["file", "lens", "globe"].includes(doing(b).icon)));
      if (quiet && last?.quiet) last.of.push(b); else runs.push({ quiet, of: [b] });
    }
    if (!it.rows) {
      it.el.innerHTML = `<button class="ev sum" type="button" hidden></button><div class="fold"><div></div></div>`;
      it.rows = new Map(); it.fold = it.el.lastChild; it.head = it.el.firstChild; it.box = it.fold.firstChild;
      it.head.onclick = () => this.fold(it, key, it.fold.classList.contains("shut"), true);
    }
    const keep = new Set(runs.map((r) => r.of[0].n));
    for (const [n, e] of it.rows) if (!keep.has(n)) { e.el.remove(); it.rows.delete(n); }
    runs.forEach((r, i) => {
      const n = r.of[0].n, now = live && i === runs.length - 1 && r.of.includes(g.blocks.at(-1)); let e = it.rows.get(n);
      const mark = r.of.map((b) => { const s = this.info(b.n); return `${b.sig}${s ? `.${s.ms}.${s.l}.${s.end}` : ""}`; }).join() + now;
      if (!e) { e = this.row(); it.rows.set(n, e); it.box.append(e.el); if (!fresh) { e.of = r.of; this.draw(e, r.of, now); e.mark = mark; grow(e.el, 300); return; } }
      if (e.mark === mark) return;
      e.mark = mark;
      // A thought joined by what it led to becomes one line with it, and eases into that.
      if (e.bars && r.of.length > 1 && !fresh) { tween(e.el, () => this.draw(e, r.of, now)); if (!still.matches) e.line.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 260, easing: "ease-out" }); } else this.draw(e, r.of, now);
    });
    // Once you have said something new, the work before it folds to one line that keeps its shape.
    const foldable = old && runs.length > 3, tools = g.blocks.filter((b) => b.kind === "tool");
    it.head.hidden = !foldable;
    if (foldable) {
      const st = g.blocks.map((b) => this.info(b.n) || guess(b)).filter(Boolean), bad = st.filter((s) => s.end === 2 && (s.k === "x" || s.k === "e")).length, ms = st.reduce((n, s) => n + s.ms, 0);
      it.head.innerHTML = `<span class="ic">${icon("down", "chev")}</span><span class="shape"><canvas class="tr"></canvas></span><i>${[plural(tools.length || g.blocks.length, "step"), bad ? `${bad} failed` : "", ms >= 1000 ? clock(ms / 1000) : ""].filter(Boolean).join(", ")}</i>`;
      strip(it.head.querySelector("canvas"), st);
      const open = this.hand.get(key) ?? false; if (it.fold.classList.contains("shut") === open) this.fold(it, key, open);
    } else if (it.fold.classList.contains("shut")) this.fold(it, key, true);
  }
  fold(it, key, open, byHand) {
    if (byHand) this.hand.set(key, open);
    it.fold.classList.toggle("shut", !open); it.fold.inert = !open;
    it.head.setAttribute("aria-expanded", open);
    wake();
  }

  row() {
    const el = document.createElement("div"), e = { el, of: [] };
    el.className = "step"; el.innerHTML = `<button class="ev" type="button"></button><div class="under"></div><div class="fold shut" inert><div class="in"></div></div>`;
    [e.line, e.live, e.box] = el.children; e.in = e.box.firstChild;
    e.line.onclick = () => this.open(e, !e.shown, true);
    return e;
  }
  open(e, on, byHand) {
    if (e.line.classList.contains("plain")) return;
    e.shown = on; if (on) this.fill(e);
    e.box.classList.toggle("shut", !on); e.box.inert = !on; e.line.classList.toggle("on", on); e.line.setAttribute("aria-expanded", on);
    if (e.bars) { if (on) this.lay(e); e.el.classList.toggle("open", on); e.line.classList.remove("landing"); if (!on) warm(e.bars, null); unfold(e.bars, on); }
    if (byHand) this.chosen?.(e.of.map((b) => b.n), on, e.of.length === 1 ? e.of[0] : null);
  }

  /** One line of the trace: a mark, what was done, and the fact that came of it. */
  draw(e, of, now) {
    e.of = of;
    const line = (mark, verb, what, fact, cls = "") => {
      const html = `<span class="ic">${mark}</span><span class="what"><em>${verb}</em>${what ? ` <code>${what}</code>` : ""}</span><i>${fact}</i>`;
      if (e.html !== html) { e.html = html; e.line.innerHTML = html; }
      e.line.className = `ev ${cls} ${e.shown ? "on" : ""}`;
    };
    e.live.replaceChildren();
    if (e.bars && (now || of.length > 1 || of[0].kind !== "thinks")) { e.bars.remove(); e.bars = e.html = e.filled = null; e.el.classList.remove("thought-step", "open"); e.in.replaceChildren(); }
    if (of.length > 1) {
      const tools = of.filter((b) => b.kind === "tool"), cur = of.at(-1), ms = of.reduce((n, b) => n + (this.info(b.n)?.ms || 0), 0);
      if (now && (cur.kind === "thinks" || cur.state === "running")) {
        const d = cur.kind === "thinks" ? { now: "Thinking", lamp: "think", what: "" } : doing(cur);
        line(lamp(d.lamp), d.now, d.what ? path(d.what) : "", tools.length > 1 ? `${tools.length} so far` : "", "live");
      } else {
        const kinds = {}; for (const b of tools) { let d = doing(b); if (d.icon === "spark") d = { was: "Read", many: "files", icon: "file" }; (kinds[d.was] ||= [0, d.many, d.icon])[0]++; }
        const names = Object.entries(kinds), only = tools.length === 1 && doing(tools[0]);
        const text = only ? only.was : names.map(([w, [n, many]], i) => `${i ? w.toLowerCase() : w} ${n === 1 ? `1 ${many.replace(/s$/, "")}` : `${n} ${many}`}`).join(", ") || "Thought it through";
        line(icon(names[0]?.[1][2] || "spark"), text, only?.what ? path(only.what) : "", ms >= 1000 ? clock(ms / 1000) : "");
      }
      e.subs ||= new Map();
      if (e.shown) this.fill(e);
      return;
    }
    const b = of[0], s = this.info(b.n), took = s?.ms >= 1000 ? clock(s.ms / 1000) : "";
    e.subs = null;
    if (b.kind === "note") { line(`<i class="pip faint"></i>`, esc(plain(b.text)), "", "", "plain aside"); return; }
    if (b.kind === "thinks") {
      if (now) line(lamp("think"), "Thinking", "", took, "live"); else this.thought(e, b, took);
      if (e.shown) this.fill(e);
      return;
    }
    const d = doing(b), run = b.state === "running", out = (b.output || "").replace(/\s+$/, ""), t = s?.tests, end = s ? s.end : { running: 0, ok: 1, failed: 2 }[b.state], p = patched(b);
    let fact = took, cls = "";
    if (run) { fact = s?.at ? `<span data-at="${s.at}"></span>` : ""; cls = "live"; }
    else if (end === 2 && ["prompt", "pencil"].includes(d.icon)) { cls = "bad"; fact = t?.[2] ? `${count(t[2])} of ${count(t[1])} failed` : "failed"; }
    else if (end === 2) fact = d.icon === "lens" ? "nothing found" : "didn't work";
    else if (s?.check && end === 1) { cls = "ok"; fact = t ? `${count(t[1])} passed` : "passed"; }
    else if (end === 3) fact = s.ms || !s.at ? "no clear result" : "stopped";
    else if (p) fact = `<span class="plus">+${p.add}</span> <span class="minus">\u2212${p.del}</span>`;
    else if (s?.l) fact = plural(s.l, "line");
    line(run ? lamp(d.lamp) : icon(cls === "bad" ? "x" : cls === "ok" ? "check" : d.icon), run ? d.now : d.was, d.what ? path(d.what) : "", fact, cls + (out || run || b.detail?.includes("\n") || b.detail?.length > 60 ? "" : " plain"));
    // A check is worth watching: each test is a dot. Without counts, its last lines say how it goes.
    if (run && s?.check && t) this.tests(e, t, true);
    else if (run && out) e.live.innerHTML = `<pre class="out">${esc(out.split("\n").slice(-4).join("\n"))}</pre>`;
    else if (!run && this.watched.has(b.n) && t) this.tests(e, t);
    if (run) this.watched.add(b.n); else if (this.watched.has(b.n) && !e.landed) { e.landed = true; e.line.classList.add("landed"); }
    if (e.shown) this.fill(e);
  }
  /** A finished thought: a small chart of it, that opens into its steps. */
  thought(e, b, took) {
    const label = took ? `Thought for ${took}` : "Thought";
    if (!e.bars) {
      e.html = null; e.el.classList.add("thought-step"); e.el.classList.toggle("open", !!e.shown);
      e.line.className = `ev think-pill ${e.shown ? "on" : ""}`; e.line.setAttribute("aria-expanded", !!e.shown);
      e.line.innerHTML = `<span class="tp-label"><span></span><svg class="i tp-chev" aria-hidden="true"><use href="#down"/></svg></span>`;
      e.bars = Object.assign(document.createElement("canvas"), { className: "th" }); e.bars.setAttribute("aria-hidden", "true"); e.el.prepend(e.bars);
      const landed = this.watched.has(b.n) && !this.settled.has(b.n) && !e.shown; this.settled.add(b.n);
      thought(e.bars, profile(b.text), landed && this.field); e.shape = b.sig;
      if (landed && !still.matches) { e.line.classList.add("landing"); e.line.firstChild.onanimationend = () => e.line.classList.remove("landing"); }
      if (e.shown) unfold(e.bars, true);
      new ResizeObserver(() => { if (e.bars?.isConnected && e.shown) this.lay(e); }).observe(e.in);
    } else if (e.shape !== b.sig) { e.shape = b.sig; thought(e.bars, profile(b.text)); }
    const words = e.line.querySelector(".tp-label > span"); if (words.textContent !== label) words.textContent = label;
  }
  /** Set the bars down the side of the steps they belong to. */
  lay(e) {
    const panel = e.in.querySelector(".thought-panel"); if (!panel || !panel.offsetHeight) return;
    const top = panel.offsetTop, high = panel.offsetHeight, n = Math.max(6, Math.round((high - 12) / 7)), steps = [...panel.children], key = `${top}|${high}|${steps.length}`;
    if (e.laid === key) return; e.laid = key;
    const ends = steps.map((s) => s.offsetTop + s.offsetHeight);
// Every bar has a place to go: in a short thought several share one, in a long one they split.
    const m = Math.max(n, CHART);
    lie(e.bars, Array.from({ length: m }, (_, i) => { const y = 6 + (Math.floor(i * n / m) + .5) * (high - 12) / n; return { b: Math.floor(i * CHART / m), y: top + y, seg: Math.max(0, ends.findIndex((v) => y <= v)) }; }), top + high);
  }
  tests(e, [done, total, failed], now) {
    if (!e.dots) { e.dots = document.createElement("div"); e.dots.className = "tests"; e.dots.innerHTML = `<canvas class="fd" role="img"></canvas><small></small>`; }
    e.live.append(e.dots);
    const c = e.dots.firstChild, k = share(total);
    c.setAttribute("aria-label", `${done} of ${total} tests, ${failed} failed`);
    e.dots.lastChild.textContent = `${now ? `${count(done)} of ${count(total)}` : failed ? `${count(failed)} of ${count(total)} failed` : `All ${count(total)} passed`}${k > 1 ? `, each dot is ${k} tests` : ""}`;
    field(c, { done, total, failed, over: !now });
  }

  /** What opens under a line. */
  fill(e) {
    if (e.subs) {
      for (const b of e.of) { let x = e.subs.get(b.n); if (!x) { x = this.row(); e.subs.set(b.n, x); e.in.append(x.el); } const m = b.sig + (this.info(b.n)?.ms || 0); if (x.mark !== m) { x.mark = m; this.draw(x, [b], false); } }
      return;
    }
    const b = e.of[0]; if (e.filled === b.sig) return; e.filled = b.sig;
    if (b.kind === "thinks") { e.in.innerHTML = renderThoughtPanel(b.text); e.laid = null; wireThoughtHover(e.in, e.bars); if (e.shown) this.lay(e); return; }
    const out = (b.output || "").replace(/\s+$/, ""), tail = out.split("\n").slice(-60).join("\n");
    e.in.innerHTML = `${b.detail && (b.detail.includes("\n") || b.detail.length > 60) ? `<pre class="out cmd" tabindex="0">${esc(b.detail)}</pre>` : ""}${tail ? `<pre class="out" tabindex="0">${/^@@ /m.test(tail) ? patch(tail) : esc(tail)}</pre>` : b.state === "running" ? "" : `<p class="out none">No output</p>`}`;
  }

  time() {
    if (this.pausing && performance.now() - this.room.grew > 1600) return this.show(this.room, false);
    if (!this.live) return;
    const s = this.room.started == null ? 0 : (performance.now() - this.room.started) / 1000;
    const on = this.began ? (Date.now() + this.room.skew - this.began) / 1000 : s; this.tock.textContent = on >= 1 ? clock(on) : "";
    for (const t of this.el.querySelectorAll("[data-at]")) { const s = (Date.now() + this.room.skew - t.dataset.at) / 1000; t.textContent = s >= 1 ? clock(s) : ""; }
  }
}
const patch = (s) => s.split("\n").map((l) => `<span class="${l[0] === "+" ? "a" : l[0] === "-" ? "d" : l.startsWith("@@") ? "at" : ""}">${esc(l) || " "}</span>`).join("\n");

/* ---- a thought, in steps --------------------------------------------------- */
/** A thought as steps. Everything it says is there, once: a stop inside 14.1% or app.js ends nothing. */
function splitThoughts(raw) {
  const clean = (raw || "").trim(), even = (t) => t.replace(/\s+/g, " ").trim(), headed = (t) => { const nl = t.indexOf("\n"); return nl > 0 && nl <= 72 ? nl : 0; };
  if (!clean) return [{ title: "Thought", detail: "" }];
  let parts = clean.split(/\n{2,}/).map((s) => s.trim()).filter(Boolean);
  if (parts.length === 1 && !headed(clean)) {
    const sents = even(clean).match(/\S.*?[.!?]+(?=\s|$)|\S.*$/g), by = Math.ceil(sents.length / 4);
    if (sents.length >= 3) parts = Array.from({ length: Math.ceil(sents.length / by) }, (_, i) => sents.slice(i * by, (i + 1) * by).join(" "));
  }
  return parts.map((p) => {
    const flat = p.replace(/^#{1,6}\s+/, "").replace(/\*\*([^*]+)\*\*/g, "$1").trim(), nl = headed(flat);
    if (nl) return { title: flat.slice(0, nl).trim(), detail: even(flat.slice(nl)) };
    const m = even(flat).match(/^(.{3,67}?[.!?:])\s+(.+)$/);
    if (m) return { title: m[1].replace(/[.:]$/, ""), detail: m[2] };
    return flat.length > 72 ? { title: "", detail: even(flat) } : { title: even(flat), detail: "" };
  });
}
/** The shape of a thought: how long its words run, from beginning to end, evened out. */
function profile(text) {
  const words = (text || "").split(/\s+/).filter(Boolean).map((w) => Math.min(12, w.length)), at = (i) => words[Math.max(0, Math.min(words.length - 1, i))] || 1;
  const raw = Array.from({ length: CHART }, (_, i) => at(Math.floor((i + .5) / CHART * words.length)));
  const even = raw.map((_, i) => [1, 2, 3, 2, 1].reduce((n, k, j) => n + k * raw[Math.max(0, Math.min(CHART - 1, i + j - 2))], 0) / 9), low = Math.min(...even), span = Math.max(...even) - low;
  return even.map((v, i) => { const edge = Math.min(1, .55 + Math.min(i, CHART - 1 - i) * .12); return Math.max(2, Math.round((3 + 7 * (span > .4 ? (v - low) / span : .5 + .4 * Math.sin(i * .5))) * edge)); });
}
function renderThoughtPanel(text) {
  return `<div class="thought-panel">${splitThoughts(text).map((s, i) => `<div class="tp-row" data-seg="${i}" style="--i:${Math.min(i, 9)}">${s.title ? `<b>${esc(s.title)}</b>` : ""}${s.detail ? `<p>${esc(s.detail)}</p>` : ""}</div>`).join("")}</div>`;
}
function wireThoughtHover(el, bars) {
  const panel = el.querySelector(".thought-panel"); let was = null;
  const set = (row) => { if (row === was) return; was?.classList.remove("hot"); row?.classList.add("hot"); was = row; warm(bars, row ? +row.dataset.seg : null); };
  panel.onpointerover = (ev) => set(ev.target.closest(".tp-row"));
  panel.onpointerleave = () => set(null);
}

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
