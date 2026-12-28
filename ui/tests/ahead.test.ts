import { afterEach, expect, test, vi } from "vitest";
import type { Entity } from "../src/generated/Entity";
import type { Spectrum } from "../src/generated/Spectrum";

const asked: string[] = [];
let answer: (id: string) => Promise<unknown> = async () => {};
vi.mock("../src/core/client", () => ({
  request: (_: string, { spectrum }: { spectrum: string }) => {
    asked.push(spectrum);
    return answer(spectrum);
  },
  onEvent: () => () => {},
  onClosed: () => () => {},
}));
vi.mock("../src/core/preferences", () => ({ loadPreferences: async () => {}, usePreferences: () => null }));
vi.stubGlobal("requestIdleCallback", (go: () => void) => setTimeout(go, 0));

const { useProject } = await import("../src/core/project");
const { fetchAhead, fetchSpectrum } = await import("../src/spectrum/data");

const spectrum = (id: string, reference = 0) =>
  ({ type: "spectrum", id, source: "f1", versions: [], shown: 0, reference: [reference] }) as unknown as Entity;
const numbers = {
  head: {
    spectrum: "",
    axes: [],
    levels: [],
    noise: 1,
    offset: 0,
    low: 0,
    high: 1,
    x: null,
    sticks: false,
    down: false,
  },
  bytes: new ArrayBuffer(8),
};
const hold = (...list: Entity[]) => useProject.setState({ entities: new Map(list.map(e => [e.id, e])) });
const settle = () => new Promise(go => setTimeout(go, 60));

afterEach(() => {
  asked.length = 0;
});

test("spectra are fetched one after the other, not more than ten, and a failure does not end it", async () => {
  const ids = Array.from({ length: 14 }, (_, i) => `s${i + 1}`);
  hold(...ids.map(id => spectrum(id)));
  let open = 0;
  let most = 0;
  answer = async id => {
    most = Math.max(most, ++open);
    await new Promise(go => setTimeout(go, 1));
    open--;
    if (id === "s2") throw new Error("unreadable");
    return numbers;
  };
  fetchAhead(ids);
  await vi.waitFor(() => expect(asked).toHaveLength(10));
  await settle();
  expect(asked).toEqual(ids.slice(0, 10));
  expect(most).toBe(1);
});

test("a spectrum changed in the meantime is fetched as it is now, so that undo does not bring wrong numbers", async () => {
  const [first, before, after] = [spectrum("s21"), spectrum("s22"), spectrum("s22", 1.4)];
  hold(first, before);
  let go = () => {};
  answer = id => (id === "s21" ? new Promise(done => (go = () => done(numbers))) : Promise.resolve(numbers));
  fetchAhead(["s21", "s22"]);
  await vi.waitFor(() => expect(asked).toEqual(["s21"]));
  hold(first, after);
  go();
  await vi.waitFor(() => expect(asked).toEqual(["s21", "s22"]));
  await fetchSpectrum(after as unknown as Spectrum);
  expect(asked).toEqual(["s21", "s22"]); // there already
  await fetchSpectrum(before as unknown as Spectrum);
  expect(asked).toEqual(["s21", "s22", "s22"]); // the older version was never kept
});

test("it stops when the list is no longer wanted", async () => {
  hold(spectrum("s31"), spectrum("s32"));
  answer = async () => numbers;
  fetchAhead(["s31", "s32"])();
  await settle();
  expect(asked).toEqual([]);
});
