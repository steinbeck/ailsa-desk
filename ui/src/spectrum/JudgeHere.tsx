/** The correlation behind a cross-peak, at its place in the spectrum: what is known of it, and used, held back or rejected. */
import { useRef } from "react";
import { Dialog, Popover } from "react-aria-components";
import { chosenLinks } from "../core/links";
import { useProject } from "../core/project";
import type { Spectrum } from "../generated/Spectrum";
import { useT } from "../i18n";
import { LinkBar } from "../stage/LinkBar";
import { askNothing, useAsk } from "./ask";

export function JudgeHere({ spectrum }: { spectrum: Spectrum }) {
  const t = useT();
  const ask = useAsk(s => (s.ask?.kind === "judge" && s.ask.spectrum === spectrum.id ? s.ask : null));
  const entities = useProject(s => s.entities);
  const anchor = useRef<HTMLSpanElement>(null);
  const links = ask?.signal ? chosenLinks([ask.signal], entities) : [];
  if (!ask || links.length === 0) return null;
  return (
    <>
      <span ref={anchor} className="ask-anchor" style={{ left: ask.x, top: ask.y }} />
      <Popover className="popover" triggerRef={anchor} isOpen onOpenChange={open => !open && askNothing()} offset={8}>
        <Dialog className="dialog judge-here" aria-label={t("links.chosen")}>
          <LinkBar links={links} done={askNothing} />
        </Dialog>
      </Popover>
    </>
  );
}
