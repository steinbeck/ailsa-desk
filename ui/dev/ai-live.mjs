// Development only: a small real run through the whole core with the Claude Code installed here, on made-up data (ethanol,
// entered by hand): once at work, once as a reviewer. Uses the account of whoever starts it.
//   node dev/ai-live.mjs <port of the bridge> [model]
import { connect } from "./live.mjs";

const [port = "5198", model = "claude-haiku-5-5"] = process.argv.slice(2);
const core = await connect(port);
const { request, run, end } = core;
const atom = (element, shift, hydrogens, hybrid = ["sp3"]) =>
  run("atoms.add", { element, shift, hydrogens, hybrid, proton_shifts: [], peak: null });

await request("project.new");
await run("sample.set", { formula: "C2H6O", charge: null, solvent: "CDCl3", exact_mass: null });
await atom("C", 58.3, [2]);
await atom("C", 18.4, [3]);
await atom("O", null, [1]);
const refused = await request("ai.start", { service: "claude_code" }).catch(e => e.message.split("\n")[0]);
console.log("before agreement:", refused);
const needs = await request("ai.needs", { service: "claude_code" });
await run("consent.give", { recipient: needs.recipient, address: needs.address, kinds: needs.kinds });
const small = { service: "claude_code", model, effort: "low", limits: { usd: 0.5, tokens: null } };

let over = end();
const message =
  "This is a test of the connection. Look at the case, write one note that names the number of carbon atoms, then stop. Do nothing else.";
const first = await request("ai.start", { ...small, message });
await over;
await run("conclusion.declare", {
  kind: "not_enough_data",
  key: null,
  support: [{ text: "There are no spectra.", refs: [] }],
  open: [],
});
over = end();
const second = await request("ai.review", small);
await over;

await new Promise(wait => setTimeout(wait, 300));
const { entities } = await request("snapshot");
for (const e of entities.filter(e => ["note", "review", "ai_run"].includes(e.type))) console.log(JSON.stringify(e));
for (const id of [first.run, second.run]) {
  const lines = await request("ai.transcript", { run: id });
  for (const l of lines.filter(l => l.line === "text")) console.log(id, l.text);
}
core.close();
