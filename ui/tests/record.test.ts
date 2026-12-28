import { expect, test } from "vitest";
import type { Said } from "../src/core/ai";
import { lines, type RecordFilter, takenBack } from "../src/core/record";
import type { EntryKind } from "../src/generated/EntryKind";
import type { Step } from "../src/generated/Step";

function step(n: number, kind: EntryKind = { kind: "do" }, more: Partial<Step> = {}): Step {
  const text = { en: `Step ${n}`, de: `Schritt ${n}` };
  return { step: n, at: "", actor: { who: "human" }, kind, command: "", why: null, text, about: [], ...more };
}
const words = (after: number, by: Said["by"], text: string): Said => ({
  key: `${after} ${by} ${text}`,
  after,
  by,
  text,
});
const all: RecordFilter = { who: "all", text: "", about: null };
const show = (filter: Partial<RecordFilter>, steps: Step[], said: Said[] = []) =>
  lines(steps, said, { ...all, ...filter }, s => s.text.en).map(l => l.step?.step ?? l.words?.text);

test("a step is struck through only while it is not in force", () => {
  const steps = [step(1), step(2), step(3, { kind: "undo", of: 2 }), step(4, { kind: "redo", of: 2 })];
  expect([...takenBack(steps, 2)]).toEqual([]);
  expect([...takenBack(steps, 3)]).toEqual([2]);
  expect([...takenBack(steps)]).toEqual([]);
});

test("undoing a withdrawal brings the step back, redoing it takes it away again", () => {
  const steps = [step(1), step(2, { kind: "withdraw", of: 1 }), step(3, { kind: "undo", of: 2 })];
  expect([...takenBack(steps, 2)]).toEqual([1]);
  expect(takenBack(steps).has(1)).toBe(false);
  expect(takenBack([...steps, step(4, { kind: "redo", of: 2 })]).has(1)).toBe(true);
});

test("words stand between the steps they were said between", () => {
  const said = [words(0, "user", "please"), words(1, "ai", "first"), words(1, "ai", "second"), words(2, "ai", "done")];
  expect(show({}, [step(1), step(2)], said)).toEqual(["please", 1, "first", "second", 2, "done"]);
});

test("the record can be narrowed to somebody, to words and to certain steps", () => {
  const ai: Partial<Step> = { actor: { who: "ai", run: "r", model: "m" }, why: "Die Kopplung ist zu groß für 3J" };
  const steps = [step(1), step(2, { kind: "do" }, ai), step(3, { kind: "do" }, { actor: { who: "app" } })];
  const said = [words(1, "ai", "Größe"), words(2, "user", "why?"), words(3, "app", "note")];
  expect(show({ who: "ai" }, steps, said)).toEqual(["Größe", 2]);
  expect(show({ who: "human" }, steps, said)).toEqual([1, "why?"]);
  expect(show({ who: "app" }, steps, said)).toEqual([3, "note"]);
  expect(show({ text: "GROSSE" }, steps, said)).toEqual(["Größe"]);
  expect(show({ text: "gross  kopplung" }, steps, said)).toEqual([2]);
  expect(show({ text: "groß  kopplung" }, steps, said)).toEqual([2]);
  expect(show({ text: "kopplung nichts" }, steps, said)).toEqual([]);
  expect(show({ about: new Set([1, 3]) }, steps, said)).toEqual([1, 3]);
  expect(show({ about: new Set() }, steps, said)).toEqual([]);
});
