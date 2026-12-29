// Development only: the bar at the top with everything that can stand in it at once, in several widths. Nothing may lie on top
// of anything else or outside the window.   AILSA_DESK_PAGE=… node dev/check-head.mjs <folder for pictures> [light|dark] [en-GB|de-DE]
import { check, finish, openExample, start } from "./operate.mjs";

const [out = ".", scheme = "light", locale = "en-GB"] = process.argv.slice(2);
const { browser, page } = await start({ scheme, locale });
await openExample(page);

const FILE =
  "“A project with a long name.ailsadesk” came from an older version of the app and is now saved in the new format. The old file is kept as “A project with a long name (format 1).ailsadesk”.";
const REFUSED =
  "This cannot be taken back: step 14 builds on it, the correlation 163.11 / 0.93 belongs to this signal. Take back step 14 first.";
const QUESTION = "Does the sample come from an essential oil, or was it made in a laboratory from something you know?";
/** States of a run as the core writes them; null: no run, so the next question stands there. */
const RUNS = {
  question: null,
  running: { state: "running" },
  asking: { state: "asking", question: QUESTION, wants: null },
  "quota used up": { state: "quota_used_up", resets_at: "2030-01-02T18:30:00Z" },
};

/** Puts the page into a state without the core knowing of it. */
const put = (state, file, refused) =>
  page.evaluate(
    async ([state, file, refused]) => {
      const { useProject } = await import("/src/core/project.ts");
      const { complain, dismiss } = await import("/src/core/notice.ts");
      const { useAi } = await import("/src/core/ai.ts");
      const entities = new Map(useProject.getState().entities);
      entities.delete("ai1");
      const usage = {
        requests: 9,
        input_tokens: 412_000,
        output_tokens: 30_000,
        cache_read_tokens: 0,
        cache_write_tokens: 0,
        cost_usd: null,
        basis: "unknown",
      };
      const run = {
        type: "ai_run",
        id: "ai1",
        role: "solver",
        about: null,
        provider: "Claude Code",
        service: "claude_code",
        recipient: "Anthropic",
        address: "Claude Code",
        model: "claude-opus-5-6",
        effort: "high",
        strategy: "0123456789ab",
        usage,
        limit_usd: null,
        limit_tokens: 1_000_000,
        told: 0,
      };
      if (state) entities.set("ai1", { ...run, state });
      const words =
        "The methyl groups couple with the carbonyl carbon, so they stand beside it. I look at the furan next.";
      useAi.setState({ said: state ? [{ key: "x", by: "ai", text: words, after: 0 }] : [] });
      const problem = file ? { en: file, de: file } : null;
      const saved = { name: "A project with a long name.ailsadesk", path: "/x", up_to_date: true, problem };
      useProject.setState({ entities, saved });
      if (refused) complain(refused);
      else dismiss();
    },
    [state, file, refused],
  );

/** Pairs that lie on top of each other, and what reaches beyond the window. */
const faults = () =>
  page.evaluate(() => {
    const parts = [
      ...document.querySelectorAll(
        ".head button, .head input, .head strong, .head p, .head .ai-cost, .save-name, .save-word",
      ),
    ]
      .filter(e => e.getClientRects().length > 0 && !e.closest(".visually-hidden"))
      .map(e => ({
        e,
        name: e.getAttribute("aria-label") ?? e.textContent.slice(0, 20),
        box: e.getBoundingClientRect(),
      }));
    const over = (a, b) =>
      Math.min(a.right, b.right) - Math.max(a.left, b.left) > 2 &&
      Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 2;
    const found = [];
    for (const [i, a] of parts.entries()) {
      if (a.box.left < -1 || a.box.right > window.innerWidth + 1) found.push(`${a.name} is outside`);
      for (const b of parts.slice(i + 1))
        if (!a.e.contains(b.e) && !b.e.contains(a.e) && over(a.box, b.box)) found.push(`${a.name} | ${b.name}`);
    }
    const words = document.querySelector(".ai-words")?.getBoundingClientRect().width;
    if (words !== undefined && words < 200) found.push(`${Math.round(words)} pixels are left for the words of the AI`);
    return found;
  });

for (const width of [1280, 1000, 900, 750]) {
  await page.setViewportSize({ width, height: 800 });
  for (const [name, state] of Object.entries(RUNS)) {
    const found = [];
    for (const [file, refused] of [
      [null, null],
      [FILE, null],
      [null, REFUSED],
      [FILE, REFUSED],
    ]) {
      await put(state, file, refused);
      await page.waitForTimeout(150);
      found.push(...(await faults()));
    }
    await page.screenshot({ path: `${out}/head-${width}-${name.replaceAll(" ", "-")}.png` });
    check(
      `${width}, ${name}: with and without messages`,
      found.length === 0,
      [...new Set(found)].slice(0, 3).join("; "),
    );
  }
}

// A message about the file can be put aside; its word in the bar brings it back.
await page.setViewportSize({ width: 1280, height: 800 });
await put(null, FILE, null);
const lines = page.locator(".notice-line");
await lines.getByRole("button").click();
check("the message is put aside", (await lines.count()) === 0);
await page.locator(".save-word").click();
check("and comes back", (await lines.count()) === 1);
await finish(browser);
