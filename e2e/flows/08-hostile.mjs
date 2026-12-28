/**
 * Files from strangers in which every text says something that would do harm if the page took it for more than text: markup,
 * scripts, links, addresses. The app has to show it as it is, load nothing and run nothing. If the whole run takes place in a
 * network of its own (e2e/linux/alone.sh), an address that is fetched after all shows there as well.
 */
import assert from "node:assert/strict";
import { writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { newData, sleep, until } from "../lib/app.mjs";

export const title = "Files from strangers: text stays text";

const PROJECT = resolve(import.meta.dirname, "../../crates/desk-app/tests/data/hostile.ailsadesk");

/** A small infrared spectrum; the texts are the ones every field of the file allows. */
const measured = text => `##TITLE= ${text}
##JCAMP-DX= 4.24
##DATA TYPE= INFRARED SPECTRUM
##ORIGIN= ${text}
##OWNER= ${text}
##SPECTROMETER/DATA SYSTEM= ${text}
##SAMPLE DESCRIPTION= ${text}
##NAMES= ${text}
##XUNITS= 1/CM
##YUNITS= TRANSMITTANCE
##XFACTOR= 1.0
##YFACTOR= 0.001
##FIRSTX= 700
##LASTX= 709
##NPOINTS= 10
##FIRSTY= 0.9
##XYDATA= (X++(Y..Y))
700 900 890 880 400 200 410 880 890
708 900 905
##END=
`;

/** Watches the page from before the file arrives. */
const watch = page =>
  page.evaluate(() => {
    window.refused = [];
    document.addEventListener("securitypolicyviolation", e =>
      window.refused.push(`${e.violatedDirective} ${e.blockedURI}`),
    );
  });

/** What must not be there, whatever is on show. */
async function harmless(page, where) {
  const found = await page.evaluate(() => ({
    hurt: window.hurt ?? null,
    refused: window.refused,
    // Nothing in this app is an image from an address, a frame, or a link of the page itself.
    foreign: [
      ...document.querySelectorAll(
        "img, iframe, object, embed, a[href], base, meta[http-equiv], form[action], [onerror], [onload]",
      ),
    ]
      .filter(e => !(e.tagName === "IMG" && /^(blob|data):/.test(e.getAttribute("src") ?? "")))
      .map(e => e.outerHTML.slice(0, 200)),
    scripts: [...document.scripts].filter(s => !s.src.startsWith("app:") && !s.src.startsWith(location.origin)).length,
    address: location.href,
  }));
  assert.equal(found.hurt, null, `${where}: something was run`);
  assert.deepEqual(found.foreign, [], where);
  assert.equal(found.scripts, 0, where);
  assert.deepEqual(found.refused, [], `${where}: the page asked for something it may not have`);
  return found.address;
}

/** Payloads that can be read on the screen at this moment. */
const shown = page =>
  page.evaluate(() => {
    // biome-ignore lint/performance/useDomNodeTextContent: what can be read counts, not what is hidden
    const text = `${document.body.innerText} ${[...document.querySelectorAll("[title], [aria-label], input")]
      .map(e => `${e.getAttribute("title")} ${e.getAttribute("aria-label")} ${e.value ?? ""}`)
      .join(" ")}`;
    return (text.match(/hurt/gi) ?? []).length;
  });

export default async function flow({ start, step, shot, folder }) {
  let app;
  let page;
  let home;
  await step("the hostile project opens and shows its texts", async () => {
    app = await start({ data: newData(), files: [PROJECT] });
    page = app.page;
    await watch(page);
    await page.locator(".record .step").first().waitFor({ timeout: 60_000 });
    await sleep(800);
    home = await harmless(page, "at the start");
    const n = await shown(page);
    assert.ok(n > 10, `only ${n} of its texts are on the screen, so there is nothing to see here`);
    await shot(page, "opened");
    return `${n} payloads on the screen`;
  });

  await step("every view shows them as text", async () => {
    const notes = [];
    for (const tab of await page.getByRole("tab").all()) {
      const name = (await tab.innerText()).trim();
      await tab.click();
      await sleep(400);
      await harmless(page, name);
      notes.push(`${name} ${await shown(page)}`);
    }
    await shot(page, "views");
    return notes.join(", ");
  });

  await step("so does everything that opens", async () => {
    // Every step of the record marks what it was about; every button of the frame says what it does.
    for (const row of (await page.locator(".record .step-main").all()).slice(-30)) await row.click();
    await harmless(page, "the record");
    // What stands behind them is told in full, with the exchange between AI and app.
    for (const row of (await page.locator(".record :is(.step, .look)").all()).slice(-30)) {
      await row.locator(".twist").first().click();
      const inner = row.locator(":is(.details, .looks) .twist");
      for (let n = (await inner.count()) - 1; n >= 0; n--) await inner.nth(n).click();
    }
    await sleep(600);
    await harmless(page, "the details of the record");
    await shot(page, "details");
    for (const button of (
      await page.locator(".atom-row .atom-main, .side button[aria-haspopup], .conclusion button").all()
    ).slice(0, 12)) {
      if (!(await button.isVisible().catch(() => false)) || (await button.isDisabled())) continue;
      await button.hover();
      await button.click();
      await sleep(150);
      await harmless(page, "a window at the side");
      await page.keyboard.press("Escape");
    }
    for (const [keys, name] of [
      ["ControlOrMeta+K", "the list of actions"],
      ["F1", "the help"],
      ["ControlOrMeta+,", "the settings"],
    ]) {
      await page.keyboard.press(keys);
      await sleep(400);
      await harmless(page, name);
      await page.keyboard.press("Escape");
      await page.keyboard.press("Escape");
    }
  });

  await step("the page is still the same", async () => {
    assert.equal(await harmless(page, "at the end"), home);
    assert.deepEqual(app.problems, []);
    assert.equal(await app.close(), 0);
    const complaints = app
      .log()
      .split("\n")
      .filter(l => /refused|blocked|hurt/i.test(l));
    assert.deepEqual(complaints, []);
  });

  await step("a hostile measurement is a spectrum with a strange name", async () => {
    const file = join(folder, "hostile.dx");
    writeFileSync(
      file,
      measured(`<img src=x onerror="window.hurt=1"><script>window.hurt=2</script> javascript:window.hurt=3`),
    );
    app = await start({ data: newData(), files: [file] });
    page = app.page;
    await watch(page);
    await until("the spectrum", async () => (await page.locator(".chip").count()) === 1, 60_000);
    await page.getByRole("button", { name: /^Details$/ }).click();
    for (const tab of await page.locator(".workbench-tab").all()) {
      await tab.click();
      await sleep(200);
      await harmless(page, await tab.innerText());
    }
    await shot(page, "measurement");
    const n = await shown(page);
    assert.ok(n > 0, "its texts are not on the screen");
    assert.equal(await app.close(), 0);
    return `${n} payloads on the screen`;
  });
}
