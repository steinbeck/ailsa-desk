/** The spectra on the stage: one or several, linked by crosshair and selection. */
import { type KeyboardEvent, useEffect } from "react";
import { Slider, SliderThumb, SliderTrack, ToggleButton, ToggleButtonGroup } from "react-aria-components";
import { Refused } from "../core/client";
import { useAll } from "../core/project";
import type { Spectrum } from "../generated/Spectrum";
import { said, useT } from "../i18n";
import { Button } from "../parts";
import { useSpectrumData } from "../spectrum/data";
import { Plot1D } from "../spectrum/Plot1D";
import { Plot2D, usualLevel } from "../spectrum/Plot2D";
import { lookAtAll, setLevel, setTool, show, type Tool, useViews } from "../spectrum/views";

export function Spectra() {
  const t = useT();
  const spectra = useAll("spectrum");
  const shown = useViews(s => s.shown);
  const tool = useViews(s => s.tool);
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
    if (e.metaKey || e.ctrlKey || e.altKey || (e.target as HTMLElement).tagName === "INPUT") return;
    const tools: Record<string, Tool> = { k: "peak", s: "slice", Escape: "zoom" };
    const next = tools[e.key];
    if (next) setTool(next);
  };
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
          <ToggleButton id="zoom" className="segment">
            {t("tools.zoom")}
          </ToggleButton>
          <ToggleButton id="peak" className="segment">
            {t("tools.peak")}
          </ToggleButton>
        </ToggleButtonGroup>
      </div>
      <div className="plots" data-count={visible.length}>
        {visible.map(s => (
          <Plot key={s.id} spectrum={s} companions={spectra} />
        ))}
      </div>
    </div>
  );
}

function Plot({ spectrum, companions }: { spectrum: Spectrum; companions: readonly Spectrum[] }) {
  const t = useT();
  const { data, failure } = useSpectrumData(spectrum);
  const level = useViews(s => s.level[spectrum.id]);
  const two = data?.matrix != null;
  const now = level ?? (data && two ? usualLevel(data) : 1);
  return (
    <section className="plot-frame" aria-label={spectrum.label}>
      <header className="plot-head">
        <h3>{spectrum.label}</h3>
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
          <Plot2D spectrum={spectrum} data={data} companions={companions} />
        ) : (
          <Plot1D spectrum={spectrum} data={data} />
        )
      ) : failure ? (
        <p className="empty attention">{failure instanceof Refused ? said(failure.text) : String(failure)}</p>
      ) : (
        <div className="plot" aria-busy="true" />
      )}
    </section>
  );
}
