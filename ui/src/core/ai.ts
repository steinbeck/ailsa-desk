/** The AI run that is going on or was the last one: what it says, what it is doing, what it wants to know. */
import { create } from "zustand";
import type { AiRun } from "../generated/AiRun";
import type { RunEvent } from "../generated/RunEvent";
import { onEvent, request } from "./client";
import { attempt } from "./notice";
import { useAll, useProject } from "./project";

export interface Said {
  key: string;
  by: "ai" | "user" | "app";
  text: string;
  /** The last step of the record when this was said, so that words and steps can be shown in one order. */
  after: number;
  /** Still being written. */
  open?: boolean;
}

interface AiState {
  said: readonly Said[];
  /** What it is doing at this moment, as the name of a tool; none while it thinks or writes. */
  tool: string | null;
  /** Its latest considerations, if the service tells them. */
  thought: string;
  /** Used share of a subscription, 0 to 1. */
  plan: number | null;
  /** Why it is waiting for the service. */
  retrying: boolean;
}

const nothing: AiState = { said: [], tool: null, thought: "", plan: null, retrying: false };
export const useAi = create<AiState>(() => nothing);

/** A line of the transcript as the core gives it. */
interface Told {
  by: Said["by"];
  text: string;
  after_step: number;
}

const lastStep = () => useProject.getState().steps.at(-1)?.step ?? 0;

function add(by: Said["by"], text: string, key: string): void {
  if (!text.trim()) return;
  useAi.setState(s => ({ said: [...s.said, { key, by, text, after: lastStep() }] }));
}

let counter = 0;

function hear(run: string, news: RunEvent): void {
  switch (news.is) {
    case "text": {
      const key = `${run} ${news.part}`;
      useAi.setState(s => {
        const known = s.said.findIndex(x => x.key === key && x.open);
        if (known < 0) {
          return { retrying: false, said: [...s.said, { key, by: "ai", text: news.more, after: lastStep(), open: true }] };
        }
        const said = [...s.said];
        said[known] = { ...(said[known] as Said), text: (said[known] as Said).text + news.more };
        return { said };
      });
      break;
    }
    case "thought":
      useAi.setState(s => ({ thought: (s.thought + news.more).slice(-600), retrying: false }));
      break;
    case "withdrawn":
      useAi.setState(s => ({ said: s.said.filter(x => x.key !== `${run} ${news.part}` || !x.open) }));
      break;
    case "call":
      useAi.setState(s => ({
        tool: news.tool,
        thought: "",
        retrying: false,
        said: s.said.map(x => (x.open ? { ...x, key: `${x.key} done`, open: false } : x)),
      }));
      break;
    case "call_ended":
      useAi.setState({ tool: null });
      break;
    case "delivered":
      break;
    case "plan":
      useAi.setState({ plan: news.plan.used });
      break;
    case "retrying":
      useAi.setState({ retrying: true });
      break;
    case "state":
      if (news.state.state !== "running") {
        useAi.setState(s => ({
          tool: null,
          thought: "",
          retrying: false,
          said: s.said.map(x => (x.open ? { ...x, key: `${x.key} done`, open: false } : x)),
        }));
      }
      break;
  }
}

onEvent(event => {
  if (event.event === "ai") hear(event.run, event.news);
  if (event.event === "project_changed") {
    useAi.setState(nothing);
    void recall();
  }
});

/** Words of earlier runs, after a project was opened. */
async function recall(): Promise<void> {
  // The entities arrive with the snapshot; a project without runs has nothing to recall.
  await new Promise(resolve => setTimeout(resolve, 0));
  const stop = useProject.subscribe(async s => {
    if (s.status !== "open") return;
    stop();
    const said: Said[] = [];
    for (const entity of s.entities.values()) {
      if (entity.type !== "ai_run") continue;
      const lines = await request<Told[]>("ai.transcript", { run: entity.id }).catch(() => []);
      for (const line of lines) {
        counter += 1;
        said.push({ key: `${entity.id} told ${counter}`, by: line.by, text: line.text, after: line.after_step });
      }
    }
    if (said.length > 0) useAi.setState(now => ({ said: [...said, ...now.said] }));
  });
}

const LIVE: readonly AiRun["state"]["state"][] = ["running", "paused", "asking", "taken_over"];
export const isLive = (run: AiRun) => LIVE.includes(run.state.state);

/** The run that is going on, else the last one. */
export function useRun(): AiRun | null {
  const runs = useAll("ai_run");
  return runs.find(isLive) ?? runs.at(-1) ?? null;
}

export const pause = () => attempt(request("ai.pause"));
export const goOn = () => attempt(request("ai.go_on"));
export const takeOver = () => attempt(request("ai.take_over"));
export const handBack = (note?: string) => attempt(request("ai.hand_back", note ? { note } : {}));
export const stop = () => attempt(request("ai.stop"));
export const resume = (run: string, message?: string) =>
  attempt(request("ai.resume", message ? { run, message } : { run }));
export const decide = (agree: boolean, remark?: string) =>
  attempt(request("ai.decide", remark ? { agree, remark } : { agree }));

/** A message or the answer to a question. */
export async function say(text: string): Promise<boolean> {
  const words = text.trim();
  if (!words) return false;
  const done = (await attempt(request("ai.say", { text: words }).then(() => true))) ?? false;
  counter += 1;
  if (done) add("user", words, `mine ${counter}`);
  return done;
}
