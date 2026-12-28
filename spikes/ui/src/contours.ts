/** 2D spectrum as contour lines, computed per pixel in the fragment shader from an R32F texture. */
import type { Meta } from "./shell.ts";

const VERT = `#version 300 es
void main() { vec2 p = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 4.0 - 1.0; gl_Position = vec4(p, 0, 1); }`;

// uOrigin: data index at the lower left corner of the canvas, uScale: data points per device pixel.
const FRAG = `#version 300 es
precision highp float;
precision highp sampler2D;
uniform sampler2D uData;
uniform ivec2 uSize;
uniform vec2 uOrigin, uScale;
uniform float uBase, uStep, uCount, uWidth;
uniform vec3 uPos, uNeg;
out vec4 color;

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

void main() {
  vec2 p = uOrigin + gl_FragCoord.xy * uScale;
  if (any(lessThan(p, vec2(-0.5))) || any(greaterThan(p, vec2(uSize) - 0.5))) discard;
  float s = max(uScale.x, uScale.y), v;
  if (s <= 0.8) v = smoothValue(p);
  else if (s >= 1.3) v = extremeValue(p);
  else v = mix(smoothValue(p), extremeValue(p), (s - 0.8) / 0.5);
  float L = max(log(max(abs(v), 1e-30) / uBase) / uStep, -1.0);
  float slope = max(length(vec2(dFdx(L), dFdy(L))), 1e-6);
  float n = clamp(round(L), 0.0, uCount - 1.0);
  float d = abs(L - n) / slope;
  float a = 1.0 - smoothstep(uWidth * 0.5 - 0.5, uWidth * 0.5 + 0.5, d);
  color = vec4((v > 0.0 ? uPos : uNeg) * a, a);
}`;

export interface View { cx: number; cy: number; sx: number; sy: number } // centre (data index) and data points per CSS pixel

export class Contours {
  gl: WebGL2RenderingContext;
  view: View = { cx: 0, cy: 0, sx: 1, sy: 1 };
  base = 1; factor = 1.3; count = 24;
  meta: Meta | null = null;
  colors: [number[], number[]] = [[0, 0, 0], [1, 0, 0]];
  private u: Record<string, WebGLUniformLocation | null> = {};
  private timer: any;
  gpuMs: number[] = [];
  private pending: WebGLQuery[] = [];

  constructor(public canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl2", { alpha: true, antialias: false, depth: false, premultipliedAlpha: true, powerPreference: "high-performance" });
    if (!gl) throw new Error("WebGL2 is not available");
    this.gl = gl;
    const prog = gl.createProgram()!;
    for (const [t, s] of [[gl.VERTEX_SHADER, VERT], [gl.FRAGMENT_SHADER, FRAG]] as const) {
      const sh = gl.createShader(t)!;
      gl.shaderSource(sh, s); gl.compileShader(sh);
      if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(sh) ?? "shader");
      gl.attachShader(prog, sh);
    }
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(prog) ?? "link");
    gl.useProgram(prog);
    for (const n of ["uSize", "uOrigin", "uScale", "uBase", "uStep", "uCount", "uWidth", "uPos", "uNeg"]) this.u[n] = gl.getUniformLocation(prog, n);
    gl.bindVertexArray(gl.createVertexArray());
    this.timer = gl.getExtension("EXT_disjoint_timer_query_webgl2");
  }

  load(meta: Meta, data: ArrayBuffer): number {
    const gl = this.gl, t0 = performance.now(), f = new Float32Array(data);
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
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
    return [this.canvas.clientWidth / 2 + (ix - cx) / sx, this.canvas.clientHeight / 2 - (iy - cy) / sy];
  }
  toIndex(px: number, py: number): [number, number] {
    const { cx, cy, sx, sy } = this.view;
    return [cx + (px - this.canvas.clientWidth / 2) * sx, cy - (py - this.canvas.clientHeight / 2) * sy];
  }

  draw() {
    const gl = this.gl, m = this.meta, c = this.canvas;
    const dpr = devicePixelRatio, w = Math.round(c.clientWidth * dpr), h = Math.round(c.clientHeight * dpr);
    if (c.width !== w || c.height !== h) { c.width = w; c.height = h; }
    gl.viewport(0, 0, w, h); gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT);
    if (!m) return;
    const { cx, cy, sx, sy } = this.view, u = this.u;
    gl.uniform2i(u.uSize, m.x.n, m.y.n);
    gl.uniform2f(u.uScale, sx / dpr, sy / dpr);
    gl.uniform2f(u.uOrigin, cx - (w / 2 / dpr) * sx, cy - (h / 2 / dpr) * sy);
    gl.uniform1f(u.uBase, this.base); gl.uniform1f(u.uStep, Math.log(this.factor)); gl.uniform1f(u.uCount, this.count);
    gl.uniform1f(u.uWidth, Math.max(1, dpr * 0.9));
    gl.uniform3fv(u.uPos, this.colors[0]); gl.uniform3fv(u.uNeg, this.colors[1]);
    let q: WebGLQuery | null = null;
    if (this.timer && this.pending.length < 4) { q = gl.createQuery()!; gl.beginQuery(this.timer.TIME_ELAPSED_EXT, q); }
    gl.drawArrays(gl.TRIANGLES, 0, 3);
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
