/** Wording shared by the parts of the report. */
import type { Correlation } from "../../generated/Correlation";
import type { Origin } from "../../generated/Origin";
import type { Side } from "../../generated/Side";
import { ppm, tr } from "../../i18n";

function shifts(sides: readonly Side[]): string {
  const known = sides.map(s => (s.shift === null ? s.name : ppm(s.shift)));
  return [...new Set(known)].join(", ");
}

/** `0.93 / 163.11`: proton first, as chemists say it. */
export const correlationName = (c: Correlation): string => `${shifts(c.b)} / ${shifts(c.a)}`;

export const protonSide = (c: Correlation): string => shifts(c.b);
export const otherSide = (c: Correlation): string => shifts(c.a);

export function whoIs(origin: Origin): string {
  switch (origin.from) {
    case "human":
      return tr("report.human");
    case "ai":
      return origin.model;
    case "computed":
      return origin.by;
    case "imported":
      return origin.by;
    case "measured":
      return "";
  }
}

export const signed = (v: number, digits = 1): string => `${v < 0 ? "−" : "+"}${ppm(Math.abs(v), digits)}`;
