import { beforeEach, expect, test, vi } from "vitest";
import type { UpdateState } from "../src/core/transport";

vi.stubGlobal("document", { documentElement: {} });
vi.stubGlobal("navigator", { language: "en-GB" });
let looked = 0;
let tell: (state: UpdateState) => void = () => undefined;
const updates = {
  onState: (listener: (state: UpdateState) => void) => {
    tell = listener;
  },
  look: () => {
    looked += 1;
    tell({ kind: "looking" });
  },
};
vi.stubGlobal("window", {
  ailsaDesk: { onFrame: () => undefined, onClosed: () => undefined, send: () => undefined, updates },
});

const MINUTE = 60_000;
const failed: UpdateState = { kind: "failed", why: "unreachable", reason: { en: "a", de: "b" }, detail: "no answer" };
const current: UpdateState = { kind: "current", version: "0.1.0" };

/** The modules as after a start of the app, with the answer of the person from before. */
async function started(check: boolean | null) {
  vi.resetModules();
  vi.clearAllTimers();
  const { usePreferences } = await import("../src/core/preferences");
  const core = await import("../src/core/updates");
  usePreferences.setState({ updates: { check } });
  core.followUpdates();
  const say = (yes: boolean) => {
    core.answered(yes);
    usePreferences.setState({ updates: { check: yes } });
  };
  return { ...core, say };
}

beforeEach(() => {
  vi.useFakeTimers();
  looked = 0;
});

test("after a failure it looks again after an hour, otherwise once a day", async () => {
  await started(true);
  expect(looked).toBe(1);
  tell(failed);
  vi.advanceTimersByTime(50 * MINUTE);
  expect(looked).toBe(1);
  vi.advanceTimersByTime(20 * MINUTE);
  expect(looked).toBe(2);
  tell(current);
  vi.advanceTimersByTime(23 * 60 * MINUTE);
  expect(looked).toBe(2);
  vi.advanceTimersByTime(2 * 60 * MINUTE);
  expect(looked).toBe(3);
});

test("a package that could not be loaded is no reason to look again", async () => {
  await started(true);
  tell({ kind: "loading", version: "0.2.0", part: 0.5 });
  tell({ kind: "failed", why: "damaged", reason: { en: "a", de: "b" }, detail: "changed" });
  vi.advanceTimersByTime(5 * 60 * MINUTE);
  expect(looked).toBe(1);
});

test("a failure is told to whoever has just said yes, and to nobody else", async () => {
  const quiet = await started(true);
  tell(failed);
  expect(quiet.isToldOfFailure(quiet.useUpdate.getState())).toBe(false);

  const { say, useUpdate, isToldOfFailure, openUpdate } = await started(null);
  expect(looked).toBe(1);
  say(true);
  expect(looked).toBe(2);
  expect(isToldOfFailure(useUpdate.getState())).toBe(false);
  tell(failed);
  expect(isToldOfFailure(useUpdate.getState())).toBe(true);
  // Once seen it is enough, also if the next attempt fails.
  openUpdate();
  expect(isToldOfFailure(useUpdate.getState())).toBe(false);
  vi.advanceTimersByTime(70 * MINUTE);
  tell(failed);
  expect(looked).toBe(3);
  expect(isToldOfFailure(useUpdate.getState())).toBe(false);
});

test("a success ends the waiting for a failure", async () => {
  const { say, useUpdate, isToldOfFailure } = await started(null);
  say(true);
  tell(current);
  vi.advanceTimersByTime(25 * 60 * MINUTE);
  tell(failed);
  expect(isToldOfFailure(useUpdate.getState())).toBe(false);
});
