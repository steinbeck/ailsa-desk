/** What is said about a run of an AI: when a quota comes back, where it looks, what stands behind a step. */
import { beforeEach, expect, test, vi } from "vitest";

vi.hoisted(() => vi.stubGlobal("document", { documentElement: { lang: "" } }));
vi.mock("../src/core/transport", () => ({ shell: {} }));
vi.mock("../src/core/client", () => ({
  request: async () => null,
  onEvent: () => {},
  onClosed: () => {},
  Refused: class {},
}));

import { type Look, looksSaid } from "../src/ai/looks";
import { looksIn, type Said } from "../src/core/ai";
import { changesOf, SILENT, settingsOf } from "../src/core/details";
import { around, placeOf, regionOf } from "../src/core/gaze";
import { lines } from "../src/core/record";
import { quotaSaid, whenSaid } from "../src/core/when";
import type { Change } from "../src/generated/Change";
import commandTypes from "../src/generated/Command.ts?raw";
import type { Entity } from "../src/generated/Entity";
import type { Said as Line } from "../src/generated/Said";
import type { Spectrum } from "../src/generated/Spectrum";
import type { Step } from "../src/generated/Step";
import { applyLanguage } from "../src/i18n";
import { texts } from "../src/i18n/texts";
import { blocks, unbroken } from "../src/parts/Prose";

beforeEach(() => applyLanguage("en"));

const axis = (nucleus: string, first: number, last: number) => ({
  nucleus,
  unit: "ppm",
  size: 1001,
  first,
  last,
  mhz: 100,
});
const hmbc = {
  type: "spectrum",
  id: "s6",
  label: "HMBC",
  axes: [axis("13C", 220, -10), axis("1H", 10, 0)],
  reference: [0, 0],
} as unknown as Spectrum & { type: "spectrum" };
const carbon = { ...hmbc, id: "s2", label: "13C", axes: [axis("13C", 220, -10)], reference: [0] };
const atom = (id: string, label: string, more = {}) =>
  ({ type: "atom", id, label, element: "C", shift: 20, hydrogens: { allowed: [3] }, ...more }) as unknown as Entity;
const things: Entity[] = [
  hmbc,
  carbon,
  { type: "peak", id: "p14", spectrum: "s2", at: [31.5], role: "signal" } as unknown as Entity,
  atom("a1", "C1"),
  atom("a2", "C2"),
  { type: "link", id: "l1", kind: "hmbc", a: ["a1"], b: ["a2"], status: "used" } as unknown as Entity,
];
const entities = new Map(things.map(e => [e.id, e]));

test("a quota that comes back on another day names the day", () => {
  const now = new Date(2026, 11, 28, 14, 0);
  const at = (day: number, hour: number) => new Date(2026, 11, day, hour, 26);
  expect(whenSaid(at(28, 19), now)).toBe("today at 19:26");
  expect(whenSaid(at(29, 0), now)).toBe("tomorrow at 00:26");
  expect(whenSaid(at(31, 19), now)).toMatch(/^on Thursday,? 31 December at 19:26$/);
  expect(whenSaid(new Date(2027, 11, 1, 8, 0), now)).toContain("2027");
  expect(quotaSaid(at(31, 19).toISOString(), now)).toContain("31 December");
  expect(quotaSaid(at(28, 13).toISOString(), now)).toContain("by now");
  expect(quotaSaid(null, now)).toContain("does not say");
  expect(quotaSaid("soon", now)).toContain("does not say");
  applyLanguage("de");
  expect(whenSaid(at(28, 19), now)).toBe("heute um 19:26");
  expect(whenSaid(at(31, 19), now)).toBe("am Donnerstag, 31. Dezember, um 19:26");
});

test("a region is taken whichever end comes first, and refused if it does not fit the spectrum", () => {
  expect(
    regionOf(
      [
        [20, 60],
        [0.5, 2],
      ],
      hmbc,
    ),
  ).toEqual([
    [60, 20],
    [2, 0.5],
  ]);
  expect(
    regionOf(
      [
        [60, 20],
        [2, 0.5],
      ],
      hmbc,
    ),
  ).toEqual([
    [60, 20],
    [2, 0.5],
  ]);
  for (const wrong of [
    null,
    undefined,
    "x",
    [],
    [[60, 20]],
    [
      [60, 20],
      [2, null],
    ],
    [[60, 20], [2]],
  ])
    expect(regionOf(wrong, hmbc)).toBeNull();
});

test("the window shows the region with some air around it, never beyond the spectrum", () => {
  const { x, y } = around(
    [
      [60, 20],
      [2, 0.5],
    ],
    hmbc,
  );
  expect(y?.[0]).toBeGreaterThan(60);
  expect(y?.[1]).toBeLessThan(20);
  expect(x[0]).toBeCloseTo(2.18);
  expect(x[1]).toBeCloseTo(0.32);
  const edge = around([[400, 200]], carbon as Spectrum);
  expect(edge.x[0]).toBeCloseTo(220.115);
  expect(edge.y).toBeNull();
});

test("a tool leads to its spectrum, also if it only names a signal in it", () => {
  const look = placeOf(
    "spectrum_picture",
    {
      spectrum: "s6",
      region: [
        [60, 20],
        [2, 0.5],
      ],
      level: 5,
    },
    entities,
  );
  expect(look).toEqual({
    view: "spectra",
    picked: [],
    gaze: {
      spectrum: "s6",
      region: [
        [60, 20],
        [2, 0.5],
      ],
      level: 5,
    },
  });
  expect(placeOf("peaks_set_role", { peaks: ["p14", "p99"], role: "impurity" }, entities)).toEqual({
    view: "spectra",
    picked: ["p14"],
    gaze: { spectrum: "s2", region: null, level: null },
  });
  expect(placeOf("links.set", { links: ["l1"] }, entities)?.view).toBe("links");
  expect(placeOf("atoms_set", { atom: "a1" }, entities)).toEqual({ view: null, gaze: null, picked: ["a1"] });
  expect(placeOf("case_look", {}, entities)).toBeNull();
  expect(placeOf("spectrum_picture", { spectrum: "s99" }, entities)).toBeNull();
});

const line = (n: number, after_step: number, rest: object) => ({ n, after_step, at: "", ...rest }) as unknown as Line;
const lookAt = (call: string, tool: string, input = {}): Look => ({ run: "ai1", call, tool, input });

test("looks and refused changes are found in the transcript, steps and questions are not", () => {
  const found = looksIn("ai1", [
    line(1, 4, { line: "call", call: "a", tool: "case_look", input: {} }),
    line(2, 4, { line: "result", call: "a", is_error: false }),
    line(3, 4, { line: "call", call: "b", tool: "peaks_pick", input: { spectrum: "s2" } }),
    line(4, 5, { line: "result", call: "b", is_error: false }),
    line(5, 5, { line: "call", call: "c", tool: "links_set", input: {} }),
    line(6, 5, { line: "result", call: "c", is_error: true }),
    line(7, 5, { line: "call", call: "d", tool: "ask_user", input: {} }),
    line(8, 5, { line: "result", call: "d", is_error: true }),
  ]);
  expect([...found].map(([n, l]) => [n, l.call, l.refused ?? false])).toEqual([
    [1, "a", false],
    [6, "c", true],
  ]);
});

test("looks between two steps make one line, a refused change stands for itself", () => {
  const said = (after: number, look: Look): Said => ({ key: look.call, by: "ai", text: "", after, look });
  const words: Said[] = [
    said(1, lookAt("a", "case_look")),
    said(1, lookAt("b", "peaks_look", { spectrum: "s2" })),
    { key: "w", by: "ai", text: "Now the HMBC.", after: 1 },
    said(1, lookAt("c", "spectrum_picture", { spectrum: "s6" })),
    said(1, { ...lookAt("d", "links_set"), refused: true }),
    said(1, lookAt("e", "case_look")),
    said(2, lookAt("f", "case_look")),
  ];
  const step = (n: number) => ({ step: n, actor: { who: "ai" }, why: null }) as unknown as Step;
  const all = { who: "all", text: "", about: null } as const;
  const found = lines(
    [step(1), step(2)],
    words,
    all,
    () => "",
    l => looksSaid([l], entities),
  );
  const shape = found.map(l => l.step?.step ?? l.words?.text ?? l.looks?.map(x => x.call).join(""));
  expect(shape).toEqual([1, "ab", "Now the HMBC.", "c", "d", "e", 2, "f"]);
  const about = lines(
    [step(1), step(2)],
    words,
    { ...all, text: "hmbc" },
    () => "",
    l => looksSaid([l], entities),
  );
  expect(about.map(l => l.key)).toEqual(["w", "c"]);
});

test("a line names what was looked at once, and counts the rest", () => {
  const part = {
    spectrum: "s6",
    region: [
      [20, 60],
      [2, 0.5],
    ],
  };
  const looks = [
    lookAt("a", "spectrum_picture", part),
    lookAt("b", "spectrum_picture", part),
    lookAt("c", "case_look"),
  ];
  expect(looksSaid(looks, entities)).toBe("Looked at: HMBC 60.0–20.0 / 2.00–0.50 ppm, the case");
  const many = ["case_look", "atoms_look", "links_look", "result_look", "record_look", "rounds_look"];
  expect(
    looksSaid(
      many.map(t => lookAt(t, t)),
      entities,
    ),
  ).toMatch(/ and 2 more$/);
  expect(looksSaid([{ ...lookAt("d", "links_set"), refused: true }], entities)).toMatch(/^Not carried out: .*correl/);
});

test("settings are told in words, with names in place of ids", () => {
  const said = (args: object) =>
    settingsOf(args as Record<string, unknown>, entities).map(f => `${f.name}: ${f.value}`);
  expect(said({ spectrum: "s2", min_snr: 8, region: [[60, 20]], why: "x" })).toEqual([
    "Spectrum: 13C",
    "At least × noise: 8",
    "Section: 60.0–20.0 ppm",
  ]);
  expect(said({ links: ["l1"], status: "held", a: null, reach: [2, 4] })).toEqual([
    "Correlations: HMBC C1–C2",
    "Status: held back",
    "Bonds: 2–4",
  ]);
  // Somebody's own words stay as they are, even if the program has the same word.
  applyLanguage("de");
  expect(said({ text: "used", status: "used" })).toEqual(["Text: used", "Status: verwendet"]);
  applyLanguage("en");
  expect(said({ tolerance_indirect: 0, tolerance_proton: 0.005 })).toEqual([
    "Tolerance, indirect axis: by the resolution",
    "Tolerance, proton axis: 0.005",
  ]);
  expect(said({ snap: false, atoms: [] })).toEqual(["At the nearest maximum: no", "Atoms: none"]);
});

test("every setting of every command has a name for people", () => {
  const plain = commandTypes.replace(/\/\*\*.*?\*\//gs, "");
  const commands = [...plain.matchAll(/"cmd": "([\w.]+)", "args": \{(.*?)\} \}/gs)];
  expect(commands.length).toBeGreaterThan(40);
  const nameless = commands.flatMap(([, command, args]) =>
    [...(args ?? "").matchAll(/(\w+)\??:/g)]
      .map(m => m[1] as string)
      .filter(field => !SILENT.has(field) && !(`field.${field}` in texts))
      .map(field => `${command} ${field}`),
  );
  expect(nameless).toEqual([]);
});

test("changes are told with before and after, and what is gone keeps its name", () => {
  const link = entities.get("l1") as Entity;
  const changes: Change[] = [
    { id: "l1", before: link, after: { ...link, status: "held", basis: "other" } as unknown as Entity },
    { id: "a9", before: atom("a9", "C9"), after: null },
    { id: "a10", before: null, after: atom("a10", "C10") },
    { id: "a1", before: atom("a1", "C1"), after: atom("a1", "C1", { hydrogens: { allowed: [2, 3] } }) },
  ];
  const { made, removed, changed } = changesOf(changes, entities);
  expect([made, removed]).toEqual([[{ type: "atom", n: 1, names: ["C10"] }], [{ type: "atom", n: 1, names: ["C9"] }]]);
  expect(changed.map(c => [c.name, ...c.facts.map(f => `${f.name} ${f.value}`)])).toEqual([
    ["HMBC C1–C2", "Status used → held back"],
    ["C1", "Hydrogens 3 → 2 or 3"],
  ]);
});

test("things that went together keep each other's names", () => {
  const gone = ["l1", "a1", "a2"].map(id => ({ id, before: entities.get(id) as Entity, after: null }));
  const left = new Map([...entities].filter(([id]) => !gone.some(g => g.id === id)));
  expect(changesOf(gone, left).removed[0]?.names).toEqual(["HMBC C1–C2"]);
});

test("instructions are set by the window, and their lists keep their numbers", () => {
  const text =
    "One sentence\nover two lines.\n\n# Head\n\n6. six, and\n   more\n   - inner\n   - other\n     half\n7. seven";
  const made = blocks(unbroken(text));
  expect(made).toEqual([
    { is: "text", text: "One sentence over two lines." },
    { is: "head", text: "Head" },
    { is: "list", items: ["six, and more"], ordered: true, from: 6, inner: false },
    { is: "list", items: ["inner", "other half"], ordered: false, from: 1, inner: true },
    { is: "list", items: ["seven"], ordered: true, from: 7, inner: false },
  ]);
});
