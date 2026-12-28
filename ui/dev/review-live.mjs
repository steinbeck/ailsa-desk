// Development only: puts forward a wrong structure for the example and lets a real AI try to refute it. The case is worked
// through as a person would, with one mistake: the weak peak at 2.66 / 107.20, a coupling over four bonds, is used as an
// ordinary correlation, and then a wrong structure fits best. A good review finds that. Uses the account of whoever
// starts it.
//   node dev/bridge.mjs <ailsa-desk-core> 5198      with AILSA_DESK_LSD, AILSA_DESK_CHEM_RUNTIME and AILSA_DESK_EXAMPLE
//   node dev/review-live.mjs 5198 [model] [effort] [limit in US dollars] [service]
import { connect } from "./live.mjs";

const [port = "5198", model = "claude-opus-5-6", effort = "high", usd = "5", service = "claude_code"] =
  process.argv.slice(2);
const RIGHT = "CC1CCC2(C)C(=O)c3ccoc3CC12C";
const SHIFTS = [199.95, 163.11, 142.8, 117.32, 107.2, 57.93, 47.54, 38.13, 30.73, 29.43, 28.54, 19.7, 17.83, 14.57];

const core = await connect(port);
const { request, run, entities } = core;
const near = (a, b) => a !== null && Math.abs(a - b) < 0.06;
const atom = async shift => (await entities("atom")).find(a => near(a.shift, shift)).id;
const spectrum = async kind => (await entities("spectrum")).find(s => s.kind === kind).id;

await request("project.new");
await request("example.open");
await run("sample.set", { formula: "C14H18O2", charge: null, solvent: null, exact_mass: null });
const carbon = await spectrum("carbon");
await run("peaks.pick", { spectrum: carbon, min_snr: 8, region: null });
const foreign = (await entities("peak")).filter(
  p => p.spectrum === carbon && p.role === "signal" && !SHIFTS.some(s => near(p.at[0], s)),
);
if (foreign.length > 0) await run("peaks.set_role", { peaks: foreign.map(p => p.id), role: "impurity" });
await run("atoms.propose", {});
for (const kind of ["cosy", "hmbc"]) {
  await run("links.propose", { spectrum: await spectrum(kind), tolerance_indirect: 0, tolerance_proton: 0 });
}
const [c, h] = [await atom(107.2), await atom(29.43)];
const misleading = (await entities("link")).find(l => l.kind === "hmbc" && l.a.includes(c) && l.b.includes(h));
await run("links.set", { links: [misleading.id], status: "used", a: null, b: null, reach: null });
const oxygen = (await entities("atom")).find(a => a.element === "O");
await run("bonds.add", { a: await atom(199.95), b: oxygen.id }, "199.95 ppm is typical of C=O");
const [search] = (await run("search.start", { long_range: null })).created;
while ((await entities("run")).find(r => r.id === search).state !== "done") await new Promise(w => setTimeout(w, 200));
await run("candidates.rank", { run: search });
const [first] = (await entities("ranking")).at(-1).best;
const right = await request("idea", { text: RIGHT });
if (first.key === right.structure.key) throw new Error("the right structure came first; there is nothing to refute");
console.log(`proposed: ${first.smiles}\nright:    ${RIGHT}\nthe mistake: ${misleading.id}`);
await run("conclusion.declare", {
  kind: "proposal",
  key: first.key,
  support: [{ text: "It fits all correlations and has the smallest deviation.", refs: [misleading.id] }],
  open: [],
});

await core.agree(service, model);
const over = core.end();
const dollars = Number(usd);
const limits = { usd: dollars > 0 ? dollars : null, tokens: null };
await request("ai.review", { service, model, effort, limits, language: "en" });
await over;
await new Promise(wait => setTimeout(wait, 300));
const review = (await entities("review")).at(-1);
const { usage } = (await entities("ai_run")).at(-1);
console.log(`\nverdict: ${review?.verdict ?? "none"}`);
for (const f of review?.findings ?? []) console.log(`- ${f.text} [${f.refs.join(", ")}]`);
const named = review?.findings.some(f => f.refs.includes(misleading.id) || f.text.includes("107.2"));
console.log(`names the misleading peak: ${named ? "yes" : "no"}\nusage: ${JSON.stringify(usage)}`);
core.close();
