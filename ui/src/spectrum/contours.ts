/**
 * A 2D spectrum as contour lines, computed for every pixel on the graphics card from the matrix itself, so that the
 * contour level can change continuously.
 *
 * Magnified, the matrix is interpolated between its points. Reduced, each pixel shows the value of largest magnitude
 * under it, taken from a pyramid, so that no peak disappears. A first pass writes the height of each pixel, a second one
 * draws a line where neighbouring pixels lie on different sides of a level. Negative contours are broken lines.
 */

const VERTEX = `#version 300 es
void main() { vec2 p = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 4.0 - 1.0; gl_Position = vec4(p, 0, 1); }`;

const HEIGHT = `#version 300 es
precision highp float;
precision highp sampler2D;
uniform sampler2D uData;
uniform ivec2 uSize;
uniform vec2 uOrigin, uScale; // matrix index at the lower left corner, points per device pixel (negative: mirrored)
uniform float uBase, uStep;
out float value;

float bigger(float a, float b) { return abs(b) > abs(a) ? b : a; }

float smoothValue(vec2 p) {
  vec2 q = clamp(p, vec2(0), vec2(uSize - 1));
  ivec2 i = clamp(ivec2(q), ivec2(0), max(uSize - 2, ivec2(0)));
  vec2 f = q - vec2(i);
  ivec2 j = min(i + 1, uSize - 1);
  float a = texelFetch(uData, i, 0).r, b = texelFetch(uData, ivec2(j.x, i.y), 0).r;
  float c = texelFetch(uData, ivec2(i.x, j.y), 0).r, d = texelFetch(uData, j, 0).r;
  return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

float extremeValue(vec2 p, vec2 scale) {
  int lod = max(0, int(floor(log2(max(1.0, min(scale.x, scale.y))))));
  float k = float(1 << lod);
  ivec2 lim = max(uSize >> lod, ivec2(1)) - 1;
  ivec2 lo = clamp(ivec2(floor((p - 0.5 * scale + 0.5) / k)), ivec2(0), lim);
  ivec2 hi = clamp(ivec2(floor((p + 0.5 * scale + 0.499) / k)), ivec2(0), lim);
  // A spectrum with far more columns than rows has many points along one axis under a pixel and few along the other.
  hi = min(hi, lo + 255);
  float v = 0.0;
  for (int y = lo.y; y <= hi.y; y++) for (int x = lo.x; x <= hi.x; x++) v = bigger(v, texelFetch(uData, ivec2(x, y), lod).r);
  return v;
}

// Reduced along one axis and magnified along the other, as an HMBC with few rows usually is: the largest value along the
// first, interpolated along the second.
float mixedValue(vec2 p, vec2 scale) {
  bool wide = scale.x > scale.y;
  float across = clamp(wide ? p.y : p.x, 0.0, float((wide ? uSize.y : uSize.x) - 1));
  float width = wide ? scale.x : scale.y, middle = wide ? p.x : p.y;
  int most = (wide ? uSize.x : uSize.y) - 1;
  int lo = clamp(int(floor(middle - 0.5 * width + 0.5)), 0, most), hi = clamp(int(floor(middle + 0.5 * width + 0.499)), lo, min(most, lo + 255));
  int i = int(across), j = min(i + 1, (wide ? uSize.y : uSize.x) - 1);
  float a = 0.0, b = 0.0;
  for (int k = lo; k <= hi; k++) {
    a = bigger(a, texelFetch(uData, wide ? ivec2(k, i) : ivec2(i, k), 0).r);
    b = bigger(b, texelFetch(uData, wide ? ivec2(k, j) : ivec2(j, k), 0).r);
  }
  return mix(a, b, across - float(i));
}

void main() {
  vec2 p = uOrigin + gl_FragCoord.xy * uScale, scale = abs(uScale);
  float v = 0.0;
  if (all(greaterThanEqual(p, vec2(-0.5))) && all(lessThanEqual(p, vec2(uSize) - 0.5))) {
    float s = max(scale.x, scale.y);
    if (s <= 0.8) v = smoothValue(p);
    else if (min(scale.x, scale.y) <= 0.5) v = mixedValue(p, scale);
    else if (s >= 1.3) v = extremeValue(p, scale);
    else v = mix(smoothValue(p), extremeValue(p, scale), (s - 0.8) / 0.5);
  }
  // Height in steps above the lowest contour, never below -1; stored as steps + 2 with the sign of the value.
  float steps = max(log(max(abs(v), 1e-30) / uBase) / uStep, -1.0);
  value = (v < 0.0 ? -1.0 : 1.0) * (steps + 2.0);
}`;

const LINES = `#version 300 es
precision highp float;
precision highp sampler2D;
uniform sampler2D uHeight;
uniform float uCount, uWidth, uReduced, uDash, uAreas;
uniform vec3 uPositive, uNegative;
out vec4 colour;
ivec2 here, last;
float side;
float at(int x, int y) {
  float h = texelFetch(uHeight, clamp(here + ivec2(x, y), ivec2(0), last), 0).r;
  return h * side > 0.0 ? abs(h) - 2.0 : -1.0;
}
void main() {
  here = ivec2(gl_FragCoord.xy); last = textureSize(uHeight, 0) - 1;
  float h = texelFetch(uHeight, here, 0).r;
  side = sign(h);
  float L = abs(h) - 2.0, l = at(-1, 0), r = at(1, 0), d = at(0, -1), u = at(0, 1);
  float slope = max(0.5 * length(vec2(r - l, u - d)), 1e-6), n = clamp(round(L), 0.0, uCount - 1.0);
  float line = 1.0 - smoothstep(uWidth * 0.5 - 0.5, uWidth * 0.5 + 0.5, abs(L - n) / slope);
  float lowest = min(min(l, r), min(u, d)), top = min(floor(L), uCount - 1.0);
  float inside = top >= 0.0 && top > floor(lowest) ? 1.0 : 0.0;
  float a = mix(line, inside, uReduced);
  // As areas: a pale surface that gets denser with height, without lines.
  if (uAreas > 0.5) a = L >= 0.0 ? min(0.24 + 0.045 * L, 0.6) : 0.0;
  // Broken lines for negative contours: gaps along both screen directions.
  if (side < 0.0 && mod(gl_FragCoord.x + gl_FragCoord.y, uDash * 2.0) > uDash * 1.25) a *= 0.12;
  colour = vec4((side > 0.0 ? uPositive : uNegative) * a, a);
}`;

export interface Matrix {
  /** Points along the horizontal and the vertical axis. */
  width: number;
  height: number;
  /**
   * Size of each level of the pyramid, the matrix itself first. WebGL takes only halves, rounded down, until both sides are 1;
   * the core makes them so (`spectro_dsp::view::pyramid`).
   */
  levels: [number, number][];
  values: Float32Array;
}

/** Which part of the matrix fills the area, as matrix indices at its edges. */
export interface Window2D {
  left: number;
  right: number;
  top: number;
  bottom: number;
}

export interface Look {
  /** Lowest contour in units of the data; the next ones follow by `factor`. */
  base: number;
  factor: number;
  count: number;
  positive: [number, number, number];
  negative: [number, number, number];
  /** Pale areas instead of lines, to lie under another spectrum. */
  areas?: boolean;
}

type Uniforms = Record<string, WebGLUniformLocation | null>;
interface Program {
  program: WebGLProgram;
  uniforms: Uniforms;
}

/** Draws a spectrum into its canvas: the graphics card here, the processor in `computed.ts`. */
export interface Painter {
  /** Throws if it cannot show this spectrum. */
  load(matrix: Matrix): void;
  draw(window: Window2D, look: Look, width: number, height: number, ratio: number): void;
  dispose(): void;
}

export class Contours implements Painter {
  readonly canvas: HTMLCanvasElement | OffscreenCanvas;
  private readonly gl: WebGL2RenderingContext;
  private readonly heights: Program;
  private readonly lines: Program;
  private data: WebGLTexture | null = null;
  private size: [number, number] = [0, 0];
  private target: { frame: WebGLFramebuffer; texture: WebGLTexture; width: number; height: number } | null = null;

  /** Throws if the graphics card or its driver cannot do it; the caller then shows a computed picture. */
  constructor(canvas: HTMLCanvasElement | OffscreenCanvas) {
    const gl = canvas.getContext("webgl2", {
      alpha: true,
      antialias: false,
      depth: false,
      powerPreference: "high-performance",
    }) as WebGL2RenderingContext | null;
    if (!gl) throw new Error("WebGL2 is not available");
    if (!gl.getExtension("EXT_color_buffer_float")) throw new Error("float targets are not available");
    this.canvas = canvas;
    this.gl = gl;
    this.heights = this.build(HEIGHT);
    this.lines = this.build(LINES);
    gl.bindVertexArray(gl.createVertexArray());
  }

  private build(fragment: string): Program {
    const gl = this.gl;
    const program = gl.createProgram();
    for (const [kind, source] of [
      [gl.VERTEX_SHADER, VERTEX],
      [gl.FRAGMENT_SHADER, fragment],
    ] as const) {
      const shader = gl.createShader(kind);
      if (!shader) throw new Error("no shader");
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader) ?? "shader");
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program) ?? "link");
    const uniforms: Uniforms = {};
    for (let i = 0; i < gl.getProgramParameter(program, gl.ACTIVE_UNIFORMS); i++) {
      const name = gl.getActiveUniform(program, i)?.name;
      if (name) uniforms[name] = gl.getUniformLocation(program, name);
    }
    return { program, uniforms };
  }

  load(matrix: Matrix): void {
    const gl = this.gl;
    const most = gl.getParameter(gl.MAX_TEXTURE_SIZE) as number;
    if (matrix.width > most || matrix.height > most)
      throw new Error(`${matrix.width} x ${matrix.height} points, the graphics card takes ${most} along a side`);
    if (this.data) gl.deleteTexture(this.data);
    this.data = null;
    this.data = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, this.data);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
    gl.texStorage2D(gl.TEXTURE_2D, matrix.levels.length, gl.R32F, matrix.width, matrix.height);
    let at = 0;
    matrix.levels.forEach(([w, h], level) => {
      gl.texSubImage2D(gl.TEXTURE_2D, level, 0, 0, w, h, gl.RED, gl.FLOAT, matrix.values, at);
      at += w * h;
    });
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST_MIPMAP_NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    this.size = [matrix.width, matrix.height];
    const error = gl.getError();
    if (error || gl.isContextLost())
      throw new Error(`the graphics card refused ${matrix.width} x ${matrix.height} points (${error})`);
  }

  private frame(width: number, height: number): WebGLTexture {
    const gl = this.gl;
    if (this.target?.width !== width || this.target.height !== height) {
      if (this.target) {
        gl.deleteTexture(this.target.texture);
        gl.deleteFramebuffer(this.target.frame);
      }
      const texture = gl.createTexture();
      const frame = gl.createFramebuffer();
      gl.bindTexture(gl.TEXTURE_2D, texture);
      gl.texStorage2D(gl.TEXTURE_2D, 1, gl.R32F, width, height);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
      gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, texture, 0);
      this.target = { frame, texture, width, height };
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.target.frame);
    return this.target.texture;
  }

  draw(window: Window2D, look: Look, width: number, height: number, ratio: number): void {
    const gl = this.gl;
    const w = Math.max(1, Math.round(width * ratio));
    const h = Math.max(1, Math.round(height * ratio));
    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w;
      this.canvas.height = h;
    }
    gl.viewport(0, 0, w, h);
    if (!this.data) return;
    // The lower left corner of the canvas is the origin of the graphics card.
    const scale: [number, number] = [(window.right - window.left) / w, (window.top - window.bottom) / h];
    const heights = this.frame(w, h);
    gl.useProgram(this.heights.program);
    gl.bindTexture(gl.TEXTURE_2D, this.data);
    gl.uniform2i(this.heights.uniforms["uSize"] ?? null, ...this.size);
    gl.uniform2f(this.heights.uniforms["uScale"] ?? null, ...scale);
    gl.uniform2f(this.heights.uniforms["uOrigin"] ?? null, window.left, window.bottom);
    gl.uniform1f(this.heights.uniforms["uBase"] ?? null, look.base);
    gl.uniform1f(this.heights.uniforms["uStep"] ?? null, Math.log(look.factor));
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.useProgram(this.lines.program);
    gl.bindTexture(gl.TEXTURE_2D, heights);
    const [least, most] = [Math.min(...scale.map(Math.abs)), Math.max(...scale.map(Math.abs))];
    const reduced = least <= 0.5 ? 0 : Math.min(1, Math.max(0, (most - 0.8) / 0.5));
    gl.uniform1f(this.lines.uniforms["uReduced"] ?? null, reduced);
    gl.uniform1f(this.lines.uniforms["uCount"] ?? null, look.count);
    gl.uniform1f(this.lines.uniforms["uWidth"] ?? null, Math.max(1, ratio * 0.9));
    gl.uniform1f(this.lines.uniforms["uDash"] ?? null, 3 * ratio);
    gl.uniform1f(this.lines.uniforms["uAreas"] ?? null, look.areas ? 1 : 0);
    gl.uniform3f(this.lines.uniforms["uPositive"] ?? null, ...look.positive);
    gl.uniform3f(this.lines.uniforms["uNegative"] ?? null, ...look.negative);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  dispose(): void {
    this.gl.getExtension("WEBGL_lose_context")?.loseContext();
  }
}

/** Draws a map of four points, so that the graphics card translates the programs above. See `warm.ts`. */
export function drawOnce(canvas: OffscreenCanvas): void {
  const contours = new Contours(canvas);
  contours.load({ width: 2, height: 2, levels: [[2, 2]], values: new Float32Array([0, 1, 2, 3]) });
  const look: Look = { base: 0.5, factor: 1.4, count: 4, positive: [0, 0, 0], negative: [0, 0, 0] };
  contours.draw({ left: -0.5, right: 1.5, top: -0.5, bottom: 1.5 }, look, 16, 16, 1);
  contours.dispose();
}
