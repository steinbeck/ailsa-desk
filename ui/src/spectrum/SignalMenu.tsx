/** What can be done with a signal, at the place where it is clicked with the right button. */
import { useLayoutEffect, useRef, useState } from "react";
import { Menu, MenuItem, Popover, Separator } from "react-aria-components";
import { run } from "../core/client";
import { chosenLinks, judge } from "../core/links";
import { attempt } from "../core/notice";
import { useIsPast, useProject } from "../core/project";
import type { Peak } from "../generated/Peak";
import type { PeakRole } from "../generated/PeakRole";
import { useT } from "../i18n";
import { askFormula } from "../workbench/FormulaDialog";
import { askHere } from "./ask";
import { chosenIn, closeMenu, useMarking } from "./marking";

export const ROLES: readonly PeakRole[] = ["signal", "solvent", "impurity", "artefact", "unsure"];

export function SignalMenu() {
  const t = useT();
  const menu = useMarking(s => s.menu);
  const entities = useProject(s => s.entities);
  const past = useIsPast();
  const anchor = useRef<HTMLSpanElement>(null);
  const [ready, setReady] = useState(false);
  useLayoutEffect(() => setReady(menu !== null), [menu]);
  if (!menu || past) return null;
  const first = entities.get(menu.ids[0] ?? "") as (Peak & { type: "peak" }) | undefined;
  if (first?.type !== "peak") return null;
  // A click on one of several chosen signals is about all of them.
  const chosen = chosenIn(first.spectrum).peaks;
  const ids = chosen.includes(first.id) ? chosen : [...menu.ids];
  const shown = entities.get(first.spectrum);
  const nmr = shown?.type !== "spectrum" || shown.axes[0]?.unit === "ppm";
  const mass = shown?.type === "spectrum" && shown.axes[0]?.unit === "m/z";
  const links = chosenLinks(ids, entities);
  const act = (key: string) => {
    closeMenu();
    if (key === "formula") {
      askFormula(first.at[0] ?? null);
      return;
    }
    if (key === "remove") void attempt(run("peaks.remove", { peaks: ids }));
    else if (key === "used" || key === "held" || key === "rejected") void judge(links, key);
    else if (key === "assign" || key === "reference" || key === "judge") {
      const spectrum = shown;
      const plot =
        spectrum?.type === "spectrum"
          ? document.querySelector(`.plot-frame[aria-label="${CSS.escape(spectrum.label)}"] .plot-area`)
          : null;
      const box = plot?.getBoundingClientRect();
      const at = { x: menu.x - (box?.left ?? 0), y: menu.y - (box?.top ?? 0) };
      askHere({ kind: key, spectrum: first.spectrum, signal: first.id, at: first.at, ...at });
    } else void attempt(run("peaks.set_role", { peaks: ids, role: key as PeakRole }));
  };
  return (
    <>
      <span ref={anchor} style={{ position: "fixed", left: menu.x, top: menu.y, width: 1, height: 1 }} />
      <Popover
        className="popover"
        triggerRef={anchor}
        isOpen={ready}
        onOpenChange={open => !open && closeMenu()}
        placement="bottom start"
        offset={2}
      >
        <Menu className="menu" autoFocus="first" aria-label={t("signals.menu")} onAction={key => act(String(key))}>
          {links.length > 0 ? (
            <>
              {(["used", "held", "rejected"] as const).map(status => (
                <MenuItem key={status} id={status} className="menu-item">
                  {t(`links.do.${status}`)}
                  {links.every(l => l.status === status) ? <span aria-hidden="true">✓</span> : null}
                </MenuItem>
              ))}
              <MenuItem id="judge" className="menu-item">
                {t("links.judge")}
              </MenuItem>
              <Separator className="menu-line" />
            </>
          ) : null}
          {ROLES.map(role => (
            <MenuItem key={role} id={role} className="menu-item">
              {t(`role.${role}`)}
              {first.role === role ? <span aria-hidden="true">✓</span> : null}
            </MenuItem>
          ))}
          <Separator className="menu-line" />
          {nmr ? (
            <MenuItem id="assign" className="menu-item">
              {t("signals.assign")}
            </MenuItem>
          ) : null}
          {nmr ? (
            <MenuItem id="reference" className="menu-item">
              {t("signals.reference")}
            </MenuItem>
          ) : null}
          {mass ? (
            <MenuItem id="formula" className="menu-item">
              {t("mass.menu")}
            </MenuItem>
          ) : null}
          {nmr || mass ? <Separator className="menu-line" /> : null}
          <MenuItem id="remove" className="menu-item">
            {ids.length > 1 ? t("signals.removeMany", { n: ids.length }) : t("signals.remove")}
          </MenuItem>
        </Menu>
      </Popover>
    </>
  );
}
