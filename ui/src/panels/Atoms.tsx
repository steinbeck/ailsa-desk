/** The spine of the case: every atom, named by its shift, with what is known and what is open. */
import { useMemo, useState } from "react";
import { Input, Label, TextField, ToggleButton, ToggleButtonGroup } from "react-aria-components";
import { run } from "../core/client";
import { balance, doubleBondEquivalents, hydrogensName, parseFormula, prettyFormula, subscript } from "../core/formula";
import { attempt, complain } from "../core/notice";
import { inOrder, useAll, useIsPast, useSample } from "../core/project";
import { hover, pick, useHoverLit, useLit } from "../core/selection";
import type { Atom } from "../generated/Atom";
import type { Hybrid } from "../generated/Hybrid";
import type { Link } from "../generated/Link";
import { ppm, said, tr, useT } from "../i18n";
import { Button, Disclose, Section } from "../parts";
import { Icon } from "../parts/icons";
import { BondBar, useBonded } from "./Bonds";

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

/** A methyl group has at most four atoms two or three bonds away: its own and three behind it. */
export function tooManyPartners(atom: Atom, partners: readonly Link[]): boolean {
  return atom.hydrogens.allowed.length === 1 && atom.hydrogens.allowed[0] === 3 && partners.length > 4;
}

export function AtomsPanel() {
  const t = useT();
  const atoms = useAll("atom");
  const links = useAll("link");
  const ordered = useMemo(() => inOrder(atoms), [atoms]);
  const past = useIsPast();
  return (
    <Section title={t("atoms.title")} end={past ? null : <AddAtom />} grow={3}>
      <SampleLine />
      {ordered.length === 0 ? (
        <p className="empty soft">{t("atoms.none")}</p>
      ) : (
        <ul className="scroll atoms" aria-label={t("atoms.title")}>
          {ordered.map(atom => (
            <AtomRow key={atom.id} atom={atom} partners={partnersOf(atom.id, links)} />
          ))}
        </ul>
      )}
      <BondBar />
      <BalanceLine atoms={ordered} />
    </Section>
  );
}

function SampleLine() {
  const t = useT();
  const past = useIsPast();
  const sample = useSample();
  const [text, setText] = useState<string | null>(null);
  const formula = sample?.formula ?? "";
  const commit = () => {
    if (text !== null && text.replace(/\s/g, "") !== formula) void attempt(run("sample.set", { formula: text }));
    setText(null);
  };
  return (
    <div className="sample">
      <TextField
        isReadOnly={past}
        value={text ?? prettyFormula(formula)}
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
      {past ? null : <Solvent />}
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
  const open = atom.hydrogens.allowed.length > 1 || atom.hybrid.allowed.length > 1;
  const many = tooManyPartners(atom, partners);
  const kind = hydrogensName(atom.element, atom.hydrogens.allowed);
  const hybrid = atom.hybrid.allowed.join(" / ");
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
        <span className="atom-shift">{atom.shift === null ? atom.element : ppm(atom.shift)}</span>
        <span className="atom-kind">{kind}</span>
        <span className="atom-hybrid soft">
          {hybrid} {bonded}
        </span>
        <span className="atom-label soft">{atom.label}</span>
        <span
          className={`atom-partners ${many ? "attention" : "soft"}`}
          title={
            partners.length === 0
              ? undefined
              : `${t("atoms.partnersText", { n: partners.length })}${many ? `, ${t("atoms.tooMany")}` : ""}`
          }
        >
          {partners.length > 0 ? partners.length : ""}
          {many ? "!" : ""}
          {/* What the figures mean, for those who hear the row. */}
          {partners.length > 0 ? <span className="visually-hidden"> {t("atoms.partners")}</span> : null}
          {many ? <span className="visually-hidden">, {t("atoms.tooMany")}</span> : null}
          {open ? <span className="visually-hidden">, {t("atoms.isOpen")}</span> : null}
        </span>
      </button>
      <Disclose
        label={t("atoms.edit", { label: atom.label })}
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

const HYBRIDS: Hybrid[] = ["sp3", "sp2", "sp"];

function Several<T extends string>({
  label,
  options,
  value,
  onChange,
}: {
  label: string;
  options: readonly { key: T; text: string }[];
  value: readonly T[];
  onChange: (value: T[]) => void;
}) {
  return (
    <div className="line">
      <span className="line-label">{label}</span>
      <ToggleButtonGroup
        aria-label={label}
        className="segments"
        selectionMode="multiple"
        disallowEmptySelection
        selectedKeys={value}
        onSelectionChange={keys => onChange([...keys] as T[])}
      >
        {options.map(o => (
          <ToggleButton key={o.key} id={o.key} className="segment">
            {o.text}
          </ToggleButton>
        ))}
      </ToggleButtonGroup>
    </div>
  );
}

function EditAtom({ atom, close }: { atom: Atom; close: () => void }) {
  const t = useT();
  const [name, setName] = useState(atom.label);
  const [shift, setShift] = useState(atom.shift === null ? "" : ppm(atom.shift));
  const [hydrogens, setHydrogens] = useState(atom.hydrogens.allowed.map(String));
  const [hybrid, setHybrid] = useState<Hybrid[]>(atom.hybrid.allowed);
  const [why, setWhy] = useState("");
  const most =
    atom.element === "C" ? 4 : atom.element === "N" ? 3 : atom.element === "O" || atom.element === "S" ? 2 : 1;
  const save = async () => {
    const value = shift.trim() === "" ? null : Number(shift.replace(",", "."));
    // JSON would turn it into "leave as it is".
    if (value !== null && !Number.isFinite(value)) return complain(tr("atoms.notANumber", { text: shift }));
    const emptied = value === null && atom.shift !== null;
    if (emptied && !(await attempt(run("atoms.clear_shift", { atoms: [atom.id] }, why || undefined)))) return;
    const same = (a: readonly unknown[], b: readonly unknown[]) => [...a].sort().join() === [...b].sort().join();
    const more = !same(hydrogens.map(Number), atom.hydrogens.allowed) || !same(hybrid, atom.hybrid.allowed);
    if (!emptied || more) {
      const change = { atom: atom.id, shift: value, hydrogens: hydrogens.map(Number), hybrid };
      if (!(await attempt(run("atoms.set", change, why || undefined)))) return;
    }
    const label = name.trim();
    if (label && label !== atom.label && !(await attempt(run("atoms.name", { atom: atom.id, label })))) return;
    close();
  };
  return (
    <form
      className="form"
      onSubmit={e => {
        e.preventDefault();
        void save();
      }}
    >
      <h3>{atom.label}</h3>
      <TextField className="line" value={name} onChange={setName}>
        <Label className="line-label">{t("atoms.name")}</Label>
        <Input className="field short" maxLength={12} />
      </TextField>
      <TextField className="line" value={shift} onChange={setShift}>
        <Label className="line-label">{t("atoms.shift")}</Label>
        <Input className="field short" inputMode="decimal" />
      </TextField>
      <Several
        label={t("atoms.hydrogens")}
        options={Array.from({ length: most + 1 }, (_, h) => ({
          key: String(h),
          text: hydrogensName(atom.element, [h]),
        }))}
        value={hydrogens}
        onChange={setHydrogens}
      />
      <Several
        label={t("atoms.hybrid")}
        options={HYBRIDS.map(h => ({ key: h, text: h }))}
        value={hybrid}
        onChange={setHybrid}
      />
      <p className="small soft hint-text">{t("atoms.severalHint")}</p>
      {said(atom.hydrogens.basis) ? <p className="small">{said(atom.hydrogens.basis)}</p> : null}
      <TextField className="line" value={why} onChange={setWhy}>
        <Label className="line-label">{t("atoms.why")}</Label>
        <Input className="field" />
      </TextField>
      <div className="form-end">
        <Button
          look="quiet"
          onPress={async () => {
            if (await attempt(run("atoms.remove", { atoms: [atom.id] }))) close();
          }}
        >
          {t("atoms.remove")}
        </Button>
        <Button look="primary" type="submit">
          {t("apply")}
        </Button>
      </div>
    </form>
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
        <Button look="quiet" small aria-label={t("atoms.add")} hint={t("atoms.add")}>
          <Icon name="add" />
        </Button>
      }
    >
      {close => (
        <div className="form">
          <h3>{t("atoms.add")}</h3>
          <div className="choices">
            {["C", "N", "O", "S", "F", "Cl", "Br"].map(element => (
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
      <span className="soft">{t("atoms.dbe", { n: dbe })}</span>
    </footer>
  );
}
