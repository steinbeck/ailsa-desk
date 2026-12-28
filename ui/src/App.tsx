import { useEffect, useState } from "react";
import { Tab, TabList, TabPanel, Tabs } from "react-aria-components";
import { onDrop, saveAs } from "./core/actions";
import { useFollowCandidates } from "./core/candidates";
import { useFollowChecks } from "./core/checks";
import { request } from "./core/client";
import { attempt, dismiss, useNotice } from "./core/notice";
import { useProject } from "./core/project";
import { pickNothing } from "./core/selection";
import { shell } from "./core/transport";
import { said, useLanguage, useT } from "./i18n";
import { AtomsPanel } from "./panels/Atoms";
import { Guide } from "./panels/Guide";
import { RecordPanel } from "./panels/Record";
import { RemainsPanel } from "./panels/Remains";
import { Start } from "./panels/Start";
import { Button } from "./parts";
import { Icon } from "./parts/icons";
import { Compare } from "./stage/Compare";
import { Doubts } from "./stage/Doubts";
import { LinksTable } from "./stage/LinksTable";
import { Spectra } from "./stage/Spectra";

const undo = () => void attempt(request("undo"));
const redo = () => void attempt(request("redo"));

function useMenu(): void {
  const { undo: canUndo, redo: canRedo, status } = useProject();
  const language = useLanguage(s => s.language);
  useEffect(() => {
    shell.setMenu({
      undo: canUndo ? said(canUndo) : null,
      redo: canRedo ? said(canRedo) : null,
      project: status === "open",
      language,
    });
  }, [canUndo, canRedo, status, language]);
}

shell.onMenu(action => {
  if (action === "undo") undo();
  if (action === "redo") redo();
  if (action === "saveAs") void saveAs();
});

export function App() {
  const t = useT();
  const status = useProject(s => s.status);
  useMenu();
  if (status === "connecting") return <div className="frame" aria-busy="true" />;
  if (status === "lost") {
    return (
      <main className="start">
        <h1>{t("lost.title")}</h1>
        <p>{t("lost.text")}</p>
      </main>
    );
  }
  return status === "none" ? <Start /> : <Workplace />;
}

function Workplace() {
  const t = useT();
  const [view, setView] = useState("spectra");
  const damage = useProject(s => s.damage);
  useFollowCandidates();
  useFollowChecks();
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: Escape is a shortcut for the whole window
    <div
      className="frame"
      onKeyDown={e => {
        if (e.key === "Escape") pickNothing();
      }}
      onDragOver={e => e.preventDefault()}
      onDrop={onDrop}
    >
      <TopBar goTo={setView} />
      <aside className="side">
        <AtomsPanel />
      </aside>
      <main className="stage">
        <Tabs className="views" selectedKey={view} onSelectionChange={key => setView(String(key))}>
          <TabList aria-label={t("stage.views")} className="view-list">
            <Tab id="spectra">{t("stage.spectra")}</Tab>
            <Tab id="links">{t("stage.links")}</Tab>
            <Tab id="doubts">{t("stage.doubts")}</Tab>
            <Tab id="compare">{t("stage.compare")}</Tab>
            <Tab id="report">{t("stage.report")}</Tab>
          </TabList>
          <TabPanel id="spectra" className="view">
            <Spectra />
          </TabPanel>
          <TabPanel id="links" className="view">
            <LinksTable />
          </TabPanel>
          <TabPanel id="doubts" className="view">
            <Doubts />
          </TabPanel>
          <TabPanel id="compare" className="view">
            <Compare />
          </TabPanel>
        </Tabs>
      </main>
      <aside className="side">
        <RemainsPanel goTo={setView} />
        <RecordPanel />
      </aside>
      {damage ? (
        <p className="notice alarm" role="alert">
          {t("damaged.text")}
        </p>
      ) : null}
    </div>
  );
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

function TopBar({ goTo }: { goTo: (view: string) => void }) {
  const t = useT();
  const notice = useNotice(s => s.text);
  const canUndo = useProject(s => s.undo);
  const canRedo = useProject(s => s.redo);
  return (
    <div className="bar">
      <Button
        look="quiet"
        small
        aria-label={t("undo")}
        isDisabled={!canUndo}
        hint={canUndo ? t("undoWhat", { what: said(canUndo) }) : undefined}
        onPress={undo}
      >
        <Icon name="undo" />
      </Button>
      <Button
        look="quiet"
        small
        aria-label={t("redo")}
        isDisabled={!canRedo}
        hint={canRedo ? t("redoWhat", { what: said(canRedo) }) : undefined}
        onPress={redo}
      >
        <Icon name="redo" />
      </Button>
      <Guide goTo={goTo} />
      <SaveState />
      {notice ? (
        <p className="notice-line" role="alert">
          {notice}
          <Button look="quiet" small aria-label={t("close")} onPress={dismiss}>
            <Icon name="close" />
          </Button>
        </p>
      ) : null}
    </div>
  );
}
