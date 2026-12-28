// Development only: operates the window with the conditions of the search with mouse and keyboard and checks what comes of
// it.  AILSA_DESK_PAGE=… node dev/check-conditions.mjs <folder for pictures> [light|dark] [en-GB|de-DE]
// Needs LSD and Surge (AILSA_DESK_LSD, AILSA_DESK_SURGE).
import { fillExample } from "./example.mjs";
import { check, finish, project, start } from "./operate.mjs";

const [out = ".", scheme = "light", locale = "en-GB"] = process.argv.slice(2);
const { browser, page } = await start({ scheme, locale });
const de = locale.startsWith("de");
const say = (en, german) => (de ? german : en);
let n = 0;
const shot = name => page.screenshot({ path: `${out}/conditions-${String(++n).padStart(2, "0")}-${name}.png` });
const text = selector => page.locator(selector).first().textContent();
const press = (name, where = page) => where.getByRole("button", { name, exact: true }).click();
const tab = name => page.locator(".conditions-side").getByRole("tab", { name, exact: true }).click();
const counted = () => page.locator('.conditions-now[aria-busy="false"]').waitFor();
const settle = async () => {
  await page.waitForTimeout(400);
  await counted();
};
const state = () =>
  page.evaluate(async () => (await import("/src/core/project.ts")).useProject.getState().live?.state.is);

await press(say("Start without spectra", "Ohne Spektren beginnen"));
await page.waitForSelector(".frame .views");
await fillExample(page);
await page.waitForFunction(() => /^\d/.test(document.querySelector(".remains-number")?.textContent ?? ""));
const structures = await text(".remains-number");

// A bond, with the mouse
await press(say("Further conditions…", "Weitere Bedingungen…"));
await settle();
check("the window counts what the panel counts", (await text(".conditions-now")).startsWith(structures.split(" ")[0]));
const [bond, rule] = [page.locator("form.sentence").nth(0), page.locator("form.sentence").nth(1)];
await bond.locator(".atom-pick").nth(0).click();
await page.getByRole("option", { name: /^C1 / }).click();
await bond.locator(".atom-pick").nth(1).click();
await page.getByRole("option", { name: /^O1/ }).click();
await bond.locator("input").fill("199.95 ppm");
await page.waitForFunction(() => /\d/.test(document.querySelector(".trial")?.textContent ?? ""));
check("a bond says what it would leave", true, await text(".trial"));
await press(say("Fix bond", "Bindung vorgeben"), bond);
await page.locator(".condition-list li").waitFor();
await settle();
check("bond with reason", (await text(".condition-list li")).includes("199.95 ppm"), await text(".condition-list li"));

// A rule, with the keyboard alone
await rule.locator(".atom-pick").focus();
await page.keyboard.press("Enter");
await page.locator(".atom-menu").waitFor();
await page.keyboard.type("C13");
await page.keyboard.press("Enter");
await page.keyboard.press("Escape");
await page.waitForTimeout(200);
check("Esc closes the list and keeps the atom", (await rule.locator(".atom-pick").textContent()) === "C13");
for (let i = 0; i < 4; i++) await page.keyboard.press("Tab");
await page.keyboard.type("m");
await page.keyboard.press("Enter");
await page.locator(".condition-list").nth(1).locator("li").waitFor();
await settle();
const sentence = await page.locator(".condition-list").nth(1).locator("li .condition-text").textContent();
check(
  "the rule reads like a sentence",
  sentence.startsWith(say("C13 has exactly one CH neighbour", "C13 hat genau einen CH-Nachbarn")),
  sentence,
);
check(
  "with nothing left, the rule is named as the suspect",
  (await page.locator(".carries.attention").count()) === 1,
  await page
    .locator(".carries")
    .allTextContents()
    .then(l => l.join(" | ")),
);
await shot("rules");
await page.locator(".condition-list").nth(1).getByRole("button").click();
await settle();
check("removed again", (await project(page, "rule")).list.length === 0);

// Rings and limits
await tab(say("Search", "Suche"));
await page.getByRole("button", { name: say("3 atoms", "3 Atomen") }).click();
await settle();
check(
  "the ring says what it carries",
  /\d|changes|ändert/.test(await text(".rings .carries")),
  await text(".rings .carries"),
);
await shot("search");
await press(say("Search with these conditions", "Mit diesen Bedingungen suchen"));
await page.locator(".last-search").waitFor();
check("the search is in the record", (await project(page, "run")).list.length === 1, await text(".last-search"));

// The input and a text by hand
await tab(say("LSD input", "LSD-Eingabe"));
await page.locator(".input-lines").waitFor();
const origin = page.locator(".input-lines tr", { hasText: "BOND 1 15" });
check("a line names its origin", /C1–O1/.test(await origin.textContent()), await origin.textContent());
await shot("input");
await press(say("Edit by hand…", "Von Hand bearbeiten…"));
const area = page.getByRole("textbox", { name: say("LSD input", "LSD-Eingabe") });
const generated = await area.inputValue();
await area.fill(generated.replace("EXIT", 'DEFF F2 "/elsewhere/ring"\nCOUF "../count"\nEXIT'));
await page.locator(".input-warnings .alarm").waitFor();
check(
  "a text that would overwrite a file cannot be used",
  await page.getByRole("button", { name: say("Use this text", "Diesen Text benutzen") }).isDisabled(),
  await text(".input-warnings"),
);
await shot("warnings");
await area.fill(generated.replace(/^BOND.*\n/m, "").replace(/^(HMBC 1 5|ELIM|; l).*\n/gm, ""));
await page.waitForFunction(() => document.querySelectorAll(".input-warnings p").length === 0);
await press(say("Use this text", "Diesen Text benutzen"));
await page.locator(".by-hand").waitFor();
check("the search no longer follows the entries", (await state()) === "by_hand");
await press(say("Search with this text", "Mit diesem Text suchen"), page.locator(".conditions-page"));
await page.locator(".last-search").waitFor();
await shot("by-hand");
await page.keyboard.press("Escape");
await page.locator(".objection").waitFor();
await page.getByRole("tab", { name: say("Doubts", "Zweifel") }).click();
await page.locator('.doubt[data-weight="objection"]').first().waitFor();
check("the result says that it rests on a text by hand", /by hand|von Hand/.test(await text(".doubt")));
await shot("by-hand-doubts");
await press(say("Back to the generated input", "Zurück zur erzeugten Eingabe"), page.locator(".doubt").first());
await page.waitForFunction(() => /^\d/.test(document.querySelector(".remains-number")?.textContent ?? ""));
check("one press leads back", (await state()) === "done", await text(".remains-number"));

// Surge, found by its name
await page.keyboard.press(process.platform === "darwin" ? "Meta+K" : "Control+K");
await page.keyboard.type("Surge");
await page.waitForTimeout(200);
await page.keyboard.press("Enter");
await page.locator(".engine").nth(1).click();
await page.waitForFunction(() => document.querySelectorAll(".engine")[1]?.hasAttribute("data-selected"));
check("Surge names what it leaves aside", /29/.test(await page.locator(".engine").nth(1).textContent()));
await page.keyboard.press("Escape");
await page.locator(".objection").waitFor();
check("and so does the result", /29/.test(await text(".objection")), await text(".objection"));
await shot("surge");
await press(say("Use LSD", "LSD benutzen"), page.locator(".doubt").first());
await page.waitForFunction(() => /^\d/.test(document.querySelector(".remains-number")?.textContent ?? ""));
check("back to LSD", true, await text(".remains-number"));

// Every step can be taken back
await press(say("Undo", "Rückgängig"));
await page.waitForTimeout(300);
const engine = await page.evaluate(
  async () => (await import("/src/core/project.ts")).useProject.getState().entities.get("search")?.engine,
);
check("undo brings the engine back that was chosen before", engine === "surge");
await finish(browser);
