/**
 * A 2D spectrum as contour lines without a graphics card: the two programs of `contours.ts`, step by step, on the processor.
 * For computers without WebGL, for a card that refuses, and for spectra longer than its largest texture. Slower, so it
 * draws fewer pixels on fine screens; every signal lies at the same place.
 */
import type { Look, Matrix, Painter, Window2D } from "./contours";

/** More than this many pixels are drawn at half the fineness, so that moving stays possible. */
const MOST_PIXELS = 700_000;

/** Which points of one axis lie under each pixel, as the shaders work it out. */
interface Reach {
  /** Place on the axis, clamped to it; NaN where the pixel lies outside the spectrum. */
  at: Float64Array;
  low: Int32Array;
  high: Int32Array;
}

function reach(from: number, to: number, pixels: number, size: number, level: number): Reach {
  const scale = Math.abs(to - from) / pixels;
  const [k, last] = [2 ** level, Math.max(size >> level, 1) - 1];
  const at = new Float64Array(pixels);
  const [low, high] = [new Int32Array(pixels), new Int32Array(pixels)];
  const inside = (i: number) => Math.min(Math.max(i, 0), last);
  for (let i = 0; i < pixels; i++) {
    const p = from + ((i + 0.5) / pixels) * (to - from);
    at[i] = p >= -0.5 && p <= size - 0.5 ? Math.min(Math.max(p, 0), size - 1) : Number.NaN;
    low[i] = inside(Math.floor((p - 0.5 * scale + 0.5) / k));
    high[i] = Math.max(low[i] as number, inside(Math.floor((p + 0.5 * scale + 0.499) / k)));
  }
  return { at, low, high };
}

/**
 * The value each pixel stands for, row after row from the top: magnified, interpolated between the points; reduced, the one
 * furthest from zero among all points below the pixel.
 */
export function valuesUnder(matrix: Matrix, window: Window2D, width: number, height: number): Float32Array {
  const { values } = matrix;
  const [columns, rows] = [matrix.width, matrix.height];
  const out = new Float32Array(width * height);
  const sx = Math.abs(window.right - window.left) / width;
  const sy = Math.abs(window.bottom - window.top) / height;
  const [least, most] = [Math.min(sx, sy), Math.max(sx, sy)];
  const along = (level: number) => [
    reach(window.left, window.right, width, columns, level),
    reach(window.top, window.bottom, height, rows, level),
  ];
  const [x, y] = along(0) as [Reach, Reach];

  const smooth = (px: number, py: number): number => {
    const [p, q] = [x.at[px] as number, y.at[py] as number];
    const [i, j] = [Math.floor(p), Math.floor(q)];
    const [i1, j1] = [Math.min(i + 1, columns - 1), Math.min(j + 1, rows - 1)];
    const [f, g] = [p - i, q - j];
    const above = (values[j * columns + i] as number) * (1 - f) + (values[j * columns + i1] as number) * f;
    const below = (values[j1 * columns + i] as number) * (1 - f) + (values[j1 * columns + i1] as number) * f;
    return above * (1 - g) + below * g;
  };

  // Reduced along one axis, magnified along the other.
  const mixed = (px: number, py: number): number => {
    const wide = sx > sy;
    const [long, across, pl, pa] = wide ? [x, y, px, py] : [y, x, py, px];
    const q = across.at[pa] as number;
    const i = Math.floor(q);
    const j = Math.min(i + 1, (wide ? rows : columns) - 1);
    let [a, b] = [0, 0];
    for (let k = long.low[pl] as number; k <= (long.high[pl] as number); k++) {
      const u = values[wide ? i * columns + k : k * columns + i] as number;
      const v = values[wide ? j * columns + k : k * columns + j] as number;
      if (Math.abs(u) > Math.abs(a)) a = u;
      if (Math.abs(v) > Math.abs(b)) b = v;
    }
    return a + (b - a) * (q - i);
  };

  const level = Math.min(Math.floor(Math.log2(Math.max(1, least))), matrix.levels.length - 1);
  const [cx, cy] = along(level) as [Reach, Reach];
  const across = Math.max(columns >> level, 1);
  const start = matrix.levels.slice(0, level).reduce((sum, [w, h]) => sum + w * h, 0);
  const extreme = (px: number, py: number): number => {
    let v = 0;
    for (let r = cy.low[py] as number; r <= (cy.high[py] as number); r++) {
      const row = start + r * across;
      for (let c = cx.low[px] as number; c <= (cx.high[px] as number); c++) {
        const w = values[row + c] as number;
        if (Math.abs(w) > Math.abs(v)) v = w;
      }
    }
    return v;
  };

  const share = Math.min(Math.max((most - 0.8) / 0.5, 0), 1);
  const value =
    most <= 0.8
      ? smooth
      : least <= 0.5
        ? mixed
        : share >= 1
          ? extreme
          : (px: number, py: number) => smooth(px, py) * (1 - share) + extreme(px, py) * share;
  for (let py = 0; py < height; py++) {
    if (Number.isNaN(y.at[py])) continue;
    for (let px = 0; px < width; px++) if (!Number.isNaN(x.at[px])) out[py * width + px] = value(px, py);
  }
  return out;
}

const step = (from: number, to: number, x: number) => {
  const t = Math.min(Math.max((x - from) / (to - from), 0), 1);
  return t * t * (3 - 2 * t);
};

/** Colours the pixels: a line where neighbours lie on different sides of a level. Returns red, green, blue, opacity. */
export function lines(under: Float32Array, width: number, height: number, look: Look, reduced: number, ratio: number) {
  const out = new Uint8ClampedArray(width * height * 4);
  const [thin, dash, growth] = [Math.max(1, ratio * 0.9), 3 * ratio, Math.log(look.factor)];
  const floor = look.base * Math.exp(-growth);
  // Height in steps above the lowest contour, never below -1.
  const steps = new Float32Array(under.length);
  for (let i = 0; i < under.length; i++) {
    const v = Math.abs(under[i] as number);
    steps[i] = v > floor ? Math.log(v / look.base) / growth : -1;
  }
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const i = y * width + x;
      const here = steps[i] as number;
      const up = (under[i] as number) >= 0;
      // At the edge a pixel is its own neighbour; one of the other sign lies below everything.
      const next = (j: number) => (steps[j] === -1 || (under[j] as number) >= 0 !== up ? -1 : (steps[j] as number));
      const l = next(x > 0 ? i - 1 : i);
      const r = next(x < width - 1 ? i + 1 : i);
      const u = next(y > 0 ? i - width : i);
      const d = next(y < height - 1 ? i + width : i);
      if (here === -1 && l === -1 && r === -1 && u === -1 && d === -1) continue;
      let opacity: number;
      if (look.areas) opacity = here >= 0 ? Math.min(0.24 + 0.045 * here, 0.6) : 0;
      else {
        const slope = Math.max(0.5 * Math.hypot(r - l, u - d), 1e-6);
        const nearest = Math.min(Math.max(Math.round(here), 0), look.count - 1);
        const line = 1 - step(thin * 0.5 - 0.5, thin * 0.5 + 0.5, Math.abs(here - nearest) / slope);
        const top = Math.min(Math.floor(here), look.count - 1);
        const inside = top >= 0 && top > Math.floor(Math.min(l, r, u, d)) ? 1 : 0;
        opacity = line * (1 - reduced) + inside * reduced;
      }
      // Broken lines for negative contours, counted from the lower edge as on the graphics card.
      if (!up && (x + height - y) % (dash * 2) > dash * 1.25) opacity *= 0.12;
      if (opacity <= 0) continue;
      const colour = up ? look.positive : look.negative;
      out[i * 4] = colour[0] * 255;
      out[i * 4 + 1] = colour[1] * 255;
      out[i * 4 + 2] = colour[2] * 255;
      out[i * 4 + 3] = opacity * 255;
    }
  }
  return out;
}

/** How far a view is reduced, 0 to 1: lines that lie closer than the pixels become edges of steps. */
export function reducedBy(window: Window2D, width: number, height: number): number {
  const scale = [Math.abs(window.right - window.left) / width, Math.abs(window.top - window.bottom) / height];
  return Math.min(...scale) <= 0.5 ? 0 : Math.min(1, Math.max(0, (Math.max(...scale) - 0.8) / 0.5));
}

export class Computed implements Painter {
  private readonly context: CanvasRenderingContext2D;
  private matrix: Matrix | null = null;

  constructor(private readonly canvas: HTMLCanvasElement) {
    const context = canvas.getContext("2d");
    if (!context) throw new Error("no canvas");
    this.context = context;
  }

  load(matrix: Matrix): void {
    this.matrix = matrix;
  }

  draw(window: Window2D, look: Look, width: number, height: number, ratio: number): void {
    const fine = width * height * ratio * ratio <= MOST_PIXELS ? ratio : 1;
    const w = Math.max(1, Math.round(width * fine));
    const h = Math.max(1, Math.round(height * fine));
    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w;
      this.canvas.height = h;
    }
    if (!this.matrix) return;
    const under = valuesUnder(this.matrix, window, w, h);
    const pixels = lines(under, w, h, look, reducedBy(window, w, h), fine);
    this.context.putImageData(new ImageData(pixels, w, h), 0, 0);
  }

  dispose(): void {
    this.matrix = null;
  }
}
