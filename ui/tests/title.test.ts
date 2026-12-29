import { expect, test, vi } from "vitest";

vi.mock("../src/core/transport", () => ({ shell: { platform: "darwin", send() {}, onFrame() {}, onClosed() {} } }));
vi.mock("../src/core/project", () => ({ useProject: () => null }));
vi.mock("../src/i18n", () => ({ useT: () => (key: string) => key }));
const { openDocument } = await import("../src/core/title");

const file = {
  name: "Sample 12.ailsadesk",
  path: "/data/Sample 12.ailsadesk",
  up_to_date: true,
  problem: null,
  protected: false,
};
const behind = { ...file, up_to_date: false };

test("the title bar names the project without the ending of its file", () => {
  expect(openDocument(file, false, false, "Untitled")).toEqual({ name: "Sample 12", path: file.path, unsaved: false });
});

test("the mark comes when saving takes long or fails, not with every step", () => {
  expect(openDocument(behind, false, false, "Untitled")?.unsaved).toBe(false);
  expect(openDocument(behind, false, true, "Untitled")?.unsaved).toBe(true);
  expect(openDocument({ ...behind, problem: { en: "a", de: "b" } }, false, false, "Untitled")?.unsaved).toBe(true);
  expect(openDocument(file, false, true, "Untitled")?.unsaved).toBe(false);
});

test("a project without a file is untitled and unsaved; without steps there is nothing to name", () => {
  const unnamed = { ...behind, name: null, path: null };
  expect(openDocument(unnamed, false, false, "Untitled")).toEqual({ name: "Untitled", path: null, unsaved: true });
  expect(openDocument(unnamed, true, false, "Untitled")).toBeNull();
  expect(openDocument(null, true, false, "Untitled")).toBeNull();
});
