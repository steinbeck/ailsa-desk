/** Favouring or rejecting a candidate, with the reason that will stand in the report. */
import { useEffect, useId, useState } from "react";
import type { Verdict } from "../generated/Verdict";
import { useT } from "../i18n";
import { Button } from "../parts";
import { judge, useAsking, useJudgement } from "./compare";
import "./insight.css";

export function JudgeLine({ candidate }: { candidate: string }) {
  const t = useT();
  const id = useId();
  const known = useJudgement(candidate);
  const [verdict, setVerdict] = useState<Verdict | null>(null);
  const [reason, setReason] = useState("");
  const [busy, setBusy] = useState(false);
  const asking = useAsking();
  useEffect(() => {
    if (asking.candidate !== candidate) return;
    setVerdict(asking.verdict);
    useAsking.setState({ candidate: null });
  }, [asking, candidate]);
  const close = () => {
    setVerdict(null);
    setReason("");
  };
  if (verdict) {
    return (
      <form
        className="judge"
        onSubmit={async e => {
          e.preventDefault();
          setBusy(true);
          const done = await judge(candidate, verdict, reason.trim());
          setBusy(false);
          if (done) close();
        }}
        onKeyDown={e => {
          if (e.key !== "Escape") return;
          e.stopPropagation();
          close();
        }}
      >
        <label htmlFor={id} className="small">
          {t(verdict === "favoured" ? "judge.whyFavour" : "judge.whyReject")}
        </label>
        <input
          id={id}
          className="field"
          // biome-ignore lint/a11y/noAutofocus: the field appears because it was asked for
          autoFocus
          value={reason}
          autoComplete="off"
          onChange={e => setReason(e.target.value)}
        />
        <span className="judge-act">
          <Button small type="submit" isDisabled={!reason.trim() || busy}>
            {t(busy ? "judge.busy" : verdict === "favoured" ? "judge.favour" : "judge.reject")}
          </Button>
          <Button look="quiet" small onPress={close}>
            {t("judge.cancel")}
          </Button>
        </span>
      </form>
    );
  }
  if (known) {
    return (
      <p className="judge judged small" data-verdict={known.verdict}>
        <span>
          <strong>{t(known.verdict === "favoured" ? "judge.favoured" : "judge.rejected")}</strong> {known.reason}
        </span>
        <Button look="quiet" small onPress={() => void judge(candidate, null, "")}>
          {t("judge.back")}
        </Button>
      </p>
    );
  }
  return (
    <p className="judge judge-act">
      <Button look="quiet" small onPress={() => setVerdict("favoured")}>
        {t("judge.favourOpen")}
      </Button>
      <Button look="quiet" small onPress={() => setVerdict("rejected")}>
        {t("judge.rejectOpen")}
      </Button>
    </p>
  );
}

/** The judgement in the list of candidates. */
export function JudgeMark({ candidate }: { candidate: string }) {
  const t = useT();
  const known = useJudgement(candidate);
  if (!known) return null;
  return (
    <p className="judged" data-verdict={known.verdict}>
      <strong>{t(known.verdict === "favoured" ? "judge.favoured" : "judge.rejected")}</strong> {known.reason}
    </p>
  );
}
