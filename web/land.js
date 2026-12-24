// The landscapes from kiln's terminal (/scene), redrawn for the web. Every pixel is computed at the
// screen's own resolution, so a phone and an ultrawide are equally sharp. As in the terminal, each room
// has its own place, clouds move only while an agent works, and the land pans with the transcript.
import { still } from "./scene.js";

// Colours: sky top, sky middle, horizon, cloud shadow, cloud light, sun or moon, far land, near land.
const P = (day, night) => ({ day, night });
export const LANDS = [
  { name: "peaks", desc: "Cold sky over a hard ridge", kind: 0, sun: [.57, .30], cover: .34, ...P(["#5E93CF", "#A6C8EA", "#E9F1F6", "#A9BCD3", "#FFFFFF", "#FFF4DC", "#B9CDE2", "#3E566F"], ["#070C1B", "#14233F", "#3C5478", "#16233A", "#6E86AC", "#DDE7FB", "#33496B", "#0B1422"]) },
  { name: "dunes", desc: "One hot edge on the sand", kind: 1, sun: [.60, .16], cover: .16, ...P(["#7FB0D4", "#C5D8E0", "#F8E6CC", "#D8C4B4", "#FFF8EC", "#FFF0CC", "#EBC79B", "#C98B58"], ["#090E1D", "#1A2440", "#56506A", "#241F30", "#8B7078", "#F4E3CB", "#46506E", "#20263C"]) },
  { name: "sea", desc: "Deep blue and a small glint", kind: 2, sun: [.55, .22], cover: .36, ...P(["#4A97CF", "#9CCDE8", "#EAF4F3", "#A4C2D4", "#FFFFFF", "#FFF6DF", "#9FC4D6", "#1D6E93"], ["#050D1A", "#0D2740", "#2A5672", "#10243A", "#6A93AC", "#E3EEFA", "#1F4159", "#061522"]) },
  { name: "beach", desc: "Blue sky and warm sand", kind: 3, sun: [.58, .26], cover: .26, ...P(["#58A8D8", "#A9D8EA", "#F6F1E2", "#B5CFDA", "#FFFFFF", "#FFF3D2", "#8FC6CE", "#2A8CA0"], ["#081222", "#152F48", "#4C6070", "#18293C", "#8496A4", "#EDEBE2", "#24465A", "#0A2230"]) },
  { name: "jungle", desc: "Mist caught in the canopy", kind: 4, sun: [.56, .20], cover: .42, ...P(["#8FBDC4", "#C3DBD3", "#F1F3DC", "#B4CBC4", "#FFFFF4", "#FFF5CF", "#A9C8B2", "#1F5442"], ["#07121A", "#122A31", "#33504C", "#13272B", "#6E8D86", "#DCEBDC", "#23423D", "#050F0F"]) },
  { name: "city", desc: "The windows are the lamps", kind: 5, sun: [.60, .40], cover: .30, ...P(["#7FA6CC", "#BFD3E4", "#F6E9DC", "#B4C2D2", "#FFFFFF", "#FFF0D4", "#B4C4D6", "#51657F"], ["#070A16", "#141C33", "#493E52", "#151B2D", "#6A6B84", "#EAE3DA", "#2A3047", "#090D18"]) },
  { name: "dusk", desc: "Violet with peach at the rim", kind: 6, sun: [.56, .10], cover: .52, ...P(["#7C83C8", "#C3A8D0", "#FBD2B6", "#A58DBE", "#FFE9D2", "#FFE3B8", "#B99BC0", "#5B4A80"], ["#120F2A", "#33285A", "#A85A5C", "#2A2148", "#D59A86", "#FFD2A0", "#4B376A", "#130E26"]) },
  { name: "dawn", desc: "Grey morning, thin warm line", kind: 7, sun: [.58, .05], cover: .24, ...P(["#8DB0D0", "#C2D6E4", "#FCE6D2", "#B7C6D6", "#FFF6EC", "#FFEFD0", "#B7C8D6", "#5F7A92"], ["#0A1222", "#1E3654", "#8A7F86", "#1C2F48", "#B7A6A2", "#FFDDB8", "#334E69", "#0B1624"]) },
  { name: "ember", desc: "Copper, and sparks from the kiln", kind: 8, sun: [.60, .09], cover: .50, ...P(["#A8819F", "#E0A897", "#FFD5A4", "#BF8791", "#FFE6C8", "#FFE2A8", "#CF9388", "#7A4552"], ["#160B1A", "#451B32", "#C6552A", "#34152A", "#E68A4E", "#FFC46A", "#5B2438", "#170A16"]) },
  { name: "storm", desc: "A low ceiling, lightning, rain", kind: 9, sun: [.55, .40], cover: .92, ...P(["#7D8DA0", "#A3B1BF", "#D3DADF", "#7C8B9C", "#DCE3E9", "#F2F5F7", "#94A3B2", "#475869"], ["#060910", "#111823", "#2D3949", "#0D131D", "#4D5B6E", "#C8D4E4", "#1D2734", "#070B12"]) },
  { name: "night", desc: "A crescent and a few stars", kind: 10, sun: [.57, .46], cover: .20, ...P(["#5A7FB8", "#93B0D6", "#D5DFEC", "#93A6C4", "#F6F8FD", "#FFFFFF", "#9FB2CE", "#4A5F85"], ["#04060F", "#0B1226", "#1E2C4C", "#0E162A", "#5C6E94", "#EEF2FF", "#18233E", "#060A16"]) },
  { name: "aurora", desc: "Curtains in a polar sky", kind: 11, sun: [.55, .48], cover: .12, ...P(["#6FA9B8", "#A9D3D2", "#E6F3EC", "#A3C4C6", "#FFFFFF", "#F7FFF8", "#A7C9C9", "#456F78"], ["#03080F", "#081723", "#153440", "#0B1A24", "#4F7C80", "#DDF3EC", "#14303A", "#040C12"]) },
];

const VERT = `#version 300 es
in vec2 p; void main(){ gl_Position = vec4(p, 0., 1.); }`;
// The land itself is real 3D ground, traced once per place and size: how lit, what it is made of, how far away.
// Colour is added live, so the sun can set on it without tracing again.
const BAKE = `#version 300 es
precision highp float;
out vec4 o;
uniform vec2 res; uniform float horizon, seed; uniform vec2 sun; uniform int kind;
float hash(vec2 p){ vec3 q = fract(vec3(p.xyx) * .1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
vec3 nd(vec2 p){ vec2 i = floor(p), f = fract(p), u = f*f*f*(f*(f*6.-15.)+10.), du = 30.*f*f*(f*(f-2.)+1.);
  float a = hash(i), b = hash(i+vec2(1,0)), c = hash(i+vec2(0,1)), d = hash(i+vec2(1,1));
  return vec3(a + (b-a)*u.x + (c-a)*u.y + (a-b-c+d)*u.x*u.y, du * (vec2(b-a, c-a) + (a-b-c+d)*u.yx)); }
const mat2 M = mat2(.8, -.6, .6, .8);
float fb(vec2 p, int n){ float a = .5, r = 0.; for (int i = 0; i < n; i++) { r += a * nd(p).x; p = M * p * 2.02; a *= .5; } return r; }
float rock(vec2 p, int n){ float a = 0., b = 1.; vec2 d = vec2(0.); for (int i = 0; i < n; i++) { vec3 v = nd(p); d += v.yz; a += b * v.x / (1. + dot(d, d)); b *= .5; p = M * p * 2.; } return a; }
#define PEAKS (kind == 0 || kind == 11)
#define TREES (kind == 4)
vec2 S(){ return vec2(seed * 71.3 + float(kind) * 13.7, seed * 37.9 + float(kind) * 5.1); }

/** Round crowns standing on the hill: height above ground, and which tree. */
vec2 crowns(vec2 p, float s){ vec2 q = p * s, c = floor(q); float h = 0., id = 0.;
  for (int j = -1; j <= 1; j++) for (int i = -1; i <= 1; i++) { vec2 g = c + vec2(i, j); float a = hash(g), b = hash(g + 17.); vec2 e = q - g - .5 - (vec2(a, b) - .5) * .7; float r = .52 + .30 * a, k = 1. - dot(e, e) / (r * r); if (k > 0.) { float y = sqrt(k) * (.55 + .75 * b); if (y > h) { h = y; id = a; } } }
  return vec2(h / s, id); }
float ground(vec2 w, int n){
  vec2 p = w + S();
  if (PEAKS) { float far = smoothstep(4., 15., w.y), tall = kind == 0 ? 1. : .80; return -.62 + far * tall * (3.9 * pow(rock(p * .165, n) * .72, 1.55)) + .16 * fb(p * .42, 4) + .30 * fb(p * .5, min(n, 6)) * smoothstep(3., 8., w.y); }
  if (kind == 1) {
    vec2 q = p * .30; q += .55 * vec2(nd(q * .8).x, nd(q * .8 + 7.).x);
    float u = q.x * .55 + q.y * .85, f = fract(u), k = floor(u), a = mix(.45, 1.15, hash(vec2(k, 3.))) * (.35 + .9 * nd(vec2(q.x * .9 - q.y * .5 + k * 5., k)).x);
    float up = pow(f / .70, 1.7), dn = pow((1. - f) / .30, 1.45), kk = clamp(.5 + .5 * (dn - up) / .16, 0., 1.), h = mix(dn, up, kk) - .16 * kk * (1. - kk);   // a crest the wind has rounded
    return -.75 + 1.65 * a * h * smoothstep(-2., 4., w.y) + .55 * fb(p * .12, 3);
  }
  if (TREES) return -.95 + 2.7 * smoothstep(1., 15., w.y) * pow(fb(p * .17, 4) * 1.25, 1.6) + .7 * fb(p * .42, 3);
  float r = kind == 8 ? 1.25 : kind == 6 ? 1.0 : .8;                 // quiet hills round a lake
  return -.62 + r * smoothstep(2.5, 13., w.y) * (1.5 * pow(fb(p * .16, min(n, 7)) * 1.35, 2.1)) + .34 * fb(p * .55, min(n, 7)) - .20 * smoothstep(6., 2., abs(w.y - 6.));
}
float top(vec2 w, int n){
  float h = ground(w, n);
  if (TREES) { vec2 q = w + S(); q += (vec2(nd(q * 9.).x, nd(q * 9. + 5.).x) - .5) * .085; vec2 a = crowns(q, 10.), b = crowns(q + 3.7, 21.); h += a.x * 1.1 + b.x * 1.0 + (n > 6 ? .062 * (fb(q * 34., 4) - .5) + .018 * (nd(q * 150.).x - .5) : 0.) + step(.93, a.y) * a.x * 1.1; }
  return h; }
#define LAKE (PEAKS || kind == 9 || kind == 6 || kind == 7 || kind == 8 || kind == 10)
const float WET = -.335;

void main(){
  vec2 g = vec2(gl_FragCoord.x, gl_FragCoord.y); float Y = horizon - 1. + g.y / res.y, X = (g.x - res.x * .5) / res.y;
  float a = X * .78; vec3 rd = normalize(vec3(sin(a), Y * 1.02, cos(a))), ro = vec3(0., kind == 1 ? .30 : .16, -.2);
  float t = .35, hit = -1., far = 34., near = 9., nt = far;
  if (Y > .62) { o = vec4(0.); return; }
  for (int i = 0; i < 260; i++) { vec3 p = ro + rd * t; float d = p.y - top(p.xz, 6); if (d < .0011 * t) { hit = t; break; } if (d / t < near) { near = d / t; nt = t; } t += max(d * (TREES ? .38 : .42), .0016 * t); if (t > far || (rd.y > 0. && p.y > 4.2)) break; }
  if (hit > 0.) { float b = hit, c = hit - .02 * hit; for (int i = 0; i < 6; i++) { float m = (b + c) * .5; vec3 p = ro + rd * m; if (p.y < top(p.xz, 6)) b = m; else c = m; } hit = b; }
  bool wet = false;
  if (LAKE && rd.y < 0.) { float w = (WET - ro.y) / rd.y; if (w > 0. && w < far && (hit < 0. || w < hit)) { hit = w; wet = true; } }
  if (hit < 0.) { float k = 1. - smoothstep(0., 1.4 / res.y, near); o = vec4(.10, .35, 1. - exp(-pow(nt / 21., 1.5)), k); return; }
  float fog = 1. - exp(-pow(hit / (TREES ? 13. : kind == 1 ? 19. : 21.), 1.5));
  if (wet) { o = vec4(0., 1., fog, 1.); return; }
  vec3 p = ro + rd * hit; float e = max(.0012 * hit, .002); int N = 11;
  vec3 n = normalize(vec3(top(p.xz - vec2(e, 0), N) - top(p.xz + vec2(e, 0), N), 2. * e, top(p.xz - vec2(0, e), N) - top(p.xz + vec2(0, e), N)));
  float side = sun.x < .5 ? -1. : 1.;
  vec3 L = normalize(vec3(side * .82, kind == 1 ? .30 : .46, .30));   // one sun for the whole land, raking across it
  float sh = 1., st = .04; for (int i = 0; i < 34; i++) { vec3 q = p + n * .008 + L * st; float d = q.y - top(q.xz, 5); sh = min(sh, 9. * d / st); if (sh < .01) break; st += clamp(d * .7, .02, .5); if (st > 7.) break; }
  sh = clamp(sh, 0., 1.);
  float dif = max(dot(n, L), 0.) * sh, amb = .5 + .5 * n.y, lit = clamp(dif * .80 + amb * .20, 0., 1.), what = .5;
  if (PEAKS) { float hi = ground(p.xz, 6); float sn = smoothstep(.44, .72, n.y + .10 * (fb(p.xz * 6., 4) - .5) * 2.) * smoothstep(-.55, .75, hi + .7 * (fb((p.xz + S()) * 1.4, 4) - .5)); what = max(sn, 0.) * .75 + .25 * fb(p.xz * 9., 4); }
  else if (TREES) { float up = p.y - ground(p.xz, 6); lit *= mix(.22, 1., smoothstep(.01, .13, up)); vec2 c = crowns(p.xz + S(), 10.); what = clamp(.12 + .62 * c.y + .9 * (fb(p.xz * 40., 4) - .47), 0., 1.); }
  else if (kind == 1) what = .30 + .9 * (fb(p.xz * vec2(3., 1.4), 5) - .3) + .16 * sin(p.x * 46. + p.z * 21. + 7. * fb(p.xz * 2.4, 4)) * smoothstep(7., 1., hit);
  else { what = .34 + 1.0 * (fb((p.xz + S()) * 1.3, 6) - .42) + .35 * (nd(p.xz * vec2(60., 22.)).x - .5) * smoothstep(9., 2., hit); }
  o = vec4(max(lit, .012), clamp(what, 0., .98), fog, 1.);
}`;

const FRAG = `#version 300 es
precision highp float;
out vec4 o;
uniform vec2 res; uniform vec3 A[8], B[8]; uniform float night, t, drift, pan, horizon, cover, seed, work;
uniform vec2 sun; uniform int kind; uniform sampler2D ground;

float hash(vec2 p){ vec3 q = fract(vec3(p.xyx) * .1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
float noise(vec2 p){ vec2 i = floor(p), f = fract(p); f = f*f*f*(f*(f*6.-15.)+10.);
  return mix(mix(hash(i), hash(i+vec2(1,0)), f.x), mix(hash(i+vec2(0,1)), hash(i+vec2(1,1)), f.x), f.y); }
const mat2 R = mat2(.8, .6, -.6, .8);
float fbm(vec2 p, int n){ float a = .5, s = 0.; for (int i = 0; i < n; i++) { s += a * noise(p); p = R * p * 2.03 + 11.7; a *= .5; } return s; }
float n1(float x, float s){ return noise(vec2(x, s * 7.31 + .5)); }
float f1(float x, float s, int n){ float a = .5, r = 0.; for (int i = 0; i < n; i++) { r += a * n1(x, s + float(i)); x = x * 2.07 + 3.1; a *= .5; } return r; }
/** Ridged line: sharp crests, broad valleys. */
float crag(float x, float s, int n){ float a = .55, r = 0., w = 1.; for (int i = 0; i < n; i++) { float k = 1. - abs(2. * n1(x, s + float(i)) - 1.); k *= k; r += a * k * w; w = clamp(k * 1.6, 0., 1.); x = x * 2.13 + 5.2; a *= .46; } return r; }

vec3 C[8];
float px;
float cut(float d){ return smoothstep(-px, px, d); }

float sky_cloud(vec2 q, int n){
  vec2 w = vec2(fbm(q * .7 + 3.1, 3), fbm(q * .7 + 9.4, 3)) - .5;
  return fbm(q + w * 1.1, n);
}

void main(){
  for (int i = 0; i < 8; i++) C[i] = mix(A[i], B[i], night);
  float dusk = 4. * night * (1. - night);                       // between day and night the sun really sets
  C[2] = mix(C[2], vec3(1., .42, .16), dusk * .55); C[4] = mix(C[4], vec3(1., .55, .30), dusk * .5); C[1] = mix(C[1], vec3(.55, .25, .36), dusk * .35);
  vec2 g = vec2(gl_FragCoord.x, res.y - gl_FragCoord.y);
  px = 1.1 / res.y;
  float X = (g.x - res.x * .5) / res.y, Y = horizon - g.y / res.y;   // height units, so a wider window simply sees more
  float aspect = res.x / res.y, H = horizon;
  float v = clamp(1. - Y / H, 0., 1.);
  vec3 col = v < .66 ? mix(C[0], C[1], pow(v / .66, 1.25)) : mix(C[1], C[2], smoothstep(.66, 1., v));

  float low = kind == 6 || kind == 7 || kind == 8 ? .55 : 1.;
  vec2 S = vec2((sun.x - .5) * aspect, sun.y * H * 1.55 - dusk * .12 * low);
  float sd = distance(vec2(X, Y), S);
  float bright = kind == 9 ? .12 : 1.;
  col += C[5] * (exp(-sd * 4.5) * .22 + exp(-sd * 17.) * .22) * bright * mix(1., .55, night);
  float r = mix(.017, .015, night);
  float disc = kind == 9 || kind == 11 ? 0. : smoothstep(r * 1.12 + px*2., r * .90 - px*2., sd) * mix(.86, 1., smoothstep(r, 0., sd));
  if (night > .5 && (kind == 10 || kind == 0 || kind == 2 || kind == 5)) disc *= smoothstep(r*.92 - px*2., r*.92 + px*2., distance(vec2(X, Y), S + vec2(-r*.52, r*.28)));
  float stars = 0.;
  if (night > .3 && kind != 9) {
    vec2 q = vec2(X, Y) * 95.; vec2 c = floor(q); float h = hash(c + 4.);
    vec2 f = fract(q) - .5 - (vec2(hash(c + 1.), hash(c + 2.)) - .5) * .7;
    stars = step(.90, h) * smoothstep(mix(.05, .16, pow(hash(c + 8.), 7.)), 0., length(f)) * mix(.35, 1.5, pow(hash(c + 8.), 5.)) * (.55 + .45 * sin(t * (.6 + h) + h * 60.)) * smoothstep(.04, .30, Y) * (night - .3) * 1.4;
    stars *= kind == 10 || kind == 11 ? 1.3 : kind == 5 ? .22 : .6;
    if (kind == 10) { float band = exp(-pow((Y - .30 - X * .42) / .13, 2.)); col += (vec3(.34, .40, .62) * (fbm(vec2(X * 5., Y * 7.) + 4., 6) - .28)) * band * .55 * smoothstep(.3, 1., night); }
  }

  if (kind == 11) {                                              // aurora: folded curtains, brightest along their hem
    vec3 sum = vec3(0.);
    for (int i = 0; i < 3; i++) {
      float fi = float(i), x = X * (1.1 + fi * .35) + fi * 4.7 + seed;
      float fold = fbm(vec2(x * 1.3 + t * .018, fi * 3. + t * .012), 4);
      float hem = .10 + .34 * fold + fi * .06 + .05 * sin(x * 2.1 + t * .02);
      float up = Y - hem;
      float ray = .55 + .45 * noise(vec2(x * 26. + fold * 22., t * .10 + fi));
      float body = smoothstep(-.03, .035, up) * exp(-up * (5.5 + fi)) * ray * smoothstep(.30, .62, fbm(vec2(x * .9 - t * .01, fi + 7.), 3) + .12);
      sum += mix(vec3(.16, .95, .62), vec3(.48, .36, 1.), smoothstep(0., .30, up) * .9) * body;
    }
    col += (1. - exp(-sum * 1.25)) * night * night * .85;
  }

  float cl = 0.;                                                 // clouds in perspective: small and flat near the horizon
  if (Y > -.02) {
    float persp = 1. / (Y + .22), kk = float(kind);
    vec2 q = vec2(X * persp * mix(.85, 1.35, hash(vec2(kk, 1.))) + drift * .012 + seed * 3. + kk * 5.1, persp * mix(1.1, 1.7, hash(vec2(kk, 2.))) + seed + kk * 2.3);
    float d = sky_cloud(q * 1.25, 7);
    float th = mix(.66, .30, cover);
    cl = smoothstep(th, th + .24, d);
    vec2 to = normalize(S - vec2(X, Y) + 1e-4) * .09;
    float d2 = sky_cloud((q + vec2(to.x, -to.y)) * 1.25, 4);
    float lit = clamp(.55 + (d - d2) * 3.4, 0., 1.);
    vec3 cc = mix(C[3], C[4], lit);
    cc += C[5] * exp(-sd * 5.) * .30 * bright * lit;
    float thin = smoothstep(-.01, .12, Y);
    if (kind == 9) cc = mix(cc, C[3] * .9, smoothstep(.18, .6, Y) * .8) + C[4] * .22 * exp(-pow((X - S.x) / .34, 2.)) * smoothstep(.34, .02, Y);
    cl *= thin * mix(.86, .97, cover);
    col = mix(col + C[5] * disc * bright * mix(1., .9, night) + stars * (1. - cl), cc, cl);
  } else col += C[5] * disc * bright;
  if (kind == 9) {                                               // lightning, seldom
    float beat = floor(t / 7.), hit = step(.62, hash(vec2(beat, 3.))), a = fract(t / 7.) * 7.;
    float flash = hit * (exp(-a * 7.) + .6 * step(.18, a) * exp(-(a - .18) * 9.));
    float lx = (hash(vec2(beat, 9.)) - .5) * aspect * .7;
    float bolt = X - lx - (fbm(vec2(Y * 9., beat), 4) - .47) * .34 * smoothstep(H, 0., Y);
    col += vec3(.72, .82, 1.) * flash * (.20 * exp(-abs(X - lx) * 2.4) + smoothstep(.0032, 0., abs(bolt)) * step(0., Y) * 1.2 * night);
  }

  float P = pan * .0006;
  if (kind != 2 && kind != 3 && kind != 5) {
    vec2 uv = gl_FragCoord.xy / res;
    vec4 q = texture(ground, uv);
    vec3 haze = mix(C[2], C[6], .38) + C[5] * exp(-abs(X - S.x) * 2.2) * .10 * bright;
    vec3 sunlit = mix(C[5], C[4], .35) * mix(1.06, .92, night), shade = mix(C[1], mix(C[3], C[2], night * .7), .55) * mix(.86, 1.75, night);
    vec3 base;
    if (kind == 0 || kind == 11) { float snow = smoothstep(.22, .70, q.g); vec3 stone = mix(C[7], C[3], .34) * (.80 + q.g * .8); base = mix(stone, mix(vec3(.86), C[4] * .92, .4), snow); }
    else if (kind == 1) base = mix(C[7], C[6], .30 + q.g * .35) * 1.10;
    else if (kind == 4) base = mix(mix(C[7], vec3(.10, .24, .10), .4 * (1. - night)) * .78, mix(C[7], vec3(.52, .60, .24), .52 * (1. - night * .8)), q.g);
    else base = mix(C[7] * .72, mix(C[7], C[6], .55), q.g);
    float l = q.r;
    vec3 c = base * (shade * (.52 + .30 * l) * 1.25 + sunlit * pow(l, 1.15) * 1.08);
    c += sunlit * C[5] * pow(l, 5.) * .10;
    float mist = q.b;
    if (kind == 4 || kind == 7) mist = clamp(mist + .80 * smoothstep(.50, .74, fbm(vec2(X * 2.4 - drift * .02 - t * .004, Y * 9.), 5)) * smoothstep(.02, .5, q.b) * smoothstep(.26, .0, abs(Y - .02)), 0., 1.);
    c = mix(c, haze, min(mist + (kind == 4 ? .16 + .12 * (1. - night) : 0.), 1.) * mix(.90, .84, night));
    if (q.r < .006 && q.g > .99) {                                  // the lake keeps the light of the sky
      float dd = max(-Y, .002), z = 1. / (dd + .015);
      float w = fbm(vec2(X * z * .9, z * 2.1 - t * .045 - drift * .05), 5) - .48;
      float yy = clamp(dd * 1.05 + w * .10 * smoothstep(0., .2, dd), 0., 1.), vv = clamp(1. - yy / H, 0., 1.);
      c = vv < .66 ? mix(C[0], C[1], pow(vv / .66, 1.25)) : mix(C[1], C[2], smoothstep(.66, 1., vv));
      vec4 m = vec4(0.); for (int i = 0; i < 6; i++) { float s = (float(i) - 2.5) * (.0016 + dd * .030); m += texture(ground, vec2(uv.x + w * .012 + s * .25, clamp((1. - horizon) + dd + w * .02 + s, 0., 1.))) / 6.; }
      c = mix(c, mix(kind == 0 || kind == 11 ? mix(mix(C[7], C[3], .3), C[4] * .84, smoothstep(.22, .70, m.g)) * (.45 + .6 * m.r) : C[7], haze, .30 + m.b * .6), .74 * smoothstep(.35, 1., m.a) * step(m.g, .99));
      if (kind == 11) c += vec3(.08, .46, .30) * night * .34 * smoothstep(.5, .0, dd) * (.6 + w);
      c = mix(c, C[7], .12 + dd * .35);
      c += C[5] * exp(-pow((X - S.x) / (.03 + dd * .42), 2.)) * (smoothstep(-.02, .26, w + (noise(vec2(X * z * 5., z * 9. - t * .2)) - .5) * .20) * .62 + .06) * bright * mix(.8, .7, night);
    }
    col = mix(col, c, q.a);
    if (kind == 11) col += vec3(.10, .55, .36) * q.a * (.35 + .65 * q.r) * .16 * night;
    if (kind == 8) for (int i = 0; i < 30; i++) {
      float fi = float(i), big = hash(vec2(fi, 11.)), life = fract(t * (.03 + .03 * hash(vec2(fi, 2.))) + hash(vec2(fi, 5.)));
      vec2 e = vec2((hash(vec2(fi, 8.)) - .5) * aspect + .04 * sin(t * .4 + fi * 3.) * life, -.12 + life * .55);
      float ed = length(vec2(X, Y) - e), sz = mix(.0009, .0024, big * big);
      col += vec3(1., .46, .12) * (smoothstep(sz, 0., ed) * 1.5 + exp(-ed / sz * .55) * .28) * sin(life * 3.14) * mix(.35, 1., night);
    }
  } else if (kind == 2 || kind == 3) {
    float hx = X * 1.7 + seed * 6. + P, isle = .055 * crag(hx, seed, 6) * smoothstep(.42, .62, n1(hx * .5, seed + 4.)) - .004;
    col = mix(col, mix(C[6], C[2], .35), cut(isle - Y) * step(-.004, Y));
    if (Y < 0.) {
      float d = -Y, z = 1. / (d + .012);
      vec2 q = vec2(X * z * .55, z * .9);
      float w = fbm(vec2(q.x * 1.6, q.y * 2.6 - drift * .10 - t * .05), 5), w2 = fbm(vec2(q.x * 4.1 + 7., q.y * 7. - drift * .16 - t * .09), 5); w += (fbm(vec2(q.x * 11., q.y * 17. - t * .16), 4) - .47) * .34 * smoothstep(.05, .5, d);
      float deep = smoothstep(0., .42, d);
      vec3 c = mix(mix(C[2], C[6], .45), C[7], smoothstep(0., .16, d));
      c = mix(c, C[7] * .55, deep * .75);
      c += (w - .47) * mix(C[1], C[4], .4) * .55 * smoothstep(.0, .06, d);
      float path = exp(-pow((X - S.x) / (.035 + d * .55), 2.));
      float spark = smoothstep(.56, .74, w2 + (w - .5) * .5);
      c += C[5] * path * (spark * 1.1 + .10) * mix(1., .62, night) * bright;
      if (kind == 3) {
        float sx = X + seed, tide = .20 + .055 * sin(sx * 1.7 + 1.) + .02 * sin(sx * 5.) + .035 * (X / aspect) + .006 * sin(t * .5 + sx * 3.);
        float s = d - tide, foam = 0.;
        c = mix(c, mix(C[6], vec3(.45, .88, .84), .45) * mix(1., .35, night), smoothstep(-.17, 0., s) * .72);
        float zz = 1. / (d + .05), lace = fbm(vec2(X * zz * 5.5, zz * 16. + t * .03), 5), warp = (fbm(vec2(X * 5., t * .06 + 2.), 4) - .47) * .06;
        float s1 = s + warp * .5, holes = smoothstep(.40, .56, lace);
        foam = smoothstep(-.030, -.002, s1) * mix(.55, 1., holes);
        float s2 = s + .085 + warp * 1.6; foam += smoothstep(.020, 0., abs(s2)) * holes * .75 * smoothstep(.36, .58, fbm(vec2(X * 2.6 + 5., 3.), 3));
        s = s1;
        c = mix(c, C[4], clamp(foam, 0., 1.) * mix(.90, .50, night));
        vec3 sand = mix(vec3(.93, .80, .62), vec3(.17, .19, .25), night) * (1. + .10 * (fbm(vec2(X * 60. * z * .2, z * 9.), 3) - .5));
        sand = mix(mix(sand * .62, C[1], .30), sand, smoothstep(0., .075, s + (lace - .47) * .03));
        c = mix(c, sand, smoothstep(-.001, .003, s));
      }
      col = mix(col, c, cut(d));
    }
  } else if (kind == 5) {
    for (int i = 0; i < 4; i++) {
      float k = float(i) / 3., fi = float(i), lots = mix(25., 8.5, k), x = (X + P * (1. + k * 6.)) * lots + seed * 40. + fi * 13.;
      x += .55 * sin(x * .9 + fi) + .35 * sin(x * 2.3 + fi * 2.);                       // no two plots the same width
      float id = floor(x), u = fract(x), a = hash(vec2(id, fi + 2.)), b = hash(vec2(id, fi + 5.));
      float Xc = X - (u - .5) / lots, town = exp(-pow((Xc - (.5 - sun.x) * aspect * .7) / .62, 2.)), wide = mix(.62, .99, b), foot = mix(.015, -.17, k);
      float tall = mix(.10, .30, k) * (.16 + .84 * a * a) * (.45 + 1.15 * town) + mix(.02, .05, k);
      float body = step(abs(u - .5), wide * .5), crown = step(.5, b) * step(abs(u - .5), wide * .31), mast = step(.86, a) * step(abs(u - .5), .010 * lots / 8.);
      float h = mast > .5 ? 1.30 : crown > .5 ? 1.12 : body, in0 = body, d = h > 0. ? foot + tall * h - Y : -1.;
      if (d < -px) continue;
      vec3 c = mix(C[7], C[6], .90 - k * .82);
      float sideLit = smoothstep(.0, .9, (u - .5) * sign(S.x - X) + .5);
      c = c * mix(.80, 1.10, sideLit) * mix(.78, 1.20, hash(vec2(id, fi + 8.))) + C[5] * .07 * sideLit * (1. - night);
      c = mix(c, mix(C[6], C[2], .6), smoothstep(-.02, .26, d) * mix(.92, .42, k) + (1. - night) * mix(.0, .08, k) * smoothstep(0., .3, d));
      if (h <= 1. && in0 > .5) {
        vec2 cell = vec2((X + P * (1. + k * 6.)) * mix(300., 128., k) + id * 3.3, d * mix(210., 96., k)), w = fract(cell), ci = floor(cell);
        float pane = smoothstep(.16, .24, w.x) * smoothstep(.84, .76, w.x) * smoothstep(.22, .32, w.y) * smoothstep(.82, .72, w.y) * step(1., ci.y);
        float on = hash(ci + id * 7.3 + fi), lamp = step(mix(.95, .70, night), on) * mix(.45, 1., hash(ci + 3.));
        vec3 glow = mix(vec3(1., .74, .40), vec3(.80, .88, 1.), step(.86, hash(ci.yx + id)));
        c = mix(c, mix(c * mix(.80, .8, night) + C[1] * .16 * (1. - night), glow, lamp * mix(.25, .92, night)), pane * mix(.35, 1., k) * mix(.8, 1., night));
      }
      col = mix(col, c, cut(d));
    }
  }
  if (kind == 9) {                                               // rain in three depths
    float rain = 0.;
    for (int i = 0; i < 3; i++) { float s = 46. + float(i) * 38.; vec2 q = vec2(X * s + Y * s * .16, Y * s * .07 + t * (1.5 - float(i) * .25)); vec2 c = floor(q); float h = hash(c + float(i) * 17.); rain += step(.90, h) * smoothstep(.055, 0., abs(fract(q.x) - .5)) * smoothstep(0., .4, fract(q.y)) * smoothstep(1., .5, fract(q.y)) * (.55 - float(i) * .13); }
    col = mix(col, C[4], rain * .15);
  }

  float down = smoothstep(.02, 1., -Y / max(1. - H, .2));        // quiet towards the bottom, where work happens
  col = mix(col, col * mix(.94, .62, night), down);
  col += work * vec3(1., .45, .15) * exp(-pow(Y / .22, 2.)) * mix(.015, .05, night);
  col += (hash(gl_FragCoord.xy + fract(t) * 61.) - .5) / 200.;
  float peak = max(col.r, max(col.g, col.b)); if (peak > .92) { float k = .92 + .08 * (1. - exp(-(peak - .92) * 2.2)); col = mix(col * k / peak, vec3(k), clamp((peak - .92) * .55, 0., .8)); }
  o = vec4(clamp(col, 0., 1.), 1.);
}`;

const rgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255);

export class Land {
  constructor(canvas) {
    this.canvas = canvas;
    const gl = (this.gl = canvas.getContext("webgl2", { alpha: false, antialias: false, preserveDrawingBuffer: true, powerPreference: "low-power" }));
    this.v = { night: 0, drift: 0, pan: 0, work: 0, horizon: .5 };
    this.land = LANDS[0]; this.seed = 0; this.detail = 1;
    if (!gl) return;
    this.build();
    canvas.addEventListener("webglcontextlost", (e) => e.preventDefault());
    canvas.addEventListener("webglcontextrestored", () => { this.build(); this.dirty = true; });
    new ResizeObserver(() => this.size()).observe(canvas);
    document.addEventListener("visibilitychange", () => this.wake());
  }

  build() {
    const gl = this.gl;
    this.tracer = this.program(BAKE, ["res", "horizon", "seed", "sun", "kind"]);
    this.painter = this.program(FRAG, ["res", "A", "B", "night", "t", "drift", "pan", "horizon", "cover", "seed", "work", "sun", "kind", "ground"]);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    this.front = this.target(); this.back = this.target(); this.traced = "";
  }

  target() {
    const gl = this.gl, tex = gl.createTexture(), fb = gl.createFramebuffer();
    gl.bindTexture(gl.TEXTURE_2D, tex);
    for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
    return { tex, fb, w: 0, h: 0 };
  }

  /** Trace the ground a strip at a time, so even a large window never misses a frame. Resolves when it can be shown. */
  async trace(land, seed) {
    const gl = this.gl, c = this.canvas, h = this.v.horizon, key = [land.name, seed, c.width, c.height, h].join();
    if (this.traced === key || [2, 3, 5].includes(land.kind)) return true;
    const mine = (this.job = {}), b = this.back, strips = Math.max(8, Math.round(c.width * c.height / 130000));
    if (b.w !== c.width || b.h !== c.height) {
      gl.bindTexture(gl.TEXTURE_2D, b.tex); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, c.width, c.height, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
      gl.bindFramebuffer(gl.FRAMEBUFFER, b.fb); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, b.tex, 0);
      b.w = c.width; b.h = c.height;
    }
    this.tracing = true;
    for (let i = 0; i < strips; i++) {
      await new Promise(requestAnimationFrame);
      if (this.job !== mine) return false; // someone asked for another place; that trace carries on from here
      const { prog, at } = this.tracer, y0 = Math.floor(b.h * i / strips), y1 = Math.floor(b.h * (i + 1) / strips);
      gl.useProgram(prog); gl.bindFramebuffer(gl.FRAMEBUFFER, b.fb); gl.viewport(0, 0, b.w, b.h);
      gl.enable(gl.SCISSOR_TEST); gl.scissor(0, y0, b.w, y1 - y0);
      gl.uniform2f(at.res, b.w, b.h); gl.uniform1f(at.horizon, h); gl.uniform1f(at.seed, seed); gl.uniform2fv(at.sun, land.sun); gl.uniform1i(at.kind, land.kind);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      gl.disable(gl.SCISSOR_TEST); gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    }
    this.tracing = false; this.traced = key; [this.front, this.back] = [this.back, this.front];
    return true;
  }

  program(frag, names) {
    const gl = this.gl, prog = gl.createProgram();
    for (const [type, src] of [[gl.VERTEX_SHADER, VERT], [gl.FRAGMENT_SHADER, frag]]) {
      const sh = gl.createShader(type);
      gl.shaderSource(sh, src); gl.compileShader(sh);
      if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(sh));
      gl.attachShader(prog, sh);
    }
    gl.bindAttribLocation(prog, 0, "p"); gl.linkProgram(prog);
    return { prog, at: Object.fromEntries(names.map((n) => [n, gl.getUniformLocation(prog, n)])) };
  }

  size() {
    const c = this.canvas, k = Math.min(devicePixelRatio || 1, 2) * this.detail, w = Math.round(c.clientWidth * k), h = Math.round(c.clientHeight * k);
    if (!w || !h || !this.gl) return;
    if (c.width === w && c.height === h) return;
    c.width = w; c.height = h;
    if (!this.wanted) return;
    if (this.arrived) this.draw();
    clearTimeout(this.later); // while a window is being dragged the old ground is stretched; then it is traced afresh
    this.later = setTimeout(() => { const [land, seed] = this.wanted; this.going = ""; this.traced = ""; this.fresh = true; this.show(land, seed, 0); }, 140);
  }

  /** Night falls or lifts over `ms`. */
  dusk(night, ms) {
    if (still.matches || !ms) { this.turn = null; this.v.night = night; this.dirty = true; } else this.turn = { from: this.v.night, to: night, start: performance.now(), ms };
    this.wake();
  }
  working(on) { this.on = on; this.wake(); }
  scroll(px) { this.panTo = px; this.wake(); }
  /** Travel to another place: trace it out of sight, then dissolve into it. */
  async show(land, seed, ms = 700) {
    const key = [land.name, seed, this.v.horizon].join();
    if (!this.gl || key === (this.going || this.shown) && !this.fresh) return;
    this.fresh = false; this.going = key; this.wanted = [land, seed];
    if (!await this.trace(land, seed)) return;
    if (this.arrived && ms && !still.matches) {
      const veil = Object.assign(document.createElement("canvas"), { width: this.canvas.width, height: this.canvas.height, className: "veil" });
      this.draw(); veil.getContext("2d").drawImage(this.canvas, 0, 0);
      this.canvas.after(veil);
      veil.animate([{ opacity: 1 }, { opacity: 0 }], { duration: ms, easing: "ease-in-out", fill: "both" }).finished.then(() => veil.remove());
    }
    this.land = land; this.seed = seed; this.arrived = true; this.canvas.dataset.showing = land.name; this.going = ""; this.shown = key;
    this.draw(); this.canvas.dataset.ready = ""; this.wake();
  }

  wake() { if (!this.raf && !document.hidden && this.gl) this.raf = requestAnimationFrame((n) => this.tick(n)); }
  tick(now) {
    this.raf = 0;
    // A graphics chip that cannot keep up gets a softer landscape rather than a slow page.
    const gap = this.last ? now - this.last : 0;
    this.slow = this.tracing ? 0 : gap > 40 && gap < 900 ? (this.slow || 0) + 1 : Math.max(0, (this.slow || 0) - .2);
    if (this.slow > 10 && this.detail > .3) { this.detail *= .6; this.slow = 0; this.size(); }
    const v = this.v, dt = Math.min(.1, (now - (this.last || now)) / 1000);
    let go = !!this.dirty;
    if (this.turn) {
      const x = Math.min(1, (now - this.turn.start) / this.turn.ms), e = x < .5 ? 2 * x * x : 1 - (-2 * x + 2) ** 2 / 2;
      v.night = this.turn.from + (this.turn.to - this.turn.from) * e; go = true;
      if (x >= 1) this.turn = null;
    }
    if (this.panTo !== undefined && Math.abs(this.panTo - v.pan) > .4) { v.pan += (this.panTo - v.pan) * (1 - Math.exp(-dt * 9)); go = true; }
    // Weather is slow: thirty pictures a second is plenty, and leaves the rest of the frame to the page.
    const alive = !still.matches && (this.on || v.work > .01 || ["storm", "aurora", "ember", "sea", "beach"].includes(this.land.name));
    if (go || !alive || now - (this.drawn || 0) > 31) {
      if (alive) { const step = Math.min(.1, (now - (this.drawn || now)) / 1000); this.t = (this.t || 40) + step; v.work += ((this.on ? 1 : 0) - v.work) * (1 - Math.exp(-step * 1.6)); v.drift += step * v.work; go = true; }
      if (go) { this.draw(); this.drawn = now; }
    }
    this.dirty = false; this.last = now;
    if (alive || this.turn || (this.panTo !== undefined && Math.abs(this.panTo - v.pan) > .4)) this.wake(); else this.last = 0;
  }

  draw() {
    const { gl, v, land } = this, c = this.canvas, { prog, at } = this.painter;
    if (!c.width) return;
    gl.useProgram(prog); gl.bindTexture(gl.TEXTURE_2D, this.front.tex); gl.uniform1i(at.ground, 0);
    gl.viewport(0, 0, c.width, c.height);
    gl.uniform2f(at.res, c.width, c.height);
    gl.uniform3fv(at.A, land.day.flatMap(rgb)); gl.uniform3fv(at.B, land.night.flatMap(rgb));
    gl.uniform1f(at.night, v.night); gl.uniform1f(at.t, still.matches ? 40 : this.t || 40); gl.uniform1f(at.drift, v.drift); gl.uniform1f(at.pan, v.pan);
    gl.uniform1f(at.horizon, v.horizon); gl.uniform1f(at.cover, land.cover); gl.uniform1f(at.seed, this.seed); gl.uniform1f(at.work, v.work);
    gl.uniform2fv(at.sun, land.sun); gl.uniform1i(at.kind, land.kind);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }
}
