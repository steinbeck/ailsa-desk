/** Letting an AI begin: which one, up to which limit, and what leaves the computer for it. */
import { useEffect, useState } from "react";
import { Checkbox } from "react-aria-components";
import { request, run } from "../core/client";
import { attempt } from "../core/notice";
import { openDialog, useStage } from "../core/stage";
import type { Needs } from "../generated/Needs";
import type { Service } from "../generated/Service";
import { said, useT } from "../i18n";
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
  const [services, setServices] = useState<readonly Service[] | null>(null);
  const [service, setService] = useState("");
  const [model, setModel] = useState("");
  const [effort, setEffort] = useState("");
  const [message, setMessage] = useState("");
  const [limit, setLimit] = useState("");
  const [needs, setNeeds] = useState<Needs | null>(null);
  const [agrees, setAgrees] = useState(false);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    void attempt(request<Service[]>("ai.services")).then(list => {
      setServices(list ?? []);
      const first = list?.find(s => s.ready) ?? list?.[0];
      if (first) {
        setService(first.id);
        setModel(first.model ?? first.models[0]?.id ?? "");
      }
    });
  }, []);
  useEffect(() => {
    if (!service) return;
    let current = true;
    setAgrees(false);
    void attempt(request<Needs>("ai.needs", { service })).then(n => {
      if (current) setNeeds(n);
    });
    return () => {
      current = false;
    };
  }, [service]);
  const chosen = services?.find(s => s.id === service);
  const billed = chosen?.basis === "billed";
  const start = async () => {
    if (!needs) return;
    setBusy(true);
    if (!needs.agreed && !needs.local) {
      const given = await attempt(
        run("consent.give", { recipient: needs.recipient, address: needs.address, kinds: needs.kinds }),
      );
      if (!given) {
        setBusy(false);
        return;
      }
    }
    const amount = Number.parseFloat(limit.replace(",", "."));
    const begun = await attempt(
      request("ai.start", {
        service,
        model: model || null,
        effort: effort || null,
        message: message.trim() || null,
        limit_usd: billed && amount > 0 ? amount : null,
        limit_tokens: !billed && amount > 0 ? Math.round(amount * 1000) : null,
      }).then(() => true),
    );
    setBusy(false);
    if (begun) openDialog(null);
  };
  if (!services) return <div className="conclude" aria-busy="true" />;
  if (services.length === 0) {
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
          options={services.map(s => ({ key: s.id, text: s.name }))}
          onChange={id => {
            setService(id);
            const s = services.find(x => x.id === id);
            setModel(s?.model ?? s?.models[0]?.id ?? "");
            setEffort("");
          }}
        />
        {chosen && chosen.models.length > 0 ? (
          <Choose
            label={t("ai.model")}
            value={model}
            options={chosen.models.map(m => ({ key: m.id, text: m.name }))}
            onChange={setModel}
          />
        ) : null}
        {chosen && chosen.efforts.length > 0 ? (
          <Choose
            label={t("ai.effort")}
            value={effort}
            options={[{ key: "", text: t("ai.effortUsual") }, ...chosen.efforts.map(e => ({ key: e, text: e }))]}
            onChange={setEffort}
          />
        ) : null}
      </div>
      {chosen && !chosen.ready ? <p className="attention">{said(chosen.state)}</p> : null}
      <label className="conclude-own">
        <span className="small">{t("ai.message")}</span>
        <textarea rows={2} value={message} onChange={e => setMessage(e.target.value)} />
        <span className="small soft">{t("ai.messageHint")}</span>
      </label>
      <label className="ai-limit">
        {t("ai.limit")}
        <input value={limit} onChange={e => setLimit(e.target.value)} inputMode="decimal" />
        {t(billed ? "ai.limitUsd" : "ai.limitTokens")}
      </label>
      {needs ? (
        <fieldset className="offers">
          <legend>{t("ai.sends")}</legend>
          {needs.local ? (
            <p>{t("ai.staysHere")}</p>
          ) : (
            <>
              <p>{t("ai.to", { recipient: needs.recipient, address: needs.address })}</p>
              <ul className="ai-kinds">
                {needs.kinds.map(k => (
                  <li key={k}>{t(`ai.data.${k}`)}</li>
                ))}
              </ul>
              <p className="small soft">{t("ai.stays")}</p>
              {needs.agreed ? (
                <p className="small">{t("ai.agreed")}</p>
              ) : (
                <Checkbox className="check" isSelected={agrees} onChange={setAgrees}>
                  <span className="check-box" aria-hidden="true" />
                  {t("ai.agree")}
                </Checkbox>
              )}
            </>
          )}
        </fieldset>
      ) : null}
      <div className="conclude-end">
        <Button onPress={() => openDialog(null)}>{t("cancel")}</Button>
        <Button
          look="primary"
          isDisabled={busy || !chosen?.ready || !needs || !(needs.agreed || needs.local || agrees)}
          onPress={() => void start()}
        >
          {t("ai.start")}
        </Button>
      </div>
    </div>
  );
}
