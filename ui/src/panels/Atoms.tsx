/** The spine of the case: every atom, named by its shift, with what is known and what is open. */
import { useMemo, useState } from "react";
import { Input, Label, TextField } from "react-aria-components";
import { roman, unusualBonds } from "../core/bonds";
import { run } from "../core/client";
import {
  balance,
  doubleBondEquivalents,
  doubleBonds,
  hasCharge,
  hydrogensName,
  parseFormula,
  prettyIon,
  subscript,
  withCharge,
} from "../core/formula";
import { attempt } from "../core/notice";
import { inOrder, useAll, useIsPast, useProject, useSample } from "../core/project";
import { hover, pick, useHoverLit, useLit } from "../core/selection";
import type { Atom } from "../generated/Atom";
import type { Hybrid } from "../generated/Hybrid";
import type { Link } from "../generated/Link";
import type { SpectrumKind } from "../generated/SpectrumKind";
import { type Key, ppm, useT } from "../i18n";
import { Button, Disclose, Section } from "../parts";
import { Icon } from "../parts/icons";
import { BondBar, useBonded } from "./Bonds";
import { EditAtom } from "./EditAtom";
import { FormulaOffers } from "./FormulaOffers";

/** A correlation that fits several atoms is one correlation, not several. */
export function isAmbiguous(link: Link): boolean {
  return link.a.length > 1 || link.b.length > 1;
}

/**
 * HMBC partners of the protons of an atom. Held ones count, because a doubtful correlation was still seen; those that may
 * belong to another proton do not.
 */
export function partnersOf(atom: string, links: readonly Link[]): Link[] {
  return links.filter(l => l.kind === "hmbc" && l.status !== "rejected" && l.b.length === 1 && l.b[0] === atom);
}

/**
 * Partners somebody could rely on, and doubtful ones beside them: held back, and noise by their place in the spectrum or less than
 * a tenth as strong as the strongest one of the same proton.
 */
export function useSorted(): (partners: readonly Link[]) => { sure: Link[]; doubtful: Link[] } {
  const entities = useProject(s => s.entities);
  return partners => {
    const peak = (l: Link) => {
      const found = l.peak ? entities.get(l.peak) : undefined;
      return found?.type === "peak" ? found : null;
    };
    const most = Math.max(0, ...partners.map(l => peak(l)?.snr ?? 0));
    const doubted = (l: Link) => {
      const seen = peak(l);
      return l.status === "held" && seen !== null && (seen.hint !== null || (seen.snr ?? most) < most / 10);
    };
    return { sure: partners.filter(l => !doubted(l)), doubtful: partners.filter(doubted) };
  };
}

/** `5+2!`: sure ones, doubtful ones, and that there are more sure ones than there can be. */
export function PartnerCount({ sure, doubtful, many }: { sure: number; doubtful: number; many: boolean }) {
  if (sure + doubtful === 0) return null;
  return (
    <>
      {sure}
      {doubtful > 0 ? <span className="partners-doubtful">+{doubtful}</span> : null}
      {many ? "!" : ""}
    </>
  );
}

/** A methyl group has at most four atoms two or three bonds away: its own and three behind it. */
export function tooManyPartners(atom: Atom, partners: readonly Link[]): boolean {
  return atom.hydrogens.allowed.length === 1 && atom.hydrogens.allowed[0] === 3 && partners.length > 4;
}

/**
 * Which of the two steps before an atom list is still missing. The hint names only those: whoever has entered the formula is not
 * asked for it again.
 */
export function stillMissing(hasFormula: boolean, hasCarbonPeaks: boolean): Key {
  if (!hasFormula && !hasCarbonPeaks) return "atoms.none";
  if (!hasFormula) return "atoms.noneFormula";
  if (!hasCarbonPeaks) return "atoms.nonePeaks";
  return "atoms.noneReady";
}

/** Spectra whose peaks say which carbons there are. */
const CARBON: readonly SpectrumKind[] = ["carbon", "dept45", "dept90", "dept135", "apt", "hsqc", "hmqc"];

export function AtomsPanel() {
  const t = useT();
  const atoms = useAll("atom");
  const links = useAll("link");
  const ordered = useMemo(() => inOrder(atoms), [atoms]);
  const past = useIsPast();
  const sample = useSample();
  const spectra = useAll("spectrum");
  const peaks = useAll("peak");
  const missing = useMemo(() => {
    const carbons = new Set(spectra.filter(s => CARBON.includes(s.kind)).map(s => s.id));
    const picked = peaks.some(p => carbons.has(p.spectrum) && p.role === "signal");
    return stillMissing(Boolean(sample?.formula), picked);
  }, [sample, spectra, peaks]);
  return (
    <Section title={t("atoms.title")} end={past ? null : <AddAtom />} grow={3}>
      <SampleLine />
      {ordered.length === 0 ? (
        <p className="empty soft">{t(missing)}</p>
      ) : (
        <ul className="scroll atoms" aria-label={t("atoms.title")}>
          {ordered.map(atom => (
            <AtomRow key={atom.id} atom={atom} partners={partnersOf(atom.id, links)} />
          ))}
        </ul>
      )}
      <BondBar />
      <TooManyMark atoms={ordered} links={links} />
      <BalanceLine atoms={ordered} />
    </Section>
  );
}

/** `5 HMBC partners, 2 doubtful ones besides; a methyl group can have at most 4: at least 1 reaches further or is none`. */
export function partnerWords(t: ReturnType<typeof useT>, sure: number, doubtful: number, many: boolean): string {
  if (sure + doubtful === 0) return "";
  const besides = doubtful > 0 ? `, ${t("atoms.doubtful", { n: doubtful })}` : "";
  return `${t("atoms.partnersText", { n: sure })}${besides}${many ? `; ${t("atoms.tooMany", { n: sure - 4 })}` : ""}`;
}

/** What the marks behind a number of partners say, wherever one is on show. */
export function TooManyMark({ atoms, links }: { atoms: readonly Atom[]; links: readonly Link[] }) {
  const t = useT();
  const sorted = useSorted();
  const each = atoms.map(a => ({ a, ...sorted(partnersOf(a.id, links)) }));
  const many = each.some(e => tooManyPartners(e.a, e.sure));
  const doubtful = each.some(e => e.doubtful.length > 0);
  return (
    <>
      {many ? <p className="too-many small attention">{t("atoms.tooManyMark")}</p> : null}
      {doubtful ? <p className="too-many small soft">{t("atoms.doubtfulMark")}</p> : null}
    </>
  );
}

function SampleLine() {
  const t = useT();
  const past = useIsPast();
  const sample = useSample();
  const [text, setText] = useState<string | null>(null);
  const charge = sample?.charge ?? 0;
  const formula = withCharge(sample?.formula ?? "", charge);
  const commit = () => {
    if (text !== null && text.replace(/\s/g, "") !== formula.replace(/\s/g, "")) {
      // A formula without a sign is that of a neutral substance.
      void attempt(run("sample.set", { formula: text, ...(hasCharge(text) ? {} : { charge: 0 }) }));
    }
    setText(null);
  };
  return (
    <div className="sample">
      <TextField
        isReadOnly={past}
        value={text ?? prettyIon(sample?.formula ?? "", charge)}
        onChange={setText}
        onFocus={() => setText(formula)}
        onBlur={commit}
        onKeyDown={e => {
          if (e.key === "Enter") commit();
          if (e.key === "Escape") setText(null);
        }}
      >
        <Label className="visually-hidden">{t("sample.formula")}</Label>
        <Input className="field formula" placeholder={t("sample.formulaHint")} spellCheck={false} />
      </TextField>
      <FormulaOffers />
      {past ? null : <Solvent />}
      {text === null ? null : <p className="small soft formula-ion">{t("sample.formulaIon")}</p>}
    </div>
  );
}

const SOLVENTS = ["CDCl3", "CD3OD", "DMSO-d6", "Acetone-d6", "C6D6", "CD3CN", "D2O", "Pyridine-d5", "CD2Cl2", "THF-d8"];

/** The solvent decides which lines are left out and how shifts are predicted, so it is always in sight. */
function Solvent() {
  const t = useT();
  const solvent = useSample()?.solvent ?? "";
  const spectra = useAll("spectrum");
  const [other, setOther] = useState("");
  // Only a known solvent is taken over from the files. What else they say, a person can judge.
  const inFiles = [...new Set(spectra.flatMap(s => s.solvent?.trim() || []))];
  const named = (name: string) =>
    name === "Acetone-d6" ? t("sample.acetone") : name === "Pyridine-d5" ? t("sample.pyridine") : subscripts(name);
  if (spectra.length === 0 && !solvent) return null;
  const shown = solvent ? t("sample.in", { solvent: named(solvent) }) : t("sample.noSolvent");
  const set = async (name: string, close: () => void) => {
    if (await attempt(run("sample.set", { solvent: name }))) close();
  };
  return (
    <Disclose
      label={t("sample.solvent")}
      button={
        <Button look="quiet" small className="solvent" aria-label={t("sample.solventChange", { shown })}>
          {shown}
        </Button>
      }
    >
      {close => (
        <form
          className="form"
          onSubmit={e => {
            e.preventDefault();
            if (other.trim()) void set(other.trim(), close);
          }}
        >
          <h3>{t("sample.solvent")}</h3>
          {!solvent && inFiles.length > 0 ? (
            <p className="small">{t("sample.solventInFiles", { text: inFiles.join(" / ") })}</p>
          ) : null}
          <div className="choices">
            {SOLVENTS.map(s => (
              <Button key={s} small look={s === solvent ? "primary" : "plain"} onPress={() => void set(s, close)}>
                {named(s)}
              </Button>
            ))}
          </div>
          <TextField className="line" value={other} onChange={setOther}>
            <Label className="line-label">{t("sample.solventOther")}</Label>
            <Input className="field" />
          </TextField>
          <p className="small soft">{t("sample.solventHint")}</p>
        </form>
      )}
    </Disclose>
  );
}

/** `CDCl3` as CDCl₃; the 6 of `DMSO-d6` stays a letter's size, as it is written. */
const subscripts = (name: string) =>
  name.replace(/(?<=[A-Za-z])\d+/g, n => (name.includes("-d") ? n : subscript(Number(n))));

function AtomRow({ atom, partners }: { atom: Atom; partners: readonly Link[] }) {
  const t = useT();
  const lit = useLit().has(atom.id);
  const near = useHoverLit().has(atom.id);
  const open = [atom.hydrogens, atom.hybrid, atom.valence].some(c => c !== null && c.allowed.length > 1);
  const { sure, doubtful } = useSorted()(partners);
  const many = tooManyPartners(atom, sure);
  const counted = partnerWords(t, sure.length, doubtful.length, many);
  const kind = hydrogensName(atom.element, atom.hydrogens.allowed);
  const bonds = roman(atom);
  const charge =
    atom.charge === 0 ? "" : `${Math.abs(atom.charge) > 1 ? Math.abs(atom.charge) : ""}${atom.charge > 0 ? "+" : "−"}`;
  // S(VI) says all there is to say about its double bonds.
  const hybrid = unusualBonds(atom) === null ? atom.hybrid.allowed.join(" / ") : "";
  const bonded = useBonded(atom.id);
  return (
    <li
      className="atom-row"
      data-atom={atom.id}
      data-lit={lit || undefined}
      data-near={near || undefined}
      data-open={open || undefined}
      onPointerEnter={() => hover(atom.id)}
      onPointerLeave={() => hover(null)}
    >
      <button
        type="button"
        className="atom-main"
        aria-pressed={lit}
        onClick={e => pick(atom.id, e.metaKey || e.ctrlKey || e.shiftKey ? "toggle" : "only")}
        onKeyDown={e => {
          // Some systems do not turn Enter with Ctrl or Cmd into a click.
          if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
            e.preventDefault();
            pick(atom.id, "toggle");
          }
          if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            e.preventDefault();
            const row = e.currentTarget.closest("li");
            const next = e.key === "ArrowDown" ? row?.nextElementSibling : row?.previousElementSibling;
            next?.querySelector<HTMLElement>(".atom-main")?.focus();
          }
        }}
      >
        <span className="atom-shift">{atom.shift === null ? bonds || atom.element : ppm(atom.shift)}</span>
        <span className="atom-kind">
          {kind}
          {charge ? <sup>{charge}</sup> : null}
        </span>
        <span className="atom-hybrid soft">
          {atom.shift === null ? "" : bonds} {hybrid} {bonded}
        </span>
        <span className="atom-label soft">{atom.label}</span>
        <span className={`atom-partners ${many ? "attention" : "soft"}`} title={counted || undefined}>
          <span aria-hidden="true">
            <PartnerCount sure={sure.length} doubtful={doubtful.length} many={many} />
          </span>
          {/* What the figures mean, for those who hear the row. */}
          {counted ? <span className="visually-hidden">{counted}</span> : null}
          {open ? <span className="visually-hidden">, {t("atoms.isOpen")}</span> : null}
        </span>
      </button>
      <Disclose
        label={t("atoms.edit", { label: atom.label })}
        beside
        button={
          <Button look="quiet" small className="atom-edit" aria-label={t("atoms.edit", { label: atom.label })}>
            <Icon name="more" />
          </Button>
        }
      >
        {close => <EditAtom atom={atom} close={close} />}
      </Disclose>
    </li>
  );
}

function AddAtom() {
  const t = useT();
  const add = (element: string, hydrogens: number[], hybrid: Hybrid[]) =>
    attempt(run("atoms.add", { element, hydrogens, hybrid, proton_shifts: [] }));
  return (
    <Disclose
      label={t("atoms.add")}
      button={
        <Button look="quiet" small className="atom-add" aria-label={t("atoms.add")} hint={t("atoms.add")}>
          <Icon name="add" />
        </Button>
      }
    >
      {close => (
        <div className="form">
          <h3>{t("atoms.add")}</h3>
          <div className="choices">
            {["C", "N", "O", "S", "P", "F", "Cl", "Br", "I", "Si", "B"].map(element => (
              <Button
                key={element}
                onPress={async () => {
                  const open: [number[], Hybrid[]] =
                    element === "C"
                      ? [
                          [0, 1, 2, 3],
                          ["sp2", "sp3"],
                        ]
                      : element === "N"
                        ? [
                            [0, 1, 2],
                            ["sp2", "sp3"],
                          ]
                        : element === "O" || element === "S"
                          ? [
                              [0, 1],
                              ["sp2", "sp3"],
                            ]
                          : [[0], ["sp3"]];
                  if (await add(element, ...open)) close();
                }}
              >
                {element}
              </Button>
            ))}
          </div>
        </div>
      )}
    </Disclose>
  );
}

function BalanceLine({ atoms }: { atoms: readonly Atom[] }) {
  const t = useT();
  const sample = useSample();
  const counts = sample?.formula ? parseFormula(sample.formula) : null;
  if (!counts) return null;
  const { elements, hydrogens } = balance(counts, atoms);
  const dbe = doubleBondEquivalents(counts, sample?.charge ?? 0);
  const missing = elements.filter(([, n]) => n > 0).map(([e, n]) => `${n} ${e}`);
  const surplus = elements.filter(([, n]) => n < 0).map(([e, n]) => `${-n} ${e}`);
  if (hydrogens[0] > 0) missing.push(`${hydrogens[0]} H`);
  if (hydrogens[1] < 0) surplus.push(`${-hydrogens[1]} H`);
  const fine = missing.length === 0 && surplus.length === 0;
  const doubles = doubleBonds(counts, sample?.charge ?? 0, atoms);
  const { beyond } = doubles;
  const settled = doubles.least === doubles.most && beyond !== null;
  // Without all atoms there is nothing to compare yet.
  const trouble =
    atoms.length === 0 || elements.length > 0
      ? null
      : doubles.least > doubles.room
        ? t("atoms.tooManyDoubles", { n: doubles.least - (doubles.room - dbe), m: dbe })
        : settled && !Number.isInteger(doubles.least)
          ? t("atoms.oddDoubles")
          : null;
  return (
    <footer className="balance small" aria-live="polite">
      {atoms.length === 0 ? null : fine ? (
        <span>{t("atoms.balanceFine")}</span>
      ) : (
        <span className="attention">
          {[
            missing.length ? t("atoms.missing", { what: missing.join(", ") }) : "",
            surplus.length ? t("atoms.surplus", { what: surplus.join(", ") }) : "",
          ]
            .filter(Boolean)
            .join("; ")}
        </span>
      )}
      {trouble ? <span className="attention">{trouble}</span> : null}
      <span className="soft">
        {t("atoms.dbe", { n: dbe })}
        {settled && atoms.length > 0 && elements.length === 0 && !trouble
          ? t("atoms.dbeMade", { doubles: doubles.least - beyond.n, rings: doubles.room - doubles.least }) +
            (beyond.n > 0 ? t("atoms.dbeBeyond", { n: beyond.n, what: beyond.at.join(", ") }) : "")
          : ""}
      </span>
    </footer>
  );
}
