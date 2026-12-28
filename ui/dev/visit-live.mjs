// Development only: the Claude Code installed here comes as a program from outside and is let in. Nothing is entered into
// its settings. Uses the account of whoever starts it.
//   node dev/visit-live.mjs <port of the bridge> <empty folder> [model]
import { spawn } from "node:child_process";
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { WebSocket } from "ws";

const [port = "5198", folder = ".", model = "claude-haiku-5-5"] = process.argv.slice(2);
const socket = new WebSocket(`ws://127.0.0.1:${port}`);
const waiting = new Map();
let next = 1;
const request = (method, params = {}) =>
  new Promise((fine, problem) => {
    const id = next++;
    waiting.set(id, { fine, problem });
    socket.send(Buffer.concat([Buffer.from([0]), Buffer.from(JSON.stringify({ id, method, params }))]));
  });
socket.on("message", data => {
  if (data[0] !== 0) return;
  const message = JSON.parse(data.subarray(1).toString());
  if (message.id !== undefined) {
    const { fine, problem } = waiting.get(message.id);
    if (message.error) problem(new Error(`${message.error.code}: ${message.error.text.en}`));
    else fine(message.result);
  } else if (message.event === "visitor" && message.visitor.needs) {
    const { recipient, address, kinds } = message.visitor.needs;
    console.log("knocks:", message.visitor.name, message.visitor.version);
    void request("run", { command: { cmd: "consent.give", args: { recipient, address, kinds } } });
  }
});
await new Promise(open => socket.on("open", open));
await request("project.new");
await request("settings.set", { ai: { visitors: true } });
const { claude_desktop } = await request("ai.outside");
const config = join(folder, "mcp.json");
writeFileSync(config, claude_desktop);
const words =
  "Use the ailsa-desk tools: look at the case, then write one note with the text “Hello from outside”. Then stop.";
const claude = spawn(
  "claude",
  ["-p", words, "--model", model, "--strict-mcp-config", "--mcp-config", config, "--setting-sources", ""].concat([
    "--allowedTools",
    "mcp__ailsa-desk__case_look,mcp__ailsa-desk__notes_add",
  ]),
  { cwd: folder, stdio: ["ignore", "inherit", "inherit"] },
);
await new Promise(done => claude.on("exit", done));
for (const s of await request("journal")) console.log(s.step, JSON.stringify(s.actor), s.text.en);
socket.close();
