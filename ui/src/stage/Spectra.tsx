/** The spectra on the stage: one or several, linked by crosshair and selection. */
import { type KeyboardEvent, useEffect } from "react";
import {
  Slider,
  SliderThumb,
  SliderTrack,
  ToggleButton,
  ToggleButtonGroup,
  Tooltip,
  TooltipTrigger,
} from "react-aria-components";
import { act, actionForKey, keyHint } from "../core/actionList";
import { Refused } from "../core/client";
import { usePreferences } from "../core/preferences";
import { useAll } from "../core/project";
import type { Spectrum } from "../generated/Spectrum";
import { type Key, said, useT } from "../i18n";
import { Button } from "../parts";
import { useBench, usePreview } from "../spectrum/bench";
import { useSpectrumData } from "../spectrum/data";
import { usualLevel } from "../spectrum/level";
import { PhaseLines } from "../spectrum/PhaseLines";
import { Plot1D } from "../spectrum/Plot1D";
import { Plot2D } from "../spectrum/Plot2D";
import { SignalMenu } from "../spectrum/SignalMenu";
import {
  activate,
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

/** Tools; their keys are in `spectrum/spectrumActions.ts`. */
const TOOLS = [
  { id: "zoom", text: "tools.zoom", hint: "tools.zoomHint" },
  { id: "peak", text: "tools.peak", hint: "tools.peakHint" },
  { id: "integral", text: "tools.integral", hint: "tools.integralHint", only: 1 },
  { id: "multiplet", text: "tools.multiplet", hint: "tools.multipletHint", only: 1 },
  { id: "slice", text: "tools.slice", hint: "tools.sliceHint", only: 2 },
  { id: "reference", text: "tools.reference", hint: "tools.referenceHint" },
  { id: "assign", text: "tools.assign", hint: "tools.assignHint" },
] as const satisfies readonly { id: Tool; text: Key; hint: Key; only?: 1 | 2 }[];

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
  // The keys in the hints follow the settings.
  usePreferences(s => s.keys);
  const visible = shown.map(id => spectra.find(s => s.id === id)).filter(s => s !== undefined);
  // The first spectrum worth looking at: the carbons are counted before anything else.
  useEffect(() => {
    if (visible.length === 0 && spectra.length > 0) {
      const first = spectra.find(s => s.kind === "carbon") ?? spectra[0];
      if (first) show(first.id, false);
    }
  }, [visible.length, spectra]);
  if (spectra.length === 0) return <p className="empty soft">{t("spectra.none")}</p>;
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.defaultPrevented || (e.target as HTMLElement).tagName === "INPUT") return;
    // Keys, those changed by the user included, come from the common list of actions.
    const action = actionForKey(e, "spectrum");
    if (action && act(action.id)) e.preventDefault();
  };
  // Only what the spectra on the stage can be asked: a slice needs two dimensions.
  const tools = TOOLS.filter(x => !("only" in x) || visible.some(s => s.axes.length === x.only));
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
                aria-pressed={shown.includes(s.id)}
                title={s.kind_basis}
                onClick={e => show(s.id, e.metaKey || e.ctrlKey || e.shiftKey)}
              >
                {s.label}
              </button>
            </li>
          ))}
        </ul>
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
                {t(x.text)}
              </ToggleButton>
              <Tooltip className="popover hint" offset={6}>
                {keyHint(`tool.${x.id}`)
                  ? t("tools.key", { what: t(x.hint), key: keyHint(`tool.${x.id}`) ?? "" })
                  : t(x.hint)}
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
        <div className="plots" data-count={visible.length}>
          {visible.map(s => (
            <Plot key={s.id} spectrum={s} companions={spectra} />
          ))}
        </div>
        {active ? <Workbench spectrum={active} /> : null}
      </div>
      <SignalMenu />
    </div>
  );
}

function Plot({ spectrum, companions }: { spectrum: Spectrum; companions: readonly Spectrum[] }) {
  const t = useT();
  const { data: used, failure } = useSpectrumData(spectrum);
  const preview = usePreview(spectrum.id);
  const phasing = useBench(s => s.id === spectrum.id && s.recipe?.dims[s.dimension]?.magnitude === false);
  const data = preview ?? used;
  const level = useViews(s => s.level[spectrum.id]);
  const two = data?.matrix != null;
  const now = level ?? (data && two ? usualLevel(data) : 1);
  return (
    <section
      className="plot-frame"
      aria-label={spectrum.label}
      data-preview={preview ? true : undefined}
      onPointerDownCapture={() => activate(spectrum.id)}
      onFocusCapture={() => activate(spectrum.id)}
    >
      <header className="plot-head">
        <h3>{spectrum.label}</h3>
        {preview ? <span className="small preview-note">{t("process.preview")}</span> : null}
        {spectrum.edited ? <span className="small soft">{t("spectra.edited")}</span> : null}
        <span className="plot-level">
          {two ? <span className="small soft">{t("spectra.level", { n: Math.round(now) })}</span> : null}
          <Slider
            aria-label={two ? t("spectra.levelName") : t("spectra.gain")}
            className="slider"
            minValue={two ? Math.log(3) : Math.log(0.2)}
            maxValue={two ? Math.log(3000) : Math.log(300)}
            step={0.01}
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
          <Button look="quiet" small hint="F" onPress={() => lookAtAll(spectrum.id)}>
            {t("spectra.all")}
          </Button>
        </span>
      </header>
      {data ? (
        two ? (
          <>
            <Plot2D spectrum={spectrum} data={data} companions={companions} />
            {phasing ? <PhaseLines id={spectrum.id} data={data} /> : null}
          </>
        ) : (
          <Plot1D spectrum={spectrum} data={data} preview={preview !== null} />
        )
      ) : failure ? (
        <p className="empty attention">{failure instanceof Refused ? said(failure.text) : String(failure)}</p>
      ) : (
        <div className="plot" aria-busy="true" />
      )}
    </section>
  );
}
