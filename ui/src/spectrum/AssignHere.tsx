/**
 * Which atom does this signal belong to? The atoms whose shifts lie nearest are offered; a click on any atom elsewhere in
 * the window answers as well.
 */
import { useMemo, useRef } from "react";
import { Dialog, Popover } from "react-aria-components";
import { run } from "../core/client";
import { hydrogensName } from "../core/formula";
import { attempt } from "../core/notice";
import { useAll, useProject } from "../core/project";
import { hover, pick, useSelection } from "../core/selection";
import type { Atom } from "../generated/Atom";
import type { Link } from "../generated/Link";
import type { Spectrum } from "../generated/Spectrum";
import { ppm, tr, useT } from "../i18n";
import { Button } from "../parts";
import { Icon } from "../parts/icons";
import { axisName } from "./AxisLine";
import { type Ask, askNothing, takeWaiting, useAsk } from "./ask";

/** Shifts of an atom that count on an axis: its own, or those of its protons. */
function shiftsOn(atom: Atom, nucleus: string | null): number[] {
  if (nucleus === "1H") return atom.hydrogens.allowed.some(h => h > 0) ? atom.proton_shifts : [];
  return atom.shift !== null && nucleus?.endsWith(atom.element) && /^\d+$/.test(nucleus.slice(0, -atom.element.length))
    ? [atom.shift]
    : [];
}

/** Atoms that can have a signal on this axis: those with a shift by their distance, then those without one. */
export function candidatesAt(
  atoms: readonly Atom[],
  nucleus: string | null,
  at: number,
): { atom: Atom; by: number | null }[] {
  const possible = atoms.filter(a =>
    nucleus === "1H" ? a.hydrogens.allowed.some(h => h > 0) : nucleus?.replace(/^\d+/, "") === a.element,
  );
  return possible
    .map(atom => {
      const distances = shiftsOn(atom, nucleus).map(s => Math.abs(s - at));
      return { atom, by: distances.length ? Math.min(...distances) : null };
    })
    .sort((a, b) => (a.by ?? 1e6) - (b.by ?? 1e6));
}

export function AssignHere({ spectrum }: { spectrum: Spectrum }) {
  const t = useT();
  const ask = useAsk(s => (s.ask?.kind === "assign" && s.ask.spectrum === spectrum.id ? s.ask : null));
  const anchor = useRef<HTMLSpanElement>(null);
  const atoms = useAll("atom");
  if (!ask) return null;
  return (
    <>
      <span ref={anchor} className="ask-anchor" style={{ left: ask.x, top: ask.y }} />
      <Popover
        className="popover"
        triggerRef={anchor}
        isOpen
        isNonModal
        onOpenChange={open => !open && askNothing()}
        offset={8}
      >
        <Dialog className="dialog assign" aria-label={t("assign.title")}>
          <h3>{t("assign.question", { at: ask.at.map(v => ppm(v)).join(" / ") })}</h3>
          {atoms.length === 0 ? (
            <p className="soft">{t("assign.noAtoms")}</p>
          ) : ask.at.length === 1 ? (
            <OneSignal ask={ask} nucleus={spectrum.axes[0]?.nucleus ?? null} />
          ) : (
            <CrossSignal ask={ask} spectrum={spectrum} />
          )}
        </Dialog>
      </Popover>
    </>
  );
}

// With one signal in question, choosing an atom in the list of atoms or anywhere else is the answer.
useSelection.subscribe(({ picked }) => {
  const [only] = picked;
  if (picked.size !== 1 || !only || useProject.getState().entities.get(only)?.type !== "atom") return;
  const signal = takeWaiting();
  if (signal) void assign(signal, [only], true);
});

/** The one atom that is chosen: in the assign tool the next signal clicked belongs to it. */
export function chosenAtom(): string | null {
  const [only] = useSelection.getState().picked;
  const { picked } = useSelection.getState();
  return picked.size === 1 && only && useProject.getState().entities.get(only)?.type === "atom" ? only : null;
}

export async function assign(signal: string, atoms: string[], done: boolean): Promise<void> {
  if (!(await attempt(run("signals.assign", { signal, atoms }))) || !done) return;
  askNothing();
  // The signal stays chosen, not the atom: otherwise the next signal would go to the same one.
  pick(signal);
}

function OneSignal({ ask, nucleus }: { ask: Ask; nucleus: string | null }) {
  const t = useT();
  const atoms = useAll("atom");
  const signal = useProject(s => (ask.signal ? s.entities.get(ask.signal) : undefined));
  const list = useMemo(() => candidatesAt(atoms, nucleus, ask.at[0] ?? 0), [atoms, nucleus, ask.at]);
  if (!signal) return null;
  const now = signal.type === "range" ? signal.atoms : atoms.filter(a => a.peak === signal.id).map(a => a.id);
  // An integral may hold the protons of several atoms. A line mostly belongs to one, so a click moves it; that it belongs to
  // one more is said with a button of its own.
  const several = signal.type === "range";
  const together = atoms.filter(a => now.includes(a.id));
  // A carbon without hydrogen and a CH can share a line by chance only.
  const meet = (a: readonly unknown[], b: readonly unknown[]) => a.some(x => b.includes(x));
  const alike = together.every(
    a =>
      a.equivalent === null &&
      meet(a.hydrogens.allowed, together[0]?.hydrogens.allowed ?? []) &&
      meet(a.hybrid.allowed, together[0]?.hybrid.allowed ?? []),
  );
  // The nearest, and those that have no signal yet: they are what a line without an atom is most likely to be.
  const near = list.filter(x => x.by !== null).slice(0, 6);
  const offered = [...near, ...list.filter(x => x.by === null).slice(0, 8 - near.length + 2)];
  return (
    <>
      {several ? <p className="small soft">{t("assign.several")}</p> : null}
      {together.length > 1 && alike && !several ? (
        <p className="small assign-text">
          <span className="soft">{t("assign.sameLine", { list: together.map(a => a.label).join(", ") })}</span>{" "}
          <Button
            look="quiet"
            small
            onPress={() => {
              const args = { atom: together[0]?.id ?? "", count: together.length };
              void attempt(run("atoms.set_equivalents", args));
            }}
          >
            {t("assign.equivalent")}
          </Button>
        </p>
      ) : null}
      <ul className="assign-list">
        {offered.map(({ atom, by }) => (
          <AtomChoice
            key={atom.id}
            atom={atom}
            by={by}
            isChosen={now.includes(atom.id)}
            onChoose={() => {
              const next = now.includes(atom.id)
                ? now.filter(a => a !== atom.id)
                : several
                  ? [...now, atom.id]
                  : [atom.id];
              void assign(signal.id, next, !several);
            }}
            {...(!several && now.length > 0 && !now.includes(atom.id)
              ? { onAlso: () => void assign(signal.id, [...now, atom.id], false) }
              : {})}
          />
        ))}
      </ul>
    </>
  );
}

function AtomChoice({
  atom,
  by,
  isChosen,
  onChoose,
  onAlso,
}: {
  atom: Atom;
  by: number | null;
  isChosen: boolean;
  onChoose: () => void;
  /** Takes this atom in addition to the present ones. */
  onAlso?: () => void;
}) {
  const t = useT();
  return (
    <li onPointerEnter={() => hover(atom.id)} onPointerLeave={() => hover(null)}>
      <Button look="quiet" className="assign-atom" aria-pressed={isChosen} onPress={onChoose}>
        <span className="assign-check">{isChosen ? <Icon name="check" /> : null}</span>
        <span>{atom.shift === null ? atom.element : ppm(atom.shift)}</span>
        <span className="soft">{hydrogensName(atom.element, atom.hydrogens.allowed)}</span>
        <span className="soft small">{atom.label}</span>
        <span className="small assign-distance">{by === null ? "" : tr("assign.away", { by: ppm(by) })}</span>
      </Button>
      {onAlso ? (
        <Button
          look="quiet"
          small
          className="assign-also"
          aria-label={t("assign.alsoLong", { label: atom.label })}
          hint={t("assign.alsoLong", { label: atom.label })}
          onPress={onAlso}
        >
          {t("assign.also")}
        </Button>
      ) : null}
    </li>
  );
}

/** A cross-peak stands for a correlation; each of its sides may be another atom. */
function CrossSignal({ ask, spectrum }: { ask: Ask; spectrum: Spectrum }) {
  const t = useT();
  const atoms = useAll("atom");
  const link = useAll("link").find(l => l.peak === ask.signal);
  if (!link) return <p className="soft assign-text">{t("assign.noLink")}</p>;
  const side = (key: "a" | "b", d: number) => (
    <section key={key}>
      <h4 className="small">
        {axisName(spectrum.axes[d]?.nucleus ?? null, spectrum.axes[d]?.unit ?? "ppm")} {ppm(ask.at[d] ?? 0)}
      </h4>
      <ul className="assign-list">
        {candidatesAt(atoms, spectrum.axes[d]?.nucleus ?? null, ask.at[d] ?? 0)
          .slice(0, 5)
          .map(({ atom, by }) => (
            <AtomChoice
              key={atom.id}
              atom={atom}
              by={by}
              isChosen={link[key].includes(atom.id)}
              onChoose={() => {
                const now = link[key];
                const next = now.includes(atom.id) ? now.filter(a => a !== atom.id) : [...now, atom.id];
                if (next.length > 0) void attempt(run("links.set", changed(link, key, next)));
              }}
            />
          ))}
      </ul>
    </section>
  );
  return (
    <>
      <p className="small soft">{t("assign.cross")}</p>
      <div className="assign-sides">
        {side("a", 0)}
        {side("b", 1)}
      </div>
    </>
  );
}

const changed = (link: Link, key: "a" | "b", next: string[]) =>
  key === "a" ? { links: [link.id], a: next } : { links: [link.id], b: next };
