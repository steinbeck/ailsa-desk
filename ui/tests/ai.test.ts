import { beforeEach, expect, test, vi } from "vitest";
import type { RunEvent } from "../src/generated/RunEvent";
import type { Wish } from "../src/generated/Wish";

vi.stubGlobal("document", { documentElement: {} });
vi.stubGlobal("navigator", { language: "de-DE" });
vi.stubGlobal("window", { ailsaDesk: { onFrame: () => undefined, send: () => undefined } });
const listeners: ((event: unknown) => void)[] = [];
const tell = (event: unknown) => {
  for (const listener of listeners) listener(event);
};
vi.mock("../src/core/client", () => ({
  onEvent: (listener: (event: unknown) => void) => listeners.push(listener),
  onClosed: () => undefined,
  request: () => Promise.resolve([]),
  run: () => Promise.resolve(),
}));
vi.mock("../src/spectrum/views", () => ({ show: () => undefined }));
const { useAi, wishWords } = await import("../src/core/ai");

const hear = (news: RunEvent) => tell({ event: "ai", run: "run1", news });
const ended = { is: "state", state: { state: "stopped" } } as RunEvent;

beforeEach(() => useAi.setState({ said: [], plan: [] }));

test("words after going on have keys of their own", () => {
  hear({ is: "text", part: 1, more: "First." });
  hear(ended);
  // The core counts from one again when a run goes on.
  hear({ is: "text", part: 1, more: "Second" });
  hear({ is: "text", part: 1, more: ", in two pieces." });
  hear(ended);
  const { said } = useAi.getState();
  expect(said.map(s => s.text)).toEqual(["First.", "Second, in two pieces."]);
  expect(new Set(said.map(s => s.key)).size).toBe(2);
});

test("words that are withdrawn take only themselves away", () => {
  hear({ is: "text", part: 1, more: "Stays." });
  hear(ended);
  hear({ is: "text", part: 1, more: "Goes." });
  hear({ is: "withdrawn", part: 1 });
  expect(useAi.getState().said.map(s => s.text)).toEqual(["Stays."]);
});

test("a look is told when it has happened, not while the run is paused", () => {
  const looks = () => useAi.getState().said.flatMap(s => (s.look ? [s.look.call] : []));
  const look = (call: string) => hear({ is: "call", call, tool: "peaks_look", input: { spectrum: "s2" } });
  hear({ is: "state", state: { state: "paused" } } as RunEvent);
  look("c1");
  look("c2");
  expect(looks()).toEqual([]);
  hear({ is: "call_ended", call: "c1", is_error: false });
  // The run was ended before the second.
  hear({ is: "call_ended", call: "c2", is_error: true });
  expect(looks()).toEqual(["c1"]);
});

test("each window of the plan keeps its latest share", () => {
  const plan = (window: string, used: number | null) =>
    hear({ is: "plan", plan: { window, used, resets_at: null, paid_extra: false } });
  plan("five_hour", 0.4);
  plan("seven_day", 0.1);
  plan("five_hour", 0.42);
  expect(useAi.getState().plan.map(p => [p.window, p.used])).toEqual([
    ["five_hour", 0.42],
    ["seven_day", 0.1],
  ]);
});

test("a wish is told in the language of the window", () => {
  const same = (s: string) => ({ en: s, de: s });
  const wish: Wish = {
    command: { cmd: "links.set", args: { links: ["l1"], status: "used" } } as Wish["command"],
    text: { en: "The user decided this.", de: "Das hat ein Mensch entschieden." },
    changes: [
      {
        what: same("HMBC 163.11 / 0.93"),
        before: { en: "held back", de: "zurückgehalten" },
        after: { en: "used", de: "verwendet" },
      },
    ],
    more: 0,
    why: "It is strong.",
    step: 3,
  };
  expect(wishWords(wish)).toBe("HMBC 163.11 / 0.93: zurückgehalten → verwendet. It is strong.");
  expect(wishWords({ ...wish, changes: [], why: null })).toBe("Das hat ein Mensch entschieden.");
});

test("of several verdicts on a conclusion the gravest counts", async () => {
  const { gravest } = await import("../src/core/verdict");
  expect(gravest([])).toBeNull();
  expect(gravest(["holds"])).toBe("holds");
  expect(gravest(["refuted", "holds"])).toBe("refuted");
  expect(gravest(["holds", "objections"])).toBe("objections");
});
