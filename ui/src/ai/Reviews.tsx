/** What came of attempts to refute the conclusion, and the way to ask for one. */
import { isLive, useRun } from "../core/ai";
import { useAll, useIsPast } from "../core/project";
import { pickMany } from "../core/selection";
import { goTo, openDialog } from "../core/stage";
import { gravest } from "../core/verdict";
import type { Conclusion } from "../generated/Conclusion";
import type { ReviewVerdict } from "../generated/ReviewVerdict";
import { type Key, useT } from "../i18n";
import { Button } from "../parts";
import { Prose } from "../parts/Prose";
import { whoIs } from "../stage/report/words";
import "./ai.css";

/** In the narrow column beside the conclusion this many are shown; the candidates below have to stay in sight. */
const BRIEF = 2;

/** What second AIs made of a conclusion. */
export function useVerdict(of: Conclusion | undefined): ReviewVerdict | null {
  return gravest(
    useAll("review")
      .filter(r => r.of === of?.id)
      .map(r => r.verdict),
  );
}

export function Reviews({ of, brief = false }: { of: Conclusion; brief?: boolean }) {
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
              {review.findings.slice(0, brief ? BRIEF : undefined).map((finding, i) => (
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
          {brief && review.findings.length > BRIEF ? (
            <Button look="quiet" small onPress={() => goTo("doubts")}>
              {t("ai.reviewAll", { n: review.findings.length })}
            </Button>
          ) : null}
        </div>
      ))}
      {reviews.length === 0 ? <p className="small">{t("report.checked.none")}</p> : null}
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
