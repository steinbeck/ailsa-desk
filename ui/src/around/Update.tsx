/** New versions of the app: the question whether to look for them, the offer, the way to install. */
import { useEffect } from "react";
import { ProgressBar } from "react-aria-components";
import { setPreferences, usePreferences } from "../core/preferences";
import { shell } from "../core/transport";
import { answered, hasNews, isToldOfFailure, lookForUpdate, openUpdate, useUpdate } from "../core/updates";
import { language, said, useT } from "../i18n";
import { Button } from "../parts";
import { OnOff } from "../parts/fields";
import { Window } from "../parts/Window";
import { useKnown } from "./RecentList";

/** Asked once, on the start screen. Until it is answered nothing goes over the network. */
export function UpdateQuestion() {
  const t = useT();
  const open = usePreferences(s => s.updates.check) === null;
  // One thing at a time: work that was interrupted comes first.
  const interrupted = useKnown(s => s.unsaved.some(p => p.interrupted));
  if (!open || interrupted || !shell.updates) return null;
  const answer = (check: boolean) => {
    answered(check);
    void setPreferences({ updates: { check } });
  };
  return (
    <section className="update-question" aria-label={t("update.question")}>
      <p>
        <strong>{t("update.question")}</strong> <span className="soft">{t("update.questionText")}</span>
      </p>
      <span className="start-actions">
        <Button small onPress={() => answer(true)}>
          {t("update.yes")}
        </Button>
        <Button small onPress={() => answer(false)}>
          {t("update.no")}
        </Button>
      </span>
    </section>
  );
}

/** One word in the bar, as long as there is something to decide. */
export function UpdateNews() {
  const t = useT();
  const state = useUpdate(s => s.state);
  const failed = useUpdate(isToldOfFailure);
  if (failed) {
    return (
      <Button look="quiet" small className="update-news attention" onPress={openUpdate}>
        {t("update.failedShort")}
      </Button>
    );
  }
  if (!hasNews(state) || !("version" in state)) return null;
  const text =
    state.kind === "loading"
      ? t("update.loadingShort", { part: Math.round(state.part * 100) })
      : t(state.kind === "ready" ? "update.readyShort" : "update.offeredShort", { version: state.version });
  return (
    <Button look="quiet" small className="update-news" onPress={openUpdate}>
      {text}
    </Button>
  );
}

export function UpdateWindow() {
  const t = useT();
  return (
    <Window name="update" title={t("update.title")} size="text">
      <div className="scroll window-body update">
        <Offer />
      </div>
    </Window>
  );
}

const megabytes = (bytes: number) => Math.max(1, Math.round(bytes / 1e6));

function Offer() {
  const t = useT();
  const state = useUpdate(s => s.state);
  const updates = shell.updates;
  // Whoever opens this window wants an answer now.
  useEffect(() => {
    if (state.kind === "idle") lookForUpdate(true);
  }, [state.kind]);
  if (!updates) return null;
  switch (state.kind) {
    case "idle":
    case "looking":
      return <p role="status">{t("update.looking")}</p>;
    case "current":
      return <p role="status">{t("update.current", { version: state.version })}</p>;
    case "offered":
      return (
        <>
          <p>
            <strong>{t("update.offered", { version: state.version })}</strong>{" "}
            <span className="soft">
              {new Date(state.date).toLocaleDateString(language() === "de" ? "de-DE" : "en-GB")}
            </span>
          </p>
          {/* Text of the release, shown as text and nothing else. */}
          <div className="update-notes">{state.notes[language() === "de" ? "de" : "en"]}</div>
          {state.how === "install" ? (
            <p>
              <Button look="primary" onPress={updates.load}>
                {t("update.load", { mb: megabytes(state.bytes) })}
              </Button>
            </p>
          ) : (
            <>
              <p className="soft">{t("update.visitText")}</p>
              <p>
                <Button look="primary" onPress={() => shell.openExternal(state.page)}>
                  {t("update.visit")}
                </Button>
              </p>
            </>
          )}
        </>
      );
    case "loading":
      return (
        <>
          <ProgressBar value={state.part * 100} aria-label={t("update.loading", { version: state.version })}>
            {({ percentage, valueText }) => (
              <>
                <p>
                  {t("update.loading", { version: state.version })} <span className="soft">{valueText}</span>
                </p>
                <div className="update-track">
                  <div className="update-done" style={{ width: `${percentage ?? 0}%` }} />
                </div>
              </>
            )}
          </ProgressBar>
          <p>
            <Button onPress={updates.stop}>{t("update.stop")}</Button>
          </p>
        </>
      );
    case "ready":
      return (
        <>
          <p>{t("update.ready", { version: state.version })}</p>
          <p>
            <Button look="primary" onPress={updates.install}>
              {t("update.install")}
            </Button>
          </p>
        </>
      );
    case "installing":
      return <p role="status">{t("update.installing")}</p>;
    case "failed":
      return (
        <>
          <p role="alert" className="alarm">
            {t(`update.failed.${state.why}`)}
          </p>
          <p className="small soft">{t("update.reason", { why: said(state.reason) })}</p>
          <p>
            <Button onPress={() => lookForUpdate(true)}>{t("update.again")}</Button>
          </p>
        </>
      );
  }
}

/** Page of the settings. */
export function UpdateSettings() {
  const t = useT();
  const check = usePreferences(s => s.updates.check);
  return (
    <>
      <OnOff
        label={t("settings.updatesCheck")}
        hint={t("settings.updatesHint")}
        value={check === true}
        onChange={value => void setPreferences({ updates: { check: value } })}
      />
      {shell.updates ? (
        <p>
          <Button onPress={openUpdate}>{t("update.look")}</Button>
        </p>
      ) : null}
    </>
  );
}
