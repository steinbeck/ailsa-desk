/** What things are called when they are spoken of: by shift and kind, never by the ids the tools use. */
import type { Entity } from "../generated/Entity";
import { ppm, tr } from "../i18n";

type Entities = ReadonlyMap<string, Entity>;

const digits = (nucleus: string | null | undefined) => (nucleus === "1H" ? 2 : 1);

/** A name by which a person finds the thing again; null where there is none. */
export function nameOf(entity: Entity | undefined, entities: Entities): string | null {
  const several = (ids: readonly string[]) => ids.map(id => nameOf(entities.get(id), entities) ?? "?").join("/");
  switch (entity?.type) {
    case "atom":
    case "spectrum":
      return entity.label;
    case "peak":
      return `${entity.at.map(x => ppm(x)).join(" / ")} ppm`;
    case "range":
      return `${ppm(entity.from)}–${ppm(entity.to)} ppm`;
    case "link":
      return `${tr(`kind.${entity.kind}`)} ${several(entity.a)}–${several(entity.b)}`;
    case "bond":
      return `${several([entity.a])}–${several([entity.b])}`;
    case "fragment":
    case "source":
      return entity.name || null;
    default:
      return null;
  }
}

/** A name in every case, for lists of what changed. */
export function calledBy(entity: Entity, entities: Entities): string {
  const name = nameOf(entity, entities);
  switch (entity.type) {
    case "peak":
    case "range":
    case "bond":
    case "fragment":
      return `${tr(`thing.${entity.type}`)} ${name ?? ""}`.trim();
    default:
      return name ?? tr(`thing.${entity.type}`);
  }
}

/** A stretch of an axis, or a section of a plane. */
export function regionSaid(region: readonly (readonly [number, number])[], entity: Entity | undefined): string {
  const axes = entity?.type === "spectrum" ? entity.axes : [];
  const said = region.map(([a, b], i) => {
    const n = digits(axes[i]?.nucleus);
    return `${ppm(a, n)}–${ppm(b, n)}`;
  });
  return `${said.join(" / ")} ppm`;
}

/** How many of what: `60 correlations`; kinds of which there is only one at a time are not counted. */
export function howMany(type: Entity["type"], n: number): string {
  switch (type) {
    case "spectrum":
    case "peak":
    case "range":
    case "atom":
    case "link":
    case "bond":
    case "rule":
    case "fragment":
      return tr(`things.${type}`, { n });
    default:
      return tr(`thing.${type}`);
  }
}
