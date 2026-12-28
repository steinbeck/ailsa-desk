/** 2D spectrum as contour lines, computed per pixel in the fragment shader from an R32F texture. */
import type { Meta } from "./shell.ts";

const VERT = `#version 300 es
void main() { vec2 p = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 4.0 - 1.0; gl_Position = vec4(p, 0, 1); }`;

// uOrigin: data index at the lower left corner of the canvas, uScale: data points per device pixel.
const COMMON = `#version 300 es
precision highp float;
precision highp sampler2D;
uniform sampler2D uData;
uniform ivec2 uSize;
uniform vec2 uOrigin, uScale;
uniform float uBase, uStep, uCount, uWidth;
uniform bool uNaive; // for the counter-check only: plain nearest sampling, as without the pyramid

float bigger(float a, float b) { return abs(b) > abs(a) ? b : a; }

// Magnified: bilinear between the four neighbouring points (point i sits at coordinate i).
float smoothValue(vec2 p) {
  vec2 q = clamp(p, vec2(0), vec2(uSize - 1));
  ivec2 i = min(ivec2(q), uSize - 2);
  vec2 f = q - vec2(i);
  float a = texelFetch(uData, i, 0).r, b = texelFetch(uData, i + ivec2(1, 0), 0).r;
  float c = texelFetch(uData, i + ivec2(0, 1), 0).r, d = texelFetch(uData, i + ivec2(1, 1), 0).r;
  return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

// Minified: value of largest magnitude under the pixel, from the max-abs pyramid.
float extremeValue(vec2 p) {
  int lod = max(0, int(floor(log2(max(1.0, min(uScale.x, uScale.y))))));
  float k = float(1 << lod);
  ivec2 lim = max(uSize >> lod, ivec2(1)) - 1;
  ivec2 lo = clamp(ivec2(floor((p - 0.5 * uScale + 0.5) / k)), ivec2(0), lim);
  ivec2 hi = clamp(ivec2(floor((p + 0.5 * uScale + 0.499) / k)), ivec2(0), lim);
  hi = min(hi, lo + 15);
  float v = 0.0;
  for (int y = lo.y; y <= hi.y; y++) for (int x = lo.x; x <= hi.x; x++) v = bigger(v, texelFetch(uData, ivec2(x, y), lod).r);
  return v;
}

float height(vec2 frag) {
  vec2 p = uOrigin + frag * uScale;
  if (any(lessThan(p, vec2(-0.5))) || any(greaterThan(p, vec2(uSize) - 0.5))) return 0.0;
  float s = max(uScale.x, uScale.y), v;
  if (uNaive) v = texelFetch(uData, clamp(ivec2(p + 0.5), ivec2(0), uSize - 1), 0).r;
  else if (s <= 0.8) v = smoothValue(p);
  else if (s >= 1.3) v = extremeValue(p);
  else v = mix(smoothValue(p), extremeValue(p), (s - 0.8) / 0.5);
  return v;
}
// Height in contour steps above the lowest contour, never below -1.
float steps(float v) { return max(log(max(abs(v), 1e-30) / uBase) / uStep, -1.0); }
`;

// Method "derivative": one pass, slope from the screen derivatives. These are constant over blocks of 2 x 2 pixels.
const FRAG_ONE = COMMON + `
uniform vec3 uPos, uNeg;
out vec4 color;
void main() {
  float v = height(gl_FragCoord.xy), L = steps(v);
  float slope = max(length(vec2(dFdx(L), dFdy(L))), 1e-6);
  float n = clamp(round(L), 0.0, uCount - 1.0);
  float d = abs(L - n) / slope;
  float a = 1.0 - smoothstep(uWidth * 0.5 - 0.5, uWidth * 0.5 + 0.5, d);
  color = vec4((v > 0.0 ? uPos : uNeg) * a, a);
}`;

// Method "twopass", first pass: signed height per screen pixel into a float target. 0 cannot occur, |value| is steps + 2.
const FRAG_HEIGHT = COMMON + `
out float value;
void main() { float v = height(gl_FragCoord.xy); value = (v < 0.0 ? -1.0 : 1.0) * (steps(v) + 2.0); }`;

// Second pass: compare each pixel with its four real neighbours.
const FRAG_LINES = `#version 300 es
precision highp float;
precision highp sampler2D;
uniform sampler2D uHeight;
uniform float uCount, uWidth, uMinified;
uniform vec3 uPos, uNeg;
out vec4 color;
ivec2 here, last;
float side;
float at(int x, int y) { float h = texelFetch(uHeight, clamp(here + ivec2(x, y), ivec2(0), last), 0).r; return h * side > 0.0 ? abs(h) - 2.0 : -1.0; }
void main() {
  here = ivec2(gl_FragCoord.xy); last = textureSize(uHeight, 0) - 1;
  float h = texelFetch(uHeight, here, 0).r;
  side = sign(h);
  float L = abs(h) - 2.0, l = at(-1, 0), r = at(1, 0), d = at(0, -1), u = at(0, 1);
  // Magnified: smooth line at the exact height, slope from central differences.
  float slope = max(0.5 * length(vec2(r - l, u - d)), 1e-6), n = clamp(round(L), 0.0, uCount - 1.0);
  float smoothLine = 1.0 - smoothstep(uWidth * 0.5 - 0.5, uWidth * 0.5 + 0.5, abs(L - n) / slope);
  // Minified: the pixels just inside a contour. A peak of a single pixel is its own contour.
  float lowest = min(min(l, r), min(u, d)), top = min(floor(L), uCount - 1.0);
  float inside = top >= 0.0 && top > floor(lowest) ? 1.0 : 0.0;
  float a = mix(smoothLine, inside, uMinified);
  color = vec4((side > 0.0 ? uPos : uNeg) * a, a);
}`;

export interface View { cx: number; cy: number; sx: number; sy: number } // centre (data index) and data points per CSS pixel

export class Contours {
  gl: WebGL2RenderingContext;
  view: View = { cx: 0, cy: 0, sx: 1, sy: 1 };
  base = 1; factor = 1.3; count = 24;
  naive = false; cssW = 1; cssH = 1;
  meta: Meta | null = null;
  colors: [number[], number[]] = [[0, 0, 0], [1, 0, 0]];
  method: "twopass" | "derivative" = "twopass";
  private programs: Record<string, { p: WebGLProgram; u: Record<string, WebGLUniformLocation | null> }> = {};
  private data: WebGLTexture | null = null;
  private target: { fb: WebGLFramebuffer; tex: WebGLTexture; w: number; h: number } | null = null;
  private timer: any;
  gpuMs: number[] = [];
  private pending: WebGLQuery[] = [];

  constructor(public canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl2", { alpha: true, antialias: false, depth: false, premultipliedAlpha: true, powerPreference: "high-performance" });
    if (!gl) throw new Error("WebGL2 is not available");
    this.gl = gl;
    const build = (frag: string) => {
      const p = gl.createProgram()!;
      for (const [t, src] of [[gl.VERTEX_SHADER, VERT], [gl.FRAGMENT_SHADER, frag]] as const) {
        const sh = gl.createShader(t)!;
        gl.shaderSource(sh, src); gl.compileShader(sh);
        if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(sh) ?? "shader");
        gl.attachShader(p, sh);
      }
      gl.linkProgram(p);
      if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p) ?? "link");
      const u: Record<string, WebGLUniformLocation | null> = {};
      for (let i = 0; i < gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i++) { const n = gl.getActiveUniform(p, i)!.name; u[n] = gl.getUniformLocation(p, n); }
      return { p, u };
    };
    this.programs.one = build(FRAG_ONE);
    if (gl.getExtension("EXT_color_buffer_float")) { this.programs.height = build(FRAG_HEIGHT); this.programs.lines = build(FRAG_LINES); }
    else this.method = "derivative";
    gl.bindVertexArray(gl.createVertexArray());
    this.timer = gl.getExtension("EXT_disjoint_timer_query_webgl2");
  }

  load(meta: Meta, data: ArrayBuffer): number {
    const gl = this.gl, t0 = performance.now(), f = new Float32Array(data);
    if (this.data) gl.deleteTexture(this.data);
    this.data = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, this.data);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
    gl.texStorage2D(gl.TEXTURE_2D, meta.levels.length, gl.R32F, meta.x.n, meta.y.n);
    let at = 0;
    meta.levels.forEach(([w, h], i) => { gl.texSubImage2D(gl.TEXTURE_2D, i, 0, 0, w, h, gl.RED, gl.FLOAT, f, at); at += w * h; });
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST_MIPMAP_NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    const e = gl.getError(); if (e) throw new Error(`WebGL error ${e} while uploading`);
    this.meta = meta;
    return performance.now() - t0;
  }

  /** CSS pixel of a data index, relative to the canvas. F1 grows downwards in ppm, so the y index runs upwards. */
  toPx(ix: number, iy: number): [number, number] {
    const { cx, cy, sx, sy } = this.view;
    return [this.cssW / 2 + (ix - cx) / sx, this.cssH / 2 - (iy - cy) / sy];
  }
  toIndex(px: number, py: number): [number, number] {
    const { cx, cy, sx, sy } = this.view;
    return [cx + (px - this.cssW / 2) * sx, cy - (py - this.cssH / 2) * sy];
  }

  measure() { ({ width: this.cssW, height: this.cssH } = this.canvas.getBoundingClientRect()); }

  draw() {
    const gl = this.gl, m = this.meta, c = this.canvas;
    // The plot area may have a fractional size. Everything uses the exact size, or zooming drifts away from the pointer.
    this.measure();
    const dpr = devicePixelRatio, w = Math.round(this.cssW * dpr), h = Math.round(this.cssH * dpr);
    if (c.width !== w || c.height !== h) { c.width = w; c.height = h; }
    gl.viewport(0, 0, w, h); gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT);
    if (!m) return;
    const { cx, cy, sx, sy } = this.view, two = this.method === "twopass";
    const use = (name: string) => { const { p, u } = this.programs[name]; gl.useProgram(p); return u; };
    const common = (u: Record<string, WebGLUniformLocation | null>) => {
      gl.uniform2i(u.uSize, m.x.n, m.y.n);
      gl.uniform2f(u.uScale, (sx * this.cssW) / w, (sy * this.cssH) / h);
      gl.uniform2f(u.uOrigin, cx - (this.cssW / 2) * sx, cy - (this.cssH / 2) * sy);
      gl.uniform1f(u.uBase, this.base); gl.uniform1f(u.uStep, Math.log(this.factor)); gl.uniform1i(u.uNaive, this.naive ? 1 : 0);
    };
    const ink = (u: Record<string, WebGLUniformLocation | null>) => { gl.uniform1f(u.uCount, this.count); gl.uniform1f(u.uWidth, Math.max(1, dpr * 0.9)); gl.uniform3fv(u.uPos, this.colors[0]); gl.uniform3fv(u.uNeg, this.colors[1]); };
    let q: WebGLQuery | null = null;
    if (this.timer && this.pending.length < 4) { q = gl.createQuery()!; gl.beginQuery(this.timer.TIME_ELAPSED_EXT, q); }
    gl.bindTexture(gl.TEXTURE_2D, this.data);
    if (two) {
      if (this.target?.w !== w || this.target.h !== h) {
        if (this.target) { gl.deleteTexture(this.target.tex); gl.deleteFramebuffer(this.target.fb); }
        const tex = gl.createTexture()!, fb = gl.createFramebuffer()!;
        gl.bindTexture(gl.TEXTURE_2D, tex); gl.texStorage2D(gl.TEXTURE_2D, 1, gl.R32F, w, h);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
        gl.bindFramebuffer(gl.FRAMEBUFFER, fb); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
        this.target = { fb, tex, w, h }; gl.bindTexture(gl.TEXTURE_2D, this.data);
      }
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.target.fb); common(use("height")); gl.drawArrays(gl.TRIANGLES, 0, 3);
      gl.bindFramebuffer(gl.FRAMEBUFFER, null); gl.bindTexture(gl.TEXTURE_2D, this.target.tex);
      const u = use("lines"); ink(u); gl.uniform1f(u.uMinified, Math.min(1, Math.max(0, (Math.max((sx * this.cssW) / w, (sy * this.cssH) / h) - 0.8) / 0.5)));
      gl.drawArrays(gl.TRIANGLES, 0, 3); gl.bindTexture(gl.TEXTURE_2D, this.data);
    } else { const u = use("one"); common(u); ink(u); gl.drawArrays(gl.TRIANGLES, 0, 3); }
    if (q) { gl.endQuery(this.timer.TIME_ELAPSED_EXT); this.pending.push(q); }
    while (this.pending.length && gl.getQueryParameter(this.pending[0], gl.QUERY_RESULT_AVAILABLE)) {
      const d = this.pending.shift()!; this.gpuMs.push(gl.getQueryParameter(d, gl.QUERY_RESULT) / 1e6); gl.deleteQuery(d);
    }
  }

  renderer() {
    const gl = this.gl, e = gl.getExtension("WEBGL_debug_renderer_info");
    return { renderer: String(gl.getParameter(e ? e.UNMASKED_RENDERER_WEBGL : gl.RENDERER)), vendor: String(gl.getParameter(e ? e.UNMASKED_VENDOR_WEBGL : gl.VENDOR)), version: String(gl.getParameter(gl.VERSION)), maxTexture: gl.getParameter(gl.MAX_TEXTURE_SIZE) as number, gpuTimer: !!this.timer };
  }
}
