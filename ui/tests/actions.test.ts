import { expect, test, vi } from "vitest";

// Loaded before there is anything like a page: it would otherwise look for the events of a real one.
await import("react-aria-components");
const element = { lang: "", dataset: {}, style: {} };
vi.stubGlobal("document", { documentElement: element, addEventListener() {}, querySelector: () => null });
vi.stubGlobal("window", { addEventListener() {}, removeEventListener() {}, setTimeout, clearTimeout });
vi.stubGlobal("location", { search: "", href: "http://localhost/" });
vi.mock("../src/core/transport", () => ({
  shell: { platform: "darwin", send() {}, onFrame() {}, onClosed() {}, onMenu() {}, onOpen() {}, setMenu() {} },
}));

const { allActions, keysOf } = await import("../src/core/actionList");
await import("../src/core/appActions");
await import("../src/core/caseActions");
await import("../src/core/output");
await import("../src/lookup/open");
await import("../src/spectrum/picture");
await import("../src/spectrum/spectrumActions");
const { meant, rank } = await import("../src/around/findText");
const { useCandidates } = await import("../src/core/candidates");
const { useProject } = await import("../src/core/project");
const { useLanguage } = await import("../src/i18n");

// A case with something of everything, so that the actions that come and go with it are there.
useProject.setState({
  status: "open",
  steps: [
    {
      step: 4,
      text: { en: "Proposed 16 atoms", de: "16 Atome vorgeschlagen" },
      kind: { kind: "do" },
      actor: { who: "human" },
    },
  ],
} as unknown as Parameters<typeof useProject.setState>[0]);
useCandidates.setState({
  list: { items: [{ rank: 1, key: "A", smiles: "C" }] },
} as unknown as Parameters<typeof useCandidates.setState>[0]);

/**
 * Where the search leads for each thing the interface can ask the core to do: an action by the beginning of its id, or the
 * reason why there is none. Whoever adds a button with a new command has to decide here.
 */
const none = (why: string) => ({ why });
type Place = string | { why: string };

const COMMANDS: Record<string, Place> = {
  "atoms.add": "atom.add",
  "atoms.clear_shift": "atom.edit",
  "atoms.name": "atom.edit",
  "atoms.propose": "atoms.propose",
  "atoms.remove": "atom.edit",
  "atoms.set": "atom.edit",
  "atoms.set_equivalents": "atom.edit",
  "bonds.add": "bond.join",
  "bonds.remove": "conditions.rules",
  "candidates.judge": "candidate.favoured",
  "conclusion.declare": "conclude",
  "conclusion.withdraw": "conclude.withdraw",
  "consent.give": none("agreeing to an AI needs the text beside the button to be read first"),
  "consent.withdraw": "ai.start",
  "data.import": "spectra.open",
  "fragments.remove": "conditions.fragments",
  "fragments.set": "conditions.fragments",
  "links.add": "view.links",
  "links.propose": "links.propose",
  "links.set": "link.used",
  "peaks.add": "spectrum.tool.peak",
  "peaks.move": none("a signal is dragged, or pushed with the arrow keys; there is no button"),
  "peaks.pick": "spectrum.pick",
  "peaks.remove": "signals.remove",
  "peaks.set_role": "signals.role.impurity",
  "project.set": none("the tour names its own project"),
  "ranges.add": "spectrum.tool.integral",
  "ranges.analyse": "spectrum.tool.multiplet",
  "ranges.calibrate": "spectrum.panel.integrals",
  "ranges.detect": "spectrum.integrate",
  "ranges.remove": "signals.remove",
  "ranges.set": "spectrum.panel.integrals",
  "rounds.restore": none("going back to a search needs the comparison beside its button, which says what would change"),
  "rules.add": "conditions.rules",
  "rules.remove": "conditions.rules",
  "sample.decline_formulas": none("asked below the field for the formula, only while a file states one"),
  "sample.formula_from_file": none("asked below the field for the formula, only while a file states one"),
  "sample.set": "formula.enter",
  "search.cancel": "conditions.search",
  "search.set": "conditions.search",
  "search.set_manual_lsd": "conditions.input",
  "search.start": "search.start",
  "signals.assign": "spectrum.tool.assign",
  "spectrum.auto_phase": "spectrum.auto_phase",
  "spectrum.process": "spectrum.panel.process",
  "spectrum.reference": "spectrum.tool.reference",
  "spectrum.set_kind": "spectrum.panel.about",
  "spectrum.show_version": "spectrum.panel.process",
};

const running = none("stands in the bar of a running AI, which is in sight as long as it runs");
const REQUESTS: Record<string, Place> = {
  "ai.check": "ai.start",
  "ai.decide": running,
  "ai.go_on": running,
  "ai.hand_back": running,
  "ai.key.remove": "settings",
  "ai.key.set": "settings",
  "ai.limits": running,
  "ai.outside": "settings",
  "ai.pause": running,
  "ai.resume": running,
  "ai.review": "conclude",
  "ai.say": running,
  "ai.service.remove": "settings",
  "ai.service.set": "settings",
  "ai.start": "ai.start",
  "ai.stop": running,
  "ai.take_over": running,
  "ai.try": "settings",
  "ai.visitor.decline": none("answers a program that is asking at this moment"),
  "example.open": "example.open",
  export: "report.pdf",
  "fragments.read": "conditions.fragments",
  "job.cancel": none("stands beside the progress it ends"),
  "live.once": "search.now",
  "lookup.search": "lookup.open",
  "lsd.save": "conditions.input",
  picture: "spectrum.picture",
  "project.close": "project.close",
  "project.new": "project.new",
  "project.open": "project.open",
  "project.resume": none("the start screen lists the projects that were not saved"),
  "project.save": "project.save",
  "project.save_clean": "project.save_clean",
  redo: "redo",
  "settings.set": "settings",
  "stability.start": "view.doubts",
  undo: "undo",
  withdraw: "record.withdraw",
};
/** They only ask; what is done with the answer has its own line above, or none is needed. */
const QUESTIONS =
  /^(about\.licences|ai\.(instructions|needs|services|transcript|visitors)|blame|candidates|checks|compare|conclusion\.(changed|draft)|conditions(\.\w+)?|diagnostics\.\w+|engine\.\w+|engines|formula\.\w+|fragments\.(arrange|blocks?)|hello|hints|idea|import\.report|isomers|journal(\.\w+|_text)?|lookup\.(drawings|read|suggest)|lsd\.check|peaks\.preview|projects|record\.structure|reference\.signals|report(\.html)?|rounds|run|search\.settings|settings\.get|shared|snapshot|spectra\.words|spectrum\.\w+|stability|what_if)$/;

const DIALOGS: Record<string, Place> = {
  about: "about",
  ai: "ai.start",
  conclude: "conclude",
  conditions: "conditions.rules",
  diagnostics: "diagnostics",
  instructions: "ai.instructions",
  journal: "report.journal",
  lookup: "lookup.open",
  search: "actions.search",
  settings: "settings",
};

const files = import.meta.glob<string>(["../src/**/*.{ts,tsx}", "!../src/generated/**"], {
  query: "?raw",
  import: "default",
  eager: true,
});
const source = Object.values(files).join("\n");
const used = (pattern: RegExp) => [...new Set([...source.matchAll(pattern)].map(m => m[1] as string))].sort();
const ids = allActions().map(a => a.id);

test.each([
  ["command", used(/\brun\(\s*"([a-z_.]+)"/g), COMMANDS],
  ["request", used(/\brequest(?:<[^;(]*?>)?\(\s*"([a-z_.]+)"/g).filter(m => !QUESTIONS.test(m)), REQUESTS],
  ["window", used(/\bopenDialog\(\s*"([a-z]+)"/g), DIALOGS],
] as [string, string[], Record<string, Place>][])(
  "every %s behind a button is found in the search, or a reason is given",
  (_, found: string[], places: Record<string, Place>) => {
    expect(found.length).toBeGreaterThan(5);
    expect(
      found.filter(f => !(f in places)),
      "without a place in the search and without a reason",
    ).toEqual([]);
    expect(
      Object.keys(places).filter(p => !found.includes(p)),
      "no longer used",
    ).toEqual([]);
    const missing = Object.values(places).filter(
      p => typeof p === "string" && !ids.some(id => id === p || id.startsWith(`${p}.`)),
    );
    expect(missing, "actions that do not exist").toEqual([]);
  },
);

// What people type, in both languages, whatever the language of the window.
const ASKED: [string, string, string][] = [
  ["impurity", "Verunreinigung", "signals.role.impurity"],
  ["mark solvent", "Signale Lösungsmittel", "signals.role.solvent"],
  ["delete peak", "Signal löschen", "signals.remove"],
  ["correlations cosy", "Korrelationen vorschlagen COSY", "links.propose.cosy"],
  ["propose hmbc", "Korrelationen HMBC", "links.propose.hmbc"],
  ["four bonds", "vier Bindungen", "link.reach"],
  ["add atom", "Atom hinzufügen", "atom.add"],
  ["favour candidate", "Kandidat bevorzugen", "candidate.favoured.1"],
  ["reject candidate", "Kandidat verwerfen", "candidate.rejected.1"],
  ["take back step", "Schritt zurücknehmen", "record.withdraw.4"],
  ["solvent", "Lösungsmittel angeben", "solvent.enter"],
  ["hybridisation", "Hybridisierung", "atom.edit"],
  ["withdraw agreement", "Zustimmung zurücknehmen", "ai.start"],
  ["withdraw conclusion", "Schluss zurückziehen", "conclude.withdraw"],
];
test.each(ASKED)("%s / %s", (en, de, id) => {
  for (const language of ["en", "de"] as const) {
    useLanguage.setState({ language });
    for (const words of [en, de]) {
      const found = rank(words, meant(words, allActions()), a => [a.name(), ...(a.also ?? [])]).map(a => a.id);
      expect(found.slice(0, 5), `"${words}" with the window in ${language}`).toContain(id);
    }
  }
});

test("a step is offered to be taken back only if that is asked for", () => {
  const found = (words: string) => meant(words, allActions()).map(a => a.id);
  for (const words of ["atoms", "16 Atome", "propose", "", "at"])
    expect(found(words), words).not.toContain("record.withdraw.4");
  for (const words of ["take back atoms", "undo", "16 Atome zurücknehmen", "Schritt"])
    expect(found(words), words).toContain("record.withdraw.4");
});

test("without candidates and steps these are in grey, not gone", () => {
  const [{ list }, { steps }] = [useCandidates.getState(), useProject.getState()];
  useCandidates.setState({ list: null });
  useProject.setState({ steps: [] });
  for (const id of ["candidate.favoured", "candidate.rejected", "record.withdraw"])
    expect(
      allActions()
        .find(a => a.id === id)
        ?.can?.(),
      id,
    ).toBe(false);
  useCandidates.setState({ list });
  useProject.setState({ steps });
});

test("no two actions share an id, and a key is not given twice in one place", () => {
  expect(ids.length).toBe(new Set(ids).size);
  const keys = allActions().flatMap(a =>
    keysOf(a)
      .split(" ")
      .filter(Boolean)
      .map(k => `${a.scope ?? "window"} ${k}`),
  );
  expect(keys.filter((k, i) => keys.indexOf(k) !== i)).toEqual([]);
});
