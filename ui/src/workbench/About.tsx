/** What a spectrum is: kind of experiment and why, where it came from, and what it can really tell apart. */
import { run } from "../core/client";
import { attempt } from "../core/notice";
import { useAll } from "../core/project";
import { pickMany } from "../core/selection";
import type { Spectrum } from "../generated/Spectrum";
import type { SpectrumKind } from "../generated/SpectrumKind";
import { type Key, ppm, said, useT } from "../i18n";
import { Choose } from "../parts/Choose";
import { axisName } from "../spectrum/AxisLine";
import { useSpectrumData } from "../spectrum/data";
import { useWordsOf } from "../spectrum/remarks";
import { tooClose, useResolution } from "../spectrum/resolution";
import { useEditing } from "../spectrum/Signs";

/** Names chemists use are the same in both languages; only the vague ones need words. */
const NAMES: Partial<Record<SpectrumKind, string>> = {
  proton: "¹H",
  carbon: "¹³C",
  dept45: "DEPT-45",
  dept90: "DEPT-90",
  dept135: "DEPT-135",
  apt: "APT",
  cosy: "COSY",
  tocsy: "TOCSY",
  noesy: "NOESY",
  roesy: "ROESY",
  hsqc: "HSQC",
  hmqc: "HMQC",
  hmbc: "HMBC",
  hsqc_tocsy: "HSQC-TOCSY",
  inadequate: "INADEQUATE",
};
const ONE: readonly SpectrumKind[] = ["proton", "carbon", "dept45", "dept90", "dept135", "apt", "other1d"];
const TWO: readonly SpectrumKind[] = [
  "cosy",
  "tocsy",
  "noesy",
  "roesy",
  "hsqc",
  "hmqc",
  "hmbc",
  "hsqc_tocsy",
  "inadequate",
  "other2d",
];
const OTHER: readonly SpectrumKind[] = ["mass_spectrum", "infrared", "raman", "uv_vis"];

export function About({ spectrum }: { spectrum: Spectrum }) {
  const t = useT();
  const name = (kind: SpectrumKind) => NAMES[kind] ?? t(`kind.${kind}` as Key);
  const two = spectrum.axes.length === 2;
  const kinds = two ? TWO : [...ONE, ...OTHER];
  const mhz = spectrum.axes.at(-1)?.mhz;
  const by = spectrum.kind_origin.from;
  const words = useWordsOf(spectrum);
  const { data } = useSpectrumData(spectrum);
  const editing = useEditing(spectrum, data?.chUp ?? null);
  // What spoils the spectrum comes first.
  const remarks = [...(words?.remarks ?? [])].sort((a, b) => Number(b.serious) - Number(a.serious));
  return (
    <div className="scroll workbench-body">
      <section className="block">
        <Choose
          label={t("about.kind")}
          value={spectrum.kind}
          options={[...new Set<SpectrumKind>([spectrum.kind, ...kinds])].map(kind => ({ key: kind, text: name(kind) }))}
          onChange={kind => void attempt(run("spectrum.set_kind", { spectrum: spectrum.id, kind }))}
        />
        <p className="small soft">
          {by === "human"
            ? t("about.byYou")
            : t("about.because", { basis: words ? said(words.basis) : spectrum.kind_basis })}
        </p>
      </section>
      <section className="block">
        <dl className="facts small">
          <Fact name={t("about.place")} value={spectrum.path} />
          <Fact name={t("about.name")} value={spectrum.title} />
          <Fact name={t("about.sequence")} value={spectrum.pulse_sequence} />
          <Fact name={t("about.editing")} value={editing?.long ?? null} />
          <Fact name={t("sample.solvent")} value={spectrum.solvent} />
          <Fact name={t("about.frequency")} value={mhz ? `${mhz.toFixed(1)} MHz` : null} />
          <Fact name={t("about.points")} value={spectrum.axes.map(a => a.size).join(" × ")} />
        </dl>
      </section>
      <Resolution spectrum={spectrum} />
      {spectrum.non_uniform ? <p className="block small">{t("process.gaps")}</p> : null}
      {remarks.length > 0 ? (
        <section className="block">
          <h4>{t("about.remarks")}</h4>
          <ul className="small remarks">
            {remarks.map(r => (
              <li key={r.text.en} className={r.serious ? "attention" : undefined}>
                {said(r.text)}
              </li>
            ))}
          </ul>
        </section>
      ) : null}
    </div>
  );
}

function Fact({ name, value }: { name: string; value: string | null | undefined }) {
  return value ? (
    <>
      <dt className="soft">{name}</dt>
      <dd className="selectable">{value}</dd>
    </>
  ) : null;
}

function Resolution({ spectrum }: { spectrum: Spectrum }) {
  const t = useT();
  const resolution = useResolution(spectrum);
  const atoms = useAll("atom");
  if (spectrum.axes.length !== 2) return null;
  const [f1] = resolution ?? [];
  const close = f1?.ppm ? tooClose(atoms, f1.nucleus, f1.ppm) : [];
  return (
    <section className="block">
      <h4>{t("about.resolution")}</h4>
      {resolution ? (
        [...resolution].reverse().map((r, i) => (
          <p key={`${r.nucleus} ${i}`} className="small">
            {t("about.resolved", {
              axis: axisName(r.nucleus, "ppm"),
              n: Math.round(r.points),
              ppm: r.ppm === null ? "–" : ppm(r.ppm, r.ppm < 0.1 ? 3 : 2),
              m: r.drawn,
            })}
          </p>
        ))
      ) : (
        <p className="small soft">{t("about.noResolution")}</p>
      )}
      {close.length > 0 ? (
        <>
          <p className="small attention">{t("about.close")}</p>
          <ul className="small">
            {close.map(({ atoms: [a, b], by }) => (
              <li key={`${a.id} ${b.id}`}>
                <button type="button" className="signal-row small" onClick={() => pickMany([a.id, b.id])}>
                  <span className="signal-at">{ppm(a.shift ?? 0)}</span>
                  <span className="signal-at">{ppm(b.shift ?? 0)}</span>
                  <span className="soft">{ppm(by)} ppm</span>
                </button>
              </li>
            ))}
          </ul>
        </>
      ) : null}
    </section>
  );
}
