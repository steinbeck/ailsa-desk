/** Integrals and multiplets of a 1H spectrum as a list, with a form for the one chosen. */
import { useMemo, useState } from "react";
import { run } from "../core/client";
import { parseFormula } from "../core/formula";
import { attempt } from "../core/notice";
import { useAll, useSample } from "../core/project";
import { hover, pick, useHoverLit, useLit } from "../core/selection";
import type { Range } from "../generated/Range";
import type { Spectrum } from "../generated/Spectrum";
import { ppm, said, useT } from "../i18n";
import { Button } from "../parts";
import { askHere } from "../spectrum/ask";
import { multipletName, protonsOf, readCouplings } from "../spectrum/integral";
import { USUAL_THRESHOLD, useMarking } from "../spectrum/marking";

/** A doublet of doublets, written the same in every language. */
const USUAL_PATTERN = "dd";

export function IntegralsPanel({ spectrum }: { spectrum: Spectrum }) {
  const t = useT();
  const all = useAll("range");
  const atoms = useAll("atom");
  const sample = useSample();
  const lit = useLit();
  const near = useHoverLit();
  const threshold = useMarking(s => s.threshold[spectrum.id]) ?? USUAL_THRESHOLD;
  const ranges = useMemo(
    () => all.filter(r => r.spectrum === spectrum.id).sort((a, b) => b.from - a.from),
    [all, spectrum.id],
  );
  const chosen = ranges.find(r => lit.has(r.id));
  if (spectrum.axes.length !== 1 || spectrum.axes[0]?.unit !== "ppm") {
    return <p className="soft workbench-body">{t("integrals.only1d")}</p>;
  }
  const sum = ranges.reduce((n, r) => n + (r.protons ?? 0), 0);
  const hydrogens = sample?.formula ? parseFormula(sample.formula)?.get("H") : undefined;
  const scaled = ranges.some(r => r.protons !== null);
  return (
    <>
      <div className="workbench-top">
        <div className="row block">
          <Button
            small
            look={ranges.length === 0 ? "primary" : "plain"}
            onPress={() => void attempt(run("ranges.detect", { spectrum: spectrum.id, min_snr: threshold }))}
          >
            {t("integrals.find")}
          </Button>
          <span className="small soft">
            {scaled
              ? hydrogens === undefined
                ? t("integrals.sum", { n: sum.toFixed(1) })
                : t("integrals.sumOf", { n: sum.toFixed(1), m: hydrogens })
              : ranges.length > 0
                ? t("integrals.noScale")
                : ""}
          </span>
        </div>
      </div>
      {chosen ? null : <NewRange spectrum={spectrum.id} />}
      {ranges.length === 0 ? (
        <p className="soft workbench-body">{t("integrals.none")}</p>
      ) : (
        <div className="scroll signal-list">
          {ranges.map(r => (
            <button
              key={r.id}
              type="button"
              className="signal-row integral-row"
              aria-pressed={r.id === chosen?.id}
              data-lit={lit.has(r.id) || undefined}
              data-near={near.has(r.id) || undefined}
              onClick={e => pick(r.id, e.metaKey || e.ctrlKey ? "toggle" : "only")}
              onKeyDown={e => {
                if (e.key === "Delete" || e.key === "Backspace") void attempt(run("ranges.remove", { ranges: [r.id] }));
              }}
              onPointerEnter={() => hover(r.id)}
              onPointerLeave={() => hover(null)}
            >
              <span className="signal-at">{ppm(r.multiplet?.shift ?? (r.from + r.to) / 2)}</span>
              <span>{protonsOf(r, ranges)}</span>
              <span className="soft small signal-snr">
                {r.atoms.map(a => atoms.find(x => x.id === a)?.label ?? "").join(", ")}
              </span>
              {r.multiplet ? <span className="small soft signal-hint">{multipletName(r.multiplet, t)}</span> : null}
              {r.multiplet?.note ? <span className="small signal-hint">{said(r.multiplet.note)}</span> : null}
              {r.line ? <span className="small signal-hint">{t("integrals.sloping")}</span> : null}
            </button>
          ))}
        </div>
      )}
      {chosen ? <RangeForm key={`${chosen.id} ${JSON.stringify(chosen)}`} range={chosen} /> : null}
    </>
  );
}

const number = (text: string) => Number(text.trim().replace(",", ".").replace("−", "-"));

/** The same as dragging over a signal, for the keyboard. */
function NewRange({ spectrum }: { spectrum: string }) {
  const t = useT();
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const ready = [from, to].every(v => v.trim() !== "" && Number.isFinite(number(v))) && number(from) !== number(to);
  return (
    <form
      className="row range-form new-entry"
      onSubmit={async e => {
        e.preventDefault();
        if (!ready) return;
        const done = await attempt(run("ranges.add", { spectrum, from: number(from), to: number(to) }));
        if (!done) return;
        setFrom("");
        setTo("");
      }}
    >
      <input
        className="field"
        inputMode="decimal"
        value={from}
        onChange={e => setFrom(e.target.value)}
        placeholder={t("integrals.from")}
        aria-label={t("integrals.from")}
      />
      <span>–</span>
      <input
        className="field"
        inputMode="decimal"
        value={to}
        onChange={e => setTo(e.target.value)}
        placeholder={t("integrals.to")}
        aria-label={t("integrals.to")}
      />
      <Button small type="submit" isDisabled={!ready}>
        {t("integrals.add")}
      </Button>
    </form>
  );
}

function RangeForm({ range }: { range: Range }) {
  const t = useT();
  const [from, setFrom] = useState(ppm(range.from, 3));
  const [to, setTo] = useState(ppm(range.to, 3));
  const [protons, setProtons] = useState(range.protons === null ? "" : String(range.protons));
  const [pattern, setPattern] = useState(range.multiplet?.pattern ?? "");
  const [couplings, setCouplings] = useState(range.multiplet?.couplings.map(j => j.toFixed(1)).join(", ") ?? "");
  const read = readCouplings(couplings);
  const limits = number(from) !== Number(ppm(range.from, 3)) || number(to) !== Number(ppm(range.to, 3));
  const count = number(protons);
  const counted = protons.trim() !== "" && Number.isFinite(count) && count > 0;
  const multiplet = range.multiplet;
  const changed =
    pattern.trim() !== (multiplet?.pattern ?? "") ||
    (read ?? []).join() !== (multiplet?.couplings.map(j => Number(j.toFixed(1))).join() ?? "");
  const setMultiplet = () =>
    attempt(
      run("ranges.set", {
        range: range.id,
        multiplet: {
          shift: multiplet?.shift ?? (range.from + range.to) / 2,
          pattern: pattern.trim() || "m",
          couplings: read ?? [],
          spacing: null,
          note: null,
        },
      }),
    );
  return (
    <div className="workbench-actions range-form">
      <form
        className="row"
        onSubmit={e => {
          e.preventDefault();
          if (limits) void attempt(run("ranges.set", { range: range.id, from: number(from), to: number(to) }));
        }}
      >
        <input
          className="field"
          value={from}
          onChange={e => setFrom(e.target.value)}
          aria-label={t("integrals.from")}
        />
        <span>–</span>
        <input className="field" value={to} onChange={e => setTo(e.target.value)} aria-label={t("integrals.to")} />
        <Button small type="submit" isDisabled={!limits}>
          {t("integrals.set")}
        </Button>
      </form>
      <form
        className="row"
        onSubmit={e => {
          e.preventDefault();
          if (counted) void attempt(run("ranges.calibrate", { range: range.id, protons: count }));
        }}
      >
        <input
          className="field"
          inputMode="decimal"
          value={protons}
          onChange={e => setProtons(e.target.value)}
          aria-label={t("integrals.protons")}
        />
        <span>H</span>
        <Button small type="submit" look="primary" isDisabled={!counted} hint={t("integrals.scaleHint")}>
          {t("integrals.scale")}
        </Button>
        <Button
          small
          look="quiet"
          isDisabled={!counted || count === range.protons}
          onPress={() => void attempt(run("ranges.set", { range: range.id, protons: count }))}
        >
          {t("integrals.onlyThis")}
        </Button>
      </form>
      <form
        className="row"
        onSubmit={e => {
          e.preventDefault();
          if (changed && read) void setMultiplet();
        }}
      >
        <input
          className="field pattern"
          value={pattern}
          onChange={e => setPattern(e.target.value)}
          placeholder={USUAL_PATTERN}
          aria-label={t("integrals.pattern")}
        />
        <input
          className="field couplings"
          value={couplings}
          onChange={e => setCouplings(e.target.value)}
          placeholder="J / Hz"
          aria-label={t("integrals.couplings")}
          aria-invalid={read === null}
        />
        <Button small type="submit" isDisabled={!changed || !read}>
          {t("integrals.set")}
        </Button>
      </form>
      <div className="choices">
        <Button small onPress={() => void attempt(run("ranges.analyse", { range: range.id }))}>
          {t("integrals.analyse")}
        </Button>
        <Button
          small
          onPress={() => {
            const at = (range.from + range.to) / 2;
            const plot = document.querySelector(".plot-1d .plot-area")?.getBoundingClientRect();
            const x = (plot?.width ?? 400) / 2;
            askHere({ kind: "assign", spectrum: range.spectrum, signal: range.id, at: [at], x, y: 80 });
          }}
        >
          {t("signals.assign")}
        </Button>
        <Button small look="quiet" onPress={() => void attempt(run("ranges.remove", { ranges: [range.id] }))}>
          {t("signals.remove")}
        </Button>
      </div>
    </div>
  );
}
