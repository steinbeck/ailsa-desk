// Development and CI: opens every view, window and dialog, in light and dark, with more contrast and in a small window, and
// lets axe-core look at each (WCAG 2.2 A and AA). Then measures the contrast of lines, which axe does not.
//
//   node dev/accessible.mjs [<folder for pictures>]     AILSA_DESK_PAGE says where the page is
import AxeBuilder from "@axe-core/playwright";
import { chromium } from "@playwright/test";
import { openAtom } from "./operate.mjs";

const out = process.argv[2];
const address = process.env.AILSA_DESK_PAGE ?? "http://127.0.0.1:5199/";
const RULES = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];
const browser = await chromium.launch({ args: ["--ignore-gpu-blocklist", "--enable-unsafe-swiftshader"] });
const problems = new Map();
let looked = 0;

async function look(page, name) {
  await page.waitForTimeout(250);
  looked++;
  if (out) await page.screenshot({ path: `${out}/${name.replace(/\W+/g, "-")}.png` });
  const { violations } = await new AxeBuilder({ page }).withTags(RULES).analyze();
  for (const v of violations)
    for (const node of v.nodes) {
      // Lists below a search field are scrolled with the arrow keys while the focus stays in the field.
      if (v.id === "scrollable-region-focusable" && /found|block-menu/.test(node.html)) continue;
      const what = `${v.id}: ${node.target.join(" ")}\n    ${v.help}\n    ${(node.any[0] ?? node.all[0] ?? node.none[0])?.message ?? ""}`;
      problems.set(what, [...(problems.get(what) ?? []), name]);
    }
}

async function through(name, options) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, locale: "en-GB", ...options });
  const page = await context.newPage();
  page.on("pageerror", e => problems.set(`fault in the page: ${e}`, [name]));
  await page.goto(address);
  const isMac = await page.evaluate(() => navigator.userAgent.includes("Mac"));
  const key = k => page.keyboard.press(`${isMac ? "Meta" : "Control"}+${k}`);
  const action = async words => {
    await key("k");
    await page.locator(".search-input").fill(words);
    await page.waitForTimeout(80);
    await page.keyboard.press("Enter");
    await page.waitForTimeout(150);
  };
  const closed = () => page.waitForSelector("[role=dialog]", { state: "detached" });

  await page.waitForSelector(".start");
  await look(page, `${name} start`);
  await key("n");
  await page.waitForSelector(".frame");
  await look(page, `${name} empty project`);
  await action("first steps");
  await page.waitForSelector(".tour");
  await page.waitForSelector(".chip");
  await look(page, `${name} tour, 13C`);
  // The tour brings a complete case with it.
  for (let i = 0; i < 14; i++) {
    await page.waitForFunction(
      n => /\d+/.exec(document.querySelector(".tour-about p")?.textContent ?? "")?.[0] === String(n),
      i + 1,
    );
    // Either the button of the tour itself or the one of the question it shows; looking may come before deciding.
    const doIt = page.locator(".tour-buttons > .button:first-child, .tour-offer .button.primary").first();
    const next = page.locator(".tour-ways .button").last();
    for (let n = 0; n < 3 && (await next.isDisabled()) && (await doIt.count()) > 0; n++) {
      // The button goes away as soon as the step before has worked, perhaps just now.
      await doIt.click({ timeout: 2000 }).catch(() => {});
      await page.waitForTimeout(400);
    }
    await page.waitForFunction(
      () => !document.querySelector(".tour-ways .button:last-child")?.hasAttribute("data-disabled"),
      null,
      {
        timeout: 25000,
      },
    );
    if (i === 3) await look(page, `${name} atoms`);
    if (i === 5) await look(page, `${name} HMBC`);
    if (i === 7) await look(page, `${name} two atoms picked`);
    if (i === 8) await look(page, `${name} compare`);
    if (i === 9) {
      await look(page, `${name} correlations, one picked`);
      await page.getByRole("radio", { name: /^(List|Liste)$/ }).check({ force: true });
      await look(page, `${name} correlations as a list`);
      await page.getByRole("radio", { name: /^(Table|Tabelle)$/ }).check({ force: true });
    }
    if (i === 11) await look(page, `${name} correlations, nothing fits`);
    if (i === 13) {
      await page.waitForTimeout(3000);
      await look(page, `${name} doubts`);
    }
    await next.click();
    await page.waitForTimeout(120);
  }
  await page.locator(".tour-ways .button").last().click();
  await key("5");
  await look(page, `${name} report`);
  await key("1");
  await page.waitForTimeout(500);
  for (const chip of ["1H", "DEPT-135", "HSQC"]) {
    await page.locator(".chip", { hasText: new RegExp(`^${chip}$`) }).click();
    await look(page, `${name} ${chip}`);
  }
  // A region being chosen with the keys.
  await page.locator(".plot-area").first().focus();
  for (const press of ["b", "Shift+ArrowRight", "Enter", "Shift+ArrowRight"]) await page.keyboard.press(press);
  await look(page, `${name} region with the keys`);
  await page.keyboard.press("Escape");
  // The panel beside a spectrum, opened by the names of other programs.
  for (const command of ["peak list", "integral list", ".ph"]) {
    if (command === "integral list") await page.locator(".chip", { hasText: /^1H$/ }).click();
    await action(command);
    await look(page, `${name} panel ${command}`);
  }
  // In a small window only one side is open.
  if (await page.locator("#side-left").isHidden()) await key("b");
  await openAtom(page.locator(".atom-row").nth(4), "focus");
  await look(page, `${name} atom dialog`);
  await page.keyboard.press("Escape");
  await key("k");
  await look(page, `${name} search for actions`);
  await page.keyboard.press("Escape");
  await closed();
  await key(",");
  for (const tab of await page.locator(".settings-pages [role=tab]").all()) {
    await tab.click();
    await look(page, `${name} settings, ${await tab.textContent()}`);
  }
  await page.keyboard.press("Escape");
  await closed();
  for (const words of ["rules and bonds", "fragments", "surge", "lsd input"]) {
    await action(words);
    await page.waitForTimeout(600);
    await look(page, `${name} conditions, ${words}`);
    await page.keyboard.press("Escape");
    await closed();
  }
  // A line of the record can be opened, where the window has room for the record.
  const step = page.locator(".step .twist").nth(3);
  if (await step.isVisible()) {
    await step.click();
    await page.locator(".details").waitFor();
    await look(page, `${name} details of a step`);
    await step.click();
    // A message below the bar: the atoms were built on these signals, so the step cannot be taken back.
    const signals = page.locator(".step", { hasText: /times the noise|des Rauschens/ }).first();
    await signals.hover();
    await signals.getByRole("button", { name: /Take back this step|Diesen Schritt zurücknehmen/ }).click();
    await page.locator(".notice-line").waitFor();
    await look(page, `${name} message below the bar`);
    await page.locator(".notice-line button").click();
  }
  for (const window of ["conclusion", "dereplication", "nuzillard", "diagnos", "prompt"]) {
    await action(window);
    await look(page, `${name} window ${window}`);
    await page.keyboard.press("Escape");
    await closed();
  }
  for (const article of ["definition", "manual"]) {
    await action(article);
    await look(page, `${name} help, ${article}`);
  }
  await page
    .locator(".help")
    .getByRole("button", { name: /Close help|Hilfe schließen/ })
    .click();
  await action("playback");
  await page.waitForSelector(".past");
  await page
    .locator(".past")
    .getByRole("button", { name: /One step back|Einen Schritt zurück/ })
    .click();
  await look(page, `${name} the past`);
  await page.getByRole("button", { name: /Back to the present|Zurück zur Gegenwart/ }).click();
  if (await page.locator("#side-right").isHidden()) await key("Shift+b");
  await page.getByRole("button", { name: /Search the record|Verlauf durchsuchen/ }).click();
  await page.locator(".record-search input").fill("nothing like this");
  await look(page, `${name} search of the record`);
  await action("start screen");
  await page.waitForSelector(".recent");
  await look(page, `${name} start with projects`);
  await context.close();
}

/** Lines, marks and letters against what they lie on, computed from the variables of the theme. */
async function contrasts(options, name) {
  const page = await browser.newPage(options);
  await page.goto(address);
  await page.waitForSelector(".start, .frame");
  const list = await page.evaluate(() => {
    const probe = document.body.appendChild(document.createElement("span"));
    const canvas = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
    const rgb = v => {
      probe.style.color = `var(--${v})`;
      canvas.fillStyle = getComputedStyle(probe).color;
      canvas.fillRect(0, 0, 1, 1);
      return [...canvas.getImageData(0, 0, 1, 1).data].slice(0, 3);
    };
    const light = c => {
      const [r, g, b] = c.map(x => x / 255).map(x => (x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4));
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    };
    const ratio = (a, b) => {
      const [x, y] = [light(rgb(a)), light(rgb(b))].sort((p, q) => q - p);
      return (x + 0.05) / (y + 0.05);
    };
    const grounds = ["chart", "panel", "panel-raised"];
    const pairs = [];
    for (const g of grounds) {
      for (const line of ["sea", "sand", "mark", "rule-strong", "focus", "alarm"]) pairs.push([line, g, 3]);
      for (const text of ["ink", "ink-soft", "sea", "sand", "mark", "alarm"]) pairs.push([text, g, 4.5]);
    }
    for (const g of ["shallow", "beach", "mark-soft"]) pairs.push(["ink", g, 4.5]);
    pairs.push(
      ["ink-soft", "shallow", 4.5],
      ["ink-soft", "mark-soft", 4.5],
      ["mark", "mark-soft", 4.5],
      ["on-sea", "sea", 4.5],
    );
    pairs.push(["sea", "mark-soft", 3], ["sand", "beach", 3], ["sand", "mark-soft", 3]);
    return pairs.map(([a, b, wanted]) => ({ a, b, wanted, is: ratio(a, b) }));
  });
  for (const { a, b, wanted, is } of list)
    if (is < wanted) problems.set(`contrast of ${a} on ${b}: ${is.toFixed(2)}, wanted ${wanted}`, [name]);
  const least = list.reduce((x, y) => (y.is / y.wanted < x.is / x.wanted ? y : x));
  console.log(
    `${name}: ${list.length} pairs of colours, tightest ${least.a} on ${least.b} with ${least.is.toFixed(2)} (wanted ${least.wanted})`,
  );
  await page.close();
}

const rounds = {
  light: { colorScheme: "light" },
  dark: { colorScheme: "dark", locale: "de-DE" },
  small: { viewport: { width: 853, height: 533 }, contrast: "more", reducedMotion: "reduce" },
};
// One round alone: AILSA_DESK_ROUND=dark
const only = process.env.AILSA_DESK_ROUND;
for (const colorScheme of ["light", "dark"]) await contrasts({ colorScheme }, colorScheme);
for (const [name, options] of Object.entries(rounds)) if (!only || only === name) await through(name, options);
await browser.close();
for (const [what, where] of problems)
  console.error(
    `${what}\n    in: ${where.slice(0, 4).join("; ")}${where.length > 4 ? ` and ${where.length - 4} more` : ""}`,
  );
console.log(`${looked} views looked at, ${problems.size} findings`);
process.exit(problems.size ? 1 : 0);
