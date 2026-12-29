/** What the engine is given, line by line with its origin; and a text written by hand that takes its place. */
import { useEffect, useState } from "react";
import { Label, TextArea, TextField } from "react-aria-components";
import { request, run } from "../core/client";
import { attempt } from "../core/notice";
import { useProject } from "../core/project";
import { hover, pick, useLit } from "../core/selection";
import { shell } from "../core/transport";
import type { EngineInput } from "../generated/EngineInput";
import type { InputByHand } from "../generated/InputByHand";
import { said, useT } from "../i18n";
import { Button } from "../parts";
import { Choose } from "../parts/Choose";
import { useConditions } from "./data";
import { StartSearch } from "./SearchPage";

const textOf = (input: EngineInput) => input.lines.map(l => `${l.text}\n`).join("");

export function InputPage() {
  const step = useProject(s => s.steps.length);
  const [combination, setCombination] = useState(0);
  const [input, setInput] = useState<EngineInput | null>(null);
  /** The text being written; none: nobody writes. */
  const [draft, setDraft] = useState<string | null>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `step` stands for everything entered
  useEffect(() => {
    let current = true;
    request<EngineInput>("engine.input", { combination }).then(
      found => {
        if (current) setInput(found);
      },
      () => {},
    );
    return () => {
      current = false;
    };
  }, [step, combination]);
  if (!input) return null;
  if (draft !== null) return <Editor start={draft} close={() => setDraft(null)} />;
  if (input.by_hand) return <ByHand input={input.by_hand} edit={() => setDraft(input.by_hand?.text ?? "")} />;
  return (
    <Generated
      input={input}
      combination={combination}
      setCombination={setCombination}
      edit={() => setDraft(textOf(input))}
    />
  );
}

function Generated({
  input,
  combination,
  setCombination,
  edit,
}: {
  input: EngineInput;
  combination: number;
  setCombination: (n: number) => void;
  edit: () => void;
}) {
  const t = useT();
  const n = input.combinations.length;
  const lsd = input.engine === "lsd";
  if (input.problem) return <p className="soft">{t("input.nothing", { why: said(input.problem) })}</p>;
  return (
    <>
      <div className="input-bar">
        {lsd && n > 1 ? (
          <Choose
            label={t("input.combination")}
            value={String(combination)}
            options={input.combinations.map((choices, i) => ({
              key: String(i),
              text: t("input.combinationName", { i: i + 1, n, what: choices.join(", ") }),
            }))}
            onChange={v => setCombination(Number(v))}
          />
        ) : null}
        <CopyAndSave text={textOf(input)} combination={combination} canSave={lsd} />
        {lsd ? <Button onPress={edit}>{t("input.edit")}</Button> : null}
      </div>
      {lsd ? null : <p className="small">{t("input.surge")}</p>}
      <Lines input={input} />
      {lsd ? <ExtraLines /> : null}
    </>
  );
}

function CopyAndSave({ text, combination, canSave }: { text: string; combination: number; canSave: boolean }) {
  const t = useT();
  const [done, setDone] = useState<"input.copied" | "input.saved" | null>(null);
  useEffect(() => {
    if (!done) return;
    const wait = window.setTimeout(() => setDone(null), 4000);
    return () => window.clearTimeout(wait);
  }, [done]);
  const save = async () => {
    const path = await shell.saveAs("problem.lsd", ["lsd"]);
    if (path && (await attempt(request("lsd.save", { path, text, combination }).then(() => true))))
      setDone("input.saved");
  };
  return (
    <>
      <Button onPress={() => void navigator.clipboard.writeText(text).then(() => setDone("input.copied"))}>
        {t("input.copy")}
      </Button>
      {canSave ? <Button onPress={() => void save()}>{t("input.save")}</Button> : null}
      <span className="small soft" role="status">
        {done ? t(done) : ""}
      </span>
    </>
  );
}

function Lines({ input }: { input: EngineInput }) {
  const t = useT();
  const lit = useLit();
  return (
    <table className="input-lines" aria-label={t("input.table")}>
      <tbody>
        {input.lines.map((line, i) => (
          <tr
            key={`${i} ${line.text}`}
            data-lit={(line.from !== null && lit.has(line.from)) || undefined}
            data-remark={line.text.startsWith(";") || undefined}
            onPointerEnter={() => hover(line.from)}
            onPointerLeave={() => hover(null)}
          >
            <td className="input-text selectable">{line.text}</td>
            <td className="input-origin small soft">
              {line.what && line.from ? (
                <button type="button" className="plain-link" onClick={() => line.from && pick(line.from)}>
                  {said(line.what)}
                </button>
              ) : line.what ? (
                said(line.what)
              ) : null}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

/** Lines for commands the app does not offer. */
function ExtraLines() {
  const t = useT();
  const saved = useConditions(s => s.settings?.extra_lsd ?? "");
  const [text, setText] = useState(saved);
  useEffect(() => setText(saved), [saved]);
  return (
    <form
      className="input-extra"
      onSubmit={e => {
        e.preventDefault();
        void attempt(run("search.set", { extra_lsd: text }));
      }}
    >
      <TextField value={text} onChange={setText}>
        <Label>{t("input.extra")}</Label>
        <TextArea className="field lsd-text" rows={2} spellCheck="false" />
      </TextField>
      <p className="small soft">{t("input.extraHint")}</p>
      <Button type="submit" isDisabled={text === saved}>
        {t("apply")}
      </Button>
    </form>
  );
}

function Warnings({ look }: { look: InputByHand }) {
  const t = useT();
  return (
    <div className="input-warnings" aria-live="polite">
      {look.problem ? <p className="alarm">{said(look.problem)}</p> : null}
      {look.outside.length > 0 ? (
        <p className="attention">
          {t("input.outside", {
            list: look.outside.map(o => t("input.place", { command: o.command, path: o.path })).join(", "),
          })}
        </p>
      ) : null}
    </div>
  );
}

function ByHand({ input, edit }: { input: InputByHand; edit: () => void }) {
  const t = useT();
  return (
    <>
      <div className="by-hand">
        <h3>{t("input.active")}</h3>
        <p>{t("input.activeText")}</p>
        <Button look="primary" onPress={() => void attempt(run("search.set_manual_lsd", { text: "" }))}>
          {t("input.back")}
        </Button>
      </div>
      <Warnings look={input} />
      <div className="input-bar">
        <CopyAndSave text={input.text} combination={0} canSave />
        <Button onPress={edit}>{t("input.edit")}</Button>
      </div>
      {/* biome-ignore lint/a11y/noNoninteractiveTabindex: scrolled with the arrow keys */}
      <pre className="lsd-text selectable" role="region" aria-label={t("input.text")} tabIndex={0}>
        {input.text}
      </pre>
      <StartSearch label={t("input.run")} byHand />
    </>
  );
}

function Editor({ start, close }: { start: string; close: () => void }) {
  const t = useT();
  const [text, setText] = useState(start);
  const [look, setLook] = useState<InputByHand | null>(null);
  useEffect(() => {
    let current = true;
    const wait = window.setTimeout(() => {
      request<InputByHand>("lsd.check", { text }).then(
        found => {
          if (current) setLook(found);
        },
        () => {},
      );
    }, 300);
    return () => {
      current = false;
      window.clearTimeout(wait);
    };
  }, [text]);
  return (
    <form
      className="input-editor"
      onSubmit={async e => {
        e.preventDefault();
        if (await attempt(run("search.set_manual_lsd", { text }))) close();
      }}
    >
      <p className="small">{t("input.activeText")}</p>
      <TextField value={text} onChange={setText} aria-label={t("input.text")} autoFocus>
        <TextArea className="field lsd-text" rows={18} spellCheck="false" />
      </TextField>
      {look ? <Warnings look={look} /> : null}
      <div className="input-bar">
        <Button onPress={close}>{t("input.cancel")}</Button>
        <Button look="primary" type="submit" isDisabled={!text.trim() || look?.problem !== null}>
          {t("input.take")}
        </Button>
      </div>
    </form>
  );
}
