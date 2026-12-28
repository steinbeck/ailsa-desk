/** The signals of a spectrum as a list: what each is taken for, what speaks against it, and the threshold to find them. */
import { type KeyboardEvent, useEffect, useMemo, useRef, useState } from "react";
import { run } from "../core/client";
import { keyLabel } from "../core/keys";
import { attempt } from "../core/notice";
import { useAll } from "../core/project";
import { hover, pick, pickMany, useHoverLit, useLit } from "../core/selection";
import type { Peak } from "../generated/Peak";
import type { PeakRole } from "../generated/PeakRole";
import type { Spectrum } from "../generated/Spectrum";
import { ppm, said, useT } from "../i18n";
import { Button } from "../parts";
import { Dial } from "../parts/Dial";
import { useSpectrumData } from "../spectrum/data";
import { openMenu, pickSignals, removeChosen, setThreshold, USUAL_THRESHOLD, useMarking } from "../spectrum/marking";
import { extent, usualThreshold } from "../spectrum/other";
import { ROLES } from "../spectrum/SignalMenu";
import { useLevel } from "../spectrum/useLevel";

export function Signals({ spectrum }: { spectrum: Spectrum }) {
  const t = useT();
  const all = useAll("peak");
  const mine = useMemo(() => all.filter(p => p.spectrum === spectrum.id), [all, spectrum.id]);
  const [only, setOnly] = useState<PeakRole | null>(null);
  const shown = useMemo(() => {
    const list = only ? mine.filter(p => p.role === only) : [...mine];
    return list.sort((a, b) => (b.at[0] ?? 0) - (a.at[0] ?? 0) || (b.at[1] ?? 0) - (a.at[1] ?? 0));
  }, [mine, only]);
  const lit = useLit();
  const chosen = shown.filter(p => lit.has(p.id));
  const counts = ROLES.map(role => ({ role, n: mine.filter(p => p.role === role).length })).filter(c => c.n > 0);
  useEffect(() => {
    if (only && !mine.some(p => p.role === only)) setOnly(null);
  }, [only, mine]);
  return (
    <>
      <div className="workbench-top">
        <Find spectrum={spectrum} />
        {counts.length > 1 ? (
          <fieldset className="filters" aria-label={t("signals.show")}>
            <Filter text={t("signals.all", { n: mine.length })} on={only === null} onPress={() => setOnly(null)} />
            {counts.map(({ role, n }) => (
              <Filter
                key={role}
                text={`${t(`role.${role}`)} ${n}`}
                on={only === role}
                onPress={() => setOnly(only === role ? null : role)}
              />
            ))}
          </fieldset>
        ) : null}
      </div>
      {mine.length === 0 ? (
        <p className="soft workbench-body">{t("signals.none")}</p>
      ) : (
        <PeakList spectrum={spectrum} peaks={shown} lit={lit} />
      )}
      {mine.length > 0 ? <Actions spectrum={spectrum} chosen={chosen} /> : null}
    </>
  );
}

function Filter({ text, on, onPress }: { text: string; on: boolean; onPress: () => void }) {
  return (
    <button type="button" className="filter small" aria-pressed={on} onClick={onPress}>
      {text}
    </button>
  );
}

function Find({ spectrum }: { spectrum: Spectrum }) {
  const t = useT();
  const two = spectrum.axes.length === 2;
  const { data } = useSpectrumData(spectrum);
  const threshold = useMarking(s => s.threshold[spectrum.id]) ?? usualThreshold(data, USUAL_THRESHOLD);
  // Outside NMR a share of the largest signal says more than a multiple of the noise.
  const nmr = spectrum.axes[0]?.unit === "ppm";
  const share = useMemo(() => {
    if (nmr || !data) return 1;
    const [low, high] = extent(data);
    return (100 * data.noise) / (high - low);
  }, [data, nmr]);
  const found = useMarking(s => (s.found?.spectrum === spectrum.id ? s.found.peaks.length : null));
  const failure = useMarking(s => s.failure);
  const [level, setLevel] = useLevel(spectrum);
  const value = two ? level : threshold;
  return (
    <section className="block">
      <Dial
        label={t("signals.threshold")}
        hint={t("process.dial")}
        value={value * share}
        onChange={n => (two ? setLevel(n) : setThreshold(spectrum.id, n / share))}
        digits={value * share < 20 ? 1 : 0}
        step={1}
        perPixel={(value * share) / 60}
        min={nmr ? (two ? 3 : 2) : 0.01}
        max={nmr ? 1e5 : 100}
        unit={nmr ? "S/N" : "%"}
      />
      <div className="row">
        <Button small look="primary" onPress={() => void pickSignals(spectrum.id, Math.max(value, two ? 3 : 2))}>
          {found === null || two ? t("signals.pick") : t("signals.pickMany", { n: found })}
        </Button>
        {two ? <span className="small soft">{t("signals.fromContour")}</span> : null}
      </div>
      <p className="small soft">{t("signals.kept")}</p>
      {failure && !two ? <p className="attention small">{failure}</p> : null}
      <AddSignal spectrum={spectrum} />
    </section>
  );
}

/** The same as a click with the tool, for the keyboard: `142.8`, or `142.8 / 7.31` in a 2D spectrum. */
function AddSignal({ spectrum }: { spectrum: Spectrum }) {
  const t = useT();
  const [text, setText] = useState("");
  const at = text
    .split(/[/;]|\s+/)
    .filter(Boolean)
    .map(v => Number(v.replace(",", ".").replace("−", "-")));
  const ready = at.length === spectrum.axes.length && at.every(Number.isFinite);
  return (
    <form
      className="row range-form"
      onSubmit={async e => {
        e.preventDefault();
        if (ready && (await attempt(run("peaks.add", { spectrum: spectrum.id, at, snap: true })))) setText("");
      }}
    >
      <input
        className="field"
        value={text}
        onChange={e => setText(e.target.value)}
        placeholder={t(spectrum.axes.length === 2 ? "signals.addTwo" : "signals.addOne")}
        aria-label={t("signals.addAt")}
      />
      <Button small type="submit" isDisabled={!ready}>
        {t("integrals.add")}
      </Button>
    </form>
  );
}

function PeakList({ spectrum, peaks, lit }: { spectrum: Spectrum; peaks: readonly Peak[]; lit: ReadonlySet<string> }) {
  const t = useT();
  const near = useHoverLit();
  const last = useRef<string | null>(null);
  const list = useRef<HTMLDivElement>(null);
  const unit = spectrum.axes[0]?.unit;
  const digits = (d: number) =>
    unit === "m/z" ? 4 : unit === "1/cm" ? 0 : unit === "nm" ? 1 : spectrum.axes[d]?.nucleus === "1H" ? 3 : 2;
  // What is chosen in the plot comes into view here.
  const first = peaks.find(p => lit.has(p.id))?.id;
  useEffect(() => {
    if (first) document.getElementById(`row-${first}`)?.scrollIntoView({ block: "nearest" });
  }, [first]);
  const choose = (id: string, e: { shiftKey: boolean; metaKey: boolean; ctrlKey: boolean }) => {
    const from = peaks.findIndex(p => p.id === last.current);
    if (e.shiftKey && from >= 0) {
      const to = peaks.findIndex(p => p.id === id);
      pickMany(peaks.slice(Math.min(from, to), Math.max(from, to) + 1).map(p => p.id));
      return;
    }
    last.current = id;
    pick(id, e.metaKey || e.ctrlKey ? "toggle" : "only");
  };
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Delete" || e.key === "Backspace") {
      e.preventDefault();
      void removeChosen(spectrum.id);
    }
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const rows = [...(list.current?.querySelectorAll<HTMLButtonElement>(".signal-row") ?? [])];
    const next = rows[rows.indexOf(document.activeElement as HTMLButtonElement) + (e.key === "ArrowDown" ? 1 : -1)];
    next?.focus();
    const id = next?.dataset["id"];
    if (id) choose(id, { shiftKey: false, metaKey: e.shiftKey, ctrlKey: false });
  };
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: the rows are buttons; arrows and Delete work on all of them
    <div
      className="scroll signal-list"
      data-two={spectrum.axes.length === 2 || undefined}
      ref={list}
      onKeyDown={onKeyDown}
    >
      {peaks.map(p => (
        <button
          key={p.id}
          id={`row-${p.id}`}
          data-id={p.id}
          type="button"
          className="signal-row"
          aria-pressed={lit.has(p.id)}
          data-role={p.role}
          data-lit={lit.has(p.id) || undefined}
          data-near={near.has(p.id) || undefined}
          onClick={e => choose(p.id, e)}
          onContextMenu={e => {
            e.preventDefault();
            if (!lit.has(p.id)) pick(p.id);
            openMenu([p.id], e.clientX, e.clientY);
          }}
          onPointerEnter={() => hover(p.id)}
          onPointerLeave={() => hover(null)}
        >
          <span className="signal-at">{p.at.map((v, d) => ppm(v, digits(d))).join(" / ")}</span>
          <span className="signal-role">{t(`role.${p.role}`)}</span>
          <span className="soft small signal-snr">
            {p.snr === null || unit !== "ppm" ? "" : `S/N ${Math.round(p.snr)}`}
          </span>
          {p.hint ? <span className="small signal-hint">{said(p.hint)}</span> : null}
        </button>
      ))}
    </div>
  );
}

function Actions({ spectrum, chosen }: { spectrum: Spectrum; chosen: readonly Peak[] }) {
  const t = useT();
  const peaks = chosen.map(p => p.id);
  const none = peaks.length === 0;
  return (
    <div className="workbench-actions">
      <span className="small soft">{none ? t("signals.chooseFirst") : t("signals.chosen", { n: peaks.length })}</span>
      <div className="choices">
        {ROLES.map(role => (
          <Button
            key={role}
            small
            isDisabled={none || chosen.every(p => p.role === role)}
            onPress={() => void attempt(run("peaks.set_role", { peaks, role }))}
          >
            {t(`role.${role}`)}
          </Button>
        ))}
        <Button
          small
          look="quiet"
          isDisabled={none}
          hint={keyLabel("Delete")}
          onPress={() => void removeChosen(spectrum.id)}
        >
          {t("signals.remove")}
        </Button>
      </div>
    </div>
  );
}
