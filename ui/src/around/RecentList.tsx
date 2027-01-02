/** Projects to go on with, named by what they are about, never by where they lie. */
import { type ReactNode, useEffect } from "react";
import { create } from "zustand";
import { request } from "../core/client";
import { prettyFormula } from "../core/formula";
import { attempt } from "../core/notice";
import type { Known } from "../generated/Known";
import { language, said, tr, useT } from "../i18n";
import { Button, Disclose } from "../parts";
import { Icon } from "../parts/icons";

export const useKnown = create<{ recent: readonly Known[]; unsaved: readonly Known[] }>(() => ({
  recent: [],
  unsaved: [],
}));

const load = () => request<{ recent: Known[]; unsaved: Known[] }>("projects").then(useKnown.setState, () => {});
const change = async (method: string, path: string) => {
  await attempt(request(method, { path }));
  await load();
};
const resume = (path: string) => void attempt(request("project.resume", { path }));

function day(at: string): string {
  const date = new Date(at);
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleString(language() === "de" ? "de-DE" : "en-GB", { dateStyle: "medium", timeStyle: "short" });
}

function nameOf(p: Known): string {
  const name = p.title || p.name.replace(/\.ailsadesk$/i, "");
  return name || (p.formula ? prettyFormula(p.formula) : tr("recent.unnamed"));
}

function details(p: Known): string {
  const formula = p.formula ? prettyFormula(p.formula) : "";
  // Several files may bear one title. The name of a working copy, though, is none that anybody gave.
  const file = /\.ailsadesk$/i.test(p.name) && p.title && !p.name.startsWith(`${p.title}.`) ? p.name : "";
  return [p.exists ? "" : tr("recent.missing"), file, formula === nameOf(p) ? "" : formula, day(p.opened_at)]
    .filter(Boolean)
    .join(", ");
}

/** Offers to go on with the project that was open when the app ended without closing it. */
export function Interrupted() {
  const t = useT();
  const project = useKnown(s => s.unsaved.find(p => p.interrupted));
  if (!project) return null;
  return (
    <section className="interrupted" aria-label={t("recent.interrupted")}>
      <p>
        <strong>{t("recent.interrupted")}</strong>{" "}
        {t("recent.interruptedText", { what: nameOf(project), last: project.last ? said(project.last) : "" })}
      </p>
      <span>
        <Button look="primary" onPress={() => resume(project.path)}>
          {t("recent.continue")}
        </Button>
      </span>
    </section>
  );
}

export function RecentList() {
  const t = useT();
  const { recent, unsaved } = useKnown();
  useEffect(() => void load(), []);
  const first = unsaved.find(p => p.interrupted);
  const unnamed = unsaved.filter(p => p !== first);
  return (
    <>
      {unnamed.length > 0 ? (
        <section className="recent">
          <h2>{t("recent.unsaved")}</h2>
          <ul>
            {unnamed.slice(0, 5).map(p => (
              <Row key={p.path} project={p} open={() => resume(p.path)}>
                <Disclose
                  label={t("recent.delete", { what: nameOf(p) })}
                  button={
                    <Button look="quiet" small aria-label={t("recent.delete", { what: nameOf(p) })}>
                      <Icon name="close" />
                    </Button>
                  }
                >
                  {close => (
                    <div className="form">
                      <p>{t("recent.deleteText")}</p>
                      <div className="form-end">
                        <Button look="quiet" onPress={close}>
                          {t("cancel")}
                        </Button>
                        <Button onPress={() => void change("project.forget_unsaved", p.path)}>
                          {t("recent.deleteDo")}
                        </Button>
                      </div>
                    </div>
                  )}
                </Disclose>
              </Row>
            ))}
          </ul>
        </section>
      ) : null}
      {recent.length > 0 ? (
        <section className="recent">
          <h2>{t("recent.title")}</h2>
          <ul>
            {recent.slice(0, 6).map(p => (
              <Row key={p.path} project={p} open={() => void attempt(request("project.open", { path: p.path }))}>
                <Button
                  look="quiet"
                  small
                  aria-label={t("recent.forget", { what: nameOf(p) })}
                  hint={t("recent.forgetHint")}
                  onPress={() => void change("project.forget_recent", p.path)}
                >
                  <Icon name="close" />
                </Button>
              </Row>
            ))}
          </ul>
        </section>
      ) : null}
    </>
  );
}

function Row({ project, open, children }: { project: Known; open: () => void; children: ReactNode }) {
  return (
    <li className="recent-row">
      <button type="button" className="recent-main" onClick={open} disabled={!project.exists}>
        <span className="recent-name">{nameOf(project)}</span>
        <span className="small soft">{details(project)}</span>
      </button>
      {children}
    </li>
  );
}
