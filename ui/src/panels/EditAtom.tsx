/** The form of an atom. It changes what was changed in it and nothing else: a new name is no decision about hydrogens. */
import { useState } from "react";
import { Input, Label, TextField, ToggleButton, ToggleButtonGroup } from "react-aria-components";
import { bondNumbers, otherBonds, usualBonds } from "../core/bonds";
import { bondsInWords, leftOut } from "../core/bondWords";
import { run } from "../core/client";
import { hydrogensName, parseFormula } from "../core/formula";
import { attempt, complain } from "../core/notice";
import { useAll, useSample } from "../core/project";
import type { Atom } from "../generated/Atom";
import type { Hybrid } from "../generated/Hybrid";
import type { Text } from "../generated/Text";
import { ppm, said, useT } from "../i18n";
import { Button } from "../parts";
import { NumberLine } from "../parts/fields";

const HYBRIDS: Hybrid[] = ["sp3", "sp2", "sp"];

function Choice<T extends string>({
  label,
  options,
  value,
  only = false,
  onChange,
}: {
  label: string;
  options: readonly { key: T; text: string; spoken?: string }[];
  value: readonly T[];
  /** One answer; otherwise several leave the question open. */
  only?: boolean;
  onChange: (value: T[]) => void;
}) {
  return (
    <div className="line">
      <span className="line-label">{label}</span>
      <ToggleButtonGroup
        aria-label={label}
        className="segments"
        selectionMode={only ? "single" : "multiple"}
        disallowEmptySelection
        selectedKeys={value}
        onSelectionChange={keys => onChange([...keys] as T[])}
      >
        {options.map(o => (
          <ToggleButton key={o.key} id={o.key} className="segment" {...(o.spoken ? { "aria-label": o.spoken } : {})}>
            {o.text}
          </ToggleButton>
        ))}
      </ToggleButtonGroup>
    </div>
  );
}

/** Why an entry is as it is; empty reasons take no room. */
function Reason({ basis }: { basis: Text }) {
  return said(basis) ? <p className="small soft reason">{said(basis)}</p> : null;
}

const same = (a: readonly unknown[], b: readonly unknown[]) => [...a].sort().join() === [...b].sort().join();

const CHARGES = ["-1", "0", "1", "2"] as const;

export function EditAtom({ atom, close }: { atom: Atom; close: () => void }) {
  const t = useT();
  const sample = useSample();
  const together = useAll("atom").filter(a => atom.equivalent !== null && a.equivalent === atom.equivalent).length || 1;
  const [name, setName] = useState(atom.label);
  const [shift, setShift] = useState(atom.shift === null ? "" : ppm(atom.shift));
  const [count, setCount] = useState(together);
  const [hydrogens, setHydrogens] = useState(atom.hydrogens.allowed.map(String));
  const [hybrid, setHybrid] = useState<Hybrid[]>(atom.hybrid.allowed);
  const usual = usualBonds(atom.element);
  const before = atom.valence?.allowed ?? (usual === null ? [] : [usual]);
  const [bonds, setBonds] = useState(before.map(String));
  const [known, setKnown] = useState(false);
  const [charge, setCharge] = useState(String(atom.charge));
  const [why, setWhy] = useState("");
  const formula = parseFormula(sample?.formula ?? "");
  const most =
    atom.element === "C" || atom.element === "Si"
      ? 4
      : atom.element === "N" || atom.element === "P" || atom.element === "B"
        ? 3
        : atom.element === "O" || atom.element === "S"
          ? 2
          : 1;
  const numbers = charge === "0" ? bondNumbers(atom.element) : [];
  const assumed = atom.valence === null && same(bonds, before.map(String)) && !known;
  const choice = formula === null || otherBonds(atom.element, formula).length > 0;
  // With four bonds or more at sulfur the double bonds are those of the group.
  const settled = numbers.length > 0 && !bonds.includes(String(usual));

  const save = async () => {
    const value = shift.trim() === "" ? null : Number(shift.replace(",", "."));
    if (value !== null && !Number.isFinite(value)) return complain(t("atoms.notANumber", { text: shift }));
    const change = {
      ...(value !== null && ppm(value) !== (atom.shift === null ? "" : ppm(atom.shift)) ? { shift: value } : {}),
      ...(same(hydrogens.map(Number), atom.hydrogens.allowed) ? {} : { hydrogens: hydrogens.map(Number) }),
      ...(settled || same(hybrid, atom.hybrid.allowed) ? {} : { hybrid }),
      ...(numbers.length > 0 && (known || !same(bonds, before.map(String))) ? { valence: bonds.map(Number) } : {}),
      ...(Number(charge) === atom.charge ? {} : { charge: Number(charge) }),
    };
    const emptied = value === null && atom.shift !== null;
    if (emptied && !(await attempt(run("atoms.clear_shift", { atoms: [atom.id] }, why || undefined)))) return;
    if (Object.keys(change).length > 0) {
      if (!(await attempt(run("atoms.set", { atom: atom.id, ...change }, why || undefined)))) return;
    }
    if (count !== together) {
      if (!(await attempt(run("atoms.set_equivalents", { atom: atom.id, count }, why || undefined)))) return;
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
      <NumberLine
        label={t("atoms.equivalents")}
        {...(count > 1 ? { hint: t("atoms.equivalentsMany", { n: count }) } : {})}
        value={count}
        min={1}
        max={12}
        onChange={setCount}
      />
      <Choice
        label={t("atoms.hydrogens")}
        options={Array.from({ length: most + 1 }, (_, h) => ({
          key: String(h),
          text: hydrogensName(atom.element, [h]),
        }))}
        value={hydrogens}
        onChange={setHydrogens}
      />
      <Reason basis={atom.hydrogens.basis} />
      {numbers.length > 0 ? (
        <>
          <Choice
            label={t("atoms.bonds")}
            options={numbers.map(n => ({
              key: String(n),
              text: String(n),
              spoken: `${n}: ${bondsInWords(atom.element, n)}`,
            }))}
            value={bonds}
            onChange={setBonds}
          />
          <ul className="small soft reason bond-words">
            {numbers.map(n => (
              <li key={n} data-chosen={bonds.includes(String(n)) || undefined}>
                {n}: {bondsInWords(atom.element, n)}
              </li>
            ))}
          </ul>
          {assumed && choice ? (
            <p className="small reason assumed-bonds">
              <span className="attention">{t("atoms.bondsAssumed", { what: leftOut(atom.element) })}</span>{" "}
              <Button look="quiet" small onPress={() => setKnown(true)}>
                {t("atoms.bondsKnown")}
              </Button>
            </p>
          ) : atom.valence ? (
            <Reason basis={atom.valence.basis} />
          ) : null}
        </>
      ) : null}
      {settled ? (
        <p className="line small">
          <span className="line-label">{t("atoms.hybrid")}</span>
          <span className="soft">{t("atoms.hybridOfGroup")}</span>
        </p>
      ) : (
        <>
          <Choice
            label={t("atoms.hybrid")}
            options={HYBRIDS.map(h => ({ key: h, text: h }))}
            value={hybrid}
            onChange={setHybrid}
          />
          <Reason basis={atom.hybrid.basis} />
        </>
      )}
      {atom.element !== "C" || atom.charge !== 0 || (sample?.charge ?? 0) !== 0 ? (
        <Choice
          label={t("atoms.charge")}
          only
          options={CHARGES.map(c => ({
            key: c,
            text: c === "0" ? "0" : c.startsWith("-") ? `−${c.slice(1)}` : `+${c}`,
          }))}
          value={[charge as (typeof CHARGES)[number]]}
          onChange={([c]) => setCharge(c ?? "0")}
        />
      ) : null}
      <p className="small soft hint-text">{t("atoms.severalHint")}</p>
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
