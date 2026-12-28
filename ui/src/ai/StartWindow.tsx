/** Letting an AI begin: which one, up to which limit, and what leaves the computer for it. */
import { useEffect, useState } from "react";
import { Checkbox } from "react-aria-components";
import { useOffers } from "../around/offers";
import { request, run } from "../core/client";
import { attempt } from "../core/notice";
import { usePreferences } from "../core/preferences";
import { openDialog, useStage } from "../core/stage";
import type { Needs } from "../generated/Needs";
import { language, said, useT } from "../i18n";
import { Button } from "../parts";
import { Choose } from "../parts/Choose";
import { Window } from "../parts/Window";

export function AiStartWindow() {
  const t = useT();
  const open = useStage(s => s.dialog === "ai");
  return (
    <Window name="ai" title={t("ai.title")} size="text">
      {open ? <StartForm /> : null}
    </Window>
  );
}

function StartForm() {
  const t = useT();
  const { services, usual, limits } = usePreferences(p => p.ai);
  const offers = useOffers() ?? [];
  const [picked, setService] = useState(usual);
  const service = services[picked] ? picked : (offers[0]?.id ?? "");
  const [message, setMessage] = useState("");
  const [needs, setNeeds] = useState<Needs | null>(null);
  const [agrees, setAgrees] = useState(false);
  const [busy, setBusy] = useState(false);
  const chosen = services[service];
  const offer = offers.find(o => o.id === service);
  // A subscription and a model of one's own have no price per answer; what counts there is the amount of text.
  const priced = chosen?.way.by !== "claude_code" && !needs?.here;
  const [limit, setLimit] = useState<string | null>(null);
  const preset = priced ? limits.usd : limits.tokens === null ? null : Math.round(limits.tokens / 1000);
  const amount = limit ?? (preset === null ? "" : String(preset));
  useEffect(() => {
    if (!service) return;
    let current = true;
    setAgrees(false);
    setNeeds(null);
    void attempt(request<Needs>("ai.needs", { service })).then(n => {
      if (current) setNeeds(n);
    });
    return () => {
      current = false;
    };
  }, [service]);
  const start = async () => {
    if (!needs) return;
    setBusy(true);
    const { recipient, address, kinds } = needs;
    const allowed = needs.agreed || needs.here || (await attempt(run("consent.give", { recipient, address, kinds })));
    const number = Number.parseFloat(amount.replace(",", "."));
    const most = number > 0 ? number : null;
    const begun =
      allowed &&
      (await attempt(
        request("ai.start", {
          service,
          message: message.trim() || null,
          limits: priced
            ? { usd: most, tokens: null }
            : { usd: null, tokens: most === null ? null : Math.round(most * 1000) },
          language: language(),
        }),
      ));
    setBusy(false);
    if (begun) openDialog(null);
  };
  if (Object.keys(services).length === 0) {
    return (
      <div className="conclude">
        <p>{t("ai.lead")}</p>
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
      <p>{t("ai.lead")}</p>
      <div className="ai-choice">
        <Choose
          label={t("ai.service")}
          value={service}
          options={offers.map(o => ({ key: o.id, text: o.name }))}
          onChange={id => {
            setService(id);
            setLimit(null);
          }}
        />
        {chosen ? (
          <span className="soft">
            {chosen.model}
            {chosen.effort ? `, ${t("ai.effort")}: ${chosen.effort}` : ""}
          </span>
        ) : null}
        <Button look="quiet" small onPress={() => openDialog("settings", "ai")}>
          {t("ai.change")}
        </Button>
      </div>
      {offer ? <p className="small soft">{said(offer.says)}</p> : null}
      <label className="conclude-own">
        <span className="small">{t("ai.message")}</span>
        <textarea rows={2} value={message} onChange={e => setMessage(e.target.value)} />
        <span className="small soft">{t("ai.messageHint")}</span>
      </label>
      <label className="ai-limit">
        {t("ai.limit")}
        <input value={amount} onChange={e => setLimit(e.target.value)} inputMode="decimal" />
        {t(priced ? "ai.limitUsd" : "ai.limitTokens")}
      </label>
      {needs ? (
        <fieldset className="offers">
          <legend>{t("ai.sends")}</legend>
          {needs.here ? (
            <p>{t("ai.staysHere")}</p>
          ) : (
            <>
              <p>{t("ai.to", { recipient: needs.recipient, address: needs.address })}</p>
              <ul className="ai-kinds">
                {needs.kinds.map(k => (
                  <li key={k}>{t(`ai.data.${k}`)}</li>
                ))}
              </ul>
              {needs.adds ? <p className="small">{said(needs.adds)}</p> : null}
              <p className="small soft">{t("ai.stays")}</p>
              {needs.elsewhere ? <p className="small">{said(needs.elsewhere)}</p> : null}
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
          isDisabled={busy || !chosen || !needs || !(needs.agreed || needs.here || agrees)}
          onPress={() => void start()}
        >
          {t("ai.start")}
        </Button>
      </div>
    </div>
  );
}
