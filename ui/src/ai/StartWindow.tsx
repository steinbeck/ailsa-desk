/** Letting an AI begin, at the case or as a reviewer of its conclusion: which one, up to which limit, and what leaves the
    computer for it. */
import { useEffect, useState } from "react";
import { Checkbox } from "react-aria-components";
import { check, useAccess } from "../around/access";
import { useOffers } from "../around/offers";
import { isLive, review, saidBefore, useRun } from "../core/ai";
import { useFirst, useTurn } from "../core/asking";
import { Refused, request, run } from "../core/client";
import { useFormulaOffers } from "../core/formulaOffers";
import { attempt } from "../core/notice";
import { usePreferences } from "../core/preferences";
import { useAll, useSample } from "../core/project";
import { openDialog, useStage } from "../core/stage";
import type { Needs } from "../generated/Needs";
import { language, said, useT } from "../i18n";
import { useConclusion } from "../panels/Conclude";
import { FormulaQuestion } from "../panels/FormulaQuestion";
import { Button } from "../parts";
import { Choose } from "../parts/Choose";
import { Window } from "../parts/Window";
import { OtherAgreements, TakeBack } from "./Agreements";
import { Instructions } from "./Instructions";
import { limitsFrom, limitText } from "./Limit";

export function AiStartWindow() {
  const t = useT();
  const open = useStage(s => s.dialog === "ai");
  const reviews = useStage(s => s.page === "review");
  return (
    <Window name="ai" title={t(reviews ? "ai.reviewTitle" : "ai.title")} size="text">
      {open ? <StartForm reviews={reviews} /> : null}
    </Window>
  );
}

function StartForm({ reviews }: { reviews: boolean }) {
  const disputed = useFormulaOffers(s => s.offers.length > 0);
  // As long as this stands there nobody else asks, and whoever asked before it goes first.
  useTurn("start", true);
  const first = useFirst();
  const running = useRun();
  const working = running !== null && isLive(running);
  const unknown = !useSample()?.formula && !reviews;
  const [formula, setFormula] = useState("");
  const [wrong, setWrong] = useState<string | null>(null);
  const t = useT();
  const { services, usual } = usePreferences(p => p.ai);
  const conclusion = useConclusion();
  const offers = useOffers() ?? [];
  const [picked, setService] = useState(usual);
  const service = services[picked] ? picked : (offers[0]?.id ?? "");
  const [message, setMessage] = useState("");
  const [needs, setNeeds] = useState<Needs | null>(null);
  // Asked anew when one is given or taken back.
  const agreements = useAll("consent").length;
  const [agrees, setAgrees] = useState(false);
  const [busy, setBusy] = useState(false);
  const [reading, setReading] = useState(false);
  const chosen = services[service];
  const offer = offers.find(o => o.id === service);
  // Only a review asks for the model here: another one than that of the proposal finds more.
  const models = useAccess(a => a.checked[service]?.models) ?? [];
  const [other, setOther] = useState<string | null>(null);
  const model = other ?? chosen?.model ?? "";
  const known = models.find(m => m.id === model);
  const effort = chosen?.effort && known && !known.efforts.includes(chosen.effort) ? null : (chosen?.effort ?? null);
  useEffect(() => {
    if (reviews && service && !useAccess.getState().checked[service]) void check(service);
  }, [reviews, service]);
  // Where no answer has a known price, a limit in dollars would never be reached; what counts there is the text.
  const priced = offer?.priced ?? false;
  const [limit, setLimit] = useState<string | null>(null);
  const amount = limit ?? (offer ? limitText(offer.limits, priced) : "");
  // biome-ignore lint/correctness/useExhaustiveDependencies: `agreements` says when to ask again
  useEffect(() => {
    if (!service) return;
    let current = true;
    setAgrees(false);
    setNeeds(null);
    // Where the data go can depend on the model.
    void attempt(request<Needs>("ai.needs", { service, model: other })).then(n => {
      if (current) setNeeds(n);
    });
    return () => {
      current = false;
    };
  }, [service, other, agreements]);
  const start = async () => {
    if (!needs) return;
    setBusy(true);
    // Said here, the AI need not ask for it. What is wrong with it is said here as well, the line at the top lies behind the window.
    if (unknown && formula.trim()) {
      try {
        await run("sample.set", { formula });
      } catch (error) {
        setWrong(error instanceof Refused ? said(error.text) : String(error));
        setBusy(false);
        return;
      }
    }
    const { recipient, address, kinds } = needs;
    const allowed = needs.agreed || needs.here || (await attempt(run("consent.give", { recipient, address, kinds })));
    const limits = limitsFrom(amount, priced);
    const begun =
      allowed &&
      (reviews && conclusion
        ? await review({ conclusion: conclusion.id, service, model, effort: effort ?? "", limits })
        : await attempt(
            request("ai.start", { service, message: message.trim() || null, limits, language: language() }),
          ));
    setBusy(false);
    if (!begun) return;
    saidBefore(message);
    openDialog(null);
  };
  if (Object.keys(services).length === 0) {
    return (
      <div className="conclude">
        <p>{t(reviews ? "ai.reviewLead" : "ai.lead")}</p>
        <p>{t("ai.noService")}</p>
        <div className="conclude-end">
          <Button onPress={() => openDialog(null)}>{t("cancel")}</Button>
          <Button look="primary" onPress={() => openDialog("settings", "ai")}>
            {t("ai.setUp")}
          </Button>
        </div>
      </div>
    );
  }
  if (first === "ai" || first === "visitor") {
    return (
      <div className="conclude ai-begin">
        <p>{t("ai.otherFirst")}</p>
        <div className="conclude-end">
          <Button look="primary" onPress={() => openDialog(null)}>
            {t("ai.toQuestion")}
          </Button>
        </div>
      </div>
    );
  }
  if (disputed) {
    // One question at a time, and this one comes first: what the AI does rests on it.
    return (
      <div className="conclude ai-begin">
        <p>{t("ai.formulaFirst")}</p>
        <FormulaQuestion className="ai-formula" />
        <div className="conclude-end">
          <Button onPress={() => openDialog(null)}>{t("cancel")}</Button>
        </div>
      </div>
    );
  }
  if (reading) {
    // In the place of the form, which keeps what was entered.
    return (
      <div className="window-body ai-instructions">
        <Instructions run={null} first={reviews ? "reviewer" : "solver"} />
        <div>
          <Button onPress={() => setReading(false)}>{t("ai.back")}</Button>
        </div>
      </div>
    );
  }
  return (
    <div className="conclude ai-begin">
      <div>
        <p>{t(reviews ? "ai.reviewLead" : "ai.lead")}</p>
        {reviews ? <p className="small soft">{t("ai.reviewOther")}</p> : null}
      </div>
      <div>
        <div className="ai-choice">
          <Choose
            label={t("ai.service")}
            value={service}
            options={offers.map(o => ({ key: o.id, text: o.name }))}
            onChange={id => {
              setService(id);
              setLimit(null);
              setOther(null);
            }}
          />
          {reviews && models.length > 0 ? (
            <Choose
              label={t("access.model")}
              value={model}
              options={[
                ...models.map(m => ({ key: m.id, text: m.name })),
                ...(known || !model ? [] : [{ key: model, text: model }]),
              ]}
              onChange={setOther}
            />
          ) : null}
          {chosen ? (
            <span className="soft">
              {[reviews && models.length > 0 ? "" : model, effort ? `${t("ai.effort")}: ${effort}` : ""]
                .filter(Boolean)
                .join(", ")}
            </span>
          ) : null}
          <span className="ai-choice-more">
            <Button look="quiet" small onPress={() => openDialog("settings", "ai")}>
              {t("ai.change")}
            </Button>
            <Button look="quiet" small onPress={() => setReading(true)}>
              {t("ai.instructionsShort")}
            </Button>
          </span>
        </div>
        {offer ? <p className="small soft">{said(offer.says)}</p> : null}
      </div>
      {unknown ? (
        <div>
          <label className="ai-limit">
            {t("ai.formula")}
            <input
              className="ai-first-formula"
              value={formula}
              onChange={e => {
                setFormula(e.target.value);
                setWrong(null);
              }}
              aria-invalid={wrong !== null}
              placeholder={t("sample.formulaHint")}
              spellCheck={false}
            />
          </label>
          {wrong ? (
            <p className="small alarm" role="alert">
              {wrong}
            </p>
          ) : (
            <p className="small soft">{t("ai.formulaHint")}</p>
          )}
        </div>
      ) : null}
      {needs ? <Leaves needs={needs} /> : null}
      <OtherAgreements besides={needs} />
      {reviews ? null : (
        <label className="conclude-own">
          <span>{t("ai.message")}</span>
          <textarea rows={2} value={message} onChange={e => setMessage(e.target.value)} />
          <span className="small soft">{t("ai.messageHint")}</span>
        </label>
      )}
      <div>
        <label className="ai-limit">
          {t("ai.limit")}
          <input value={amount} onChange={e => setLimit(e.target.value)} inputMode="decimal" />
          {t(priced ? "ai.limitUsd" : "ai.limitTokens")}
        </label>
        {offer && !priced && !offer.here && chosen?.way.by === "open_ai" ? (
          <p className="small soft">{t("ai.costUnknown")}</p>
        ) : null}
      </div>
      {working ? <p className="attention">{t("ai.oneAtWork")}</p> : null}
      <div className="conclude-end">
        {needs && !needs.agreed ? (
          <Checkbox className="check ai-agree" isSelected={agrees} onChange={setAgrees}>
            <span className="check-box" aria-hidden="true" />
            {t("ai.agree")}
          </Checkbox>
        ) : null}
        <Button onPress={() => openDialog(null)}>{t("cancel")}</Button>
        <Button
          look="primary"
          isDisabled={
            busy || working || !chosen || !needs || (reviews && !conclusion) || !(needs.agreed || needs.here || agrees)
          }
          onPress={() => void start()}
        >
          {t(reviews ? "ai.reviewStart" : "ai.start")}
        </Button>
      </div>
    </div>
  );
}

/** What goes to the service and what does not, side by side: whoever agrees has seen both without scrolling. */
function Leaves({ needs }: { needs: Needs }) {
  const t = useT();
  if (needs.here) {
    return (
      <fieldset className="offers">
        <legend>{t("ai.sends")}</legend>
        <p>{t("ai.staysHere")}</p>
      </fieldset>
    );
  }
  return (
    <fieldset className="offers">
      <legend>{t("ai.sends")}</legend>
      {needs.elsewhere ? <p>{said(needs.elsewhere)}</p> : null}
      {/* The first line of the core says to whom, and warns if others could read it on the way. */}
      <p>{said(needs.text).split("\n")[0]}</p>
      <div className="ai-leaves">
        <section>
          <h3>{t("ai.sent")}</h3>
          <ul className="ai-kinds">
            {needs.kinds.map(k => (
              <li key={k}>{t(`ai.data.${k}`)}</li>
            ))}
            <li>{t("ai.data.words")}</li>
          </ul>
        </section>
        <section>
          <h3>{t("ai.notSent")}</h3>
          <ul className="ai-keeps">
            <li>{t("ai.keeps.names")}</li>
            <li>{t("ai.keeps.titles")}</li>
          </ul>
          <p className="small soft">{t("ai.keepsWhy")}</p>
        </section>
      </div>
      {needs.adds ? <p className="small">{said(needs.adds)}</p> : null}
      {needs.agreed ? (
        <p className="small ai-agreed">
          {t("ai.agreed")} <TakeBack recipient={needs.recipient} address={needs.address} />
        </p>
      ) : null}
    </fieldset>
  );
}
