/** Verdicts of second AIs on a conclusion. */
import type { ReviewVerdict } from "../generated/ReviewVerdict";

const GRAVITY: readonly ReviewVerdict[] = ["holds", "objections", "refuted"];

/** The gravest one counts, whichever came last: a later look does not answer an objection. Null: nobody has checked it. */
export const gravest = (verdicts: readonly ReviewVerdict[]): ReviewVerdict | null =>
  GRAVITY.findLast(v => verdicts.includes(v)) ?? null;
