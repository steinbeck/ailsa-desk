/** Bonds that are given and rules about neighbours, read and written as sentences. */
import { useState } from "react";
import { run } from "../core/client";
import { pretty } from "../core/formula";
import { attempt } from "../core/notice";
import { useAll, useProject } from "../core/project";
import { hover, useSelection } from "../core/selection";
import type { AtomSet } from "../generated/AtomSet";
import type { Command } from "../generated/Command";
import type { Count } from "../generated/Count";
import { said, useT } from "../i18n";
import { Button } from "../parts";
import { AtomPick } from "../parts/AtomPick";
import { Choose } from "../parts/Choose";
import { useConditions } from "./data";
import { Basis, Carries, RemoveButton, Trial, Why } from "./parts";

const COUNTS: readonly Count[] = ["exactly", "at_least", "at_most"];

export function RulesPage() {
  return (
    <>
      <Bonds />
      <Rules />
    </>
  );
}

function Bonds() {
  const t = useT();
  const bonds = useAll("bond");
  const entities = useProject(s => s.entities);
  const label = (id: string) => {
    const atom = entities.get(id);
    return atom?.type === "atom" ? atom.label : id;
  };
  return (
    <section aria-labelledby="given-bonds">
      <h3 id="given-bonds">{t("bonds.title")}</h3>
      {bonds.length === 0 ? <p className="soft small">{t("bonds.none")}</p> : null}
      <ul className="condition-list">
        {bonds.map(bond => {
          const text = t("bonds.text", { a: label(bond.a), b: label(bond.b) });
          return (
            <li key={bond.id} onPointerEnter={() => hover(bond.id)} onPointerLeave={() => hover(null)}>
              <span className="condition-text">
                {text}
                <Basis basis={bond.basis} origin={bond.origin} />
              </span>
              <Carries id={bond.id} />
              <RemoveButton what={text} onPress={() => void attempt(run("bonds.remove", { bonds: [bond.id] }))} />
            </li>
          );
        })}
      </ul>
      <AddBond />
    </section>
  );
}

/** Atoms picked in the work are the likely ones. */
function pickedAtoms(): string[] {
  const { entities } = useProject.getState();
  return [...useSelection.getState().picked].filter(id => entities.get(id)?.type === "atom");
}

function AddBond() {
  const t = useT();
  const [ends, setEnds] = useState<(string | undefined)[]>(() => {
    const picked = pickedAtoms();
    return picked.length === 2 ? picked : [];
  });
  const [why, setWhy] = useState("");
  const [a, b] = ends;
  const args = a && b ? { a, b } : null;
  const command: Command | null = args ? { cmd: "bonds.add", args } : null;
  return (
    <form
      className="sentence"
      onSubmit={async e => {
        e.preventDefault();
        if (args && (await attempt(run("bonds.add", args, why || undefined)))) {
          setEnds([]);
          setWhy("");
        }
      }}
    >
      <div className="sentence-words">
        <span>{t("bonds.first")}</span>
        <AtomPick
          label={t("bonds.first")}
          empty={t("bonds.choose")}
          value={a ? [a] : []}
          only={o => o.id !== b}
          onChange={v => setEnds([v[0], b])}
        />
        <span>{t("bonds.second")}</span>
        <AtomPick
          label={t("bonds.second")}
          empty={t("bonds.choose")}
          value={b ? [b] : []}
          only={o => o.id !== a}
          onChange={v => setEnds([a, v[0]])}
        />
      </div>
      <Why value={why} onChange={setWhy} />
      <Button type="submit" isDisabled={!args}>
        {t("bonds.add")}
      </Button>
      <Trial command={command} />
    </form>
  );
}

function Rules() {
  const t = useT();
  const rules = useAll("rule");
  const names = useConditions(s => s.names);
  return (
    <section aria-labelledby="given-rules">
      <h3 id="given-rules">{t("rules.title")}</h3>
      {rules.length === 0 ? <p className="soft small">{t("rules.none")}</p> : null}
      <ul className="condition-list">
        {rules.map(rule => {
          const name = names.find(n => n.id === rule.id);
          const text = name ? pretty(said(name.text)) : rule.id;
          return (
            <li key={rule.id} onPointerEnter={() => hover(rule.atoms[0] ?? null)} onPointerLeave={() => hover(null)}>
              <span className="condition-text">
                {text}
                <Basis basis={rule.basis} origin={rule.origin} />
              </span>
              <Carries id={rule.id} />
              <RemoveButton what={text} onPress={() => void attempt(run("rules.remove", { rules: [rule.id] }))} />
            </li>
          );
        })}
      </ul>
      <AddRule />
    </section>
  );
}

type Of = "h0" | "h1" | "h2" | "h3" | "sp" | "sp2" | "sp3" | "among" | `e${string}`;

function setOf(of: Of, among: readonly string[]): AtomSet | null {
  if (of === "among") return among.length > 0 ? { among: "atoms", ids: [...among] } : null;
  if (of === "sp" || of === "sp2" || of === "sp3") return { among: "hybrid", value: of };
  if (of.startsWith("h")) return { among: "carbon_with_hydrogens", count: Number(of.slice(1)) };
  return { among: "element", symbol: of.slice(1) };
}

function AddRule() {
  const t = useT();
  const atoms = useAll("atom");
  const [who, setWho] = useState<string[]>(pickedAtoms);
  const [count, setCount] = useState<Count>("exactly");
  const [n, setN] = useState("1");
  const [of, setOf_] = useState<Of>("h1");
  const [among, setAmong] = useState<string[]>([]);
  const [why, setWhy] = useState("");
  const neighbours = setOf(of, among);
  const args = who.length > 0 && neighbours ? { atoms: who, count, n: Number(n), of: neighbours } : null;
  const elements = [...new Set(atoms.map(a => a.element))].sort();
  const kinds: { key: Of; text: string }[] = [
    ...(["h3", "h2", "h1"] as const).map(key => ({
      key,
      text: t("rules.neighbour", { what: { h3: "CH₃", h2: "CH₂", h1: "CH" }[key] }),
    })),
    { key: "h0", text: t("rules.quaternary") },
    ...elements.map(e => ({ key: `e${e}` as Of, text: t("rules.neighbour", { what: e }) })),
    ...(["sp3", "sp2", "sp"] as const).map(key => ({
      key,
      text: t("rules.neighbour", { what: { sp3: "sp³", sp2: "sp²", sp: "sp" }[key] }),
    })),
    { key: "among", text: t("rules.among") },
  ];
  return (
    <form
      className="sentence"
      onSubmit={async e => {
        e.preventDefault();
        if (args && (await attempt(run("rules.add", args, why || undefined)))) {
          setWho([]);
          setAmong([]);
          setWhy("");
        }
      }}
    >
      <div className="sentence-words">
        <AtomPick label={t("rules.atoms")} empty={t("rules.atomsChoose")} several value={who} onChange={setWho} />
        <span>{t(who.length > 1 ? "rules.each" : "rules.has")}</span>
        <Choose
          label={t("rules.count")}
          hideLabel
          value={count}
          options={COUNTS.map(key => ({ key, text: t(`rules.${key}`) }))}
          onChange={setCount}
        />
        <Choose
          label={t("rules.number")}
          hideLabel
          value={n}
          options={["0", "1", "2", "3", "4"].map(key => ({ key, text: key }))}
          onChange={setN}
        />
        <Choose label={t("rules.kind")} hideLabel value={of} options={kinds} onChange={setOf_} />
        {of === "among" ? (
          <AtomPick
            label={t("rules.amongAtoms")}
            empty={t("rules.atomsChoose")}
            several
            value={among}
            onChange={setAmong}
          />
        ) : null}
      </div>
      <Why value={why} onChange={setWhy} />
      <Button type="submit" isDisabled={!args}>
        {t("rules.add")}
      </Button>
      <Trial command={args ? { cmd: "rules.add", args } : null} />
    </form>
  );
}
