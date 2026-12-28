/** Says where a signal should lie; the axis and all spectra with the same nucleus follow. */
import { useEffect, useRef, useState } from "react";
import { Checkbox, Dialog, Popover } from "react-aria-components";
import { request, run } from "../core/client";
import { attempt } from "../core/notice";
import type { KnownSignal } from "../generated/KnownSignal";
import type { Spectrum } from "../generated/Spectrum";
import { ppm, useT } from "../i18n";
import { Button } from "../parts";
import { axisName } from "./AxisLine";
import { askNothing, useAsk } from "./ask";

export function ReferenceHere({ spectrum }: { spectrum: Spectrum }) {
  const t = useT();
  const ask = useAsk(s => (s.ask?.kind === "reference" && s.ask.spectrum === spectrum.id ? s.ask : null));
  const anchor = useRef<HTMLSpanElement>(null);
  if (!ask) return null;
  return (
    <>
      <span ref={anchor} className="ask-anchor" style={{ left: ask.x, top: ask.y }} />
      <Popover className="popover" triggerRef={anchor} isOpen onOpenChange={open => !open && askNothing()} offset={8}>
        <Dialog className="dialog" aria-label={t("reference.title")}>
          <ReferenceForm key={ask.at.join()} spectrum={spectrum} at={ask.at} />
        </Dialog>
      </Popover>
    </>
  );
}

function ReferenceForm({ spectrum, at }: { spectrum: Spectrum; at: readonly number[] }) {
  const t = useT();
  // The direct dimension first: it is the one people read off.
  const dimensions = at.map((_, d) => d).reverse();
  const homonuclear = at.length === 2 && spectrum.axes[0]?.nucleus === spectrum.axes[1]?.nucleus;
  const [wanted, setWanted] = useState<Record<number, string>>({});
  const [linked, setLinked] = useState(true);
  const number = (d: number) => Number((wanted[d] ?? "").replace(",", ".").replace("−", "-"));
  const chosen = dimensions.filter(d => (wanted[d] ?? "").trim() !== "" && Number.isFinite(number(d)));
  const save = async () => {
    // In a COSY both axes are the same nucleus: moving all of them once is enough.
    const list = homonuclear && linked ? chosen.slice(0, 1) : chosen;
    for (const d of list) {
      const args = { spectrum: spectrum.id, dimension: d, from: at[d] ?? 0, to: number(d), linked };
      if ((await attempt(run("spectrum.reference", args))) === null) return;
    }
    askNothing();
  };
  return (
    <form
      className="form"
      onSubmit={e => {
        e.preventDefault();
        void save();
      }}
    >
      <h3>{t("reference.title")}</h3>
      {dimensions.map((d, i) => (
        <AxisReference
          key={d}
          nucleus={spectrum.axes[d]?.nucleus ?? null}
          at={at[d] ?? 0}
          value={wanted[d] ?? ""}
          first={i === 0}
          onChange={text => setWanted(w => ({ ...w, [d]: text }))}
        />
      ))}
      <Checkbox className="check" isSelected={linked} onChange={setLinked}>
        <span className="check-box" aria-hidden="true" />
        {t("reference.linked")}
      </Checkbox>
      <div className="form-end">
        <Button look="quiet" onPress={askNothing}>
          {t("cancel")}
        </Button>
        <Button look="primary" type="submit" isDisabled={chosen.length === 0}>
          {t("reference.do")}
        </Button>
      </div>
    </form>
  );
}

function AxisReference({
  nucleus,
  at,
  value,
  first,
  onChange,
}: {
  nucleus: string | null;
  at: number;
  value: string;
  first: boolean;
  onChange: (text: string) => void;
}) {
  const t = useT();
  const [known, setKnown] = useState<KnownSignal[]>([]);
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (first) field.current?.focus();
  }, [first]);
  useEffect(() => {
    if (!nucleus) return;
    let current = true;
    request<KnownSignal[]>("reference.signals", { nucleus }).then(
      list => current && setKnown(list),
      () => {},
    );
    return () => {
      current = false;
    };
  }, [nucleus]);
  // Nobody means a signal far away; the order of the core (own solvent first) stays.
  const near = known.filter(k => Math.abs(k.ppm - at) <= (nucleus === "1H" ? 1 : 12)).slice(0, 6);
  return (
    <div className="reference-axis">
      <label className="line">
        <span className="line-label">
          {t("reference.lies", { axis: axisName(nucleus, "ppm"), at: ppm(at, nucleus === "1H" ? 3 : 2) })}
        </span>
        <input
          ref={field}
          className="field short"
          inputMode="decimal"
          value={value}
          onChange={e => onChange(e.target.value)}
          aria-label={t("reference.should", { axis: axisName(nucleus, "ppm") })}
        />
      </label>
      {near.length > 0 ? (
        <div className="choices">
          {near.map(k => (
            <Button key={`${k.of} ${k.ppm}`} small onPress={() => onChange(ppm(k.ppm))}>
              {k.of} {ppm(k.ppm)}
            </Button>
          ))}
        </div>
      ) : null}
    </div>
  );
}
