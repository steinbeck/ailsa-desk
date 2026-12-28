/** The AI run that is going on or was the last one: what it says, what it is doing, what it wants to know. */
import { create } from "zustand";
import type { AiRun } from "../generated/AiRun";
import type { Limits } from "../generated/Limits";
import type { PlanUse } from "../generated/PlanUse";
import type { RunEvent } from "../generated/RunEvent";
import type { Said as Line } from "../generated/Said";
import type { Usage } from "../generated/Usage";
import type { Wish } from "../generated/Wish";
import { said as inWords, language, tr } from "../i18n";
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
  /** Still being written: the part of the answer it belongs to. The core counts anew whenever a run goes on. */
  open?: number;
}

interface AiState {
  said: readonly Said[];
  /** What it is doing at this moment, as the name of a tool; none while it thinks or writes. */
  tool: string | null;
  /** Its latest considerations, if the service tells them. */
  thought: string;
  /** How much of a subscription is used, for each window of time the service names. */
  plan: readonly PlanUse[];
  /** Why it is waiting for the service. */
  retrying: boolean;
  /** More recent than the one in the project, which is written when the state changes. */
  usage: Usage | null;
  /** The window shows what the AI looks at. */
  follow: boolean;
}

const nothing: AiState = { said: [], tool: null, thought: "", plan: [], retrying: false, usage: null, follow: true };
export const useAi = create<AiState>(() => nothing);

const lastStep = () => useProject.getState().steps.at(-1)?.step ?? 0;

let counter = 0;
const newKey = () => {
  counter += 1;
  return `heard ${counter}`;
};

function add(by: Said["by"], text: string): void {
  if (!text.trim()) return;
  useAi.setState(s => ({ said: [...s.said, { key: newKey(), by, text, after: lastStep() }] }));
}

/** Nothing is being written any more. */
const closed = (said: readonly Said[]) => said.map(({ open: _, ...rest }) => rest);

/** What an AI wants to change of a person's decisions, in one line. */
export function wishWords(wish: Wish): string {
  const changes = wish.changes.map(c => `${inWords(c.what)}: ${inWords(c.before)} → ${inWords(c.after)}`);
  if (changes.length === 0) return [inWords(wish.text), wish.why].filter(Boolean).join(" ");
  const more = wish.more > 0 ? ` (+ ${wish.more})` : "";
  return [`${changes.join("; ")}${more}.`, wish.why].filter(Boolean).join(" ");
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
  else if (
    name === "candidate_look" ||
    name === "result_look" ||
    name === "hypothesis" ||
    name === "compare_look" ||
    name === "common_look"
  )
    goTo("compare");
}

export const follow = (on: boolean) => useAi.setState({ follow: on });

function hear(news: RunEvent): void {
  switch (news.is) {
    case "text": {
      useAi.setState(s => {
        const known = s.said.findIndex(x => x.open === news.part);
        if (known < 0) {
          return {
            retrying: false,
            said: [...s.said, { key: newKey(), by: "ai", text: news.more, after: lastStep(), open: news.part }],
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
      useAi.setState(s => ({ said: s.said.filter(x => x.open !== news.part) }));
      break;
    case "call":
      turnTo(news.tool, news.input);
      useAi.setState(s => ({
        tool: news.tool,
        thought: "",
        retrying: false,
        said: closed(s.said),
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
      useAi.setState(s => {
        const known = s.plan.some(p => p.window === news.plan.window);
        return {
          plan: known ? s.plan.map(p => (p.window === news.plan.window ? news.plan : p)) : [...s.plan, news.plan],
        };
      });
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
          said: closed(s.said),
        }));
      }
      if (news.state.state === "asking") {
        add("ai", news.state.wants ? wishWords(news.state.wants) : news.state.question);
      }
      break;
  }
}

onEvent(event => {
  if (event.event === "ai") hear(event.news);
  if (event.event === "project_changed") {
    useAi.setState(s => ({ ...nothing, follow: s.follow }));
    void recall();
  }
});

/** The answer to a wish, as the buttons call it. */
function verdict(agreed: boolean, remark?: string): string {
  return [`${tr(agreed ? "ai.yes" : "ai.no")}.`, remark].filter(Boolean).join(" ");
}

/** What a line of the transcript says to people; most lines are about tools and usage. */
function spokenIn(line: Line, wished: boolean): Pick<Said, "by" | "text"> | null {
  if (line.line === "answer" && wished) {
    const [word = "", ...remark] = line.text.split(": ");
    return { by: "user", text: verdict(word === "agreed", remark.join(": ")) };
  }
  if (line.line === "text" && line.text.trim()) return { by: "ai", text: line.text };
  if (line.line === "question") return { by: "ai", text: line.wish ? wishWords(line.wish) : line.text };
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
      let wished = false;
      for (const line of lines) {
        const words = spokenIn(line, wished);
        if (line.line === "question") wished = Boolean(line.wish);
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
/** Goes on where the run ended; with other limits if they are given. */
export const resume = (run: string, limits?: Limits) =>
  attempt(request("ai.resume", limits ? { run, limits } : { run }));
export const setLimits = (limits: Limits) => attempt(request("ai.limits", limits));
export async function decide(agree: boolean, remark = ""): Promise<void> {
  const words = remark.trim();
  const params = words ? { agree, remark: words } : { agree };
  if (await attempt(request("ai.decide", params).then(() => true))) add("user", verdict(agree, words));
}
/** Asks an AI that has not seen the reasoning to refute a conclusion. */
export const review = (wanted: {
  conclusion: string;
  service: string;
  model: string;
  /** Empty: the model knows no such setting. */
  effort: string;
  limits: Limits;
}) => attempt(request<{ run: string }>("ai.review", { ...wanted, language: language() }));

/** A message or the answer to a question. */
export async function say(text: string): Promise<boolean> {
  const words = text.trim();
  if (!words) return false;
  const done = (await attempt(request("ai.say", { text: words }).then(() => true))) ?? false;
  if (done) add("user", words);
  return done;
}
