/** What stands behind a step, in words: the settings it was given, and what it made, changed and removed. */
import type { Change } from "../generated/Change";
import type { Entity } from "../generated/Entity";
import { count, type Key, ppm, tr } from "../i18n";
import { texts } from "../i18n/texts";
import { calledBy, nameOf, regionSaid } from "./names";

type Entities = ReadonlyMap<string, Entity>;
type Fields = Readonly<Record<string, unknown>>;

export interface Fact {
  field: string;
  name: string;
  value: string;
}
export interface Changed {
  id: string;
  name: string;
  facts: readonly Fact[];
}
/** Things of one kind, by name as far as they have one. */
export interface Group {
  type: Entity["type"];
  n: number;
  names: readonly string[];
}
export interface Changes {
  made: readonly Group[];
  removed: readonly Group[];
  changed: readonly Changed[];
}

/** Bookkeeping, or said elsewhere in the same line. */
export const SILENT = new Set([
  "why",
  "kinds",
  "what",
  "conclusion",
  "note",
  "consent",
  "id",
  "type",
  "origin",
  "basis",
  "kind_basis",
  "kind_origin",
  "formula_origin",
  "formulas_declined",
  "offer",
  "named",
]);
/** Fields with words of the program in them; everywhere else a word is somebody's own text. */
const CODED = new Set(["kind", "status", "role", "mode", "verdict", "count"]);
const SHIFTS = new Set(["at", "from", "to", "shift", "proton_shifts"]);

const has = (key: string): key is Key => key in texts;
const fieldName = (field: string): string => (has(`field.${field}`) ? tr(`field.${field}` as Key) : field);

const number = (value: number): string =>
  Number.isInteger(value) ? count(value) : String(Number.parseFloat(value.toPrecision(4)));

/** A value as a person writes it; null if it is too much for a line, such as the settings of a transform. */
function valueSaid(field: string, value: unknown, entities: Entities): string | null {
  if (value === null || value === undefined) return tr("detail.none");
  if (typeof value === "boolean") return tr(value ? "detail.yes" : "detail.no");
  // Zero stands for the tolerance that follows from the resolution of the spectrum.
  if (value === 0 && field.startsWith("tolerance_")) return tr("detail.usual");
  if (typeof value === "number") return SHIFTS.has(field) ? ppm(value) : number(value);
  if (typeof value === "string") {
    if (CODED.has(field) && has(`value.${value}`)) return tr(`value.${value}` as Key);
    // A note or a conclusion has no name, and its id means nothing to a person.
    const thing = entities.get(value);
    return thing ? nameOf(thing, entities) : value;
  }
  if (Array.isArray(value)) {
    if (value.length === 0) return tr("detail.none");
    const parts = value.map(v => valueSaid(field, v, entities));
    if (parts.some(p => p === null)) return null;
    if (field === "reach") return parts.join("–");
    return parts.join(typeof value[0] === "object" ? "; " : ", ");
  }
  const { allowed, text, pattern, couplings, mz, ion } = value as Fields;
  // What is still open names every alternative.
  if (Array.isArray(allowed)) return allowed.map(a => valueSaid(field, a, entities)).join(` ${tr("detail.or")} `);
  if (typeof text === "string") return text;
  if (typeof mz === "number") return `${mz} ${ion}`;
  if (typeof pattern === "string" && Array.isArray(couplings))
    return [pattern, ...couplings.map(j => `${(j as number).toFixed(1)} Hz`)].join(", ");
  return null;
}

/** What a command was given, without what was left to the app. */
export function settingsOf(args: Fields, entities: Entities): Fact[] {
  const facts: Fact[] = [];
  for (const [field, value] of Object.entries(args)) {
    if (SILENT.has(field) || value === null || value === undefined) continue;
    const spectrum = typeof args["spectrum"] === "string" ? entities.get(args["spectrum"]) : undefined;
    const said =
      field === "region" && Array.isArray(value)
        ? regionSaid(value as [number, number][], spectrum)
        : valueSaid(field, value, entities);
    if (said !== null) facts.push({ field, name: fieldName(field), value: said });
  }
  return facts;
}

function differences(before: Entity, after: Entity, entities: Entities): Fact[] {
  const [a, b] = [before as unknown as Fields, after as unknown as Fields];
  const facts: Fact[] = [];
  for (const field of new Set([...Object.keys(a), ...Object.keys(b)])) {
    if (SILENT.has(field) || JSON.stringify(a[field] ?? null) === JSON.stringify(b[field] ?? null)) continue;
    const [was, is] = [valueSaid(field, a[field], entities), valueSaid(field, b[field], entities)];
    // Only the reason or the origin of an alternative is another one.
    if (was !== null && was === is) continue;
    // Numbers of the program nobody named; what they are for is said by the step itself.
    if (!has(`field.${field}`)) continue;
    const value = was === null || is === null ? "" : tr("detail.turned", { before: was, after: is });
    facts.push({ field, name: fieldName(field), value });
  }
  return facts;
}

function grouped(things: readonly Entity[], entities: Entities): Group[] {
  return [...new Set(things.map(e => e.type))].map(type => {
    const same = things.filter(e => e.type === type);
    return { type, n: same.length, names: same.map(e => nameOf(e, entities)).filter(n => n !== null) };
  });
}

/** What a step did, with names from the time of the step: what it removed is no longer among the things of today. */
export function changesOf(changes: readonly Change[], now: Entities): Changes {
  const entities = new Map(now);
  for (const { id, before, after } of changes) {
    const known = after ?? before;
    if (known) entities.set(id, known);
  }
  const made: Entity[] = [];
  const removed: Entity[] = [];
  const changed: Changed[] = [];
  for (const { id, before, after } of changes) {
    // What a run of an AI came to is told in a sentence of its own.
    if ((after ?? before)?.type === "ai_run") continue;
    if (after && !before) made.push(after);
    else if (before && !after) removed.push(before);
    else if (before && after) {
      changed.push({ id, name: calledBy(after, entities), facts: differences(before, after, entities) });
    }
  }
  return { made: grouped(made, entities), removed: grouped(removed, entities), changed };
}
