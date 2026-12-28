import { expect, test } from "vitest";
import { latest } from "../src/core/latest";
import type { DimRecipe } from "../src/generated/DimRecipe";
import type { Range } from "../src/generated/Range";
import type { Spectrum } from "../src/generated/Spectrum";
import type { SpectrumData } from "../src/spectrum/data";
import { coveredBy, multipletName, protonsOf, readCouplings, runningArea } from "../src/spectrum/integral";
import { common, grouped, tellingNames } from "../src/spectrum/layers";
import { fitted } from "../src/spectrum/other";
import { pivoted, turned } from "../src/spectrum/phase";
import { nearestTop, nearestTop2D } from "../src/spectrum/place";
import { type Axis, whole } from "../src/spectrum/scale";
import { spread } from "../src/spectrum/spread";
import { readElements } from "../src/workbench/elements";

const axis = (size: number, first: number, step: number): Axis => ({ size, first, step, nucleus: "1H", unit: "ppm" });

test("another pivot leaves the phase of every point as it was", () => {
  const d: DimRecipe = { window: { shape: "none" }, size: 8, phase0: 20, phase1: 170, pivot: 0.2, magnitude: false };
  const e = pivoted(d, 0.9);
  for (const x of [0, 0.3, 1]) {
    const [a, b] = [d, e].map(r => r.phase0 + r.phase1 * (x - r.pivot)) as [number, number];
    expect(turned(a - b + 0)).toBeCloseTo(0, 9);
  }
  expect([-540, -180, 180, 190, 725].map(turned)).toEqual([180, 180, 180, -170, 5]);
});

test("the nearest top lies between the points", () => {
  // a parabola with its top at index 40.3, a higher line farther away
  const values = Array.from(
    { length: 100 },
    (_, i) => Math.max(0, 5 - (i - 40.3) ** 2) + Math.max(0, 50 - (i - 70) ** 2),
  );
  const a = axis(100, 10, -0.1);
  expect(nearestTop(values, a, 10 - 3.9, 0.4)).toBeCloseTo(10 - 4.03, 6);
  expect(nearestTop(values, a, 10 - 5.5, 0.2)).toBe(10 - 5.5);
});

test("the nearest top of a matrix is found in both directions, also if it points down", () => {
  const [f1, f2] = [axis(30, 100, -2), axis(40, 8, -0.1)];
  const values = Array.from({ length: 1200 }, (_, i) => {
    const [r, c] = [Math.floor(i / 40), i % 40];
    return -Math.max(0, 9 - (r - 12.2) ** 2 - (c - 20.4) ** 2);
  });
  const [y, x] = nearestTop2D(values, [f1, f2], [78, 6.2], [5, 0.3]);
  expect(y).toBeCloseTo(100 - 2 * 12.2, 6);
  expect(x).toBeCloseTo(8 - 0.1 * 20.4, 6);
});

test("only the newest question is asked next, and dropped answers are ignored", async () => {
  const asked: number[] = [];
  const taken: number[] = [];
  const answers: (() => void)[] = [];
  const ask = latest(
    (n: number) => {
      asked.push(n);
      return new Promise<number>(done => answers.push(() => done(n)));
    },
    n => taken.push(n),
  );
  const settle = () => new Promise(done => setTimeout(done, 0));
  for (const n of [1, 2, 3, 4]) ask(n);
  expect(asked).toEqual([1]);
  answers[0]?.();
  await settle();
  expect(asked).toEqual([1, 4]);
  ask.drop();
  answers[1]?.();
  await settle();
  expect(taken).toEqual([1]);
});

test("numbers above the lines never touch and stay inside", () => {
  for (const at of [
    [5, 6, 7, 300],
    [100, 101, 395, 396, 397, 398],
    [390, 391],
    Array.from({ length: 29 }, () => 380),
  ]) {
    const places = spread(at, 13, 400);
    places.forEach((p, i) => {
      expect(p).toBeGreaterThanOrEqual(6 - 1e-9);
      expect(p).toBeLessThanOrEqual(394 + 1e-9);
      if (i > 0) expect(p - (places[i - 1] as number)).toBeGreaterThanOrEqual(13 - 1e-9);
    });
  }
  // with room enough each stays where it belongs
  expect(spread([50, 200], 13, 400)).toEqual([50, 200]);
});

test("coupling constants are read with points and with commas", () => {
  expect(readCouplings("8.1, 2")).toEqual([8.1, 2]);
  expect(readCouplings("2,0 8,1")).toEqual([8.1, 2]);
  expect(readCouplings("8,1, 2,0")).toEqual([8.1, 2]);
  expect(readCouplings("7,2")).toEqual([7.2]);
  expect(readCouplings("12; 4.5")).toEqual([12, 4.5]);
  expect(readCouplings("")).toEqual([]);
  expect(readCouplings("dd")).toBeNull();
});

test("elements and their limits are read as written", () => {
  expect(readElements("C1- H N O S2 Cl0-3")).toEqual([
    { element: "C", min: 1, max: null },
    { element: "H", min: 0, max: null },
    { element: "N", min: 0, max: null },
    { element: "O", min: 0, max: null },
    { element: "S", min: 0, max: 2 },
    { element: "Cl", min: 0, max: 3 },
  ]);
  expect(readElements("c h")).toBeNull();
  expect(readElements("")).toBeNull();
});

test("spectra with the same axes share a picture", () => {
  const spectrum = (id: string, ...nuclei: string[]) =>
    ({ id, axes: nuclei.map(nucleus => ({ nucleus, unit: "ppm" })) }) as unknown as Spectrum;
  const list = [spectrum("a", "13C"), spectrum("b", "13C", "1H"), spectrum("c", "13C"), spectrum("d", "13C", "1H")];
  const ids = (how: "beside" | "over" | "stacked") => grouped(list, how).map(g => g.map(s => s.id).join(""));
  expect(ids("beside")).toEqual(["a", "b", "c", "d"]);
  expect(ids("over")).toEqual(["ac", "bd"]);
  expect(ids("stacked")).toEqual(["ac", "b", "d"]);
});

test("the common axis covers all, and falls as they do", () => {
  const [a, b] = [axis(101, 10, -0.1), axis(51, 12, -0.2)];
  const [left, right] = whole(common([a, b]));
  expect(left).toBeCloseTo(12.1, 6);
  // whole points only: up to one more than needed
  expect(right).toBeLessThanOrEqual(-0.05 + 1e-9);
  expect(right).toBeGreaterThan(-0.15);
});

test("every spectrum in a picture is fitted by the same rule", () => {
  const data = (values: number[], unit: string, down = false) => {
    const numbers = Float32Array.from(values);
    const axes = [{ ...axis(values.length, 0, 1), unit }];
    const [low, high] = [Math.min(0, ...values), Math.max(0, ...values)];
    return { axes, values: numbers, low, high, down, sticks: false, x: null } as unknown as SpectrumData;
  };
  const row = (d: SpectrumData, v: number) => {
    const { base, scale } = fitted(d, 200, 20, 30, 1);
    return base - v * scale;
  };
  // NMR stands on zero, its highest line reaches the free height
  const nmr = data([0, 5, 10], "ppm");
  expect([row(nmr, 0), row(nmr, 10)]).toEqual([170, 20]);
  // a transmission spectrum between 60 and 98 % fills the same height, hanging from its level
  const infrared = data([98, 60, 97], "1/cm", true);
  expect(row(infrared, 98)).toBeCloseTo(20, 4);
  expect(row(infrared, 60)).toBeCloseTo(170, 4);
});

const range = (from: number, to: number, more: Partial<Range> = {}): Range => ({
  id: `r${from}`,
  spectrum: "s1",
  from,
  to,
  area: 1,
  line: null,
  protons: null,
  multiplet: null,
  atoms: [],
  origin: { from: "human" },
  ...more,
});

test("a multiplet dragged over an integral means that integral", () => {
  const all = [range(3.8, 3.6), range(3.58, 3.4), range(1.3, 1.2)];
  expect(coveredBy(all, 3.79, 3.62)?.from).toBe(3.8);
  expect(coveredBy(all, 3.5, 3.9)?.from).toBe(3.8);
  // a little overlap is a neighbour, not the same signal
  expect(coveredBy(all, 4.1, 3.75)).toBeUndefined();
  expect(coveredBy(all, 2.2, 2.0)).toBeUndefined();
});

test("the running area ends at the area of the core, with the line below taken off", () => {
  // ten points of height 5 on a slope from 20 to 2, 0.1 ppm apart
  const data = {
    axes: [axis(10, 4, -0.1)],
    values: Float32Array.from({ length: 10 }, (_, i) => 5 + 20 - 2 * i),
  } as unknown as SpectrumData;
  const place = { x: [4, 3.1] as const, width: 90, height: 100, base: 100, scale: 1 } as never;
  const last = (line: [number, number] | null) => {
    const path = runningArea(data, { from: 4, to: 3.1, line }, place, 1);
    return 100 - 16 - Number(path.split(" ").at(-1));
  };
  expect(last([20, 2])).toBeCloseTo(5, 1);
  expect(last(null)).toBeCloseTo(5 + 11, 1);
});

test("numbers that are less certain say so", () => {
  const all = [range(4, 3, { area: 2 }), range(2, 1, { area: 3, line: [1, 2] })];
  expect(all.map(r => protonsOf(r, all))).toEqual(["1.00", "≈ 1.50"]);
  expect(protonsOf(range(2, 1, { protons: 1.02, line: [1, 2] }), all)).toBe("≈ 1.02 H");
  const tr = (key: string, values?: Record<string, unknown>) => `${key} ${values?.["n"]}`;
  const m = { shift: 1.85, pattern: "m", couplings: [], spacing: 6.78, note: null };
  expect(multipletName(m, tr)).toBe("m, integrals.apart 6.8");
  expect(multipletName({ ...m, spacing: null }, tr)).toBe("m");
  expect(multipletName({ ...m, pattern: "nonet", couplings: [6.75], spacing: null }, tr)).toBe("nonet, 6.8 Hz");
});

test("the same experiment on two samples is told apart by its sample", () => {
  const spectrum = (id: string, label: string, source: string, title: string | null, path: string) =>
    ({ id, label, source, title, path }) as Spectrum;
  const sources = [
    { id: "f1", name: "ibuprofen.zip" },
    { id: "f2", name: "anethole" },
  ];
  const names = (...list: Spectrum[]) => [...tellingNames(list, sources).values()];
  const [a, b] = [spectrum("s1", "1H", "f1", "x", "1"), spectrum("s2", "1H (2)", "f2", "x", "1")];
  expect(names(a, b)).toEqual(["1H · ibuprofen", "1H · anethole"]);
  // two experiments of one sample need no more than their label
  expect(names(a, spectrum("s3", "13C", "f1", "x", "2"))).toEqual(["1H", "13C"]);
  // from one source: the title, and if that is the same or missing, the folder
  const [c, d] = [spectrum("s4", "1H (3)", "f1", "crude\nCDCl3", "7"), spectrum("s5", "1H", "f1", "pure", "8")];
  expect(names(c, d)).toEqual(["1H · crude", "1H · pure"]);
  expect(names(c, { ...d, title: null })).toEqual(["1H · 7", "1H · 8"]);
});
