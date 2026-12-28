/** Requests to the core and events from it. */
import type { Command } from "../generated/Command";
import type { Event as CoreEvent } from "../generated/Event";
import type { Refusal } from "../generated/Refusal";
import type { Text } from "../generated/Text";
import { shell } from "./transport";

const encoder = new TextEncoder();
const decoder = new TextDecoder();

export interface Data<Head> {
  head: Head;
  bytes: ArrayBuffer;
}

/** The core said no. Nothing was changed; `text` says why in the user's language. */
export class Refused extends Error {
  readonly code: string;
  readonly text: Text;
  constructor(refusal: Refusal) {
    super(refusal.text.en);
    this.code = refusal.code;
    this.text = refusal.text;
  }
}

interface Waiting {
  fine: (value: unknown) => void;
  problem: (error: unknown) => void;
}

const waiting = new Map<number, Waiting>();
const listeners = new Set<(event: CoreEvent) => void>();
const closed = new Set<() => void>();
let next = 1;

shell.onFrame(frame => {
  const view = new DataView(frame.buffer, frame.byteOffset, frame.byteLength);
  let message: Record<string, unknown>;
  let bytes: ArrayBuffer | null = null;
  if (view.getUint8(0) === 0) {
    message = JSON.parse(decoder.decode(frame.subarray(1)));
  } else {
    const length = view.getUint32(1, true);
    message = JSON.parse(decoder.decode(frame.subarray(5, 5 + length)));
    // A copy of its own, so that numbers inside are aligned.
    bytes = frame.slice(5 + length).buffer as ArrayBuffer;
  }
  if ("event" in message) {
    for (const listener of listeners) listener(message as unknown as CoreEvent);
    return;
  }
  const id = message["id"] as number;
  const request = waiting.get(id);
  if (!request) return;
  waiting.delete(id);
  if (bytes) request.fine({ head: message, bytes });
  else if ("error" in message) request.problem(new Refused(message["error"] as Refusal));
  else request.fine(message["result"]);
});

shell.onClosed(() => {
  for (const request of waiting.values()) request.problem(new Error("the core has ended"));
  waiting.clear();
  for (const listener of closed) listener();
});

/** Methods that change the project. */
const CHANGING = new Set(["run", "undo", "redo", "withdraw", "live.once", "ai.start", "ai.resume", "stability.start"]);
let held: Text | null = null;

/** While somebody looks at an earlier step, changes are refused here, whatever part of the window asks for them. */
export function holdChanges(why: Text | null): void {
  held = why;
}

export function request<T>(method: string, params: unknown = null): Promise<T> {
  if (held && CHANGING.has(method)) return Promise.reject(new Refused({ code: "past", text: held }));
  const id = next++;
  const json = encoder.encode(JSON.stringify({ id, method, params }));
  const frame = new Uint8Array(json.length + 1);
  frame.set(json, 1);
  return new Promise<T>((fine, problem) => {
    waiting.set(id, { fine: fine as (value: unknown) => void, problem });
    shell.send(frame);
  });
}

export function onEvent(listener: (event: CoreEvent) => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function onClosed(listener: () => void): () => void {
  closed.add(listener);
  return () => closed.delete(listener);
}

type Name = Command["cmd"];
type ArgsOf<N extends Name> = Extract<Command, { cmd: N }>["args"];
/** Arguments that may be null may also be left out. */
type Loose<T> = { [K in keyof T as null extends T[K] ? never : K]: T[K] } & {
  [K in keyof T as null extends T[K] ? K : never]?: T[K];
};

export interface Receipt {
  step: number | null;
  text: Text;
  created: string[];
}

/** Carries out a command. */
export function run<N extends Name>(cmd: N, args: Loose<ArgsOf<N>>, why?: string): Promise<Receipt> {
  return request<Receipt>("run", { command: { cmd, args }, why: why ?? null });
}
