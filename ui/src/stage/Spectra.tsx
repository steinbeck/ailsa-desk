/** The spectra on the stage: one or several, linked by crosshair and selection. */
import { type KeyboardEvent, useEffect, useRef } from "react";
import {
  Slider,
  SliderThumb,
  SliderTrack,
  ToggleButton,
  ToggleButtonGroup,
  Tooltip,
  TooltipTrigger,
} from "react-aria-components";
import { actionForKey, keyHint } from "../core/actionList";
import { Refused, run } from "../core/client";
import { attempt } from "../core/notice";
import { useAll, useProject } from "../core/project";
import type { Remark } from "../generated/Remark";
import type { Spectrum } from "../generated/Spectrum";
import { type Key, said, useT } from "../i18n";
import { Button } from "../parts";
import { Choose } from "../parts/Choose";
import { Icon } from "../parts/icons";
import { useBench, usePreview } from "../spectrum/bench";
import { fetchAhead, useSpectrumData } from "../spectrum/data";
import { Legend } from "../spectrum/Legend";
import { canShare, grouped } from "../spectrum/layers";
import { usualLevel } from "../spectrum/level";
import { PhaseLines } from "../spectrum/PhaseLines";
import { Plot1D } from "../spectrum/Plot1D";
import { Plot2D } from "../spectrum/Plot2D";
import { savePicture } from "../spectrum/picture";
import { useWarnings } from "../spectrum/remarks";
import { SignalMenu } from "../spectrum/SignalMenu";
import { isUseful, TOOLS } from "../spectrum/spectrumActions";
import { useLayers } from "../spectrum/useLayers";
import {
  activate,
  arrange,
  lookAtAll,
  openPanel,
  type Panel,
  setLevel,
  setTool,
  show,
  type Tool,
  useViews,
} from "../spectrum/views";
import { Workbench } from "../workbench/Workbench";
import { NotRead } from "./NotRead";

/** What the panel opens with. */
const PANEL_OF: Record<Tool, Panel> = {
  zoom: "signals",
  peak: "signals",
  integral: "integrals",
  multiplet: "integrals",
  slice: "signals",
  reference: "process",
  assign: "signals",
};

export function Spectra() {
  const t = useT();
  const spectra = useAll("spectrum");
  const shown = useViews(s => s.shown);
  const tool = useViews(s => s.tool);
  const panel = useViews(s => s.panel);
  const touched = useViews(s => s.active);
  const arrangement = useViews(s => s.arrangement);
  const warnings = useWarnings();
  const visible = shown.map(id => spectra.find(s => s.id === id)).filter(s => s !== undefined);
  // The first spectrum worth looking at: the carbons are counted before anything else.
  useEffect(() => {
    if (visible.length === 0 && spectra.length > 0) {
      const first = spectra.find(s => s.kind === "carbon") ?? spectra[0];
      if (first) show(first.id, false);
    }
  }, [visible.length, spectra]);
  // Once after an import, not again with every change of a phase.
  const names = spectra.map(s => s.id).join();
  useEffect(() => fetchAhead(names.split(",").filter(Boolean)), [names]);
  const hint = (tool: Tool) => {
    const [what, key] = [t(`tools.${tool}Hint` as Key), keyHint(`spectrum.tool.${tool}`)];
    return key ? t("tools.key", { what, key }) : what;
  };
  if (spectra.length === 0) return <p className="empty soft">{t("spectra.none")}</p>;
  // Keys work while a spectrum has the focus; which ones, says the common list of actions.
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.defaultPrevented || (e.target as HTMLElement).tagName === "INPUT") return;
    // A cross-peak that is chosen stands for its correlation, which has keys of its own.
    const action = actionForKey(e, "spectrum") ?? actionForKey(e, "correlation");
    if (!action || action.can?.() === false) return;
    e.preventDefault();
    void action.act();
  };
  // Only what the spectra on the stage can be asked.
  const tools = TOOLS.filter(x => isUseful(x, visible));
  const groups = grouped(visible, arrangement);
  const active = visible.find(s => s.id === touched) ?? visible.at(-1);
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: single-letter keys work while a spectrum has the focus
    <div className="spectra" onKeyDown={onKeyDown}>
      <div className="spectra-bar">
        <ul className="chips" aria-label={t("stage.spectra")}>
          {spectra.map(s => (
            <li key={s.id}>
              <button
                type="button"
                className="chip"
                data-spectrum={s.id}
                aria-pressed={shown.includes(s.id)}
                title={t("overlay.hint")}
                onClick={e => show(s.id, e.metaKey || e.ctrlKey || e.shiftKey)}
              >
                {s.label}
                {warnings.has(s.id) ? (
                  <>
                    {" "}
                    <Icon name="warning" />
                    <span className="visually-hidden">{t("spectra.warned")}</span>
                  </>
                ) : null}
              </button>
            </li>
          ))}
          <li>
            <NotRead />
          </li>
        </ul>
        {canShare(visible) ? (
          <Choose
            label={t("overlay.title")}
            hideLabel
            value={arrangement}
            options={[
              { key: "beside", text: t("overlay.beside") },
              { key: "over", text: t("overlay.over") },
              { key: "stacked", text: t("overlay.stacked") },
            ]}
            onChange={arrange}
          />
        ) : null}
        <ToggleButtonGroup
          className="segments tools"
          aria-label={t("tools.title")}
          disallowEmptySelection
          selectedKeys={[tool]}
          onSelectionChange={keys => setTool([...keys][0] as Tool)}
        >
          {tools.map(x => (
            <TooltipTrigger key={x.id} delay={500}>
              <ToggleButton id={x.id} className="segment">
                {t(`tools.${x.id}` as Key)}
              </ToggleButton>
              <Tooltip className="popover hint" offset={6}>
                {hint(x.id)}
              </Tooltip>
            </TooltipTrigger>
          ))}
        </ToggleButtonGroup>
        <ToggleButton
          className="button small"
          isSelected={panel !== null}
          onChange={on => openPanel(on ? PANEL_OF[tool] : null)}
        >
          {t("panel.open")}
        </ToggleButton>
      </div>
      <div className="spectra-body">
        <div className="plots" data-count={groups.length}>
          {groups.map(group => (
            <Plot key={group[0]?.id} group={group} companions={spectra} warnings={warnings} />
          ))}
        </div>
        {active ? <Workbench spectrum={active} /> : null}
      </div>
      <SignalMenu />
    </div>
  );
}

/** One picture: a spectrum, or several with the same axes. */
function Plot({
  group,
  companions,
  warnings,
}: {
  group: readonly Spectrum[];
  companions: readonly Spectrum[];
  warnings: ReadonlyMap<string, readonly Remark[]>;
}) {
  const t = useT();
  const touched = useViews(s => s.active);
  const arrangement = useViews(s => s.arrangement);
  const past = useProject(s => s.past !== null);
  const spectrum = (group.find(s => s.id === touched) ?? group[0]) as Spectrum;
  const viewKey = group[0]?.id ?? spectrum.id;
  const { data: used, failure } = useSpectrumData(spectrum);
  const preview = usePreview(spectrum.id);
  const others = useLayers(group.filter(s => s.id !== spectrum.id));
  const phasing = useBench(s => s.id === spectrum.id && s.recipe?.dims[s.dimension]?.magnitude === false);
  const data = preview ?? used;
  const level = useViews(s => s.level[spectrum.id]);
  // Single spectra of a mass spectrometry run have a list of their own.
  const processed = spectrum.versions.filter(v => !v.raw && !/^spectrum \d+$/.test(v.part));
  const unread = spectrum.non_uniform && spectrum.versions[spectrum.shown]?.raw === true;
  const doubt = spectrum.versions[spectrum.shown]?.doubt;
  const two = data?.matrix != null;
  const now = level ?? (data && two ? usualLevel(data) : 1);
  const spoken = useRef<HTMLDivElement>(null);
  // The slider moves on a logarithmic scale; read out it would be a number that stands nowhere.
  useEffect(() => {
    const words = two ? t("spectra.level", { n: Math.round(now) }) : `× ${now < 10 ? now.toFixed(1) : Math.round(now)}`;
    spoken.current?.querySelector("input")?.setAttribute("aria-valuetext", words);
  });
  return (
    <section
      className="plot-frame"
      aria-label={spectrum.label}
      data-id={spectrum.id}
      data-preview={preview ? true : undefined}
      onPointerDownCapture={() => activate(spectrum.id)}
      onFocusCapture={() => activate(spectrum.id)}
    >
      <header className="plot-head">
        {group.length > 1 ? <Legend spectra={group} active={spectrum.id} areas={two} /> : <h3>{spectrum.label}</h3>}
        {preview ? <span className="small preview-note">{t("process.preview")}</span> : null}
        {processed.length > 1 ? (
          <Choose
            label={t("versions.title")}
            hideLabel
            value={spectrum.versions[spectrum.shown]?.part ?? ""}
            options={processed.map(v => ({ key: v.part, text: v.recipe ? t("versions.own") : v.part }))}
            onChange={part => void attempt(run("spectrum.show_version", { spectrum: spectrum.id, part }))}
          />
        ) : null}
        {spectrum.edited ? (
          <span className="small soft" title={t("spectra.edited")}>
            {t("spectra.edited")}
          </span>
        ) : null}
        <span className="plot-level">
          {two ? <span className="small soft">{t("spectra.level", { n: Math.round(now) })}</span> : null}
          <Slider
            ref={spoken}
            aria-label={two ? t("spectra.levelName") : t("spectra.gain")}
            className="slider"
            minValue={two ? Math.log(3) : Math.log(0.2)}
            maxValue={two ? Math.log(3000) : Math.log(300)}
            // A tenth more or less with each press of an arrow key: a hundredth would not be seen.
            step={0.1}
            value={Math.log(now)}
            onChange={v => setLevel(spectrum.id, Math.exp(v))}
          >
            <SliderTrack className="slider-track">
              <SliderThumb className="slider-thumb" />
            </SliderTrack>
          </Slider>
          <Button look="quiet" small onPress={() => setLevel(spectrum.id, two ? now * 2 : now / 2)}>
            ÷2
          </Button>
          <Button look="quiet" small onPress={() => setLevel(spectrum.id, two ? now / 2 : now * 2)}>
            ×2
          </Button>
          <Button look="quiet" small hint="F" onPress={() => lookAtAll(viewKey)}>
            {t("spectra.all")}
          </Button>
          <Button
            look="quiet"
            small
            hint={t("picture.save", { what: spectrum.label })}
            isDisabled={preview !== null || past}
            onPress={() => void savePicture(spectrum)}
          >
            {t("picture.button")}
          </Button>
        </span>
      </header>
      {group.map(s => (
        <Warning key={s.id} spectrum={s} remarks={warnings.get(s.id) ?? []} named={group.length > 1} />
      ))}
      {doubt && !preview ? (
        <p className="plot-doubt small attention">
          {said(doubt)}
          <Button
            small
            onPress={() => {
              activate(spectrum.id);
              openPanel("process");
            }}
          >
            {t("process.phaseLook")}
          </Button>
        </p>
      ) : null}
      {unread ? (
        <p className="empty">{t("process.gapsOnly")}</p>
      ) : data ? (
        two ? (
          <>
            <Plot2D
              spectrum={spectrum}
              data={data}
              companions={companions}
              under={others[0] ?? null}
              viewKey={viewKey}
            />
            {phasing ? <PhaseLines id={spectrum.id} data={data} /> : null}
          </>
        ) : (
          <Plot1D
            spectrum={spectrum}
            data={data}
            others={others}
            stacked={arrangement === "stacked" && others.length > 0}
            viewKey={viewKey}
            preview={preview !== null}
          />
        )
      ) : failure ? (
        <p className="empty attention">{failure instanceof Refused ? said(failure.text) : String(failure)}</p>
      ) : (
        <div className="plot" aria-busy="true" />
      )}
    </section>
  );
}

/** Half a spectrum looks like a spectrum: what is wrong with it stands above it, the rest one press away. */
function Warning({ spectrum, remarks, named }: { spectrum: Spectrum; remarks: readonly Remark[]; named: boolean }) {
  const t = useT();
  const first = remarks[0];
  if (!first) return null;
  return (
    <p className="plot-warning small attention" role="note">
      <Icon name="warning" />
      <span>
        {named ? <strong>{spectrum.label}: </strong> : null}
        {said(first.text)}
      </span>
      {remarks.length > 1 ? (
        <Button
          look="quiet"
          small
          onPress={() => {
            activate(spectrum.id);
            openPanel("about");
          }}
        >
          {t("spectra.moreWarnings", { n: remarks.length - 1 })}
        </Button>
      ) : null}
    </p>
  );
}
