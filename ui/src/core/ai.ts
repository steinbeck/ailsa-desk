/** The AI run that is going on or was the last one: what it says, what it is doing, what it wants to know. */
import { create } from "zustand";
import { isLook, isQuestion, type Look } from "../ai/looks";
import type { AiRun } from "../generated/AiRun";
import type { RunEvent } from "../generated/RunEvent";
import type { Said as Line } from "../generated/Said";
import type { Usage } from "../generated/Usage";
import { onEvent, request } from "./client";
import { catchUp, goAhead, looksAway, turnTo, wait } from "./gaze";
import { attempt } from "./notice";
import { allOf, useProject } from "./project";

export interface Said {
  key: string;
  by: "ai" | "user" | "app";
  text: string;
  /** The last step of the record when this was said, so that words and steps can be shown in one order. */
  after: number;
  /** Still being written. */
  open?: boolean;
  /** Not words, but something it looked at or could not change; the text is empty then. */
  look?: Look;
}

interface AiState {
  said: readonly Said[];
  /** What it is doing at this moment; none while it thinks or writes. */
  tool: Look | null;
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

/** Whether the window goes where the AI looks. Whoever begins to follow is taken there at once. */
export function follow(on: boolean): void {
  useAi.setState({ follow: on });
  if (on) catchUp();
}

/** Changes under way, by the name of the call: one that is refused leaves no step and would otherwise go unseen. */
const pending = new Map<string, Look>();

function addLook(look: Look): void {
  const key = `${look.run} call ${look.call}`;
  useAi.setState(s => ({ said: [...s.said, { key, by: "ai", text: "", after: lastStep(), look }] }));
}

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
    case "call": {
      turnTo(news.tool, news.input, useAi.getState().follow);
      const look = { run, call: news.call, tool: news.tool, input: news.input };
      useAi.setState(s => ({
        tool: look,
        thought: "",
        retrying: false,
        said: s.said.map(x => (x.open ? { ...x, key: `${x.key} done`, open: false } : x)),
      }));
      if (isLook(news.tool)) addLook(look);
      else if (!isQuestion(news.tool)) pending.set(news.call, look);
      break;
    }
    case "call_ended": {
      useAi.setState({ tool: null });
      const change = pending.get(news.call);
      pending.delete(news.call);
      if (change && news.is_error) addLook({ ...change, refused: true });
      break;
    }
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
      if (news.state.state === "running") goAhead(useAi.getState().follow);
      else if (LIVE.includes(news.state.state)) wait(news.state.state === "taken_over");
      else looksAway();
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
    looksAway();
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

/** What was looked at, and changes that were refused, by the number of the line that tells of it. */
export function looksIn(run: string, lines: readonly Line[]): ReadonlyMap<number, Look> {
  const looks = new Map<number, Look>();
  const changes = new Map<string, Look>();
  for (const line of lines) {
    if (line.line === "call") {
      const look = { run, call: line.call, tool: line.tool, input: line.input };
      if (isLook(line.tool)) looks.set(line.n, look);
      else if (!isQuestion(line.tool)) changes.set(line.call, look);
    } else if (line.line === "result" && line.is_error) {
      const change = changes.get(line.call);
      if (change) looks.set(line.n, { ...change, refused: true });
    }
  }
  return looks;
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
      const looks = looksIn(entity.id, lines);
      for (const line of lines) {
        const look = looks.get(line.n);
        const words = look ? { by: "ai" as const, text: "", look } : spokenIn(line);
        if (!words) continue;
        said.push({ key: `${entity.id} line ${line.n}`, after: line.after_step, ...words });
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

/** What the person wrote before the run began, for the record on the screen; the core keeps it in the transcript. */
export function saidBefore(text: string): void {
  counter += 1;
  add("user", text.trim(), `mine ${counter}`);
}

/** A message or the answer to a question. */
export async function say(text: string): Promise<boolean> {
  const words = text.trim();
  if (!words) return false;
  const done = (await attempt(request("ai.say", { text: words }).then(() => true))) ?? false;
  counter += 1;
  if (done) add("user", words, `mine ${counter}`);
  return done;
}
