/** What a spectrum on the screen says: positions are read from the numbers on the axes, as a person would. */
import { PNG } from "pngjs";

/** Straight line through (value, pixel) of the axis numbers: value in ppm to CSS pixel of the page. */
function line(marks) {
  if (marks.length < 2) throw new Error("fewer than two numbers on the axis");
  const n = marks.length;
  const [sx, sy] = [marks.reduce((s, m) => s + m[0], 0), marks.reduce((s, m) => s + m[1], 0)];
  const slope =
    marks.reduce((s, m) => s + (m[0] - sx / n) * (m[1] - sy / n), 0) /
    marks.reduce((s, m) => s + (m[0] - sx / n) ** 2, 0);
  const at = ppm => sy / n + slope * (ppm - sx / n);
  const worst = Math.max(...marks.map(([v, p]) => Math.abs(at(v) - p)));
  if (worst > 1) throw new Error(`the numbers on the axis are not evenly spaced (${worst.toFixed(1)} px)`);
  return { at, perPixel: Math.abs(1 / slope), low: marks.at(-1)?.[0], high: marks[0]?.[0] };
}

/** Axes and area of the plot shown; `y` is missing for a 1D spectrum. */
export async function readPlot(page) {
  const found = await page.evaluate(() => {
    const area = document.querySelector(".plot-area")?.getBoundingClientRect();
    if (!area) return null;
    const axes = [...document.querySelectorAll(".plot svg.axis")].map(axis => ({
      side: axis.getBoundingClientRect().width > axis.getBoundingClientRect().height ? "x" : "y",
      marks: [...axis.querySelectorAll("g")]
        .map(g => ({
          text: g.querySelector("text")?.textContent,
          tick: g.querySelector("path")?.getBoundingClientRect(),
        }))
        .filter(m => m.text && m.tick)
        .map(m => [Number(m.text.replace("−", "-")), m.tick.left + m.tick.width / 2, m.tick.top + m.tick.height / 2]),
    }));
    return { area: { x: area.x, y: area.y, width: area.width, height: area.height }, axes };
  });
  if (!found) throw new Error("no spectrum on the screen");
  const x = found.axes.find(a => a.side === "x");
  const y = found.axes.find(a => a.side === "y");
  if (!x) throw new Error("no horizontal axis");
  return {
    area: found.area,
    x: line(x.marks.map(m => [m[0], m[1]])),
    y: y ? line(y.marks.map(m => [m[0], m[2]])) : null,
  };
}

export class Picture {
  constructor(png, scale) {
    this.png = png;
    this.scale = scale;
  }
  static async of(page, file) {
    const bytes = await page.screenshot(file ? { path: file, scale: "device" } : { scale: "device" });
    const png = PNG.sync.read(bytes);
    return new Picture(png, png.width / (await page.evaluate(() => innerWidth)));
  }
  /** Difference from the background of the plot at a device pixel, 0 to 255. */
  ink(px, py, background) {
    const at = (py * this.png.width + px) * 4;
    return Math.max(...[0, 1, 2].map(k => Math.abs(this.png.data[at + k] - background[k])));
  }
  colour(px, py) {
    const at = (Math.round(py) * this.png.width + Math.round(px)) * 4;
    return [...this.png.data.subarray(at, at + 3)];
  }
  /** Device pixels with ink inside a box given in CSS pixels. */
  marks(box, background, least = 60) {
    const s = this.scale;
    const found = [];
    for (let py = Math.max(0, Math.floor(box.y * s)); py < Math.min(this.png.height, (box.y + box.height) * s); py++)
      for (let px = Math.max(0, Math.floor(box.x * s)); px < Math.min(this.png.width, (box.x + box.width) * s); px++)
        if (this.ink(px, py, background) > least) found.push([(px + 0.5) / s, (py + 0.5) / s]);
    return found;
  }
  /** The colour most of the plot has. */
  background(area) {
    const count = new Map();
    for (let i = 1; i < 60; i++)
      for (let j = 1; j < 40; j++) {
        const c = this.colour(
          (area.x + (area.width * i) / 60) * this.scale,
          (area.y + (area.height * j) / 40) * this.scale,
        ).join();
        count.set(c, (count.get(c) ?? 0) + 1);
      }
    return [...count]
      .sort((a, b) => b[1] - a[1])[0][0]
      .split(",")
      .map(Number);
  }
}

/** Height at which most of the trace runs: the baseline. */
export function baseline(picture, area, background) {
  const tops = [];
  for (let i = 1; i < 80; i++) {
    const at = summitNear(picture, area, background, area.x + (area.width * i) / 80, 1);
    if (at) tops.push(at.y);
  }
  return tops.sort((a, b) => a - b)[tops.length >> 1];
}

/** Highest point of the trace within `reach` CSS pixels of a position in a 1D spectrum. */
export function summitNear(picture, area, background, x, reach) {
  const marks = picture.marks({ x: x - reach, y: area.y + 2, width: 2 * reach, height: area.height - 4 }, background);
  if (marks.length === 0) return null;
  const top = Math.min(...marks.map(m => m[1]));
  const summit = marks.filter(m => m[1] <= top + 1.5).map(m => m[0]);
  return { x: summit.reduce((a, b) => a + b, 0) / summit.length, y: top };
}
