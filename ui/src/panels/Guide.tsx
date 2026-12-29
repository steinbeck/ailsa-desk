/**
 * The next question: one line that says what would bring the case forward now, with the step at hand. It can be put
 * aside and never blocks anything. Everything it offers is also available elsewhere.
 */
import { type ReactNode, useMemo } from "react";
import { create } from "zustand";
import { toggleSide } from "../around/layout";
import { oneDialog, openFiles, openName, openSpectra } from "../core/actions";
import { unsaidBonds, usualBonds } from "../core/bonds";
import { leftOut, openBonds, others, settleBonds } from "../core/bondWords";
import { run } from "../core/client";
import { balance, mayCarry, ON_HETERO, parseFormula, prettyIon } from "../core/formula";
import { declineOffers, takeOffer, useFormulaOffers, whereFrom } from "../core/formulaOffers";
import { attempt } from "../core/notice";
import { inOrder, useAll, useProject, useSample } from "../core/project";
import { pickMany } from "../core/selection";
import { goTo, type View } from "../core/stage";
import type { Atom } from "../generated/Atom";
import type { Bond } from "../generated/Bond";
import type { FormulaOffer } from "../generated/FormulaOffer";
import type { Link } from "../generated/Link";
import type { Live } from "../generated/Live";
import type { Peak } from "../generated/Peak";
import type { Sample } from "../generated/Sample";
import type { Spectrum } from "../generated/Spectrum";
import { ppm, tr, useT } from "../i18n";
import { Button } from "../parts";
import { Icon } from "../parts/icons";
import { look, lookAtAll, openPanel, show } from "../spectrum/views";
import { useConclusion } from "./Conclude";

export interface Question {
  key: string;
  text: string;
  why?: string;
  actions: { label: string; primary?: boolean; act: () => unknown }[];
}

interface Case {
  sample: Sample | null;
  spectra: readonly Spectrum[];
  peaks: readonly Peak[];
  atoms: readonly Atom[];
  links: readonly Link[];
  bonds: readonly Bond[];
  live: Live | null;
  /** Formulas that files state and nobody has answered yet. */
  offers: readonly FormulaOffer[];
  /** The question whose signals were looked at. */
  looked: string | null;
  /** Somebody has written down what they claim. */
  concluded: boolean;
  goTo: (view: View) => void;
}

function kinds(c: Case, kind: Spectrum["kind"]): Spectrum | undefined {
  return c.spectra.find(s => s.kind === kind);
}

/** Carbons whose shift speaks for C=O and that nothing connects to an oxygen yet: LSD does not know shifts. */
function carbonyls(c: Case): { atom: Atom; oxygen: Atom }[] {
  const bonded = new Set(c.bonds.flatMap(b => [b.a, b.b]));
  const oxygens = c.atoms.filter(
    a => a.element === "O" && a.hybrid.allowed.includes("sp2") && a.hydrogens.allowed.includes(0) && !bonded.has(a.id),
  );
  const list = inOrder(c.atoms).filter(
    a =>
      a.element === "C" &&
      a.shift !== null &&
      a.shift > 186 &&
      a.hydrogens.allowed.every(h => h < 2) &&
      !bonded.has(a.id),
  );
  return list.flatMap((atom, i) => (oxygens[i] ? [{ atom, oxygen: oxygens[i] }] : []));
}

function toAtoms(): void {
  toggleSide("left", true);
  window.setTimeout(() => document.querySelector<HTMLElement>(".atom-main")?.focus(), 60);
}

const enterFormula = () => document.querySelector<HTMLInputElement>(".formula")?.focus();

/** A file states the formula: whether it is right, only a person knows. */
function* offered({ sample, offers }: Case): Generator<Question> {
  const [first] = offers;
  if (!first) return;
  const entered = sample?.formula ? prettyIon(sample.formula, sample.charge) : null;
  const take = (label: string, o: FormulaOffer) => ({ label, act: () => takeOffer(o) });
  const formula = prettyIon(first.formula, first.charge);
  // Another file or another formula is another question, also after this one was put aside.
  const key = `offer ${offers.map(o => o.formula).join(" ")} ${entered}`;
  if (offers.length > 1 || entered) {
    yield {
      key,
      text: entered && offers.length === 1 ? tr("guide.offerOther", { formula }) : tr("guide.offers"),
      ...(entered ? {} : { why: tr("guide.offersWhy") }),
      actions: [
        // More than a line can hold stand below the field for the formula.
        ...(offers.length > 3 ? [] : offers).map(o =>
          take(tr("offer.takeThis", { formula: prettyIon(o.formula, o.charge) }), o),
        ),
        {
          label: entered ? tr("offer.keep", { formula: entered }) : tr("offer.none"),
          act: declineOffers,
        },
      ],
    };
    return;
  }
  const drawn = first.files.every(f => f.structure);
  yield {
    key,
    text: tr("guide.offer", { formula }),
    why: tr(drawn ? "guide.offerDrawn" : "guide.offerWhy", { file: whereFrom(first) }),
    actions: [
      { ...take(tr("offer.take"), first), primary: true },
      { label: tr("guide.another"), act: enterFormula },
    ],
  };
}

function* questions(c: Case): Generator<Question> {
  // Whoever enters atoms by hand is asked about them all the same.
  if (c.spectra.length === 0 && c.atoms.length === 0) {
    yield {
      key: "spectra",
      text: tr("guide.spectra"),
      actions: [
        { label: openName(), primary: true, act: openSpectra },
        ...(oneDialog ? [] : [{ label: tr("start.openFiles"), act: openFiles }]),
      ],
    };
    return;
  }
  yield* offered(c);
  const formula = c.sample?.formula ? parseFormula(c.sample.formula) : null;
  if (!formula) {
    yield {
      key: "formula",
      text: tr("guide.formula"),
      why: tr("guide.formulaWhy"),
      actions: [
        {
          label: tr("guide.enter"),
          primary: true,
          act: enterFormula,
        },
      ],
    };
    return;
  }
  const carbon = kinds(c, "carbon") ?? kinds(c, "apt");
  if (carbon && c.atoms.length === 0) {
    const mine = c.peaks.filter(p => p.spectrum === carbon.id);
    const signals = mine.filter(p => p.role === "signal");
    const wanted = formula.get("C") ?? 0;
    if (mine.length === 0) {
      yield {
        key: "pick",
        text: tr("guide.pick", { spectrum: carbon.label }),
        actions: [
          {
            label: tr("guide.pickDo"),
            primary: true,
            act: () => {
              show(carbon.id, false);
              c.goTo("spectra");
              return attempt(run("peaks.pick", { spectrum: carbon.id, min_snr: 8 }));
            },
          },
        ],
      };
      return;
    }
    if (signals.length > wanted) {
      // The weakest are only where to look first: carbons without hydrogen are weak as well, and a C=O taken for an
      // impurity excludes the right structure for good. So looking comes before deciding.
      const surplus = signals.length - wanted;
      const weakest = [...signals]
        .sort((a, b) => Math.abs(a.height) - Math.abs(b.height))
        .slice(0, Math.min(3, surplus));
      const list = weakest.map(p => ppm(p.at[0] ?? 0)).join(", ");
      const key = `surplus ${signals.length}`;
      const looked = c.looked === key;
      yield {
        key,
        text: tr("guide.surplus", { n: signals.length, m: wanted, spectrum: carbon.label }),
        why: tr(surplus > 1 ? "guide.surplusMany" : "guide.surplusWhy", { list }),
        actions: [
          {
            label: tr("guide.look"),
            primary: !looked && surplus === 1,
            act: () => {
              useGuide.setState({ looked: key });
              c.goTo("spectra");
              show(carbon.id, false);
              pickMany(weakest.map(p => p.id));
              const at = weakest.map(p => p.at[0] ?? 0);
              look(carbon.id, { x: [Math.max(...at) + 4, Math.min(...at) - 4], y: null });
            },
          },
          // Several too many are mostly the solvent; that is sorted out in the list, line by line and not with one press.
          surplus > 1
            ? {
                label: tr("guide.surplusList"),
                primary: true,
                act: () => {
                  c.goTo("spectra");
                  show(carbon.id, false);
                  lookAtAll(carbon.id);
                  openPanel("signals");
                },
              }
            : {
                label: tr("guide.surplusDo", { list }),
                primary: looked,
                act: () => attempt(run("peaks.set_role", { peaks: weakest.map(p => p.id), role: "impurity" })),
              },
        ],
      };
      return;
    }
    yield {
      key: "atoms",
      text: tr("guide.atoms", { n: signals.length, m: wanted }),
      why: tr("guide.atomsWhy"),
      actions: [{ label: tr("guide.atomsDo"), primary: true, act: () => attempt(run("atoms.propose", {})) }],
    };
    return;
  }
  // As long as atoms and formula disagree, nothing can be searched, and whatever is added only hides the reason.
  const off = c.atoms.length > 0 ? balance(formula, c.atoms) : null;
  if (off && (off.elements.some(([, n]) => n !== 0) || off.hydrogens[0] > 0 || off.hydrogens[1] < 0)) {
    const [least, most] = off.hydrogens;
    const wrong = [
      ...off.elements.map(([e, n]) => ({ n, what: `${Math.abs(n)} ${e}` })),
      { n: least > 0 ? least : Math.min(most, 0), what: `${least > 0 ? least : -most} H` },
    ].filter(x => x.n !== 0);
    const list = (sign: number) =>
      wrong
        .filter(x => Math.sign(x.n) === sign)
        .map(x => x.what)
        .join(", ");
    const closed = off.elements.length === 0 && least > 0 ? mayCarry(c.atoms, least) : [];
    const opens = closed.length > 0;
    yield {
      key: `balance ${wrong.map(x => x.n).join()}`,
      text: [
        list(1) ? tr("guide.missing", { what: list(1) }) : "",
        list(-1) ? tr("guide.tooMany", { what: list(-1) }) : "",
      ]
        .filter(Boolean)
        .join(" "),
      why: tr(opens ? "guide.heteroWhy" : "guide.balanceWhy"),
      actions: [
        ...(opens
          ? [
              {
                label: tr("guide.heteroDo", { list: closed.map(a => a.label).join(", ") }),
                primary: true,
                act: () =>
                  attempt(
                    (async () => {
                      for (const a of closed)
                        await run("atoms.set", { atom: a.id, hydrogens: [...(ON_HETERO[a.element] ?? [])] });
                    })(),
                  ),
              },
            ]
          : []),
        {
          label: tr("guide.toAtoms"),
          primary: !opens,
          act: toAtoms,
        },
      ],
    };
  }
  // An ion without a charged atom is no molecule with this formula.
  const open = (c.sample?.charge ?? 0) - c.atoms.reduce((n, a) => n + a.charge, 0);
  if (open !== 0 && c.atoms.length > 0) {
    const usual = open > 0 ? ["N", "P", "S", "O"] : ["O", "S", "N"];
    const element = usual.find(e => c.atoms.some(a => a.element === e));
    const by = Math.sign(open);
    yield {
      key: `charge ${open}`,
      text: tr("guide.charge", { charge: `${open > 0 ? "+" : "−"}${Math.abs(open)}` }),
      why: tr("guide.chargeWhy"),
      actions: [
        ...c.atoms
          .filter(a => a.element === element && a.charge === 0)
          .slice(0, 3)
          .map(a => ({
            label: a.label,
            act: () => attempt(run("atoms.set", { atom: a.id, charge: by })),
          })),
        { label: tr("guide.toAtoms"), act: toAtoms },
      ],
    };
    return;
  }
  // Sulfur with two bonds excludes every sulfone for good. Nobody would notice, so it is asked before anything is searched.
  for (const { element, atoms } of c.atoms.length > 0 ? unsaidBonds(c.atoms, formula) : []) {
    yield {
      key: `bonds ${element} ${atoms.length}`,
      text: tr("guide.bonds", {
        list: atoms.map(a => a.label).join(", "),
        n: usualBonds(element) ?? 0,
        what: leftOut(element),
      }),
      why: tr("guide.bondsWhy"),
      actions: [
        {
          label: tr("guide.bondsDo", { what: others(element) }),
          primary: true,
          act: () => attempt(openBonds(atoms, formula, tr("guide.bondsReason"))),
        },
        { label: tr("guide.bondsKnown"), act: () => attempt(settleBonds(atoms)) },
      ],
    };
  }
  // Before anything else is entered: more entries never make something fit.
  const nothing = `nothing ${c.live?.problem}`;
  if (c.live?.state.is === "done" && c.live.state.outcome === "no_solution") {
    // Once there, the answer stands on the stage; the line speaks again when the entries are others.
    if (c.looked === nothing) return;
    yield {
      key: nothing,
      text: tr("guide.nothing"),
      why: tr("guide.nothingWhy"),
      actions: [
        {
          label: tr("guide.toWhy"),
          primary: true,
          act: () => {
            useGuide.setState({ looked: nothing });
            c.goTo("doubts");
          },
        },
      ],
    };
    return;
  }
  for (const kind of ["cosy", "hmbc"] as const) {
    const spectrum = kinds(c, kind);
    if (!spectrum || !c.atoms.some(a => a.proton_shifts.length > 0)) continue;
    const here = new Set(c.peaks.filter(p => p.spectrum === spectrum.id).map(p => p.id));
    if (c.links.some(l => (l.peak && here.has(l.peak)) || l.kind === kind)) continue;
    yield {
      key: `links ${kind}`,
      text: tr(kind === "cosy" ? "guide.cosy" : "guide.hmbc"),
      why: tr(kind === "cosy" ? "guide.cosyWhy" : "guide.hmbcWhy"),
      actions: [
        {
          label: tr("guide.linksDo", { spectrum: spectrum.label }),
          primary: true,
          act: async () => {
            await attempt(run("links.propose", { spectrum: spectrum.id, tolerance_indirect: 0, tolerance_proton: 0 }));
            show(spectrum.id, false);
          },
        },
      ],
    };
    return;
  }
  for (const { atom, oxygen } of carbonyls(c)) {
    yield {
      key: `carbonyl ${atom.id}`,
      text: tr("guide.carbonyl", { shift: ppm(atom.shift ?? 0) }),
      why: tr("guide.carbonylWhy"),
      actions: [
        {
          label: tr("guide.carbonylDo", { label: oxygen.label }),
          primary: true,
          act: async () => {
            const why = tr("guide.carbonylReason", { shift: ppm(atom.shift ?? 0) });
            if (oxygen.hybrid.allowed.length > 1) {
              await attempt(run("atoms.set", { atom: oxygen.id, hybrid: ["sp2"] }, why));
            }
            await attempt(run("bonds.add", { a: atom.id, b: oxygen.id }, why));
          },
        },
      ],
    };
  }
  // All is asked. What is left is to look at the result with a cool head; "Conclude…" stands beside it already.
  const state = c.live?.state;
  if (c.concluded || c.looked === "left") return;
  if (state?.is !== "done" || state.outcome !== "solutions" || state.structures === 0) return;
  const n = state.structures;
  const way = (label: string, view: View, primary: boolean) => ({
    label,
    primary,
    act: () => {
      useGuide.setState({ looked: "left" });
      c.goTo(view);
    },
  });
  yield {
    key: "left",
    text: tr("guide.left", { n }),
    why: tr(n === 1 ? "guide.leftOne" : "guide.leftSome"),
    actions: [
      ...(n > 1 ? [way(tr("guide.toCompare"), "compare", true)] : []),
      way(tr("guide.toDoubts"), "doubts", n === 1),
    ],
  };
}

/** Questions put aside or looked into, until the window is closed. */
const useGuide = create<{ aside: readonly string[]; looked: string | null }>(() => ({ aside: [], looked: null }));

/** The question that would bring the case forward now. */
export function useQuestion(): Question | null {
  // Its words follow the language.
  useT();
  const sample = useSample();
  const spectra = useAll("spectrum");
  const peaks = useAll("peak");
  const atoms = useAll("atom");
  const links = useAll("link");
  const bonds = useAll("bond");
  const live = useProject(s => s.live);
  const concluded = useConclusion() !== undefined;
  const { offers } = useFormulaOffers();
  const { aside, looked } = useGuide();
  return useMemo(() => {
    for (const q of questions({ sample, spectra, peaks, atoms, links, bonds, live, offers, looked, concluded, goTo }))
      if (!aside.includes(q.key)) return q;
    return null;
  }, [sample, spectra, peaks, atoms, links, bonds, live, offers, aside, looked, concluded]);
}

export function QuestionActions({ question }: { question: Question }) {
  return question.actions.map(a => (
    <Button key={a.label} small look={a.primary ? "primary" : "plain"} onPress={() => void a.act()}>
      {a.label}
    </Button>
  ));
}

export function Guide(): ReactNode {
  const t = useT();
  const question = useQuestion();
  if (!question) return <span className="guide" />;
  return (
    <section className="guide" aria-label={t("guide.title")} aria-live="polite">
      <p>
        <strong>{question.text}</strong> {question.why ? <span className="soft">{question.why}</span> : null}
      </p>
      <span className="guide-actions">
        <QuestionActions question={question} />
        <Button
          look="quiet"
          small
          aria-label={t("guide.aside")}
          hint={t("guide.aside")}
          onPress={() => useGuide.setState(s => ({ aside: [...s.aside, question.key] }))}
        >
          <Icon name="close" />
        </Button>
      </span>
    </section>
  );
}
