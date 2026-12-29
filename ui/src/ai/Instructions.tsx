/** The instructions an AI follows, to be read by a person: those of a run as it got them, or those a new run would get. */
import { useEffect, useState } from "react";
import { Radio, RadioGroup } from "react-aria-components";
import { request } from "../core/client";
import { attempt } from "../core/notice";
import { useStage } from "../core/stage";
import type { AiRole } from "../generated/AiRole";
import type { Instructions as Text } from "../generated/Instructions";
import { language, useT } from "../i18n";
import { Prose, unbroken } from "../parts/Prose";
import { Window } from "../parts/Window";

export function InstructionsWindow() {
  const t = useT();
  const open = useStage(s => s.dialog === "instructions");
  const run = useStage(s => s.page);
  return (
    <Window name="instructions" title={t("ai.instructions")} size="text">
      {open ? (
        <div className="window-body ai-instructions">
          <Instructions run={run} />
        </div>
      ) : null}
    </Window>
  );
}

/** `first`: whose instructions are shown before anybody chooses, if it is not about a run. */
export function Instructions({ run, first = "solver" }: { run: string | null; first?: AiRole }) {
  const t = useT();
  const [role, setRole] = useState<AiRole>(first);
  const [found, setFound] = useState<Text | null>(null);
  useEffect(() => {
    let current = true;
    void attempt(request<Text>("ai.instructions", { ...(run ? { run } : { role }), language: language() })).then(
      text => current && setFound(text),
    );
    return () => {
      current = false;
    };
  }, [run, role]);
  return (
    <>
      <p>{t("ai.instructionsLead")}</p>
      {run ? null : (
        <RadioGroup
          className="segments small"
          aria-label={t("ai.instructionsFor")}
          orientation="horizontal"
          value={role}
          onChange={v => setRole(v as AiRole)}
        >
          <Radio value="solver" className="segment segment-radio">
            {t("ai.instructionsSolver")}
          </Radio>
          <Radio value="reviewer" className="segment segment-radio">
            {t("ai.instructionsReviewer")}
          </Radio>
        </RadioGroup>
      )}
      {found ? (
        <>
          <p className="small soft selectable">
            {t("ai.instructionsVersion", { version: found.version })}
            {found.model ? `. ${t("ai.instructionsOfRun", { model: found.model })}` : ""}
            {found.is_current ? "" : ` ${t("ai.instructionsOld")}`}
          </p>
          {/* biome-ignore lint/a11y/noNoninteractiveTabindex: a long text is scrolled with the keyboard */}
          <section className="ai-instructions-text selectable" tabIndex={0} aria-label={t("ai.instructions")} lang="en">
            <Prose text={unbroken(found.text)} />
          </section>
        </>
      ) : null}
    </>
  );
}
