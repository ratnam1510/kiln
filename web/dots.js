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
  for (let y = 0; y < 5; y++) for (let x = 0; x < 5; x++) dot(g, (x + .5) * p, (y + .5) * p, p * (.37 + (m < 1 && k === "ok" ? .16 * Math.sin(Math.PI * Math.max(0, Math.min(1, m * 1.9 - Math.hypot(x - 2, y - 2) * .3))) : 0)), C[HUE[old && m < .5 ? c._from : k] || "t3"], old ? old(x, y, at) * (1 - m) + f(x, y, at) * m : f(x, y, at));
  if (m === 1) c._from = null;
  c._drew = moving ? -1 : rev;
  return moving;
}

/* ---- a mind at work ---------------------------------------------------------- */
const ROWS = 7, frac = (v) => v - Math.floor(v), noise = (a, b) => frac(Math.sin(a * 127.1 + b * 311.7) * 43758.5453), bump = (d, w) => Math.exp(-(d * d) / (w * w));
/** Thinking does not repeat itself: it wanders between these, one dissolving into the next. */
const MUSE = [
  (x, y, t) => .5 + .5 * Math.sin(x * .34 - t * 1.5 + Math.sin(y * .8 + t * .7) * 1.5) * Math.cos(y * .62 + x * .11 + t * .6),            // drift
  (x, y, t) => { const a = 3 + 2.6 * Math.sin(x * .27 - t * 1.7), b = 3 + 2.6 * Math.sin(x * .27 - t * 1.7 + Math.PI); return Math.max(bump(y - a, .8), .62 * bump(y - b, .8), Math.floor(x + t * 2) % 5 === 0 && (y - a) * (y - b) < 0 ? .3 : 0); }, // two strands
  (x, y, t, n) => { let v = 0; for (let k = 0; k < 3; k++) { const cx = n * (.5 + .42 * Math.sin(t * (.23 + k * .07) + k * 2.1)), cy = 3 + 2.4 * Math.sin(t * .5 + k * 1.7), d = Math.hypot(x - cx, (y - cy) * 1.25); v += .55 + .45 * Math.cos(d * .9 - t * 3) > .82 ? bump(d, 9) : .12 * bump(d, 9); } return Math.min(1, v); }, // rings that meet
  (x, y, t) => { const r = 3 + 3.2 * Math.sin(x * .16 + t * .5) * Math.sin(x * .045 - t * .23); return y > 6 - Math.abs(r) && y < Math.abs(r) + .5 ? .35 + .65 * noise(x, y + Math.floor(t * 2.2)) : bump(y - 3, .7) * .5; }, // breath
];
const MOOD = {
  think(x, y, t, n) { const span = 8, k = Math.floor(t / span), f = Math.max(0, (t / span - k - .78) / .22), a = MUSE[k % 4](x, y, t, n); return f ? a * (1 - f) + MUSE[(k + 1) % 4](x, y, t, n) * f : a; },
  // Lines of a page, and the eye going over them.
  read(x, y, t, n) { const word = y % 2 === 0 && noise(Math.floor(x / 3.2) + Math.floor(t / 3.4) * 57, y) > .3 && noise(x, y) > .1, at = frac(t / 1.7 + (y >> 1) * .07) * (n + 16) - 8; return word ? .2 + .8 * bump(x - at, 5) : .3 * bump(x - at, 1.6); },
  // Lines being written, each with its own indent and length.
  edit(x, y, t, n) { const L = 1.1, all = t / L, page = Math.floor(all / ROWS), row = all - page * ROWS, i = Math.floor(noise(y, page) * 4) * 2, len = n * (.3 + .55 * noise(y + 9, page)); if (y > row || x < i || x > i + len) return 0; const done = y < Math.floor(row) ? 1 : frac(row), head = i + len * Math.min(1, done * 1.15); return x > head ? 0 : x > head - 1.5 ? 1 : frac(noise(Math.floor(x / 4), y + page)) > .16 ? .42 : 0; },
  run(x, y, t) { const d = x + Math.abs(y - 3) * 1.1 - t * 15, q = ((d % 11) + 11) % 11; return q > 8.4 ? 1 : q > 6.6 ? .42 : q > 5 ? .16 : 0; },
  write(x, y, t) { const h = .6 + 2.7 * Math.abs(Math.sin(x * .33 + t * 2.3) * Math.sin(x * .12 - t * 1.3)); return Math.abs(y - 3) <= h ? .3 + .5 * (1 - Math.abs(y - 3) / 3.6) : 0; },
  wake(x, y, t) { const s = noise(x, 3), up = frac(t * (.22 + s * .3) + s * 7) * 9 - 1; return s > .62 ? bump(6 - y - up, 1) * (1 - up / 9) : 0; },
};
function drawMind(c, t) {
  const m = c._m, w = c.clientWidth; if (!m || !w) return false;
  if (still.matches && c._drew === `${rev}${m.mood}${w}`) return false;
  const p = 8, h = ROWS * p, n = Math.floor(w / p), g = paper(c, w, h), dt = Math.min(.1, t - (m.last ?? t)); m.last = t;
  m.heat = Math.max(0, m.heat - dt * (.25 + m.heat * .5)); m.clock += dt * (.75 + .85 * Math.min(1, m.heat)); m.waves = m.waves.filter((b) => t - b < 3.2);
  const f = MOOD[m.mood] || MOOD.think, k = m.was ? Math.min(1, (t - m.since) / .6) : 1, old = k < 1 && MOOD[m.was], rise = Math.min(1, (t - m.born) / .7);
  // Leaving, every dot is drawn into the step it became.
  const go = m.gone ? Math.min(1, (t - m.gone) / .42) : 0, pull = go * go * (3 - 2 * go);
  const share = m.mood === "run" && m.usual ? Math.min(1, (Date.now() + skew - m.at) / m.usual) : 0;
  const at = still.matches ? 2.2 : m.clock;
  for (let x = 0; x < n; x++) {
    const side = Math.min(1, (x + 1.4) / 4, (n - x + .6) / 9), here = Math.max(0, Math.min(1, rise * 1.8 - x / n * .8)); if (!here) continue;
    let wave = 0; for (const b of m.waves) wave = Math.max(wave, bump(x - (t - b) * 34, 3) * (1 - (t - b) / 3.2));
    for (let y = 0; y < ROWS; y++) {
      let v = f(x, y, at, n); if (old) v = old(x, y, at, n) * (1 - k) + v * k;
      if (share) v = x / n < share ? .5 + .5 * v : .07 + v * .1; // how far along, by how long it took last time
      v = Math.max(0, Math.min(1, v * (.62 + .38 * Math.min(1, m.heat)) + wave * .8));
      const X = (x + .5) * p * (1 - pull) , Y = (y + .5) * p * (1 - pull) + h * .5 * pull;
      dot(g, X, Y, p * (.17 + .2 * v), v > .93 && m.mood === "think" ? C.key : C.t1, (.05 + .9 * v * v) * side * here * (1 - pull * .9));
    }
  }
  g.globalAlpha = 1; c._drew = still.matches ? `${rev}${m.mood}${w}` : "";
  if (go === 1) { c._m = null; c.dispatchEvent(new Event("gone")); return false; }
  return !still.matches;
}
/** Say what it is doing. `usual`: how long, in ms, this very command took last time; `at`: when it began. */
export function mood(c, k, usual = 0, at = 0) {
  const t = clock();
  if (!c._m || c._m.gone) c._m = { mood: k, since: t, born: t, clock: Math.random() * 24, heat: .4, waves: [] };
  const m = c._m; if (m.mood !== k) { m.was = m.mood; m.mood = k; m.since = t; }
  m.usual = usual; m.at = at; wake();
}
/** New thoughts arrived: the field quickens, and a finished sentence sends a ripple through it. */
export function stir(c, much, ripple) { const m = c._m; if (!m) return; m.heat = Math.min(1.6, m.heat + much); if (ripple && m.waves.length < 4) m.waves.push(clock()); wake(); }
export function settle(c) { if (!c._m || c._m.gone) return false; if (still.matches || !c.clientWidth) { c._m = null; return false; } c._m.gone = clock(); wake(); return true; }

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
  if (fit && K.length < N) { let k = Math.min(5, N / K.length * 1.6); const at = st.map((s, i) => ({ ...s, i })); let L = columns(at, k); while (L.length > N && k > 1) { k -= .05; L = columns(at, k); } if (L.length <= N) K = L; }
  return (c._lay = { key, p, N, K, over: Math.max(0, K.length - N) });
}
function drawStrip(c, t) {
  const st = c._st, w = c.clientWidth, h = c.clientHeight;
  if (!st?.length || !w) { if (c._drew !== rev) { paper(c, w || 1, h || 1); c._drew = rev; c._map = null; } return false; }
  const last = st.at(-1), live = last.end === 0 && last.k !== "a" && !root.classList.contains("away");
  if (live && last.at) last.s = Math.max(0, (Date.now() + skew - last.at) / 1000);
  const L = lay(c, w, h), { p, N } = L, off = Math.min(L.over, Math.max(0, Math.round(c._back || 0))), K = L.K.slice(L.over - off, L.over - off + N);
  const cheer = c._cheer != null && t - c._cheer < 1.3 && !still.matches ? (t - c._cheer) / 1.05 * (Math.min(N, K.length) + 14) - 7 : null;
  const born = c._wave != null && t - c._wave < 1.6 && !still.matches, late = c._newAt != null && t - c._newAt < .9 && !still.matches, moving = born || late || cheer != null || (live && !still.matches);
  const mark = `${rev}|${L.key}|${off}|${c._sel}`;
  if (!moving && c._drew === mark) return false;
  const g = paper(c, w, h), base = (h - 5 * p) / 2, sel = c._sel;
  for (let i = 0; i < N; i++) {
    const q = K[i]; if (!q) break;
    const age = born ? t - c._wave - i * .9 / Math.max(24, K.length) : late && q.i >= c._new ? t - c._newAt - Math.max(0, i - (c._newCol ??= i)) * .03 : 9, edgeOf = L.over - off > 0 && i < 4 ? (i + 1) / 5 : 1;
    for (let y = 0; y < 5; y++) {
      const x = (i + .5) * p, Y = base + (y + .5) * p;
      if (5 - y > q.h || (q.hole && 5 - y < q.h && y < 4)) { dot(g, x, Y, p * .27, C.t1, .05 * edgeOf); continue; }
      const u = 1 - (1 - Math.min(1, Math.max(0, (age - (4 - y) * .022) / .24))) ** 3;
      let a = u;
      if (q.live && !still.matches) a *= .30 + .70 * Math.max(0, Math.sin(t * 5.2 - i * .55 - (4 - y) * .35));
      if (sel != null && !(sel >= q.i && sel <= q.to)) a *= .28;
      const lift = cheer != null ? bump(i - cheer, 4.5) : 0;
      dot(g, x, Y + (1 - u) * p * 1.1 - lift * p * .22, p * (.385 + lift * .08), lift > .35 ? C.ok : q.live && a > .8 ? C.t1 : C[q.c], Math.max(.05, a * edgeOf, lift));
    }
  }
  c._map = { p, K, from: L.over - off, over: L.over, end: K.length * p }; c._drew = moving ? "" : mark;
  c.onlaid?.();
  return moving;
}
/** Give a strip its steps. `wave` plays them in, for a run you have just opened. */
export function strip(c, steps, wave) {
  if (!c) return;
  if (c._st !== steps) { const had = c._st?.length || 0; if (!wave && had && steps.length > had && steps.length - had < 12) { c._new = had; c._newAt = clock(); c._newCol = null; } c._st = steps; c._ver = (c._ver || 0) + 1; }
  if (wave) { c._newAt = null; c._wave = clock(); c._back = 0; }
  wake();
}
/** Good news runs through a strip once, from its first step to its last. */
export function cheer(c) { if (c?._st) { c._cheer = clock(); wake(); } }
/** Play a strip in again. */
export function wave(c) { if (c._st?.length) { c._wave = clock(); wake(); } }
/** The step under a point of a strip. */
export function under(c, x) { const m = c._map, q = m?.K[Math.floor(x / m.p)]; return q && c._st[q.i] ? q : null; }
export function pickOut(c, i) { if (c && c._sel !== i) { c._sel = i; wake(); } }
export function pan(c, by) { const m = c._map; if (!m?.over) return false; const was = c._back || 0; c._back = Math.min(m.over, Math.max(0, was + by)); if (c._back !== was) wake(); return c._back !== was; }

/* ---- tests ------------------------------------------------------------------ */
/** One dot for each test; past a thousand and some, each dot stands for a few. */
export const share = (n) => Math.max(1, Math.ceil(n / 1080));
const plot = (w, n) => { const cols = Math.max(24, Math.min(60, Math.floor(w / 10))), p = w / cols; return { cols, p, h: Math.ceil(n / cols) * p }; };
function drawField(c, t) {
  const f = c._f, w = c.clientWidth; if (!f || !w) return false;
  const per = share(f.total), n = Math.ceil(f.total / per), { cols, p, h } = plot(w, n);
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
export function field(c, f) { c._f = f; const w = c.clientWidth; if (w) c.style.height = `${plot(w, Math.ceil(f.total / share(f.total))).h}px`; wake(); }

/* ---- drawing, only while something moves ------------------------------------ */
let raf = 0, rev = 0, skew = 0;
export const skewBy = (ms) => { skew = ms; };
function frame() {
  raf = 0;
  const t = clock(); let on = false;
  for (const c of $$("canvas[data-g]")) if (c.offsetParent) on = drawLamp(c, t) || on;
  for (const c of $$("canvas.tr")) if (c.offsetParent) on = drawStrip(c, t) || on;
  for (const c of $$("canvas.mf")) if (c.offsetParent) on = (drawMind(c, t) && !root.classList.contains("away")) || on;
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
let hushed = 0;
const calm = () => hushed > 0 || still.matches || document.hidden;
/** Do something without any of these motions: opening a run shows it as it is, it does not act it out. */
export function quietly(f) { hushed++; try { return f(); } finally { hushed--; } }
/** Grow an element from nothing, without shoving what is around it. */
export function grow(e, ms = 420) {
  const h = e.offsetHeight; if (calm() || !h) return;
  e.style.overflow = "clip";
  e.animate([{ height: "0px", minHeight: "0px", opacity: 0, filter: "blur(5px)", marginBlock: "0px", paddingBlock: "0px" }, { height: `${h}px`, minHeight: "0px", opacity: 1, filter: "none" }], { duration: ms, easing: EASE }).onfinish = () => { e.style.overflow = ""; };
}
/** The other way round, and then it is gone. */
export function shrink(e, ms = 260) {
  if (e._going) return; const h = e.offsetHeight; if (calm() || !h) return e.remove();
  e._going = true; e.inert = true; e.style.overflow = "clip";
  const end = () => e.remove(), a = e.animate([{ height: `${h}px`, minHeight: "0px", opacity: 1 }, { height: "0px", minHeight: "0px", opacity: 0, marginBlock: "0px", paddingBlock: "0px" }], { duration: ms, easing: "cubic-bezier(.4,0,.2,1)", fill: "forwards" }); a.onfinish = a.oncancel = end;
}
export const staying = (box) => [...box.children].filter((e) => !e._going);
/** Let a box take its new height instead of jumping to it. `change` may also hide it. */
export function tween(box, change, ms = 280) {
  box._ease?.cancel(); const from = box.offsetHeight; change(); const gone = box.hidden, to = gone ? 0 : box.offsetHeight;
  if (calm() || Math.abs(from - to) < 3) return;
  if (gone) box.hidden = false; box.style.overflow = "clip";
  const a = (box._ease = box.animate([{ height: `${from}px`, opacity: from ? 1 : 0 }, { height: `${to}px`, opacity: to ? 1 : 0 }], { duration: ms, easing: EASE }));
  a.onfinish = a.oncancel = () => { box.style.overflow = ""; if (box._ease === a) { box._ease = null; if (gone) box.hidden = true; } };
}
/** Make `old` read like `now` while keeping its nodes, so lamps cross-fade, colours ease and what you were typing stays. */
function become(old, now) {
  if (old.nodeType === 3) { if (old.data !== now.data) { old.data = now.data; const p = old.parentElement; if (p && !calm() && now.data.trim() && p.childNodes.length < 6) p.animate([{ opacity: .15, transform: "translateY(3px)" }, { opacity: 1, transform: "none" }], { duration: 240, easing: EASE }); } return; }
  const lampish = old.tagName === "CANVAS";
  for (const a of [...old.attributes]) if (!now.hasAttribute(a.name) && !(lampish && /^(width|height|style)$/.test(a.name)) && !/^(open|style|inert)$/.test(a.name)) old.removeAttribute(a.name);
  for (const a of now.attributes) if (!(lampish && a.name === "style") && a.name !== "open" && old.getAttribute(a.name) !== a.value) old.setAttribute(a.name, a.value);
  if (lampish) return;
  const A = [...old.childNodes].filter((n) => !n._going), B = [...now.childNodes], folds = old.dataset?.fold !== undefined;
  B.forEach((b, i) => {
    const a = A[i]; if (a && a.nodeType === b.nodeType && a.tagName === b.tagName) return become(a, b);
    if (a) return a.replaceWith(b);
    old.append(b); if (folds && b.nodeType === 1) grow(b, 260);
  });
  for (const a of A.slice(B.length)) folds && a.nodeType === 1 ? shrink(a, 220) : a.remove();
}
/** Bring a box in line with new HTML, piece by piece (`data-k` names each): what is new grows in, what is gone folds away, the rest only changes. */
export function patch(box, html) {
  const t = document.createElement("template"); t.innerHTML = html;
  const name = (e, i) => e.dataset.k || `${e.tagName}${i}`, had = new Map(staying(box).map((e, i) => [name(e, i), e])); let at = box.firstChild;
  const step = () => { while (at && (at.nodeType !== 1 || at._going)) at = at.nextSibling; };
  [...t.content.children].forEach((now, i) => {
    const k = name(now, i), src = now.outerHTML; let e = had.get(k); had.delete(k); step();
    if (e) { if (e._src !== src) { e._src = src; become(e, now); } if (e === at) at = at.nextSibling; else box.insertBefore(e, at); }
    else { now._src = src; box.insertBefore(now, at); grow(now, 300); }
  });
  for (const e of had.values()) shrink(e);
  wake();
}
/** Swap words in place: the old ones blur out, the new ones settle. */
export async function swap(e, html) {
  if (e._to === html) return; e._to = html;
  if (!still.matches && e.offsetParent && e.innerHTML) await e.animate([{ opacity: 1, filter: "none" }, { opacity: 0, filter: "blur(2px)" }], { duration: 90, fill: "forwards" }).finished.catch(() => {});
  if (e._to !== html) return;
  for (const a of e.getAnimations()) a.cancel();
  e.innerHTML = html; wake();
  if (!still.matches) e.animate([{ opacity: 0, filter: "blur(2px)" }, { opacity: 1, filter: "none" }], { duration: 160 });
}
/** Remember where things are, change them, and let each glide to its new place. What is new rises in; what left fades where it stood. */
export function glide(box, q, key, change) {
  const all = () => [...box.querySelectorAll(q)].filter((e) => !e._ghost), was = new Map(calm() ? [] : all().filter((e) => e.offsetParent).map((e) => [key(e), { e, r: e.getBoundingClientRect() }])), first = !was.size;
  change();
  if (calm() || first) return;
  const top = box.getBoundingClientRect(), now = new Set();
  for (const e of all()) {
    const k = key(e), o = was.get(k); now.add(k); if (!e.offsetParent) continue;
    if (!o) { e.animate([{ opacity: 0, transform: "translateY(8px)" }, { opacity: 1, transform: "none" }], { duration: 380, easing: EASE, fill: "backwards", delay: 60 }); continue; }
    const d = o.r.top - e.getBoundingClientRect().top; if (Math.abs(d) > 1) e.animate([{ transform: `translateY(${d}px)` }, { transform: "none" }], { duration: 520, easing: EASE });
  }
  for (const [k, { e, r }] of was) if (!now.has(k) && r.bottom > top.top && r.top < top.bottom) {
    const g = e.cloneNode(true); g._ghost = true; g.inert = true; g.removeAttribute("id"); g.classList.add("ghost"); for (const c of g.querySelectorAll("canvas")) c.remove();
    g.style.cssText = `position:absolute;left:${r.left - top.left + box.scrollLeft}px;top:${r.top - top.top + box.scrollTop}px;width:${r.width}px;height:${r.height}px;margin:0;pointer-events:none`;
    box.append(g); g.animate([{ opacity: 1 }, { opacity: 0, transform: "translateX(-14px)" }], { duration: 240, easing: "ease-in", fill: "forwards" }).onfinish = () => g.remove();
  }
}
