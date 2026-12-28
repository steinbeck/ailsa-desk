// Development only: draws, types and picks fragments with mouse and keyboard and checks what reaches the project.
//   AILSA_DESK_PAGE=… node dev/check-fragments.mjs <folder for pictures> [light|dark] [en-GB|de-DE]
// Needs LSD (AILSA_DESK_LSD) and the chemistry service (AILSA_DESK_CHEM_RUNTIME).
import { fillExample } from "./example.mjs";
import { check, drag, finish, project, start } from "./operate.mjs";

const [out = ".", scheme = "light", locale = "en-GB"] = process.argv.slice(2);
const { browser, page } = await start({ scheme, locale });
const de = locale.startsWith("de");
const say = (en, german) => (de ? german : en);
// The key for undo in the whole window: inside the editor it must mean the drawing.
const mod = process.platform === "darwin" ? "Meta" : "Control";
let n = 0;
const shot = name => page.screenshot({ path: `${out}/fragments-${String(++n).padStart(2, "0")}-${name}.png` });
const press = (name, where = page) => where.getByRole("button", { name, exact: true }).click();
const tool = name => page.locator(".editor-toolset").getByRole("radio", { name, exact: true }).click();
const open = async () => {
  await page.getByRole("button", { name: /further conditions?…|weitere Bedingung(en)?…/i }).click();
  await page
    .locator(".conditions-side")
    .getByRole("tab", { name: say("Fragments", "Fragmente"), exact: true })
    .click();
  await page.locator(".editor-canvas").waitFor();
};
const settle = async () => {
  await page.waitForTimeout(400);
  await page.locator('.conditions-now[aria-busy="false"]').waitFor();
};
/** `C C O 0-1:1 1-2:2` */
const drawn = () =>
  page.evaluate(async () => {
    const { atoms, bonds } = (await import("/src/conditions/data.ts")).useDraft.getState().drawing;
    return [...atoms.map(a => a.element), ...bonds.map(b => `${b.a}-${b.b}:${b.order}`)].join(" ");
  });
const place = async name => {
  const box = await page.locator(`[data-place="${name}"]`).boundingBox();
  return [box.x + box.width / 2, box.y + box.height / 2];
};
const middle = async () => {
  const box = await page.locator(".editor-canvas").boundingBox();
  return [box.x + box.width / 2, box.y + box.height / 2];
};

await press(say("Start without spectra", "Ohne Spektren beginnen"));
await page.waitForSelector(".frame .views");
await fillExample(page);
await page.waitForFunction(() => /^\d/.test(document.querySelector(".remains-number")?.textContent ?? ""));
const before = (await project(page, "fragment")).steps;
await open();

// With the mouse
await tool(say("Benzene ring", "Benzolring"));
await page.mouse.click(...(await middle()));
const benzene = "C C C C C C 0-1:4 1-2:4 2-3:4 3-4:4 4-5:4 5-0:4";
check("a click draws a benzene ring", (await drawn()) === benzene, await drawn());
await tool(say("Ring of 5", "Ring aus 5"));
await page.mouse.click(...(await place("b1")));
check("a ring of five on a bond", (await drawn()).startsWith("C C C C C C C C C 0-1:4"), await drawn());
await page.locator('[data-place="a0"]').focus();
await page.keyboard.press(`${mod}+z`);
check("undo takes back the last thing drawn", (await drawn()) === benzene, await drawn());
await page.locator(".editor-toolset").getByRole("radio", { name: "O", exact: true }).focus();
await page.keyboard.press(`${mod}+z`);
await page.keyboard.press(`${mod}+Shift+z`);
check("and redo brings it back", (await drawn()) === benzene, await drawn());
check("the project knows nothing of all this", (await project(page, "fragment")).steps === before);
await tool("O");
const [x, y] = await place("a0");
await drag(page, [x, y], [x, y - 60]);
check("dragging draws a bond to a new atom", (await drawn()).endsWith("5-0:4 0-6:1"), await drawn());
await tool(say("Choose and move", "Auswählen und verschieben"));
const from = await place("a6");
await drag(page, from, [from[0] + 40, from[1]]);
check("and moves an atom", Math.abs((await place("a6"))[0] - from[0] - 40) < 3);
await tool(say("Erase", "Löschen"));
await page.mouse.click(...(await place("a6")));
check("erased", (await drawn()) === benzene, await drawn());
await shot("benzene");
await press(say("Clear", "Leeren"));

// With keys alone: CC(=O)C
await page.locator(".editor-canvas [data-start]").focus();
await page.keyboard.press("Enter");
await page.keyboard.press("2");
await page.keyboard.press("o");
await page.waitForTimeout(100);
const oxygen = await place("a2");
const carbon = await place("a1");
const back =
  Math.abs(oxygen[1] - carbon[1]) > Math.abs(oxygen[0] - carbon[0])
    ? oxygen[1] > carbon[1]
      ? "ArrowUp"
      : "ArrowDown"
    : oxygen[0] > carbon[0]
      ? "ArrowLeft"
      : "ArrowRight";
await page.keyboard.press(back);
const bond = await page.evaluate(() => document.activeElement?.getAttribute("aria-label"));
check(
  "the arrow leads to the bond",
  bond === say("Double bond between atoms 2 and 3", "Doppelbindung zwischen Atom 2 und 3"),
  bond,
);
await page.keyboard.press(back);
await page.keyboard.press("1");
check("a ketone from the keyboard", (await drawn()) === "C C O C 0-1:1 1-2:2 1-3:1", await drawn());
for (const key of ["x", "h", "u"]) await page.keyboard.press(key);
check("letters stay in the drawing", (await project(page, "fragment")).steps === before);
await page.locator(".editor-details").getByRole("button", { name: "H₃" }).click();
await page.locator('[data-place="a1"]').focus();
await page.locator(".editor-details .atom-pick").click();
await page.getByRole("option", { name: /^C1 / }).click();
await page.waitForTimeout(200);
await shot("ketone");
await page.keyboard.press("Escape");
await page.locator(".editor").waitFor({ state: "detached" });
await open();
check("closing the window does not throw the drawing away", (await drawn()) === "C C O C 0-1:1 1-2:2 1-3:1");
await page.locator(".fragment-entry input").first().fill(say("Methyl ketone", "Methylketon"));
await page.locator(".fragment-entry input").nth(1).fill("199.95 ppm");
await page.waitForFunction(() => /\S/.test(document.querySelector(".trial")?.textContent ?? ""));
check("it says what it would leave", true, await page.locator(".trial").textContent());
await press(say("Add fragment", "Fragment hinzufügen"));
await page.locator(".fragment-list li").waitFor();
await settle();
const [ketone] = (await project(page, "fragment")).list;
check(
  "the project has it as drawn, with hydrogens, signal and reason",
  ketone.atoms.map(a => a.hydrogens.join("")).join("|") === "|||3" &&
    ketone.atoms[1].is === (await project(page, "atom")).list.find(a => a.label === "C1").id &&
    ketone.mode === "required" &&
    ketone.basis.en === "199.95 ppm",
  JSON.stringify(ketone.atoms.map(a => [a.element, a.hydrogens, a.is])),
);
check("the area is empty again", (await drawn()) === "");

// Its use, and a change
const use = async name => {
  await page.locator(".fragment-list .choose-button").click();
  await page.getByRole("option", { name, exact: true }).click();
  await settle();
};
const carries = () => page.locator(".fragment-list .carries").textContent();
const required = await carries();
await use(say("forbidden", "verboten"));
check("forbidden", (await project(page, "fragment")).list[0].mode === "forbidden", `${required} → ${await carries()}`);
await use(say("off", "aus"));
check("off carries nothing", (await page.locator(".fragment-list .carries").count()) === 0);
await press(say("Change", "Ändern"));
await page.locator('[data-place="b0"]').focus();
await page.keyboard.press("0");
await press(say("Save changes", "Änderungen übernehmen"));
await settle();
const [changed] = (await project(page, "fragment")).list;
check("changed in place", changed.id === ketone.id && changed.bonds[0].order === 0 && changed.mode === "required");

// From a text
const typed = page.locator(".fragment-text input");
await typed.fill("cC=O");
await page.keyboard.press("Enter");
await page.locator(".fragment-sources .attention").waitFor();
const refused = await page.locator(".fragment-sources .attention").textContent();
check("a text that cannot be read is explained", refused.includes("c1ccccc1"), refused);
await typed.fill("CN1C(=O)[CH2]1");
await page.keyboard.press("Enter");
await page.waitForTimeout(500);
check("a text becomes a drawing", (await drawn()) === "C N C O C 0-1:1 1-2:1 2-3:2 2-4:1 1-4:1", await drawn());

// From the shelf, with keys
await page.locator(".block-pick button").focus();
await page.keyboard.press("Enter");
await page.locator(".block-menu .menu-item").first().waitFor();
await page.keyboard.type(say("γ-lact", "γ-lact"));
await page.waitForTimeout(200);
await shot("shelf");
await page.keyboard.press("Enter");
await page.waitForTimeout(700);
check("a building block", (await drawn()).split(" ").slice(0, 6).sort().join("") === "CCCCOO", await drawn());
await press(say("Tidy up", "Ordnen"));
await page.waitForTimeout(300);
await press(say("Add fragment", "Fragment hinzufügen"));
await page.locator(".fragment-list li").nth(1).waitFor();
await settle();
await shot("list");
await page
  .locator(".fragment-list li")
  .nth(1)
  .getByRole("button", { name: say("Remove", "Entfernen") })
  .click();
await page.waitForTimeout(300);
check("removed", (await project(page, "fragment")).list.length === 1);
await page.keyboard.press("Escape");
await page.locator(".editor").waitFor({ state: "detached" });
await press(say("Undo", "Rückgängig"));
await page.waitForTimeout(300);
check("undo of the project brings it back", (await project(page, "fragment")).list.length === 2);
await finish(browser);
