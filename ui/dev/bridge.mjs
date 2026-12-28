// Development and tests only: runs the core and passes its frames through a WebSocket on this computer, so that the
// interface can be opened in an ordinary browser. Never part of the packaged app.
//
//   node dev/bridge.mjs <path of ailsa-desk-core> [port]
import { spawn } from "node:child_process";
import { WebSocketServer } from "ws";

const [program, port = "5198"] = process.argv.slice(2);
if (!program) {
  console.error("usage: node dev/bridge.mjs <ailsa-desk-core> [port]");
  process.exit(2);
}

new WebSocketServer({ host: "127.0.0.1", port: Number(port), maxPayload: 1 << 28 }).on("connection", socket => {
  const core = spawn(program, ["serve"], { stdio: ["pipe", "pipe", "inherit"] });
  let rest = Buffer.alloc(0);
  core.stdout.on("data", chunk => {
    rest = rest.length ? Buffer.concat([rest, chunk]) : chunk;
    while (rest.length >= 4) {
      const length = rest.readUInt32LE(0);
      if (rest.length < 4 + length) break;
      socket.send(rest.subarray(4, 4 + length));
      rest = rest.subarray(4 + length);
    }
  });
  socket.on("message", data => {
    const head = Buffer.alloc(4);
    head.writeUInt32LE(data.length);
    core.stdin.write(head);
    core.stdin.write(data);
  });
  socket.on("close", () => core.stdin.end());
  core.on("exit", () => socket.close());
});
console.log(`bridge on 127.0.0.1:${port}`);
