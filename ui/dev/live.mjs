// Development only: speaks to a core behind `bridge.mjs`, for the scripts that let a real AI work on a small case.
import { WebSocket } from "ws";

const LIVE = ["running", "asking", "paused", "taken_over"];

export async function connect(port) {
  const socket = new WebSocket(`ws://127.0.0.1:${port}`);
  const waiting = new Map();
  let next = 1;
  let ended = () => undefined;
  const core = {
    /** Called with every event of an AI run; replace it to react to one. */
    heard: () => undefined,
    request: (method, params = {}) =>
      new Promise((fine, problem) => {
        const id = next++;
        waiting.set(id, { fine, problem });
        socket.send(Buffer.concat([Buffer.from([0]), Buffer.from(JSON.stringify({ id, method, params }))]));
      }),
    run: (cmd, args, why) => core.request("run", { command: { cmd, args }, ...(why ? { why } : {}) }),
    entities: async type => (await core.request("snapshot")).entities.filter(e => e.type === type),
    /** Resolves when the run that goes on has ended. */
    end: () =>
      new Promise(done => {
        ended = done;
      }),
    /** Agrees for this project to what a run with the service sends. */
    agree: async (service, model) => {
      const { recipient, address, kinds } = await core.request("ai.needs", { service, model });
      await core.run("consent.give", { recipient, address, kinds });
    },
    close: () => socket.close(),
  };
  socket.on("message", data => {
    if (data[0] !== 0) return;
    const message = JSON.parse(data.subarray(1).toString());
    if (message.id !== undefined) {
      const { fine, problem } = waiting.get(message.id);
      if (message.error) problem(new Error(`${message.error.code}: ${message.error.text.en}`));
      else fine(message.result);
    } else if (message.event === "ai") {
      const { is, ...rest } = message.news;
      if (is === "call") console.log("  call", rest.tool, JSON.stringify(rest.input).slice(0, 300));
      if (is === "state") console.log("  state", JSON.stringify(rest.state));
      if (is === "notice" || is === "retrying") console.log(" ", is, JSON.stringify(rest));
      core.heard(message.news);
      if (is === "state" && !LIVE.includes(rest.state.state)) ended();
    }
  });
  await new Promise((open, problem) => {
    socket.on("open", open);
    socket.on("error", problem);
  });
  return core;
}
