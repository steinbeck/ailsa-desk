/** Letting an AI begin, at the case or as a reviewer of its conclusion: which one, up to which limit, and what leaves the
    computer for it. */
import { useEffect, useState } from "react";
import { Checkbox } from "react-aria-components";
import { check, useAccess } from "../around/access";
import { useOffers } from "../around/offers";
import { review } from "../core/ai";
import { request, run } from "../core/client";
import { attempt } from "../core/notice";
import { usePreferences } from "../core/preferences";
import { openDialog, useStage } from "../core/stage";
import type { Needs } from "../generated/Needs";
import { language, said, useT } from "../i18n";
import { useConclusion } from "../panels/Conclude";
import { Button } from "../parts";
import { Choose } from "../parts/Choose";
import { Window } from "../parts/Window";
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
  const t = useT();
  const { services, usual } = usePreferences(p => p.ai);
  const conclusion = useConclusion();
  const offers = useOffers() ?? [];
  const [picked, setService] = useState(usual);
  const service = services[picked] ? picked : (offers[0]?.id ?? "");
  const [message, setMessage] = useState("");
  const [needs, setNeeds] = useState<Needs | null>(null);
  const [agrees, setAgrees] = useState(false);
  const [busy, setBusy] = useState(false);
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
  }, [service, other]);
  const start = async () => {
    if (!needs) return;
    setBusy(true);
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
    if (begun) openDialog(null);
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
  return (
    <div className="conclude">
      <p>{t(reviews ? "ai.reviewLead" : "ai.lead")}</p>
      {reviews ? <p className="small soft">{t("ai.reviewOther")}</p> : null}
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
        <Button look="quiet" small onPress={() => openDialog("settings", "ai")}>
          {t("ai.change")}
        </Button>
      </div>
      {offer ? <p className="small soft">{said(offer.says)}</p> : null}
      {reviews ? null : (
        <label className="conclude-own">
          <span className="small">{t("ai.message")}</span>
          <textarea rows={2} value={message} onChange={e => setMessage(e.target.value)} />
          <span className="small soft">{t("ai.messageHint")}</span>
        </label>
      )}
      <label className="ai-limit">
        {t("ai.limit")}
        <input value={amount} onChange={e => setLimit(e.target.value)} inputMode="decimal" />
        {t(priced ? "ai.limitUsd" : "ai.limitTokens")}
      </label>
      {offer && !priced && !offer.here && chosen?.way.by === "open_ai" ? (
        <p className="small soft">{t("ai.costUnknown")}</p>
      ) : null}
      {needs ? (
        <fieldset className="offers">
          <legend>{t("ai.sends")}</legend>
          {needs.here ? (
            <p>{t("ai.staysHere")}</p>
          ) : (
            <>
              {needs.elsewhere ? <p>{said(needs.elsewhere)}</p> : null}
              <p>{t("ai.to", { recipient: needs.recipient, address: needs.address })}</p>
              <ul className="ai-kinds">
                {needs.kinds.map(k => (
                  <li key={k}>{t(`ai.data.${k}`)}</li>
                ))}
              </ul>
              {needs.adds ? <p className="small">{said(needs.adds)}</p> : null}
              <p className="small soft">{t("ai.stays")}</p>
              {needs.agreed ? <p className="small">{t("ai.agreed")}</p> : null}
            </>
          )}
        </fieldset>
      ) : null}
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
          isDisabled={busy || !chosen || !needs || (reviews && !conclusion) || !(needs.agreed || needs.here || agrees)}
          onPress={() => void start()}
        >
          {t(reviews ? "ai.reviewStart" : "ai.start")}
        </Button>
      </div>
    </div>
  );
}
