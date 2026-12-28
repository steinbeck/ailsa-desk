/** The single spectra of a mass spectrometry run. The one chosen takes the place of the sum. */
import { useEffect, useMemo, useState } from "react";
import { request, run } from "../core/client";
import { attempt } from "../core/notice";
import { asOf } from "../core/project";
import type { Scan } from "../generated/Scan";
import type { Scans as ScanList } from "../generated/Scans";
import type { Spectrum } from "../generated/Spectrum";
import { count, useT } from "../i18n";

/** Rows drawn at once; a run may hold thousands. */
const SHOWN = 400;

export function useScans(spectrum: Spectrum): ScanList | null {
  const [found, setFound] = useState<{ id: string; list: ScanList } | null>(null);
  const { id, kind } = spectrum;
  useEffect(() => {
    if (kind !== "mass_spectrum") return;
    let current = true;
    request<ScanList>("spectrum.scans", { spectrum: id, ...asOf() }).then(
      list => current && setFound({ id, list }),
      () => {},
    );
    return () => {
      current = false;
    };
  }, [id, kind]);
  return found?.id === id ? found.list : null;
}

export function Scans({ spectrum }: { spectrum: Spectrum }) {
  const t = useT();
  const list = useScans(spectrum);
  const [text, setText] = useState("");
  const now = spectrum.versions[spectrum.shown]?.part;
  const whole = spectrum.versions.find(v => !/^spectrum \d+$/.test(v.part));
  const wanted = Number(text.replace(",", "."));
  const shown = useMemo(() => {
    const all = list?.scans ?? [];
    if (!text.trim() || !Number.isFinite(wanted)) return all.slice(0, SHOWN);
    // A number is a time in minutes, and the nearest spectra are meant.
    return [...all]
      .sort((a, b) => Math.abs((a.minutes ?? 1e9) - wanted) - Math.abs((b.minutes ?? 1e9) - wanted))
      .slice(0, 30)
      .sort((a, b) => (a.minutes ?? 0) - (b.minutes ?? 0));
  }, [list, text, wanted]);
  const show = (part: string) => void attempt(run("spectrum.show_version", { spectrum: spectrum.id, part }));
  if (!list) return <div aria-busy="true" />;
  if (list.total === 0) return <p className="soft workbench-body">{t("scans.single")}</p>;
  return (
    <>
      <div className="workbench-top">
        <label className="row block">
          <span>{t("scans.near")}</span>
          <input
            className="field short"
            inputMode="decimal"
            value={text}
            onChange={e => setText(e.target.value)}
            placeholder={t("scans.minutes")}
          />
        </label>
      </div>
      <div className="scroll signal-list">
        {whole ? (
          <button
            type="button"
            className="signal-row"
            aria-pressed={now === whole.part}
            data-lit={now === whole.part || undefined}
            onClick={() => show(whole.part)}
          >
            <span className="signal-at">{t("scans.sum")}</span>
            <span className="soft">{t("scans.count", { n: list.total })}</span>
          </button>
        ) : null}
        {shown.map(s => (
          <ScanRow key={s.part} scan={s} isShown={s.part === now} onShow={() => show(s.part)} />
        ))}
        {!text && list.total > shown.length ? (
          <p className="soft small workbench-body">{t("scans.more", { n: list.total - shown.length })}</p>
        ) : null}
      </div>
    </>
  );
}

function ScanRow({ scan, isShown, onShow }: { scan: Scan; isShown: boolean; onShow: () => void }) {
  const t = useT();
  return (
    <button
      type="button"
      className="signal-row"
      aria-pressed={isShown}
      data-lit={isShown || undefined}
      onClick={onShow}
    >
      <span className="signal-at">
        {scan.minutes === null ? count(scan.scan ?? 0) : t("scans.at", { time: scan.minutes.toFixed(2) })}
      </span>
      <span>
        {scan.level === null
          ? ""
          : t("scans.level", {
              level: scan.level === 1 ? "" : String(scan.level),
              sign: scan.positive === null ? "" : scan.positive ? "+" : "−",
            })}
      </span>
      <span className="small soft">{scan.base_peak ? scan.base_peak[0].toFixed(3) : ""}</span>
      {scan.fragments_of === null ? null : (
        <span className="small soft signal-hint">{t("scans.fragments", { mz: scan.fragments_of.toFixed(4) })}</span>
      )}
    </button>
  );
}
