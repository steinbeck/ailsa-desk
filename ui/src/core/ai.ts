/** The AI run that is going on or was the last one: what it says, what it is doing, what it wants to know. */
import { create } from "zustand";
import type { AiRun } from "../generated/AiRun";
import type { RunEvent } from "../generated/RunEvent";
import type { Said as Line } from "../generated/Said";
import type { Usage } from "../generated/Usage";
import { show } from "../spectrum/views";
import { onEvent, request } from "./client";
import { attempt } from "./notice";
import { allOf, useProject } from "./project";
import { pickMany } from "./selection";
import { goTo } from "./stage";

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
  /** More recent than the one in the project, which is written when the state changes. */
  usage: Usage | null;
  /** The window shows what the AI looks at. */
  follow: boolean;
}

const nothing: AiState = { said: [], tool: null, thought: "", plan: null, retrying: false, usage: null, follow: true };
export const useAi = create<AiState>(() => nothing);

const lastStep = () => useProject.getState().steps.at(-1)?.step ?? 0;

function add(by: Said["by"], text: string, key: string): void {
  if (!text.trim()) return;
  useAi.setState(s => ({ said: [...s.said, { key, by, text, after: lastStep() }] }));
}

/** Turns the window to where the AI is looking. */
function turnTo(tool: string, input: unknown): void {
  if (!useAi.getState().follow || useProject.getState().past !== null) return;
  const wish = (typeof input === "object" && input ? input : {}) as {
    spectrum?: unknown;
    region?: unknown;
    links?: unknown;
  };
  const name = tool.replace(/\W/g, "_");
  if (typeof wish.spectrum === "string") {
    goTo("spectra");
    show(wish.spectrum, false);
  } else if (name === "links_look" || name === "links_set") {
    goTo("links");
    if (Array.isArray(wish.links)) pickMany(wish.links.filter((l): l is string => typeof l === "string"));
  } else if (name === "what_if" || name === "why_nothing" || name === "stability_look") goTo("doubts");
  else if (name === "candidate_look" || name === "result_look" || name === "hypothesis") goTo("compare");
}

export const follow = (on: boolean) => useAi.setState({ follow: on });

let counter = 0;

function hear(run: string, news: RunEvent): void {
  switch (news.is) {
    case "text": {
      const key = `${run} ${news.part}`;
      useAi.setState(s => {
        const known = s.said.findIndex(x => x.key === key && x.open);
        if (known < 0) {
          return {
            retrying: false,
            said: [...s.said, { key, by: "ai", text: news.more, after: lastStep(), open: true }],
          };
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
      turnTo(news.tool, news.input);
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
    case "usage":
      useAi.setState({ usage: news.usage });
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
    useAi.setState(s => ({ ...nothing, follow: s.follow }));
    void recall();
  }
});

/** What a line of the transcript says to people; most lines are about tools and usage. */
function spokenIn(line: Line): Pick<Said, "by" | "text"> | null {
  if (line.line === "text" && line.text.trim()) return { by: "ai", text: line.text };
  if (line.line === "question") return { by: "ai", text: line.text };
  if (line.line === "answer") return { by: "user", text: line.text };
  if (line.line === "said" && line.by === "user") return { by: "user", text: line.text };
  return null;
}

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
      const lines = await request<Line[]>("ai.transcript", { run: entity.id }).catch(() => []);
      for (const line of lines) {
        const words = spokenIn(line);
        if (!words) continue;
        // The last step taken before this was said.
        const after = s.steps.findLast(x => x.at <= line.at)?.step ?? 0;
        said.push({ key: `${entity.id} line ${line.n}`, after, ...words });
      }
    }
    if (said.length > 0) useAi.setState(now => ({ said: [...said, ...now.said] }));
  });
}

const LIVE: readonly AiRun["state"]["state"][] = ["running", "paused", "asking", "taken_over"];
export const isLive = (run: AiRun) => LIVE.includes(run.state.state);

/** The run that is going on, else the last one; also while the window shows the past. */
export function useRun(): AiRun | null {
  const runs = useProject(s => allOf((s.present ?? s).entities, "ai_run"));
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
