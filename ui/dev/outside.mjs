// Development only: a program from outside knocks, once let in and once not. Takes pictures of the question and the record.
//   node dev/outside.mjs <folder for pictures> <address>
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { chromium } from "@playwright/test";

const [out = ".", address = "http://127.0.0.1:5199/"] = process.argv.slice(2);

/** Just enough of the Model Context Protocol to call a tool. */
function outsider({ command, args }) {
  const child = spawn(command, args, { stdio: ["pipe", "pipe", "inherit"] });
  const waiting = new Map();
  createInterface({ input: child.stdout }).on("line", line => {
    const message = JSON.parse(line);
    waiting.get(message.id)?.(message);
  });
  let next = 1;
  const call = (name, input) =>
    new Promise(done => {
      const id = next++;
      waiting.set(id, message => done(message.result?.content?.[0]?.text ?? JSON.stringify(message)));
      const _meta = {
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {},
        "io.modelcontextprotocol/clientInfo": { name: "claude-code", version: "2.1.355" },
      };
      const params = { name, arguments: input, _meta };
      child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id, method: "tools/call", params })}\n`);
    });
  return { call, end: () => child.stdin.end() };
}

const browser = await chromium.launch();
for (const [name, colorScheme, locale] of [
  ["light", "light", "en-GB"],
  ["dark", "dark", "de-DE"],
]) {
  const page = await browser.newPage({
    viewport: { width: 1280, height: 800 },
    colorScheme,
    locale,
    deviceScaleFactor: 2,
  });
  page.on("console", m => m.type() === "error" && console.log(name, m.text()));
  page.on("pageerror", e => console.log(name, String(e)));
  const shot = part => page.screenshot({ path: `${out}/${name}-outside-${part}.png` });
  await page.goto(address);
  await page.waitForSelector(".start");
  await page.keyboard.press("ControlOrMeta+,");
  await page.getByRole("tab", { name: /AI access|KI-Zugänge/ }).click();
  const allow = page.getByRole("switch", { name: /Other programs|Andere Programme/ });
  if (!(await allow.isChecked())) await page.getByText(/Other programs on|Andere Programme auf/).click();
  const recipe = page.locator(".recipe pre").nth(1);
  await recipe.waitFor();
  await recipe.scrollIntoViewIfNeeded();
  await shot("1-settings");
  const { mcpServers } = JSON.parse(await recipe.textContent());
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: /Start without spectra|Ohne Spektren/ }).click();
  const program = outsider(mcpServers["ailsa-desk"]);
  const first = program.call("case_look", {});
  await page.locator(".visitor").waitFor();
  await page.waitForTimeout(200);
  await shot("2-question");
  await page
    .getByRole("button", { name: /^(Allow in this|In diesem Projekt)/ })
    .first()
    .click();
  console.log(name, (await first).split("\n")[0]);
  console.log(name, await program.call("notes_add", { text: "Seen from outside." }));
  await page.waitForTimeout(300);
  await shot("3-record");
  program.end();
  await page.close();
}
await browser.close();
