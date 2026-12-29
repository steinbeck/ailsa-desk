/** From raw data to a spectrum: window, size, phase and baseline, all visible while they change. */
import { useEffect, useLayoutEffect, useRef } from "react";
import { Checkbox, Radio, RadioGroup, ToggleButton, ToggleButtonGroup } from "react-aria-components";
import { run } from "../core/client";
import { attempt } from "../core/notice";
import type { Baseline } from "../generated/Baseline";
import type { DimRecipe } from "../generated/DimRecipe";
import type { Spectrum } from "../generated/Spectrum";
import type { Window } from "../generated/Window";
import { count, ppm, said, useT } from "../i18n";
import { Button } from "../parts";
import { Choose } from "../parts/Choose";
import { Dial } from "../parts/Dial";
import { axisName } from "../spectrum/AxisLine";
import {
  applySettings,
  bench,
  clearBench,
  discard,
  keepPhase,
  measuredPoints,
  phaseAutomatically,
  type RecordedSignal,
  setDimension,
  setPivot,
  sizesFor,
  tryDimension,
  tryOut,
  useBench,
  usualSettings,
} from "../spectrum/bench";
import { useColours } from "../spectrum/colours";
import { turned } from "../spectrum/phase";
import { useSize } from "../spectrum/useSize";

export function Processing({ spectrum }: { spectrum: Spectrum }) {
  const t = useT();
  const raw = spectrum.versions.some(v => v.raw);
  const processed = spectrum.versions.filter(v => !v.raw);
  const possible = raw && !(spectrum.non_uniform && spectrum.axes.length === 2);
  const own = JSON.stringify(spectrum.versions.find(v => v.recipe)?.recipe ?? null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `own` stands for the settings, which undo may change
  useEffect(() => {
    if (possible) void bench(spectrum);
    else clearBench();
  }, [spectrum.id, own, possible]);
  useEffect(() => clearBench, []);
  return (
    <div className="scroll workbench-body">
      <Versions spectrum={spectrum} />
      {possible ? (
        <Settings spectrum={spectrum} />
      ) : (
        <p className="soft">{t(!raw ? "process.noRaw" : processed.length > 0 ? "process.gaps" : "process.gapsOnly")}</p>
      )}
    </div>
  );
}

function Versions({ spectrum }: { spectrum: Spectrum }) {
  const t = useT();
  const touched = useBench(s => s.touched && s.id === spectrum.id);
  const processed = spectrum.versions.filter(v => !v.raw);
  const vendor = processed.filter(v => !v.recipe);
  if (processed.length === 0) return null;
  const moved = spectrum.reference.map((by, d) => ({ by, d })).filter(r => Math.abs(r.by) >= 0.0005);
  return (
    <section className="block">
      <RadioGroup
        className="radios"
        value={touched ? "" : (spectrum.versions[spectrum.shown]?.part ?? "")}
        onChange={part => {
          if (touched) discard();
          void attempt(run("spectrum.show_version", { spectrum: spectrum.id, part }));
        }}
        aria-label={t("versions.title")}
      >
        <h4>{t("versions.title")}</h4>
        {processed.map(v => (
          <Radio key={v.part} value={v.part} className="radio">
            <span className="radio-dot" aria-hidden="true" />
            {t(v.recipe ? "versions.own" : "versions.vendor")}
            {v.recipe ? null : <span className="small soft">{v.part}</span>}
          </Radio>
        ))}
      </RadioGroup>
      {vendor.length > 1 ? <p className="small soft">{t("versions.several", { n: vendor.length })}</p> : null}
      {moved.map(({ by, d }) => (
        <p key={d} className="small reference-now">
          {axisName(spectrum.axes[d]?.nucleus ?? null, "ppm")}{" "}
          {t("reference.now", { by: `${by > 0 ? "+" : ""}${ppm(by, 3)}`, basis: spectrum.reference_basis ?? "" })}
          <Button
            look="quiet"
            small
            onPress={() =>
              void attempt(
                run("spectrum.reference", { spectrum: spectrum.id, dimension: d, from: by, to: 0, linked: true }),
              )
            }
          >
            {t("reference.back")}
          </Button>
        </p>
      ))}
    </section>
  );
}

function Settings({ spectrum }: { spectrum: Spectrum }) {
  const t = useT();
  const { recipe, dimension, touched, failure, id } = useBench();
  const d = recipe?.dims[dimension];
  if (!recipe || !d || id !== spectrum.id) {
    return failure ? <p className="attention">{failure}</p> : <div aria-busy="true" />;
  }
  const two = recipe.dims.length === 2;
  return (
    <>
      <section className="block">
        <div className="row">
          <h4>{t("process.settings")}</h4>
          <Button look="quiet" small className="row-end" onPress={usualSettings}>
            {t("process.usual")}
          </Button>
        </div>
        <p className="small soft">{t("process.untouched")}</p>
        {/* From one spectrum of a series to the next there is nothing to process. */}
        {two && spectrum.axes[0]?.unit !== "row" ? (
          <ToggleButtonGroup
            className="segments"
            aria-label={t("process.axis")}
            disallowEmptySelection
            selectedKeys={[String(dimension)]}
            onSelectionChange={keys => setDimension(Number([...keys][0]))}
          >
            {[1, 0].map(k => (
              <ToggleButton key={k} id={String(k)} className="segment">
                F{k + 1} {axisName(spectrum.axes[k]?.nucleus ?? null, spectrum.axes[k]?.unit ?? "ppm")}
              </ToggleButton>
            ))}
          </ToggleButtonGroup>
        ) : null}
      </section>
      <WindowBlock d={d} />
      <PhaseBlock d={d} spectrum={spectrum} dimension={dimension} two={two} />
      <BaselineBlock baseline={recipe.baseline} />
      {failure ? <p className="attention">{failure}</p> : null}
      <div className="workbench-end">
        <Button small isDisabled={!touched} onPress={discard}>
          {t("process.discard")}
        </Button>
        <Button small look="primary" isDisabled={!touched} onPress={() => void applySettings()}>
          {t("apply")}
        </Button>
      </div>
    </>
  );
}

const SHAPES: Record<Window["shape"], Window> = {
  none: { shape: "none" },
  exponential: { shape: "exponential", hz: 1 },
  gaussian: { shape: "gaussian", lb: -1, gb: 0.3 },
  sine: { shape: "sine", ssb: 2 },
  sine_squared: { shape: "sine_squared", ssb: 2 },
};

function WindowBlock({ d }: { d: DimRecipe }) {
  const t = useT();
  const signal = useBench(s => s.signal);
  const w = d.window;
  const set = (window: Window) => tryDimension(x => ({ ...x, window }), true);
  const measured = useBench(measuredPoints);
  const sizes = sizesFor(measured, d.size);
  return (
    <section className="block">
      <h4>{t("process.window")}</h4>
      <Choose
        label={t("process.window")}
        hideLabel
        value={w.shape}
        options={[
          { key: "none", text: t("process.none") },
          { key: "exponential", text: t("process.exponential") },
          { key: "gaussian", text: t("process.gaussian") },
          { key: "sine", text: t("process.sine") },
          { key: "sine_squared", text: t("process.sineSquared") },
        ]}
        onChange={shape => set(SHAPES[shape])}
      />
      {w.shape === "exponential" ? (
        <Dial
          label={t("process.lb")}
          hint={t("process.dial")}
          value={w.hz}
          onChange={hz => set({ ...w, hz })}
          digits={2}
          step={0.1}
          perPixel={0.05}
          min={0}
          max={500}
          unit="Hz"
        />
      ) : null}
      {w.shape === "gaussian" ? (
        <>
          <Dial
            label={t("process.lb")}
            hint={t("process.dial")}
            value={w.lb}
            onChange={lb => set({ ...w, lb })}
            digits={2}
            step={0.1}
            perPixel={0.05}
            min={-200}
            max={0}
            unit="Hz"
          />
          <Dial
            label={t("process.gb")}
            hint={t("process.dial")}
            value={w.gb}
            onChange={gb => set({ ...w, gb })}
            digits={2}
            step={0.01}
            perPixel={0.005}
            min={0.01}
            max={1}
          />
        </>
      ) : null}
      {w.shape === "sine" || w.shape === "sine_squared" ? (
        <Dial
          label={t("process.ssb")}
          hint={t("process.dial")}
          value={w.ssb < 2 ? 1 : w.ssb}
          onChange={ssb => set({ ...w, ssb: ssb < 2 ? (ssb < w.ssb ? 0 : 2) : ssb })}
          digits={1}
          step={1}
          perPixel={0.05}
          min={1}
          max={64}
        />
      ) : null}
      {signal ? <SignalPicture signal={signal} /> : <div className="signal-picture" />}
      <div className="row">
        <Choose
          label={t("process.size")}
          value={String(d.size)}
          options={sizes.map(n => ({ key: String(n), text: count(n) }))}
          onChange={n => tryDimension(x => ({ ...x, size: Number(n) }))}
        />
      </div>
      {measured !== null ? <p className="small soft">{t("process.measured", { n: measured })}</p> : null}
    </section>
  );
}

/** The recorded signal as it enters the transform, the unweighted one behind it, and the window as a line. */
function SignalPicture({ signal }: { signal: RecordedSignal }) {
  const t = useT();
  const canvas = useRef<HTMLCanvasElement>(null);
  const { width, height, ratio } = useSize(canvas);
  const colours = useColours();
  useLayoutEffect(() => {
    const element = canvas.current;
    const context = element?.getContext("2d");
    if (!element || !context || width === 0) return;
    element.width = Math.round(width * ratio);
    element.height = Math.round(height * ratio);
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    const n = signal.columns;
    const [px, py] = [(c: number) => (c / (n - 1)) * width, (v: number) => height / 2 - v * (height / 2 - 2)];
    const band = (values: Float32Array, colour: string) => {
      context.strokeStyle = colour;
      context.lineWidth = Math.max(1, width / n);
      context.beginPath();
      for (let c = 0; c < n; c++) {
        const [low, high] = [values[2 * c] ?? 0, values[2 * c + 1] ?? 0];
        context.moveTo(px(c), py(low) + 0.4);
        context.lineTo(px(c), py(high) - 0.4);
      }
      context.stroke();
    };
    band(signal.before, colours.rule);
    band(signal.after, colours.sea);
    context.strokeStyle = colours.mark;
    context.lineWidth = 1.5;
    context.beginPath();
    for (let c = 0; c < n; c++) context.lineTo(px(c), py(signal.window[c] ?? 0));
    context.stroke();
  });
  return (
    <canvas
      ref={canvas}
      className="signal-picture"
      role="img"
      aria-label={t("process.signal", { seconds: signal.seconds.toFixed(signal.seconds < 0.1 ? 3 : 2) })}
      title={t("process.signal", { seconds: signal.seconds.toFixed(signal.seconds < 0.1 ? 3 : 2) })}
    />
  );
}

function PhaseBlock({
  d,
  spectrum,
  dimension,
  two,
}: {
  d: DimRecipe;
  spectrum: Spectrum;
  dimension: number;
  two: boolean;
}) {
  const t = useT();
  const pivots = useBench(s => s.pivots);
  const magnitudeOnly = useBench(s => s.magnitudeOnly);
  const data = useBench(s => s.data);
  const axis = data?.axes[dimension] ?? null;
  const known = spectrum.axes[dimension];
  // Before the first preview the axis of the version in use has to do; both cover the same range.
  const first = axis ? axis.first : (known?.first ?? 0) + (spectrum.reference[dimension] ?? 0);
  const length = axis
    ? axis.step * axis.size
    : ((known?.last ?? 0) - (known?.first ?? 0)) * (1 + 1 / (known?.size ?? 1));
  const by = (degrees: number) => tryDimension(x => ({ ...x, phase0: turned(x.phase0 + degrees) }));
  return (
    <section className="block">
      <h4>{t("process.phase")}</h4>
      <PhaseDoubt spectrum={spectrum} />
      {magnitudeOnly ? (
        <p className="small soft">{t("process.magnitudeOnly")}</p>
      ) : two ? (
        <Checkbox
          className="check"
          isSelected={d.magnitude}
          onChange={magnitude => tryDimension(x => ({ ...x, magnitude }))}
        >
          <span className="check-box" aria-hidden="true" />
          {t("process.magnitude")}
        </Checkbox>
      ) : null}
      {d.magnitude ? null : (
        <>
          <Dial
            label="PH0"
            hint={t("process.dial")}
            value={d.phase0}
            onChange={v => tryDimension(x => ({ ...x, phase0: turned(v) }))}
            step={1}
            perPixel={0.5}
            unit="°"
          />
          <Dial
            label="PH1"
            hint={t("process.dial")}
            value={d.phase1}
            onChange={phase1 => tryDimension(x => ({ ...x, phase1 }))}
            step={1}
            perPixel={1}
            unit="°"
          />
          <Dial
            label={t("process.pivot")}
            hint={t("process.dial")}
            value={first + d.pivot * length}
            onChange={v => setPivot(dimension, (v - first) / length)}
            digits={2}
            step={0.1}
            perPixel={Math.abs(length) / 600}
            unit="ppm"
          />
          <div className="choices">
            <Button small onPress={() => by(-90)}>
              −90°
            </Button>
            <Button small onPress={() => by(90)}>
              +90°
            </Button>
            <Button small onPress={() => by(180)}>
              180°
            </Button>
          </div>
          <div className="choices">
            <Button small onPress={() => void phaseAutomatically()}>
              {t("process.auto")}
            </Button>
            <Button small look="quiet" onPress={() => setPivot(dimension, pivots[dimension] ?? 0)}>
              {t("process.pivotTop")}
            </Button>
          </div>
        </>
      )}
    </section>
  );
}

/** What the app thinks of the phase it found: of the version in use, or of the one just tried. */
function PhaseDoubt({ spectrum }: { spectrum: Spectrum }) {
  const t = useT();
  const { doubt, note, touched } = useBench();
  const used = spectrum.versions.find(v => v.recipe)?.doubt ?? null;
  const now = touched ? doubt : (used ?? doubt);
  const block = useRef<HTMLDivElement>(null);
  // Whoever comes from the notice at the spectrum should not have to look for this.
  // biome-ignore lint/correctness/useExhaustiveDependencies: once for each spectrum, not whenever the doubt changes
  useEffect(() => {
    // the braces matter: newer browsers return a promise here, which is no clean-up
    block.current?.closest("section")?.scrollIntoView({ block: "nearest" });
  }, [spectrum.id]);
  if (!now) return touched && note ? <p className="small soft">{said(note)}</p> : null;
  return (
    <div className="phase-doubt" ref={block}>
      <p className="small attention">{said(now)}</p>
      {!touched && used ? (
        <Button small onPress={() => void keepPhase(spectrum)}>
          {t("process.phaseKeep")}
        </Button>
      ) : null}
    </div>
  );
}

const BASELINES: Record<Baseline["method"], Baseline> = {
  none: { method: "none" },
  polynomial: { method: "polynomial", order: 5 },
  smooth: { method: "smooth", stiffness: 1e5 },
};

function BaselineBlock({ baseline }: { baseline: Baseline }) {
  const t = useT();
  const set = (next: Baseline) => tryOut(r => ({ ...r, baseline: next }));
  return (
    <section className="block">
      <h4>{t("process.baseline")}</h4>
      <Choose
        label={t("process.baseline")}
        hideLabel
        value={baseline.method}
        options={[
          { key: "none", text: t("process.none") },
          { key: "polynomial", text: t("process.polynomial") },
          { key: "smooth", text: t("process.smooth") },
        ]}
        onChange={method => set(BASELINES[method])}
      />
      {baseline.method === "polynomial" ? (
        <Dial
          label={t("process.order")}
          hint={t("process.dial")}
          value={baseline.order}
          onChange={order => set({ ...baseline, order: Math.round(order) })}
          digits={0}
          step={1}
          perPixel={0.05}
          min={0}
          max={15}
        />
      ) : null}
      {baseline.method === "smooth" ? (
        <Dial
          label={t("process.stiffness")}
          hint={t("process.dial")}
          value={Math.log10(baseline.stiffness)}
          onChange={v => set({ ...baseline, stiffness: 10 ** v })}
          digits={1}
          step={0.1}
          perPixel={0.02}
          min={1}
          max={9}
        />
      ) : null}
    </section>
  );
}
