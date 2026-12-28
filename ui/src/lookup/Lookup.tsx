/** The window for known compounds: beside the elucidation, never a step of it. */
import { useEffect, useState } from "react";
import { Input, Label, TextArea, TextField, ToggleButton, ToggleButtonGroup } from "react-aria-components";
import { useProject } from "../core/project";
import { useStage } from "../core/stage";
import { useT } from "../i18n";
import { Button } from "../parts";
import { Window } from "../parts/Window";
import { AboutData, GetDatabase } from "./Database";
import "./open";
import { Results } from "./Results";
import { begin, search, takeFromProject, useLookup, write } from "./state";
import "./lookup.css";

export function LookupWindow() {
  const t = useT();
  const open = useStage(s => s.dialog === "lookup");
  const project = useProject(s => s.opened);
  // biome-ignore lint/correctness/useExhaustiveDependencies: another project brings other signals
  useEffect(() => {
    if (open) void begin();
  }, [open, project]);
  return (
    <Window name="lookup" title={t("lookup.title")} size="large">
      <div className="lookup-head">
        <p>{t("lookup.what")}</p>
        <p className="soft">{t("lookup.apart")}</p>
      </div>
      <Content />
    </Window>
  );
}

function Content() {
  const status = useLookup(s => s.status);
  const [about, setAbout] = useState(false);
  if (!status) return <div className="lookup-wait" aria-busy="true" />;
  if (status.stage.is !== "ready") return <GetDatabase status={status} />;
  return (
    <div className="lookup-body">
      <Question about={about} setAbout={setAbout} />
      {about ? (
        <AboutData status={status} stage={status.stage} />
      ) : (
        <Results predictor={status.stage.contents.predictor} />
      )}
    </div>
  );
}

function Question({ about, setAbout }: { about: boolean; setAbout: (about: boolean) => void }) {
  const t = useT();
  const { text, reading, formula, fixed, tolerance, searching, suggestion, taken, trouble } = useLookup();
  const hydrogens = reading.signals.filter(s => s.hydrogens !== null).length;
  const ready = reading.signals.length > 0 && !searching;
  return (
    <form
      className="lookup-question"
      onSubmit={e => {
        e.preventDefault();
        setAbout(false);
        if (ready) void search();
      }}
    >
      <TextField className="lookup-field" value={text} onChange={write}>
        <Label>{t("lookup.signals")}</Label>
        <TextArea className="field lookup-signals" placeholder={t("lookup.signalsHint")} spellCheck={false} />
      </TextField>
      <p className="small soft" role="status">
        {text.trim() ? t("lookup.signalsRead", { n: reading.signals.length }) : null}
        {hydrogens > 0 ? `, ${t("lookup.signalsWithHydrogens", { n: hydrogens })}` : null}
      </p>
      {reading.unread.length > 0 ? (
        <p className="small attention">{t("lookup.unread", { what: reading.unread.slice(0, 6).join("  ") })}</p>
      ) : null}
      {suggestion && suggestion.signals.length > 0 && text !== taken ? (
        <Button small onPress={takeFromProject}>
          {t("lookup.fromProject")}
        </Button>
      ) : null}
      <TextField className="lookup-field" value={formula} onChange={v => useLookup.setState({ formula: v })}>
        <Label>{t("lookup.formula")}</Label>
        <Input className="field" placeholder={t("sample.formulaHint")} spellCheck={false} />
      </TextField>
      {formula.trim() ? null : <p className="small soft">{t("lookup.formulaHint")}</p>}
      <div className="lookup-field">
        <span id="lookup-tolerance">{t("lookup.tolerance")}</span>
        <div className="lookup-tolerance">
          <ToggleButtonGroup
            aria-labelledby="lookup-tolerance"
            className="segments"
            disallowEmptySelection
            selectedKeys={[fixed ? "fixed" : "usual"]}
            onSelectionChange={keys => useLookup.setState({ fixed: keys.has("fixed") })}
          >
            <ToggleButton id="usual" className="segment">
              {t("lookup.toleranceUsual")}
            </ToggleButton>
            <ToggleButton id="fixed" className="segment">
              {t("lookup.toleranceFixed")}
            </ToggleButton>
          </ToggleButtonGroup>
          {fixed ? (
            <TextField
              aria-label={t("lookup.tolerancePpm")}
              value={tolerance}
              onChange={v => useLookup.setState({ tolerance: v })}
            >
              <Input className="field lookup-ppm" inputMode="decimal" /> ppm
            </TextField>
          ) : null}
        </div>
      </div>
      {fixed ? null : <p className="small soft">{t("lookup.toleranceUsualHint")}</p>}
      <Button look="primary" type="submit" isDisabled={!ready}>
        {t("lookup.search")}
      </Button>
      {trouble ? (
        <p role="alert" className="alarm">
          {trouble}
        </p>
      ) : null}
      <Button look="quiet" small className="lookup-about-button" onPress={() => setAbout(!about)}>
        {about ? t("lookup.results") : t("lookup.about")}
      </Button>
    </form>
  );
}
