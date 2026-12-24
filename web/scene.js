// The ceramics, lit live. Each picture layer is one light on its own (day, moon, or one piece's fire), so adding
// them in linear light gives real ignition, cooling and dusk instead of image fades. They are cut out, so they can
// stand on any panel in front of any landscape, always at a size the renders can fill sharply.

const VERT = `#version 300 es
in vec2 p; out vec2 v;
void main(){ v = p * .5 + .5; v.y = 1. - v.y; gl_Position = vec4(p, 0., 1.); }`;

const frag = (fires, glazed, top) => `#version 300 es
precision highp float;
in vec2 v; out vec4 o;
uniform sampler2D day, moon, shape${glazed ? ", glazed" : ""};
${fires.map((_, i) => `uniform sampler2D f${i};`).join("\n")}
uniform vec3 tint;
uniform float uDay, uMoon, uGlaze, t, aspect;
uniform float heat[${Math.max(1, fires.length)}];
uniform vec3 src[${Math.max(1, fires.length)}];   // where sparks leave from, and how many

vec3 lin(sampler2D s, vec2 u, float top){ return pow(texture(s, u).rgb, vec3(2.2)) * top; }
float lum(vec3 c){ return dot(c, vec3(.3, .55, .15)); }
float hash(vec2 p){ p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float noise(vec2 p){ vec2 i = floor(p), f = fract(p); f = f*f*(3.-2.*f);
  return mix(mix(hash(i), hash(i+vec2(1,0)), f.x), mix(hash(i+vec2(0,1)), hash(i+vec2(1,1)), f.x), f.y); }

vec3 neutral(vec3 c){ // Khronos PBR neutral, the same view the renders were judged in
  float x = min(c.r, min(c.g, c.b)), off = x < .08 ? x - 6.25*x*x : .04; c -= off;
  float peak = max(c.r, max(c.g, c.b)); if (peak < .76) return c;
  float d = .24, np = 1. - d*d/(peak + d - .76); c *= np/peak;
  return mix(c, vec3(np), 1. - 1./(.15*(peak - np) + 1.)); }

void main(){
  float a = texture(shape, v).r;
  vec3 fire = vec3(0.), air = vec3(0.);
  vec2 edge = smoothstep(vec2(0.), vec2(.16), v) * smoothstep(vec2(0.), vec2(.16), 1. - v);
  ${fires.map((_, i) => `if (heat[${i}] > .002) {
    vec3 c = lin(f${i}, v, ${top});
    float body = smoothstep(.12, .7, lum(c));
    float breath = 1. + .055*sin(t*1.7 + ${i}.) + .05*(noise(vec2(t*2.3, ${i}.7)) - .5);
    float lick = 1. + body * .34 * (noise(vec2(v.x*9.*aspect, v.y*9. + t*.55)) - .5);
    fire += c * heat[${i}] * breath * lick;
    float r = length((v - src[${i}].xy - vec2(0., .10)) * vec2(aspect, 1.));
    air += vec3(1., .38, .10) * src[${i}].z * breath * exp(-r * 6.5) * .16 * edge.x * edge.y;
    for (int k = 0; k < 9; k++) {
      float fk = float(k), life = fract(t * (.13 + .05*hash(vec2(fk, ${i}.))) + hash(vec2(fk*3.1, ${i}.5)));
      vec2 e = src[${i}].xy + vec2((hash(vec2(fk, 9.)) - .5) * .06 + .022*sin(t*1.3 + fk*2.)*life, -life * .30);
      float size = mix(.0050, .0018, life);
      air += vec3(1., .42, .10) * 1.6 * src[${i}].z * smoothstep(size, 0., length((v - e) * vec2(aspect, 1.))) * smoothstep(0., .1, life) * pow(1. - life, 1.3) * edge.y;
    }
  }`).join("\n")}
  vec3 d = lin(day, v, 2.);
  ${glazed ? "d = mix(d, lin(glazed, v, 2.), uGlaze);" : ""}
  float hot = smoothstep(.12, .8, lum(fire));
  vec3 c = (d * uDay * tint + lin(moon, v, 1.5) * uMoon) * (1. - .5 * hot) + fire;
  c = neutral(max(c / max(a, .02), 0.) * 1.206);
  c = mix(12.92*c, 1.055*pow(max(c, 1e-5), vec3(1./2.4)) - .055, step(.0031308, c));
  c += (hash(gl_FragCoord.xy + fract(t)) - .5) / 255.;
  o = vec4(clamp(c, 0., 1.) * a + air * (1. - a * .8), a);
}`;

const ease = {
  out: (x) => 1 - (1 - x) ** 4,
  inOut: (x) => (x < .5 ? 8 * x ** 4 : 1 - (-2 * x + 2) ** 4 / 2),
  // fire catches fast then settles, and loses heat the way clay does: quickly at first, then slowly
  catch: (x) => 1 - Math.exp(-5 * x) * Math.cos(9 * x) * (1 - x),
  cool: (x) => (1 - Math.exp(-3.6 * x)) / (1 - Math.exp(-3.6)),
};

export const still = matchMedia("(prefers-reduced-motion: reduce)");
const live = new Set();
let raf = 0, last = 0, clock = 0;
let detail = 1, slow = 0; // a device that cannot keep up gets a slightly softer scene, never a stuttering one
document.addEventListener("visibilitychange", () => { last = 0; wake(); });

function wake() { if (!raf && !document.hidden) raf = requestAnimationFrame(tick); }

function tick(now) {
  raf = 0;
  const gap = last ? now - last : 0;
  slow = gap > 21 && gap < 70 ? slow + 1 : Math.max(0, slow - .25);
  if (slow > 24 && detail > .5) { detail *= .75; slow = 0; for (const s of live) s.resize(); }
  const dt = last ? Math.min(.05, (now - last) / 1000) : 1 / 60;
  last = now;
  if (!still.matches) clock += dt;
  let more = false;
  for (const s of live) more = s.frame(now, dt) || more;
  if (more) wake(); else last = 0;
}

const bitmaps = new Map();
const bitmap = (url) => {
  if (!bitmaps.has(url)) {
    bitmaps.set(url, fetch(url).then((r) => {
      if (!r.ok) throw new Error(`${url}: ${r.status}`);
      return r.blob();
    }).then((b) => createImageBitmap(b, { colorSpaceConversion: "none" })).catch((e) => { bitmaps.delete(url); throw e; }));
  }
  return bitmaps.get(url);
};

/** Picture size, the line its feet stand on, the box of the piece itself, and its fires with where their sparks begin. */
const piece = (form, box, mouth) => ({ size: [1000, 1000], foot: box[3], box, fires: { [`fire-${form}-working`]: [.5, mouth, 1], [`fire-${form}-approval`]: [.5, mouth, .35] } });
export const SCENES = {
  jar: piece("jar", [.168, .245, .832, .864], .275), cup: piece("cup", [.195, .286, .805, .873], .33),
  vase: piece("vase", [.325, .150, .674, .857], .165), bowl: { ...piece("bowl", [.118, .505, .882, .859], .55), glazed: "raw" },
  rooms: {
    size: [1400, 920], foot: .872, glazed: "glazed",
    fires: { "fire-jar-working": [.614, .37, 1], "fire-cup-approval": [.167, .57, .35], "fire-cup-working": [.167, .57, .7], "fire-vase-working": [.344, .09, .6], "fire-bowl-working": [.855, .74, .6] },
  },
  pick: { size: [1500, 520], foot: .885, fires: { "spot-jar": [0, 0, 0], "spot-cup": [0, 0, 0], "spot-vase": [0, 0, 0], "spot-bowl": [0, 0, 0] } },
  kiln: { size: [1000, 1000], foot: .89, fires: { "fire-kiln": [.5, .66, .4] } },
};

export function preload(name) {
  const s = SCENES[name];
  const all = ["day", "moon", "alpha", ...(s.glazed ? [s.glazed] : []), ...Object.keys(s.fires)];
  return Promise.all(all.map((l) => bitmap(`obj/${name}.${l}.webp`)));
}

export class Scene {
  constructor(canvas) {
    this.canvas = canvas;
    this.val = { day: 0, moon: 0, glaze: 0 };
    this.tint = [1, 1, 1];
    this.tweens = new Map();
    this.seen = false;
    this.programs = new Map();
    this.gl = canvas.getContext("webgl2", { alpha: true, premultipliedAlpha: true, antialias: false, powerPreference: "low-power" });
    if (!this.gl) { canvas.hidden = true; return; }
    canvas.addEventListener("webglcontextlost", (e) => { e.preventDefault(); this.def = null; });
    canvas.addEventListener("webglcontextrestored", () => { this.programs.clear(); if (this.name) this.load(this.name); });
    new ResizeObserver(() => { this.resize(); }).observe(canvas);
    new IntersectionObserver(([e]) => { this.seen = e.isIntersecting; this.seen ? live.add(this) : live.delete(this); wake(); }).observe(canvas);
  }

  /** Upload and compile a scene before it is needed, so opening it never drops a frame. */
  async warm(name) {
    if (!this.gl) return;
    const def = SCENES[name], images = await preload(name);
    if (!this.programs.has(name)) this.programs.set(name, this.build(def, Object.keys(def.fires), images));
  }

  async load(name) {
    if (!this.gl) return;
    this.name = name;
    const def = SCENES[name], fires = Object.keys(def.fires);
    const images = await preload(name);
    if (this.name !== name) return;
    let P = this.programs.get(name);
    if (!P) { P = this.build(def, fires, images); this.programs.set(name, P); }
    this.def = def; this.fires = fires; this.P = P;
    this.resize();
    this.canvas.dataset.ready = "";
  }

  build(def, fires, images) {
    const gl = this.gl, prog = gl.createProgram();
    for (const [type, src] of [[gl.VERTEX_SHADER, VERT], [gl.FRAGMENT_SHADER, frag(fires, def.glazed, fires[0].startsWith("spot") ? "1." : "6.")]]) {
      const sh = gl.createShader(type);
      gl.shaderSource(sh, src); gl.compileShader(sh);
      if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(sh));
      gl.attachShader(prog, sh);
    }
    gl.bindAttribLocation(prog, 0, "p");
    gl.linkProgram(prog);
    gl.useProgram(prog);
    if (!this.quad) {
      this.quad = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, this.quad);
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    }
    const names = ["day", "moon", "shape", ...(def.glazed ? ["glazed"] : []), ...fires.map((_, i) => `f${i}`)];
    const tex = images.map((im, i) => {
      const t = gl.createTexture();
      gl.activeTexture(gl.TEXTURE0 + i);
      gl.bindTexture(gl.TEXTURE_2D, t);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, im);
      for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
      gl.uniform1i(gl.getUniformLocation(prog, names[i]), i);
      return t;
    });
    const at = {};
    for (const n of ["tint", "uDay", "uMoon", "uGlaze", "t", "aspect", "heat", "src"]) at[n] = gl.getUniformLocation(prog, n);
    return { prog, tex, at };
  }

  /** Move a light (day, moon, glaze, zoom or a fire) to a level. */
  to(key, v, ms = 900, kind = "out", delay = 0) {
    const from = this.val[key] ?? 0;
    const t = this.tweens.get(key);
    if ((t ? t.v : from) === v) return;
    if (still.matches || !ms) { this.tweens.delete(key); this.val[key] = v; } else this.tweens.set(key, { from, v, ms, kind, start: performance.now() + delay });
    wake();
  }

  set(vals) { for (const k in vals) this.to(k, vals[k], 0); }

  resize() {
    const c = this.canvas, w = c.clientWidth, h = c.clientHeight;
    if (!w || !h || !this.def) return;
    const k = Math.min(devicePixelRatio || 1, 2, 1800 / w) * detail, W = Math.round(w * k), H = Math.round(h * k);
    if (c.width !== W || c.height !== H) { c.width = W; c.height = H; }
    this.stale = true;
    this.draw();
    wake();
  }

  frame(now, dt) {
    if (!this.def) return false;
    let moving = this.stale;
    this.stale = false;
    for (const [k, t] of this.tweens) {
      const x = Math.min(1, (now - t.start) / t.ms);
      if (x > 0) this.val[k] = t.from + (t.v - t.from) * ease[t.kind](x);
      if (x >= 1) { this.val[k] = t.v; this.tweens.delete(k); }
      moving = true;
    }
    const burning = !still.matches && this.fires.some((f) => f.startsWith("fire") && this.val[f] > .002);
    if (moving || burning) this.draw();
    return moving || burning;
  }

  draw() {
    const { gl, P, val, def } = this;
    if (!P) return;
    gl.viewport(0, 0, this.canvas.width, this.canvas.height);
    gl.useProgram(P.prog);
    P.tex.forEach((t, i) => { gl.activeTexture(gl.TEXTURE0 + i); gl.bindTexture(gl.TEXTURE_2D, t); });
    const a = P.at, src = [];
    for (const f of this.fires) { const [x, y, n] = def.fires[f]; src.push(x, y, still.matches ? 0 : n * Math.min(2.2, (val[f] ?? 0) ** 3)); }
    gl.uniform3fv(a.tint, this.tint);
    gl.uniform1f(a.uDay, val.day); gl.uniform1f(a.uMoon, val.moon);
    if (a.uGlaze) gl.uniform1f(a.uGlaze, val.glaze);
    gl.uniform1f(a.t, clock);
    gl.uniform1f(a.aspect, def.size[0] / def.size[1]);
    gl.uniform1fv(a.heat, this.fires.map((f) => val[f] ?? 0));
    gl.uniform3fv(a.src, src);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }
}
