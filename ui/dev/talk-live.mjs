// Development only: a small real run in which a person speaks to the AI in the middle, takes over, changes something and
// hands back, on made-up data (ethanol, entered by hand). Uses the account of whoever starts it.
//   node dev/talk-live.mjs <port of the bridge> [model]
import { connect } from "./live.mjs";

const [port = "5198", model = "claude-haiku-5-5"] = process.argv.slice(2);
const core = await connect(port);
const { request, run, entities } = core;
const atom = (element, shift, hydrogens, hybrid = ["sp3"]) =>
  run("atoms.add", { element, shift, hydrogens, hybrid, proton_shifts: [], peak: null });

await request("project.new");
await run("sample.set", { formula: "C2H6O", charge: null, solvent: "CDCl3", exact_mass: null });
await atom("C", 58.3, [2]);
await atom("C", 18.4, [3]);
await core.agree("claude_code", model);

let said = false;
let taken = false;
const mine = [];
core.heard = news => {
  if (news.is === "call" && !said) {
    said = true;
    mine.push(request("ai.say", { text: "One more thing: begin the text of every note with the word BLUE." }));
  }
  if (news.is === "call_ended" && !taken && notes() > 0) {
    taken = true;
    mine.push(
      (async () => {
        await request("ai.take_over");
        await atom("O", null, [1]);
        await request("ai.hand_back", { note: "I have added the oxygen." });
      })(),
    );
  }
  if (news.is === "call" && /notes/.test(news.tool)) written += 1;
};
let written = 0;
const notes = () => written;
const over = core.end();
await request("ai.start", {
  service: "claude_code",
  model,
  effort: "low",
  limits: { usd: 0.5, tokens: null },
  message:
    "This is a test of the connection. Do three things, one after the other and each in a step of its own: look at the case; write a note that gives the number of atoms; look at the atoms again and write a second note that gives the number of atoms now and says what the user changed in the meantime. Then stop.",
});
await over;
await Promise.all(mine);
await new Promise(wait => setTimeout(wait, 300));
for (const n of await entities("note")) console.log("note:", n.text);
for (const s of await request("journal", { after: 0, limit: 100 })) console.log(s.step, s.actor.who, s.text.en);
console.log(JSON.stringify((await entities("ai_run")).at(-1).usage));
core.close();
