/** Engine, chemistry and limits of the search, and a search for the record. */
import { useEffect, useState } from "react";
import { Label, Radio, RadioGroup, Text, ToggleButton, ToggleButtonGroup } from "react-aria-components";
import { request, run } from "../core/client";
import { prettyFormula } from "../core/formula";
import { attempt } from "../core/notice";
import { useAll, useProject, useSample } from "../core/project";
import { remaining } from "../core/remaining";
import type { EngineInfo } from "../generated/EngineInfo";
import type { EngineRun } from "../generated/EngineRun";
import type { Isomers } from "../generated/Isomers";
import type { SearchSettings } from "../generated/SearchSettings";
import type { UnusedPart } from "../generated/UnusedPart";
import { type Key, said, tr, useT } from "../i18n";
import { Button } from "../parts";
import { NumberLine, OnOff } from "../parts/fields";
import { useConditions } from "./data";
import { Carries } from "./parts";

const set = (change: Partial<Omit<SearchSettings, "id" | "manual_lsd">>) => void attempt(run("search.set", change));

export function SearchPage() {
  const t = useT();
  const settings = useConditions(s => s.settings);
  if (!settings) return null;
  return (
    <>
      <Engines chosen={settings.engine} />
      <section aria-labelledby="search-chemistry">
        <h3 id="search-chemistry">{t("search.chemistry")}</h3>
        <Rings forbidden={settings.forbidden_rings} />
        <OnOff
          label={t("search.bredt")}
          hint={
            <>
              {t("search.bredtHint")}
              {settings.bredt ? (
                <span className="set-carries">
                  <Carries id="bredt" />
                </span>
              ) : null}
            </>
          }
          value={settings.bredt}
          onChange={bredt => set({ bredt })}
        />
        <NumberLine
          label={t("search.long")}
          hint={t("search.longHint")}
          value={settings.long_range}
          min={0}
          max={9}
          onChange={long_range => set({ long_range })}
        />
      </section>
      <section aria-labelledby="search-limits">
        <h3 id="search-limits">{t("search.limits")}</h3>
        <NumberLine
          label={t("search.time")}
          unit="s"
          value={settings.time_limit_s}
          min={1}
          max={86_400}
          onChange={time_limit_s => set({ time_limit_s })}
        />
        <NumberLine
          label={t("search.solutions")}
          hint={t("search.solutionsHint")}
          value={settings.max_solutions}
          min={1}
          max={200_000}
          onChange={max_solutions => set({ max_solutions })}
        />
        <NumberLine
          label={t("search.combinations")}
          hint={t("search.combinationsHint")}
          value={settings.max_combinations}
          min={1}
          max={1000}
          onChange={max_combinations => set({ max_combinations })}
        />
      </section>
      <StartSearch label={t("search.start")} />
    </>
  );
}

const PARTS = [
  "links",
  "bonds",
  "rules",
  "fragments",
  "forbidden_rings",
  "symmetry",
  "bredt",
  "hydrogens",
  "hybridisation",
  "extra",
] as const;

/** `11 correlations, 1 given bond`. */
export function partNames(parts: readonly UnusedPart[]): string {
  const named = PARTS.flatMap(part => {
    const found = parts.find(p => p.part === part);
    return found ? [tr(`search.part.${part}` as Key, { n: found.entries })] : [];
  });
  return named.join(", ");
}

function Engines({ chosen }: { chosen: string }) {
  const t = useT();
  const step = useProject(s => s.steps.length);
  const formula = useSample()?.formula ?? "";
  const [engines, setEngines] = useState<EngineInfo[]>([]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: what an engine leaves aside depends on everything entered
  useEffect(() => {
    let current = true;
    request<EngineInfo[]>("engines").then(
      list => {
        if (current) setEngines(list);
      },
      () => {},
    );
    return () => {
      current = false;
    };
  }, [step]);
  return (
    <section>
      <RadioGroup className="engines" value={chosen} onChange={engine => set({ engine })}>
        <Label className="engines-title">{t("search.engine")}</Label>
        {engines.map(e => {
          const unchecked = partNames(e.unused.filter(u => !u.checked));
          const checked = partNames(e.unused.filter(u => u.checked));
          return (
            <Radio key={e.key} value={e.key} isDisabled={!e.installed} className="engine">
              <span className="engine-mark" aria-hidden="true" />
              <span className="engine-text">
                <span>
                  <strong>{e.name}</strong> <span className="soft">{e.version}</span>
                </span>
                <Text slot="description" className="small">
                  {t(e.key === "surge" ? "search.surgeText" : "search.lsdText")}
                  {e.installed ? null : ` ${t("search.notInstalled")}`}
                </Text>
                {unchecked ? (
                  <span className="small attention">{t("search.unusedNow", { list: unchecked })}</span>
                ) : null}
                {checked ? <span className="small soft">{t("search.checkedNow", { list: checked })}</span> : null}
                {e.refuses ? <span className="small alarm">{said(e.refuses)}</span> : null}
              </span>
            </Radio>
          );
        })}
      </RadioGroup>
      {formula && engines.some(e => e.key === "surge" && e.installed) ? <CountIsomers formula={formula} /> : null}
    </section>
  );
}

function CountIsomers({ formula }: { formula: string }) {
  const t = useT();
  const [found, setFound] = useState<Isomers | null>(null);
  const [busy, setBusy] = useState(false);
  const name = prettyFormula(formula);
  const count = async () => {
    setBusy(true);
    setFound(await attempt(request<Isomers>("isomers")));
    setBusy(false);
  };
  return (
    <div className="isomers">
      <Button small isDisabled={busy} onPress={() => void count()}>
        {t("search.isomers", { formula: name })}
      </Button>
      <p className="small" aria-live="polite">
        {busy ? t("conditions.counting") : null}
        {!busy && found?.formula === formula
          ? found.count !== null
            ? t("search.isomersCounted", { formula: name, n: found.count })
            : found.problem
              ? said(found.problem)
              : null
          : null}
      </p>
    </div>
  );
}

function Rings({ forbidden }: { forbidden: readonly number[] }) {
  const t = useT();
  return (
    <div className="set-line">
      <span className="set-label" id="rings-label">
        {t("search.rings")}
      </span>
      <div className="rings">
        <ToggleButtonGroup
          aria-labelledby="rings-label"
          className="segments"
          selectionMode="multiple"
          selectedKeys={forbidden.map(String)}
          onSelectionChange={keys => set({ forbidden_rings: [...keys].map(Number) })}
        >
          {[3, 4, 5, 6, 7, 8].map(n => (
            <ToggleButton key={n} id={String(n)} className="segment" aria-label={t("search.ring", { n })}>
              {n}
            </ToggleButton>
          ))}
        </ToggleButtonGroup>
        {forbidden.map(n => (
          <span key={n} className="small">
            {n}: <Carries id={`ring:${n}`} />
          </span>
        ))}
      </div>
      <p className="set-hint small soft">{t("search.ringsHint")}</p>
    </div>
  );
}

/** Starts a search that is kept in the project, shows how it goes and how the last one of its kind ended. */
export function StartSearch({ label, byHand = false }: { label: string; byHand?: boolean }) {
  const t = useT();
  const runs = useAll("run");
  const live = useProject(s => s.live);
  const jobs = useProject(s => s.jobs);
  const last = runs.findLast(r => r.manual_input === byHand);
  const job = [...jobs.values()].find(j => j.kind === "search" && j.about === last?.id);
  const running = last?.state === "running";
  return (
    <section className="start-search">
      <div className="start-search-line">
        <Button
          look="primary"
          isPending={running}
          onPress={() => void attempt(run("search.start", { long_range: null }))}
        >
          {label}
        </Button>
        {running && last ? (
          <Button onPress={() => void attempt(run("search.cancel", { run: last.id }))}>{t("search.stop")}</Button>
        ) : null}
        <p aria-live="polite">
          {running
            ? job?.state.is === "running" && job.state.text
              ? said(job.state.text)
              : t("search.running")
            : null}
        </p>
      </div>
      {last && !running ? <LastSearch last={last} old={live !== null && live.problem !== last.problem} /> : null}
    </section>
  );
}

function LastSearch({ last, old }: { last: EngineRun; old: boolean }) {
  const t = useT();
  const { key, values, tone } = remaining({
    is: "done",
    outcome: last.outcome,
    structures: last.structures,
    assignments: last.solutions,
    seconds: last.seconds,
    message: null,
  });
  const removed = last.removed.reduce((sum, r) => sum + r.count, 0);
  const unchecked = partNames(last.unused.filter(u => !u.checked));
  return (
    <div className="last-search small">
      <p>
        {t("search.last")}: <strong className={tone === "plain" ? "" : tone}>{t(key, values)}</strong>{" "}
        <span className="soft">
          (
          {t("search.result", {
            engine: `${last.engine === "surge" ? "Surge" : "LSD"} ${last.engine_version}`,
            s: last.seconds.toFixed(1),
          })}
          {last.manual_input ? `, ${t("search.byHand")}` : ""})
        </span>
      </p>
      {last.outcome === "failed" && last.combinations[0]?.message ? (
        <p className="selectable">{last.combinations[0].message}</p>
      ) : null}
      {unchecked ? <p className="attention">{t("search.unusedNow", { list: unchecked })}</p> : null}
      {removed > 0 ? <p className="soft">{t("search.removed", { n: removed })}</p> : null}
      {old ? <p className="attention">{t(last.manual_input ? "search.oldText" : "search.old")}</p> : null}
    </div>
  );
}
