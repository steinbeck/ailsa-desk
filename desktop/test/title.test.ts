import assert from "node:assert/strict";
import { test } from "node:test";
import { titled } from "../src/title.ts";

const saved = { name: "Sample 12", path: "/data/Sample 12.ailsadesk", unsaved: false };

test("the Mac shows the name, the file behind it, and a dot", () => {
  assert.deepEqual(titled(saved, "darwin"), { title: "Sample 12", file: saved.path, edited: false });
  assert.equal(titled({ ...saved, unsaved: true }, "darwin").edited, true);
  assert.equal(titled({ ...saved, unsaved: true }, "darwin").title, "Sample 12");
  assert.equal(titled({ name: "Untitled", path: null, unsaved: true }, "darwin").file, "");
});

test("Windows and Linux show the name before that of the app, with an asterisk", () => {
  for (const platform of ["win32", "linux"]) {
    assert.equal(titled(saved, platform).title, "Sample 12 – Ailsa-Desk");
    assert.equal(titled({ ...saved, unsaved: true }, platform).title, "*Sample 12 – Ailsa-Desk");
    assert.equal(titled(saved, platform).file, "");
  }
});

test("without a project, or with nonsense from the page, it is the name of the app", () => {
  for (const document of [null, undefined, "x", 3, {}, { name: 3 }, { name: "\n " }]) {
    assert.deepEqual(titled(document, "darwin"), { title: "Ailsa-Desk", file: "", edited: false });
    assert.equal(titled(document, "linux").title, "Ailsa-Desk");
  }
  assert.equal(titled({ ...saved, path: "Sample 12.ailsadesk" }, "darwin").file, "");
});

test("a name cannot break the line, turn the direction or fill the screen", () => {
  assert.equal(titled({ ...saved, name: "a\nb\u202Ec" }, "win32").title, "a b c – Ailsa-Desk");
  assert.equal([...titled({ ...saved, name: "𝛼".repeat(500) }, "darwin").title].length, 201);
});
