/** What an AI only looked at: it changes nothing, but a person who follows it wants to know. */
import { regionOf } from "../core/gaze";
import { nameOf, regionSaid } from "../core/names";
import type { Entity } from "../generated/Entity";
import { type Key, tr } from "../i18n";
import { texts } from "../i18n/texts";

export interface Look {
  /** Run and name of the call, by which the core finds what was answered. */
  run: string;
  call: string;
  tool: string;
  input: unknown;
  /** A change that was not carried out; the record of steps knows nothing of it. */
  refused?: boolean;
}

type Entities = ReadonlyMap<string, Entity>;

const plain = (tool: string) => tool.replace(/\W/g, "_");
const LOOKS = new Set(["spectrum_picture", "what_if", "why_nothing", "hypothesis"]);
/** Tools that only answer. All others are commands and appear as steps, apart from the question to the person. */
export const isLook = (tool: string): boolean => plain(tool).endsWith("_look") || LOOKS.has(plain(tool));
export const isQuestion = (tool: string): boolean => plain(tool) === "ask_user";

const text = (key: string, other: Key): string => tr((key in texts ? key : other) as Key);

/** The part of a spectrum a tool was asked about: `HMBC 60.0–20.0 / 2.00–0.50 ppm`. */
export function partSaid(input: unknown, entities: Entities): string | null {
  const wish = (typeof input === "object" && input ? input : {}) as { spectrum?: unknown; region?: unknown };
  const spectrum = typeof wish.spectrum === "string" ? entities.get(wish.spectrum) : undefined;
  if (spectrum?.type !== "spectrum") return null;
  const region = regionOf(wish.region, spectrum);
  return region ? `${spectrum.label} ${regionSaid(region, spectrum)}` : spectrum.label;
}

/** What was looked at, as a noun: it stands in a list behind “Looked at”. */
export function lookSaid({ tool, input }: Look, entities: Entities): string {
  const name = plain(tool);
  const part = partSaid(input, entities);
  if (part) return name === "peaks_look" ? tr("look.peaksOf", { part }) : part;
  const wish = (typeof input === "object" && input ? input : {}) as { atom?: unknown };
  const atom = typeof wish.atom === "string" ? nameOf(entities.get(wish.atom), entities) : null;
  if (name === "links_look" && atom) return tr("look.linksOf", { atom });
  return text(`look.${name}`, "look.other");
}

/** What was to be changed, as a noun: by the first half of the name of the command. */
const changeSaid = (tool: string) => text(`look.not.${plain(tool).split("_")[0]}`, "look.not.other");

/** Most names in one line; the rest is counted. */
const NAMED = 4;

/** One line for everything that was looked at between two steps. */
export function looksSaid(looks: readonly Look[], entities: Entities): string {
  const [first] = looks;
  if (first?.refused) return tr("look.refused", { what: changeSaid(first.tool) });
  const names = [...new Set(looks.map(l => lookSaid(l, entities)))];
  const what = names.slice(0, NAMED).join(", ");
  return names.length > NAMED ? tr("look.lookedMore", { what, n: names.length - NAMED }) : tr("look.looked", { what });
}
