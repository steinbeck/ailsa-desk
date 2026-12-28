/** What came of attempts to refute the conclusion, and the way to ask for one. */
import { isLive, useRun } from "../core/ai";
import { useAll, useIsPast } from "../core/project";
import { pickMany } from "../core/selection";
import { openDialog } from "../core/stage";
import type { Conclusion } from "../generated/Conclusion";
import { type Key, useT } from "../i18n";
import { Button } from "../parts";
import { Prose } from "../parts/Prose";
import { whoIs } from "../stage/report/words";
import "./ai.css";

export function Reviews({ of }: { of: Conclusion }) {
  const t = useT();
  const past = useIsPast();
  const run = useRun();
  const reviews = useAll("review").filter(r => r.of === of.id);
  const live = run !== null && isLive(run);
  const failed = !live && run?.role === "reviewer" && run.about === of.id && !reviews.some(r => by(r.origin, run.id));
  return (
    <div className="ai-reviews">
      {reviews.map(review => (
        <div key={review.id} className="ai-review" data-verdict={review.verdict}>
          <p>
            <strong>{t(`report.review.${review.verdict}` as Key)}</strong>{" "}
            <span className="small soft">{t("ai.reviewBy", { who: whoIs(review.origin) })}</span>
          </p>
          {review.findings.length > 0 ? (
            <ul>
              {review.findings.map((finding, i) => (
                <li key={i}>
                  <Prose text={finding.text} />
                  {finding.refs.length > 0 ? (
                    <Button look="quiet" small onPress={() => pickMany(finding.refs)}>
                      {t("doubts.show")}
                    </Button>
                  ) : null}
                </li>
              ))}
            </ul>
          ) : null}
        </div>
      ))}
      {failed ? <p className="small">{t("ai.reviewNone")}</p> : null}
      {past ? null : (
        <Button small isDisabled={live} onPress={() => openDialog("ai", "review")}>
          {t(live && run.role === "reviewer" ? "ai.reviewing" : reviews.length > 0 ? "ai.reviewAgain" : "ai.review")}
        </Button>
      )}
    </div>
  );
}

const by = (origin: { from: string; run?: string }, run: string) => origin.from === "ai" && origin.run === run;
