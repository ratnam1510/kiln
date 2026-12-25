// Everything that happened, as dots: one matrix language for the list, the trace, the tests and the live marks.
// Width is time, height is size, colour is the result. A failure is hollow, so it never rests on red alone.

export const still = matchMedia("(prefers-reduced-motion: reduce)");
const root = document.documentElement, $$ = (q, e = document) => e.querySelectorAll(q);
let C = {};
const ink = () => { const s = getComputedStyle(root); for (const k of ["t1", "t2", "t3", "hotd", "ok", "bad", "key", "look", "edit"]) C[k] = s.getPropertyValue(`--${k}`).trim(); };
const T0 = performance.now(), clock = () => (performance.now() - T0) / 1000;

/* ---- live marks ------------------------------------------------------------ */
/** A 5 by 5 lamp whose pattern says what is going on, so it still reads without colour or motion. */
const edge = (x, y) => (x === 0 || y === 0 || x === 4 || y === 4), corner = (x, y) => (x === 0 || x === 4) && (y === 0 || y === 4);
const RING = [[1, 0], [2, 0], [3, 0], [4, 1], [4, 2], [4, 3], [3, 4], [2, 4], [1, 4], [0, 3], [0, 2], [0, 1]];
const PAT = {
  think: (x, y, t) => .07 + .93 * Math.max(0, 1 - Math.abs(Math.hypot(x - 2, y - 2) - ((t * 1.5) % 3.6)) * 1.1),
  read: (x, y, t) => Math.max(.08, 1 - Math.abs(y - ((t * 4.4) % 6.4)) * .8),
  edit: (x, y, t) => { const n = (t * 9) % 30, i = y * 5 + x; return i <= n ? (n - i < 1.4 ? 1 : .52) : .07; },
  run: (x, y, t) => { const q = (Math.floor(t * 6) % 6) - 1, d = x + Math.abs(y - 2); return d === q + 1 ? 1 : d === q ? .5 : .06; },
  stuck: (x, y, t) => { if (!edge(x, y) || corner(x, y)) return .06; const i = RING.findIndex((p) => p[0] === x && p[1] === y), q = Math.floor(t * 7) % 12, d = Math.min((i - q + 12) % 12, (q - i + 12) % 12); return d === 0 ? .06 : d === 1 ? .5 : 1; },
  ask: (x, y) => (x === 2 && y !== 3 ? 1 : .06),
  ok: (x, y) => ([[0, 2], [1, 3], [2, 2], [3, 1], [4, 0]].some((p) => p[0] === x && p[1] === y) ? 1 : .06),
  bad: (x, y) => (x === y || x + y === 4 ? 1 : .06),
  claim: (x, y) => (edge(x, y) && !corner(x, y) ? .62 : .06),
  idle: () => .26,
};
const HUE = { think: "t1", read: "t1", edit: "t1", run: "t1", ask: "hotd", stuck: "hotd", ok: "ok", bad: "bad", claim: "t1", idle: "t3" };
const MOVES = new Set(["think", "read", "edit", "run", "stuck"]);
export const lamp = (k, s = 15) => `<canvas data-g="${k}" data-s="${s}" style="width:${s}px;height:${s}px" aria-hidden="true"></canvas>`;
/** Change what a lamp says; it crosses from one pattern to the other. */
export function light(c, k) { if (c && c.dataset.g !== k) { c.dataset.g = k; wake(); } }

function paper(c, w, h) {
  const q = Math.min(devicePixelRatio || 1, 3), W = Math.round(w * q), H = Math.round(h * q);
  if (c.width !== W || c.height !== H) { c.width = W; c.height = H; }
  const g = c.getContext("2d"); g.setTransform(q, 0, 0, q, 0, 0); g.clearRect(0, 0, w, h);
  return g;
}
function dot(g, x, y, r, col, a) { g.globalAlpha = a; g.fillStyle = col; g.beginPath(); g.roundRect(x - r, y - r, r * 2, r * 2, r * .62); g.fill(); }

function drawLamp(c, t) {
  const s = +c.dataset.s || 15, k = c.dataset.g, f = PAT[k] || PAT.idle;
  if (c._k !== k) { c._from = c._k; c._k = k; c._at = t; }
  const m = c._from && !still.matches ? Math.min(1, (t - c._at) / .45) : 1;
  const moving = m < 1 || (MOVES.has(k) && !still.matches && !root.classList.contains("away"));
  if (!moving && c._drew === rev) return false;
  const g = paper(c, s, s), p = s / 5, old = m < 1 && PAT[c._from], at = moving ? t : .9;
  for (let y = 0; y < 5; y++) for (let x = 0; x < 5; x++) dot(g, (x + .5) * p, (y + .5) * p, p * .37, C[HUE[old && m < .5 ? c._from : k] || "t3"], old ? old(x, y, at) * (1 - m) + f(x, y, at) * m : f(x, y, at));
  if (m === 1) c._from = null;
  c._drew = moving ? -1 : rev;
  return moving;
}

/* ---- a run ------------------------------------------------------------------ */
// A step: { n, k, s seconds, l lines, end 0 live 1 ok 2 failed 3 unsure, check }
const LOW = { r: 2, t: 1, o: 3, u: 3, x: 5, a: 5 }, PART = { r: 0, t: 0, o: 0, e: 1, x: 2, a: 3, u: 4 };
const wide = (s) => Math.max(1, Math.round(Math.log2((s || 0) + 1) * .9));
const tall = (l) => (l ? Math.min(5, Math.max(1, Math.round(Math.log2(l + 1) * .86))) : 2);
const failed = (s) => s.end === 2 && (s.k === "x" || s.k === "e");
function hue(s) {
  if (s.k === "a") return "hotd";
  if (s.k === "u") return "key";
  if (failed(s)) return "bad";
  if (s.k === "x") return s.end === 0 ? "t1" : s.end === 1 && s.check ? "ok" : "t2";
  return s.k === "e" ? "edit" : "look";
}
/** Looking and thinking in a row become one stretch, then edits in a row too, when a run is too long to show step by step. */
function gather(st, level) {
  if (!level) return st.map((s, i) => ({ ...s, i }));
  const out = [];
  st.forEach((s, i) => {
    const last = out.at(-1), low = (k) => k === "r" || k === "t" || k === "o";
    const same = last && s.end !== 0 && last.end !== 0 && !failed(s) && !failed(last) && (level > 1 && low(s.k) ? low(last.k) : s.k === last.k && (low(s.k) || (level > 2 && s.k === "e")));
    if (!same) return out.push({ ...s, i });
    last.s += s.s; last.l += s.l; last.to = i; if (s.k === "r") last.k = "r";
  });
  return out;
}
/** An empty column parts looking, changing, running and asking. */
function columns(st, k = 1) {
  const out = [];
  st.forEach((s, j) => {
    const bad = failed(s), w = Math.max(bad ? 3 : s.k === "x" || s.k === "a" ? 2 : 1, Math.round((s.k === "t" ? Math.min(3, wide(s.s)) : wide(s.s)) * k));
    const h = bad ? Math.max(3, s.k === "x" ? 5 : tall(s.l)) : s.k === "e" ? tall(s.l) : LOW[s.k] || 2, c = hue(s);
    for (let x = 0; x < w; x++) out.push({ h, c, i: s.i, to: s.to ?? s.i, live: s.end === 0, hole: bad && x > 0 && x < w - 1 });
    if (j < st.length - 1 && PART[st[j + 1].k] !== PART[s.k]) out.push({ h: 0, i: s.i, to: s.to ?? s.i });
  });
  return out;
}
/** Fit a run to a width: stretched a little when short, gathered and drawn finer when long, and only then cut. */
function lay(c, w, h) {
  const st = c._st, live = st.at(-1)?.end === 0 ? Math.round(wide(st.at(-1).s) * 4) : 0, key = `${c._ver}|${w}|${h}|${live}|${st.length}`;
  if (c._lay?.key === key) return c._lay;
  const fit = "fit" in c.dataset;
  let p = h / 5, N = Math.floor(w / p), K = columns(st.map((s, i) => ({ ...s, i })));
  for (let level = 1; K.length > N && level < 4; level++) K = columns(gather(st, level));
  if (K.length > N && fit) { p = Math.max(5.4, w / K.length); N = Math.floor(w / p); }
  if (fit && K.length < N) { let k = Math.min(5, N / K.length * 1.15); const at = st.map((s, i) => ({ ...s, i })); let L = columns(at, k); while (L.length > N && k > 1) { k -= .05; L = columns(at, k); } if (L.length <= N) K = L; }
  return (c._lay = { key, p, N, K, over: Math.max(0, K.length - N) });
}
function drawStrip(c, t) {
  const st = c._st, w = c.clientWidth, h = c.clientHeight;
  if (!st?.length || !w) { if (c._drew !== rev) { paper(c, w || 1, h || 1); c._drew = rev; c._map = null; } return false; }
  const last = st.at(-1), live = last.end === 0 && last.k !== "a" && !root.classList.contains("away");
  if (live && last.at) last.s = Math.max(0, (Date.now() + skew - last.at) / 1000);
  const L = lay(c, w, h), { p, N } = L, off = Math.min(L.over, Math.max(0, Math.round(c._back || 0))), K = L.K.slice(L.over - off, L.over - off + N);
  const born = c._wave != null && t - c._wave < 1.6 && !still.matches, moving = born || (live && !still.matches);
  const mark = `${rev}|${L.key}|${off}|${c._sel}`;
  if (!moving && c._drew === mark) return false;
  const g = paper(c, w, h), base = (h - 5 * p) / 2, sel = c._sel;
  for (let i = 0; i < N; i++) {
    const q = K[i]; if (!q) break;
    const age = born ? t - c._wave - i * .9 / Math.max(24, K.length) : 9, edgeOf = L.over - off > 0 && i < 4 ? (i + 1) / 5 : 1;
    for (let y = 0; y < 5; y++) {
      const x = (i + .5) * p, Y = base + (y + .5) * p;
      if (5 - y > q.h || (q.hole && 5 - y < q.h && y < 4)) { dot(g, x, Y, p * .27, C.t1, .05 * edgeOf); continue; }
      const u = 1 - (1 - Math.min(1, Math.max(0, (age - (4 - y) * .022) / .24))) ** 3;
      let a = u;
      if (q.live && !still.matches) a *= .30 + .70 * Math.max(0, Math.sin(t * 5.2 - i * .55 - (4 - y) * .35));
      if (sel != null && !(sel >= q.i && sel <= q.to)) a *= .28;
      dot(g, x, Y + (1 - u) * p * 1.1, p * .385, q.live && a > .8 ? C.t1 : C[q.c], Math.max(.05, a * edgeOf));
    }
  }
  c._map = { p, K, from: L.over - off, over: L.over, end: K.length * p }; c._drew = moving ? "" : mark;
  c.onlaid?.();
  return moving;
}
/** Give a strip its steps. `wave` plays them in, for a run you have just opened. */
export function strip(c, steps, wave) {
  if (!c) return;
  if (c._st !== steps) { c._st = steps; c._ver = (c._ver || 0) + 1; }
  if (wave) { c._wave = clock(); c._back = 0; }
  wake();
}
/** The step under a point of a strip. */
export function under(c, x) { const m = c._map, q = m?.K[Math.floor(x / m.p)]; return q && c._st[q.i] ? q : null; }
export function pickOut(c, i) { if (c && c._sel !== i) { c._sel = i; wake(); } }
export function pan(c, by) { const m = c._map; if (!m?.over) return false; const was = c._back || 0; c._back = Math.min(m.over, Math.max(0, was + by)); if (c._back !== was) wake(); return c._back !== was; }

/* ---- tests ------------------------------------------------------------------ */
/** One dot for each test; past a thousand and some, each dot stands for a few. */
export const share = (n) => Math.max(1, Math.ceil(n / 1080));
function drawField(c, t) {
  const f = c._f, w = c.clientWidth; if (!f || !w) return false;
  const per = share(f.total), n = Math.ceil(f.total / per), cols = Math.max(24, Math.min(60, Math.floor(w / 10))), p = w / cols, h = Math.ceil(n / cols) * p;
  if (c._n !== n) { let k = 9; const key = [...Array(n).keys()].map((i) => i + ((k = (k * 16807) % 2147483647) / 2147483647) * Math.min(70, n * .4)), r = []; key.map((v, i) => [v, i]).sort((a, b) => a[0] - b[0]).forEach(([, i], j) => { r[i] = j; }); c._ord = r; c._n = n; c._shown = f.now ? f.done / per : 0; c._last = t; }
  if (c.style.height !== `${h}px`) c.style.height = `${h}px`;
  const want = f.done / per, dt = Math.min(.1, t - (c._last ?? t)); c._last = t;
  c._shown = still.matches ? want : want < c._shown ? want : Math.min(want, c._shown + dt * Math.max(24, (want - c._shown) * 3.4, n * .28));
  const moving = c._shown < want, bad = Math.ceil(f.failed / per), over = f.over && !moving;
  if (over && !c._over) c._over = t;
  const dim = over ? Math.max(.62, 1 - .38 * Math.min(1, (t - c._over - .4) / .5)) : 1, settling = over && dim > .62 && !still.matches, mark = `${rev}|${w}|${c._shown}|${bad}|${dim}`;
  if (!moving && !settling && c._drew === mark) return false;
  const g = paper(c, w, h);
  for (let i = 0; i < n; i++) {
    const j = c._ord[i], x = (i % cols + .5) * p, y = (Math.floor(i / cols) + .5) * p, d = c._shown - j;
    // Which one failed is not known here, only how many: they take the last places.
    if (d > 0 && j >= want - bad) dot(g, x, y, p * .42, C.bad, 1);
    else if (d > 0) dot(g, x, y, p * .34, moving && d < 14 ? C.t1 : C.ok, moving && d < 14 ? 1 : dim);
    else dot(g, x, y, p * .30, C.t1, .10);
  }
  c._drew = mark; g.globalAlpha = 1;
  return moving || settling;
}
export function field(c, f) { c._f = f; wake(); }

/* ---- drawing, only while something moves ------------------------------------ */
let raf = 0, rev = 0, skew = 0;
export const skewBy = (ms) => { skew = ms; };
function frame() {
  raf = 0;
  const t = clock(); let on = false;
  for (const c of $$("canvas[data-g]")) if (c.offsetParent) on = drawLamp(c, t) || on;
  for (const c of $$("canvas.tr")) if (c.offsetParent) on = drawStrip(c, t) || on;
  for (const c of $$("canvas.fd")) if (c.offsetParent) on = drawField(c, t) || on;
  if (on) raf = requestAnimationFrame(frame);
}
export function wake() { if (!raf) raf = requestAnimationFrame(frame); }
/** Colours or sizes changed: everything is drawn again. */
export function redraw() { rev++; ink(); wake(); }
ink();
addEventListener("resize", redraw);
document.fonts.ready.then(redraw);
document.addEventListener("visibilitychange", () => { if (!document.hidden) wake(); });

/* ---- small motions ----------------------------------------------------------- */
const EASE = "cubic-bezier(.22,1,.36,1)";
/** Grow an element from nothing, without shoving what is around it. */
export function grow(e, ms = 420) {
  const h = e.offsetHeight; if (still.matches || !h) return;
  e.style.overflow = "clip";
  e.animate([{ height: "0px", opacity: 0, filter: "blur(5px)" }, { height: `${h}px`, opacity: 1, filter: "none" }], { duration: ms, easing: EASE }).onfinish = () => { e.style.overflow = ""; };
}
/** Swap words in place: the old ones blur out, the new ones settle. */
export async function swap(e, html) {
  if (e._to === html) return; e._to = html;
  if (!still.matches && e.offsetParent && e.innerHTML) await e.animate([{ opacity: 1, filter: "none" }, { opacity: 0, filter: "blur(4px)" }], { duration: 110, fill: "forwards" }).finished.catch(() => {});
  if (e._to !== html) return;
  for (const a of e.getAnimations()) a.cancel();
  e.innerHTML = html; wake();
  if (!still.matches) e.animate([{ opacity: 0, filter: "blur(4px)" }, { opacity: 1, filter: "none" }], { duration: 200 });
}
/** Remember where things are, change them, and let each glide to its new place. */
export function glide(els, key, change) {
  const was = new Map([...els()].filter((e) => e.offsetParent).map((e) => [key(e), e.getBoundingClientRect().top]));
  change();
  if (still.matches) return;
  for (const e of els()) { const y = was.get(key(e)); if (y == null || !e.offsetParent) continue; const d = y - e.getBoundingClientRect().top; if (Math.abs(d) > 1) e.animate([{ transform: `translateY(${d}px)` }, { transform: "none" }], { duration: 520, easing: EASE }); }
}
