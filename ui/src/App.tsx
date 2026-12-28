import { useEffect } from "react";
import { I18nProvider, Tab, TabList, TabPanel, Tabs } from "react-aria-components";
import { GuideOrAi } from "./ai/AiBar";
import { InstructionsWindow } from "./ai/Instructions";
import { AiStartWindow } from "./ai/StartWindow";
import { AboutWindow } from "./around/About";
import { ActionSearch } from "./around/ActionSearch";
import { DiagnosticsWindow } from "./around/Diagnostics";
import { type Side, toggleSide, useColumns } from "./around/layout";
import { SettingsWindow } from "./around/Settings";
import { Splitter } from "./around/Splitter";
import { UpdateNews, UpdateWindow } from "./around/Update";
import { ConditionsWindow } from "./conditions/ConditionsWindow";
import { useFollowConditions } from "./conditions/data";
import { act, keyHint } from "./core/actionList";
import { onDrop, saveAs } from "./core/actions";
import { isLive, useRun } from "./core/ai";
import { useFollowCandidates } from "./core/candidates";
import { useFollowChecks } from "./core/checks";
import { useFollowFile } from "./core/fromFile";
import { moment } from "./core/measure";
import { useMenuAndKeys } from "./core/menu";
import { dismiss, useNotice } from "./core/notice";
import { usePreferences } from "./core/preferences";
import { useProject } from "./core/project";
import { pickNothing } from "./core/selection";
import { goTo, openDialog, useStage, type View } from "./core/stage";
import { shell } from "./core/transport";
import { articleFor } from "./help/articles";
import { Help } from "./help/Help";
import { openHelp } from "./help/state";
import { language, said, tr, useLanguage, useT } from "./i18n";
import { useFollowIdea } from "./insight/idea";
import { LookupWindow } from "./lookup/Lookup";
import { VisitorQuestion } from "./outside/Question";
import { AtomsPanel } from "./panels/Atoms";
import { ConcludeWindow } from "./panels/Conclude";
import { Guide } from "./panels/Guide";
import { Hints } from "./panels/Hints";
import { Playback } from "./panels/Playback";
import { RecordPanel } from "./panels/Record";
import { RemainsPanel } from "./panels/Remains";
import { Start } from "./panels/Start";
import { Button } from "./parts";
import { Icon } from "./parts/icons";
import { Safe } from "./parts/Safe";
import { Compare } from "./stage/Compare";
import { Doubts } from "./stage/Doubts";
import { LinksTable } from "./stage/LinksTable";
import { Report } from "./stage/Report";
import { JournalWindow } from "./stage/report/JournalSheet";
import { Spectra } from "./stage/Spectra";
import { useTouring } from "./tour/state";
import { Tour } from "./tour/Tour";
import { FormulaDialog } from "./workbench/FormulaDialog";

export function App() {
  const t = useT();
  const chosen = useLanguage(s => s.language);
  const status = useProject(s => s.status);
  useMenuAndKeys();
  useEffect(() => {
    if (status === "none" || status === "open") moment("usable");
  }, [status]);
  const usable = status === "none" || status === "open";
  useEffect(() => {
    if (!usable) return;
    const later = requestIdleCallback(() => {
      new Worker(new URL("./spectrum/warm.ts", import.meta.url), { type: "module" });
    });
    return () => cancelIdleCallback(later);
  }, [usable]);
  if (status === "connecting") return <div className="frame" aria-busy="true" />;
  if (status === "lost") {
    return (
      <main className="start">
        <div className="start-text">
          <h1>{t("lost.title")}</h1>
          <p>{t("lost.text")}</p>
          {shell.restart ? (
            <div className="start-actions">
              <Button look="primary" onPress={() => shell.restart?.()}>
                {t("lost.restart")}
              </Button>
            </div>
          ) : null}
        </div>
      </main>
    );
  }
  return (
    <I18nProvider locale={chosen === "de" ? "de-DE" : "en-GB"}>
      {status === "none" ? <Start /> : <Workplace />}
      <Help />
      <LookupWindow />
      <ActionSearch />
      <FormulaDialog />
      <SettingsWindow />
      <AboutWindow />
      <DiagnosticsWindow />
      <UpdateWindow />
      <ConcludeWindow />
      <JournalWindow />
      <ConditionsWindow />
      <AiStartWindow />
      <InstructionsWindow />
    </I18nProvider>
  );
}

function Workplace() {
  const t = useT();
  const view = useStage(s => s.view);
  const damage = useProject(s => s.damage);
  const past = useProject(s => s.past);
  const spectra = usePreferences(s => s.spectra_appearance);
  const { open, width } = useColumns();
  const columns = `${open.left ? width.left : 0}px minmax(0, 1fr) ${open.right ? width.right : 0}px`;
  useFollowCandidates();
  useFollowChecks();
  useFollowConditions();
  useFollowIdea();
  useFollowFile();
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: Escape is a shortcut for the whole window
    <div
      className="frame"
      data-past={past === null ? undefined : true}
      style={{ gridTemplateColumns: columns }}
      onKeyDown={e => {
        if (e.key === "Escape") pickNothing();
      }}
      onDragOver={e => e.preventDefault()}
      onDrop={onDrop}
    >
      <div className="head" data-help="question">
        <TopBar />
        <VisitorQuestion />
        {past === null ? <Tour /> : <Playback />}
      </div>
      <aside className="side" id="side-left" data-help="atoms" hidden={!open.left} aria-label={t("atoms.title")}>
        <Safe>
          <AtomsPanel />
          <Hints />
        </Safe>
        <Splitter side="left" />
      </aside>
      <main className="stage" data-help={view}>
        <Tabs className="views" selectedKey={view} onSelectionChange={key => goTo(key as View)}>
          <TabList aria-label={t("stage.views")} className="view-list">
            <Tab id="spectra">{t("stage.spectra")}</Tab>
            <Tab id="links">{t("stage.links")}</Tab>
            <Tab id="doubts">{t("stage.doubts")}</Tab>
            <Tab id="compare">{t("stage.compare")}</Tab>
            <Tab id="report">{t("stage.report")}</Tab>
          </TabList>
          <TabPanel id="spectra" className="view" data-appearance={spectra === "same" ? undefined : spectra}>
            <Safe>
              <Spectra />
            </Safe>
          </TabPanel>
          <TabPanel id="links" className="view">
            <Safe>
              <LinksTable />
            </Safe>
          </TabPanel>
          <TabPanel id="doubts" className="view">
            <Safe>{past === null ? <Doubts /> : <NotThen />}</Safe>
          </TabPanel>
          <TabPanel id="compare" className="view">
            <Safe>{past === null ? <Compare /> : <NotThen />}</Safe>
          </TabPanel>
          <TabPanel id="report" className="view">
            <Safe>{past === null ? <Report /> : <NotThen />}</Safe>
          </TabPanel>
        </Tabs>
      </main>
      <aside className="side" id="side-right" data-help="remains" hidden={!open.right} aria-label={t("remains.title")}>
        <Splitter side="right" />
        <Safe>
          <RemainsPanel />
        </Safe>
        <Safe>
          <RecordPanel />
        </Safe>
      </aside>
      {damage ? (
        <div className="notice alarm" role="alert">
          <p>{said(damage)}</p>
          <Button onPress={() => void saveAs()}>{t("save.as")}</Button>
        </div>
      ) : null}
    </div>
  );
}

/** Instead of what only the present result can tell. */
function NotThen() {
  return <p className="empty soft">{useT()("past.notHere")}</p>;
}

/** Name of the project and whether it is saved; the only thing to do by hand is to give it a name. */
function SaveState() {
  const t = useT();
  const saved = useProject(s => s.saved);
  const empty = useProject(s => s.steps.length === 0);
  if (!saved || (empty && !saved.name)) return null;
  if (!saved.name) {
    return (
      <Button look="quiet" small hint={t("save.unnamed")} onPress={() => void saveAs()}>
        {t("save.as")}
      </Button>
    );
  }
  const state = saved.problem ? "save.failed" : saved.up_to_date ? "save.done" : "save.pending";
  return (
    <span className="save-state" data-problem={saved.problem ? true : undefined}>
      <span className="save-name">{saved.name.replace(/\.ailsadesk$/i, "")}</span>
      <span className="save-word" role={saved.problem ? "alert" : undefined}>
        {saved.problem ? said(saved.problem) : t(state)}
      </span>
    </span>
  );
}

function TopBar() {
  const t = useT();
  const { text: notice, news } = useNotice();
  const canUndo = useProject(s => s.undo);
  const canRedo = useProject(s => s.redo);
  const touring = useTouring() !== null;
  return (
    <div className="bar">
      <Button
        look="quiet"
        small
        aria-label={t("undo")}
        isDisabled={!canUndo}
        hint={canUndo ? t("undoWhat", { what: said(canUndo) }) : undefined}
        onPress={() => act("undo")}
      >
        <Icon name="undo" />
      </Button>
      <Button
        look="quiet"
        small
        aria-label={t("redo")}
        isDisabled={!canRedo}
        hint={canRedo ? t("redoWhat", { what: said(canRedo) }) : undefined}
        onPress={() => act("redo")}
      >
        <Icon name="redo" />
      </Button>
      {/* The tour leads by itself; two voices at once would only confuse. */}
      <GuideOrAi guide={touring ? <span className="guide" /> : <Guide />} />
      <AiButton />
      <SaveState />
      <span className="bar-end">
        <UpdateNews />
        <SideButton side="left" />
        <SideButton side="right" />
        <Button
          look="quiet"
          small
          aria-label={t("help.title")}
          hint={helpHint()}
          onPress={() => openHelp(helpForView())}
        >
          <Icon name="help" />
        </Button>
      </span>
      {notice ? (
        <p className="notice-line" data-news={news || undefined} role={news ? "status" : "alert"}>
          {notice}
          <Button look="quiet" small aria-label={t("close")} onPress={dismiss}>
            <Icon name="close" />
          </Button>
        </p>
      ) : null}
    </div>
  );
}

/** Offers a run while none is going on. */
function AiButton() {
  const t = useT();
  const run = useRun();
  const ready = useProject(s => s.entities.size > 0 && s.past === null);
  if (!ready || (run && isLive(run))) return null;
  return (
    <Button look="quiet" small hint={t("ai.open")} onPress={() => openDialog("ai")}>
      {t("ai.short")}
    </Button>
  );
}

/** The button is not at any place itself, so it explains what is in the middle. */
const helpForView = () => articleFor(language(), useStage.getState().view)?.name;

function helpHint(): string {
  const key = keyHint("help");
  return key ? `${tr("help.here")} (${key})` : tr("help.here");
}

function SideButton({ side }: { side: Side }) {
  const t = useT();
  const { open } = useColumns();
  const name = t(side === "left" ? "columns.left" : "columns.right");
  const key = keyHint(`column.${side}`);
  return (
    <Button
      look="quiet"
      small
      aria-label={name}
      aria-expanded={open[side]}
      aria-controls={`side-${side}`}
      hint={key ? `${name} (${key})` : name}
      onPress={() => toggleSide(side)}
    >
      <Icon name={side === "left" ? "columnLeft" : "columnRight"} />
    </Button>
  );
}
