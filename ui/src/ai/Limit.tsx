/** What a run has used, what it may use, and the way to let it use more. */
import { type FormEvent, useState } from "react";
import { isLive, resume, setLimits, useAi } from "../core/ai";
import type { AiRun } from "../generated/AiRun";
import type { Limits } from "../generated/Limits";
import type { PlanUse } from "../generated/PlanUse";
import type { Usage } from "../generated/Usage";
import { count, type Key, tr, useT } from "../i18n";
import { texts } from "../i18n/texts";
import { Button } from "../parts";

/** The same count the core compares with the limit: what was read anew or written, not what came from the cache. */
export const counted = (usage: Usage) => usage.input_tokens + usage.cache_write_tokens + usage.output_tokens;

const thousand = (tokens: number) => count(Math.max(1, Math.round(tokens / 1000)));

/** The amount a person typed, in the unit of the limit; null if it is empty or no number. */
export function amountIn(text: string): number | null {
  const number = Number.parseFloat(text.replace(",", "."));
  return number > 0 ? number : null;
}

export function limitsFrom(text: string, priced: boolean): Limits {
  const most = amountIn(text);
  return priced ? { usd: most, tokens: null } : { usd: null, tokens: most === null ? null : Math.round(most * 1000) };
}

/** What a field for this limit starts with. */
export function limitText(limits: Limits, priced: boolean): string {
  const most = priced ? limits.usd : limits.tokens === null ? null : Math.round(limits.tokens / 1000);
  return most === null ? "" : String(most);
}

export function Cost({ run }: { run: AiRun }) {
  const t = useT();
  const latest = useAi(a => a.usage);
  const usage = latest ?? run.usage;
  const plan = useAi(a => a.plan);
  const usd = usage.cost_usd?.toFixed(2);
  const tokens = counted(usage);
  if (tokens === 0) return null;
  const billed = usage.basis === "billed" && usd !== undefined;
  const used = billed ? t("ai.cost", { usd }) : t("ai.tokens", { n: thousand(tokens) });
  const most = billed && run.limit_usd !== null ? run.limit_usd.toFixed(2) : null;
  const mostTokens = run.limit_tokens !== null ? thousand(run.limit_tokens) : null;
  const words = most
    ? t("ai.costOf", { usd: usd ?? "", most })
    : mostTokens
      ? t("ai.tokensOf", { n: thousand(tokens), most: mostTokens })
      : used;
  const hint = {
    billed: t("ai.costBilled", { usd: usd ?? "?" }),
    list_price: usd ? t("ai.costPlan", { usd }) : t("ai.tokensHint"),
    free: t("ai.costFree"),
    unknown: t("ai.costUnknown"),
  }[usage.basis];
  return (
    <span className="ai-cost small soft">
      <span title={`${hint} ${t("ai.tokensHint")}`}>{words}</span>
      {plan.map(window => (
        <PlanShare key={window.window} window={window} />
      ))}
    </span>
  );
}

/** A share of the plan as the service reports it. */
function PlanShare({ window: { window, used, resets_at, paid_extra } }: { window: PlanUse }) {
  const t = useT();
  if (used === null && !paid_extra) return null;
  const key = `ai.plan.${window}`;
  const name = key in texts ? tr(key as Key) : t("ai.plan.other");
  const share = used === null ? "" : `${Math.round(used * 100)} %`;
  const when = resets_at
    ? t("ai.planResets", {
        time: new Date(resets_at).toLocaleString([], { weekday: "short", hour: "2-digit", minute: "2-digit" }),
      })
    : "";
  return (
    <span className="ai-plan" title={[t("ai.planHint"), when].filter(Boolean).join(" ")}>
      {[name, share].filter(Boolean).join(" ")}
      {paid_extra ? <strong> {t("ai.planExtra")}</strong> : null}
    </span>
  );
}

/** A higher limit: for the run that goes on, or to go on with one that ended at it. */
export function RaiseLimit({ run, done }: { run: AiRun; done?: () => void }) {
  const t = useT();
  const usage = useAi(a => a.usage) ?? run.usage;
  const priced = run.limit_usd !== null || (run.limit_tokens === null && usage.basis === "billed");
  const reached = priced ? Math.ceil((usage.cost_usd ?? 0) * 100) / 100 : Math.ceil(counted(usage) / 1000);
  const before = priced ? run.limit_usd : run.limit_tokens === null ? null : run.limit_tokens / 1000;
  // As much again as it was allowed at first is what most people mean by "go on".
  const [amount, setAmount] = useState(() =>
    before === null ? "" : String(Math.round((Math.max(reached, before) + before) * 100) / 100),
  );
  const most = amountIn(amount);
  const enough = amount.trim() === "" || (most !== null && most > reached);
  const live = isLive(run);
  const send = async (e: FormEvent) => {
    e.preventDefault();
    const limits = limitsFrom(amount, priced);
    await (live ? setLimits(limits) : resume(run.id, limits));
    done?.();
  };
  return (
    <form className="ai-limit" onSubmit={e => void send(e)}>
      <label>
        {t("ai.newLimit")}{" "}
        <input
          value={amount}
          onChange={e => setAmount(e.target.value)}
          inputMode="decimal"
          aria-invalid={!enough || undefined}
          placeholder={t("ai.noLimit")}
        />{" "}
        {t(priced ? "ai.limitUsd" : "ai.limitTokens")}
      </label>
      <Button small look="primary" type="submit" isDisabled={!enough}>
        {t(live ? "ai.setLimit" : "ai.raise")}
      </Button>
    </form>
  );
}
