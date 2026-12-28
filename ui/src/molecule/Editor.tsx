/**
 * Draws a fragment or a whole structure, with the mouse or with keys alone. It stands for itself: a value goes in, every
 * change comes out, and it keeps its own undo. In a fragment much may stay open: hydrogens, hybridisation, element, bond.
 */
import { type KeyboardEvent, type PointerEvent, type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { ToggleButton, ToggleButtonGroup, Toolbar, Tooltip, TooltipTrigger } from "react-aria-components";
import { request } from "../core/client";
import { subscript } from "../core/formula";
import { useProject } from "../core/project";
import type { FragmentAtom } from "../generated/FragmentAtom";
import type { Hybrid } from "../generated/Hybrid";
import { type Key, useT } from "../i18n";
import { Button, Disclose } from "../parts";
import { AtomPick } from "../parts/AtomPick";
import { Choose } from "../parts/Choose";
import { Icon } from "../parts/icons";
import { Beside, BOND, Bonds, Names, type Point } from "./draw";
import {
  ANY,
  AROMATIC,
  addAtom,
  addRing,
  connect,
  type Drawn,
  type DrawnAtom,
  exists,
  grow,
  LENGTH,
  overfull,
  type Place,
  pieces,
  remove,
  setAtom,
  setElement,
  setOrder,
  stepTo,
} from "./edits";
import { drawn, MARK_ANY } from "./Fragment";
import "./editor.css";

type Kind = "fragment" | "structure";
type Tool = "move" | "erase" | `atom:${string}` | `bond:${number}` | `ring:${number}` | "benzene";

const ELEMENTS = ["C", "N", "O", "S", "P", "F", "Cl", "Br", "I"];
const LETTERS: Record<string, string> = {
  c: "C",
  n: "N",
  o: "O",
  s: "S",
  p: "P",
  f: "F",
  l: "Cl",
  b: "Br",
  i: "I",
  "*": MARK_ANY,
};
const ARROWS: Record<string, Point> = {
  ArrowLeft: { x: -1, y: 0 },
  ArrowRight: { x: 1, y: 0 },
  ArrowUp: { x: 0, y: 1 },
  ArrowDown: { x: 0, y: -1 },
};
const ORDER_NAMES: Record<number, Key> = {
  1: "editor.single",
  2: "editor.double",
  3: "editor.triple",
  4: "editor.aromatic",
  0: "editor.anyBond",
};
const SCALE = BOND / LENGTH;
/** Smallest part of the plane that is shown, in units of the drawing. */
const [WIDTH, HEIGHT] = [400, 176];

type Box = readonly [number, number, number, number];

function boxAround(points: readonly Point[]): Box {
  const xs = points.map(p => p.x);
  const ys = points.map(p => p.y);
  const [x0, x1] = points.length > 0 ? [Math.min(...xs), Math.max(...xs)] : [0, 0];
  const [y0, y1] = points.length > 0 ? [Math.min(...ys), Math.max(...ys)] : [0, 0];
  const grown = Math.max(1, (x1 - x0 + 3 * BOND) / WIDTH, (y1 - y0 + 3 * BOND) / HEIGHT);
  const [w, h] = [WIDTH * grown, HEIGHT * grown];
  return [(x0 + x1 - w) / 2, (y0 + y1 - h) / 2, w, h];
}

const inside = ([x, y, w, h]: Box, p: Point) => p.x > x + 14 && p.x < x + w - 14 && p.y > y + 14 && p.y < y + h - 14;
const code = (place: Place) => ("atom" in place ? `a${place.atom}` : `b${place.bond}`);

function placeAt(target: EventTarget | null): Place | null {
  const text = target instanceof Element ? target.closest("[data-place]")?.getAttribute("data-place") : null;
  if (!text) return null;
  const n = Number(text.slice(1));
  return text.startsWith("a") ? { atom: n } : { bond: n };
}

interface Drag {
  from: number;
  start: Point;
  /** Where the pointer is, in the plane of the model; none until it has moved. */
  to: Point | null;
}

export function Editor({
  value,
  onChange,
  kind = "fragment",
  label,
}: {
  value: Drawn;
  onChange: (value: Drawn) => void;
  kind?: Kind;
  label: string;
}) {
  const t = useT();
  const [chosenTool, setTool] = useState<Tool>("bond:1");
  // In an empty area there is nothing to choose or erase, only something to begin.
  const tool = value.atoms.length === 0 && /^(move|erase)$/.test(chosenTool) ? "bond:1" : chosenTool;
  const [at, setAt] = useState<Place | null>(null);
  const [drag, setDrag] = useState<Drag | null>(null);
  const [history, setHistory] = useState<{ past: Drawn[]; future: Drawn[]; last: Drawn }>({
    past: [],
    future: [],
    last: value,
  });
  const [box, setBox] = useState<Box>(() => boxAround(onScreen(value)));
  const svg = useRef<SVGSVGElement>(null);
  const focusNext = useRef(false);

  // Something else was put in from outside: that can be undone as well.
  if (value !== history.last) {
    setHistory({ past: [...history.past, history.last], future: [], last: value });
    setBox(boxAround(onScreen(value)));
    setAt(null);
    // What came from elsewhere is looked at first and changed afterwards.
    if (value.atoms.length > 0) setTool("move");
  }

  const preview = useMemo(() => (drag?.to ? dragged(value, drag, drag.to, tool) : value), [value, drag, tool]);
  const names = useProject(s => s.entities);
  const signal = (atom: FragmentAtom) => {
    const known = atom.is ? names.get(atom.is) : undefined;
    return known?.type === "atom" ? known.label : null;
  };
  const drawing = useMemo(() => drawn(preview, kind), [preview, kind]);
  if (!drag && !drawing.points.every(p => inside(box, p))) setBox(boxAround(drawing.points));

  useEffect(() => {
    if (!focusNext.current) return;
    focusNext.current = false;
    const wanted = at ? `[data-place="${code(at)}"]` : "[data-place], [data-start]";
    svg.current?.querySelector<SVGElement>(wanted)?.focus();
  });

  /** `next` becomes the drawing and `place` the chosen part of it. */
  const commit = (next: Drawn, place: Place | null = at) => {
    setAt(exists(next, place) ? place : null);
    if (next === value) return;
    setHistory({ past: [...history.past.slice(-99), value], future: [], last: next });
    onChange(next);
  };
  const back = (redo: boolean) => {
    const [from, to] = redo ? [history.future, history.past] : [history.past, history.future];
    const next = from.at(-1);
    if (!next) return;
    const [less, more] = [from.slice(0, -1), [...to, value]];
    setHistory({ past: redo ? more : less, future: redo ? less : more, last: next });
    setAt(exists(next, at) ? at : null);
    onChange(next);
  };
  const lastAtom = (d: Drawn): Place => ({ atom: d.atoms.length - 1 });

  const apply = (target: Place | Point) => {
    const place = "atom" in target || "bond" in target ? target : null;
    const atom = place && "atom" in place ? place.atom : null;
    if (tool === "move") return commit(value, place);
    if (tool === "erase") return place ? commit(remove(value, place), null) : undefined;
    if (tool === "benzene" || tool.startsWith("ring:")) {
      const size = tool === "benzene" ? 6 : Number(tool.slice(5));
      return commit(bestRing(value, size, target, tool === "benzene", kind), place);
    }
    const what = tool.slice(5);
    if (tool.startsWith("atom:")) {
      if (atom !== null) return commit(setElement(value, atom, what), place);
      if (place) return commit(value, place);
      const next = addAtom(value, what, target as Point);
      return commit(next, lastAtom(next));
    }
    const order = Number(what);
    if (place && "bond" in place) return commit(setOrder(value, place.bond, order), place);
    const base = atom === null ? addAtom(value, "C", target as Point) : value;
    const next = grow(base, atom ?? base.atoms.length - 1, order);
    commit(next, lastAtom(next));
  };

  /** Undo works wherever the focus is in the editor. */
  const onUndoKey = (e: KeyboardEvent) => {
    const key = e.key.toLowerCase();
    if (!(e.metaKey || e.ctrlKey) || (key !== "z" && key !== "y")) return;
    e.preventDefault();
    focusNext.current = svg.current?.contains(e.target as Node) ?? false;
    back(key === "y" || e.shiftKey);
  };
  const onKeyDown = (e: KeyboardEvent) => {
    const key = e.key.toLowerCase();
    if (e.metaKey || e.ctrlKey) return;
    const act = (what: () => void) => {
      e.preventDefault();
      focusNext.current = true;
      what();
    };
    const here = exists(value, at) ? at : value.atoms.length > 0 ? { atom: 0 } : null;
    const arrow = ARROWS[e.key];
    if (e.key === "Enter" || e.key === " ") return act(() => apply(here ?? { x: 0, y: 0 }));
    if (!here) return;
    const atom = "atom" in here ? here.atom : null;
    if (arrow && e.altKey && atom !== null) {
      const { x, y } = value.atoms[atom] as DrawnAtom;
      return act(() => commit(setAtom(value, atom, { x: x + arrow.x * 0.15, y: y + arrow.y * 0.15 }), here));
    }
    if (arrow) return act(() => setAt(stepTo(value, here, arrow)));
    if (e.key === "Delete" || e.key === "Backspace") {
      return act(() => {
        const beside = value.bonds.find(b => atom !== null && (b.a === atom || b.b === atom));
        const next = beside && atom !== null ? (beside.a === atom ? beside.b : beside.a) : 0;
        commit(remove(value, here), { atom: atom !== null && next > atom ? next - 1 : next });
      });
    }
    const element = LETTERS[key];
    if (element && atom !== null && (element !== MARK_ANY || kind === "fragment")) {
      return act(() => commit(setElement(value, atom, element), here));
    }
    if (/^[0-4]$/.test(key)) {
      const order = Number(key);
      if (kind === "structure" && (order === ANY || order === AROMATIC)) return;
      if ("bond" in here) return act(() => commit(setOrder(value, here.bond, order), here));
      return act(() => {
        const next = grow(value, here.atom, order);
        commit(next, lastAtom(next));
      });
    }
  };

  const modelPoint = (e: PointerEvent): Point => {
    const to = svg.current?.getScreenCTM()?.inverse();
    const p = to ? new DOMPoint(e.clientX, e.clientY).matrixTransform(to) : { x: 0, y: 0 };
    return { x: p.x / SCALE, y: -p.y / SCALE };
  };
  const onPointerDown = (e: PointerEvent) => {
    if (e.button !== 0) return;
    const place = placeAt(e.target);
    if (!place || !("atom" in place) || tool === "erase" || tool === "benzene" || tool.startsWith("ring:")) return;
    svg.current?.setPointerCapture(e.pointerId);
    setDrag({ from: place.atom, start: modelPoint(e), to: null });
  };
  const onPointerMove = (e: PointerEvent) => {
    if (!drag) return;
    const to = modelPoint(e);
    if (drag.to || Math.hypot(to.x - drag.start.x, to.y - drag.start.y) > LENGTH * 0.3) setDrag({ ...drag, to });
  };
  const onPointerUp = (e: PointerEvent) => {
    if (e.button !== 0) return;
    if (!drag) return apply(placeAt(e.target) ?? modelPoint(e));
    setDrag(null);
    if (!drag.to) return apply({ atom: drag.from });
    const next = dragged(value, drag, drag.to, tool);
    commit(next, next.atoms.length > value.atoms.length ? lastAtom(next) : { atom: drag.from });
  };

  const full = value.atoms.map((_, i) => overfull(value, i));
  const parts = pieces(value);
  const chosen = exists(value, at) ? at : null;
  const first = chosen ?? (value.atoms.length > 0 ? { atom: 0 } : null);
  const nameOf = (place: Place) => {
    if ("bond" in place) {
      const bond = value.bonds[place.bond];
      const what = t(ORDER_NAMES[bond?.order ?? 1] ?? "editor.single");
      return t("editor.bondName", { what, a: (bond?.a ?? 0) + 1, b: (bond?.b ?? 0) + 1 });
    }
    const atom = value.atoms[place.atom] as DrawnAtom;
    const about = [
      atom.element === MARK_ANY ? t("editor.anyElement") : atom.element,
      atom.hydrogens.length > 0 ? t("editor.withHydrogens", { list: atom.hydrogens.join(", ") }) : null,
      atom.hybrid.map(superscript).join(", "),
      signal(atom),
      full[place.atom] ? t("editor.tooMany") : null,
    ];
    return t("editor.atomName", { n: place.atom + 1, what: about.filter(Boolean).join(", ") });
  };
  const area = (place: Place, shape: ReactNode) => (
    <g
      key={code(place)}
      role="button"
      className="place"
      data-place={code(place)}
      tabIndex={first && code(first) === code(place) ? 0 : -1}
      aria-label={nameOf(place)}
      aria-pressed={chosen !== null && code(chosen) === code(place)}
      onFocus={() => setAt(place)}
      // From a screen reader; the pointer has its own way.
      onClick={e => e.detail === 0 && apply(place)}
      onKeyDown={onKeyDown}
    >
      {shape}
    </g>
  );

  return (
    <div className="editor" role="group" aria-label={label} data-own-keys onKeyDown={onUndoKey}>
      <Tools kind={kind} tool={tool} onTool={setTool}>
        <Button
          look="quiet"
          small
          aria-label={t("undo")}
          hint={t("undo")}
          isDisabled={history.past.length === 0}
          onPress={() => back(false)}
        >
          <Icon name="undo" />
        </Button>
        <Button
          look="quiet"
          small
          aria-label={t("redo")}
          hint={t("redo")}
          isDisabled={history.future.length === 0}
          onPress={() => back(true)}
        >
          <Icon name="redo" />
        </Button>
        <Button
          look="quiet"
          small
          isDisabled={value.atoms.length < 2}
          onPress={() =>
            void request<FragmentAtom[]>("fragments.arrange", { atoms: value.atoms, bonds: value.bonds }).then(
              placed => {
                const atoms = value.atoms.map((a, i) => ({ ...a, x: placed[i]?.x ?? a.x, y: placed[i]?.y ?? a.y }));
                setBox(boxAround(onScreen({ atoms, bonds: value.bonds })));
                commit({ atoms, bonds: value.bonds });
              },
              () => {},
            )
          }
        >
          {t("editor.arrange")}
        </Button>
        <Button
          look="quiet"
          small
          isDisabled={value.atoms.length === 0}
          onPress={() => commit({ atoms: [], bonds: [] }, null)}
        >
          {t("editor.clear")}
        </Button>
      </Tools>
      <div className="editor-area">
        <svg
          ref={svg}
          className="editor-canvas"
          viewBox={box.map(v => v.toFixed(1)).join(" ")}
          role="group"
          aria-label={t("editor.area")}
          data-tool={tool.split(":")[0]}
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={onPointerUp}
          onPointerCancel={() => setDrag(null)}
        >
          {value.atoms.length === 0 ? (
            <g
              role="button"
              tabIndex={0}
              className="place"
              data-start
              aria-label={t("editor.empty")}
              onClick={e => e.detail === 0 && apply({ x: 0, y: 0 })}
              onKeyDown={onKeyDown}
            >
              <rect className="start-area" x={box[0] + 3} y={box[1] + 3} width={box[2] - 6} height={box[3] - 6} />
            </g>
          ) : null}
          {value.bonds.map((b, i) => {
            const [p, q] = [drawing.points[b.a] as Point, drawing.points[b.b] as Point];
            return area({ bond: i }, <path className="bond-area" d={`M${p.x} ${p.y}L${q.x} ${q.y}`} />);
          })}
          {value.atoms.map((atom, i) => {
            const p = drawing.points[i] as Point;
            return area(
              { atom: i },
              <>
                {full[i] ? <circle className="atom-outside" cx={p.x} cy={p.y} r="11" /> : null}
                <circle className="atom-area" data-lit={atom.is ? true : undefined} cx={p.x} cy={p.y} r="9" />
              </>,
            );
          })}
          <Bonds drawing={drawing} />
          <Names drawing={drawing} />
          <Beside drawing={drawing} className="atom-signals" texts={preview.atoms.map(signal)} />
        </svg>
        {value.atoms.length === 0 ? <p className="editor-start soft">{t("editor.start")}</p> : null}
      </div>
      <Details kind={kind} value={value} at={chosen} onChange={next => commit(next)} />
      <div className="editor-foot small">
        <p aria-live="polite" className="attention">
          {parts > 1
            ? t(kind === "fragment" ? "editor.pieces" : "editor.molecules", { n: parts })
            : full.some(Boolean)
              ? t("editor.overfull")
              : ""}
        </p>
        <Keys kind={kind} />
      </div>
    </div>
  );
}

const onScreen = (d: Drawn) => d.atoms.map(a => ({ x: a.x * SCALE, y: -a.y * SCALE }));

/** The drawing while something is dragged: an atom to another place, or a bond out of an atom. */
function dragged(d: Drawn, { from, start }: Drag, to: Point, tool: Tool): Drawn {
  const atom = d.atoms[from];
  if (!atom) return d;
  if (tool === "move") return setAtom(d, from, { x: atom.x + to.x - start.x, y: atom.y + to.y - start.y });
  const order = tool.startsWith("bond:") ? Number(tool.slice(5)) : 1;
  const target = d.atoms.findIndex(a => Math.hypot(a.x - to.x, a.y - to.y) < LENGTH * 0.4);
  if (target >= 0) return connect(d, from, target, order);
  const step = Math.PI / 12;
  const angle = Math.round(Math.atan2(to.y - atom.y, to.x - atom.x) / step) * step;
  return grow(d, from, order, tool.startsWith("atom:") ? tool.slice(5) : "C", angle);
}

/** In a whole structure the double bonds of a benzene ring go where they fit. */
function bestRing(d: Drawn, size: number, on: Place | Point, benzene: boolean, kind: Kind): Drawn {
  if (!benzene) return addRing(d, size, on, () => 1);
  if (kind === "fragment") return addRing(d, size, on, () => AROMATIC);
  const [one, other] = [0, 1].map(phase => addRing(d, size, on, k => 1 + ((k + phase) % 2))) as [Drawn, Drawn];
  const crowded = (x: Drawn) => x.atoms.filter((_, i) => overfull(x, i)).length;
  return crowded(other) < crowded(one) ? other : one;
}

const superscript = (h: Hybrid) => ({ sp: "sp", sp2: "sp²", sp3: "sp³" })[h];

function Tools({
  kind,
  tool,
  onTool,
  children,
}: {
  kind: Kind;
  tool: Tool;
  onTool: (tool: Tool) => void;
  children: ReactNode;
}) {
  const t = useT();
  const open = kind === "fragment";
  const one = (id: Tool, name: string, face: ReactNode) => (
    <TooltipTrigger key={id} delay={500}>
      <ToggleButton id={id} className="button quiet small" aria-label={name}>
        {face}
      </ToggleButton>
      <Tooltip className="popover hint" offset={6}>
        {name}
      </Tooltip>
    </TooltipTrigger>
  );
  const orders = open ? [1, 2, 3, AROMATIC, ANY] : [1, 2, 3];
  return (
    <Toolbar aria-label={t("editor.tools")} className="editor-tools">
      <ToggleButtonGroup
        aria-label={t("editor.tool")}
        className="editor-toolset"
        selectionMode="single"
        disallowEmptySelection
        selectedKeys={[tool]}
        onSelectionChange={keys => onTool([...keys][0] as Tool)}
      >
        {one("move", t("editor.move"), <ToolIcon d="M4 2.5v10l2.6-2.4 1.7 3.6 1.7-.8-1.7-3.5h3.5z" />)}
        {orders.map(o => one(`bond:${o}`, t(ORDER_NAMES[o] as Key), <BondIcon order={o} />))}
        {one("benzene", t("editor.benzene"), <RingIcon size={6} aromatic />)}
        {[6, 5, 4, 3].map(n => one(`ring:${n}`, t("editor.ring", { n }), <RingIcon size={n} />))}
        {one("erase", t("editor.erase"), <ToolIcon d="M5.5 12.5 2.8 9.8l6.4-6.4 4 4-5.1 5.1zM6 6.6l4 4M5.5 12.5H13" />)}
        {[...ELEMENTS, ...(open ? [MARK_ANY] : [])].map(e =>
          one(`atom:${e}`, e === MARK_ANY ? t("editor.anyElement") : e, <span aria-hidden="true">{e}</span>),
        )}
      </ToggleButtonGroup>
      <span className="editor-actions">{children}</span>
    </Toolbar>
  );
}

function ToolIcon({ d, dotted }: { d: string; dotted?: string }) {
  return (
    <svg className="icon" viewBox="0 0 16 16" aria-hidden="true">
      <path d={d} />
      {dotted ? <path d={dotted} strokeDasharray="1.8 2.2" /> : null}
    </svg>
  );
}

function BondIcon({ order }: { order: number }) {
  if (order === ANY) return <ToolIcon d="" dotted="M3 13 13 3" />;
  if (order === AROMATIC) return <ToolIcon d="M2.5 11.5l9-9" dotted="M5.5 13.5l8-8" />;
  return (
    <ToolIcon
      d={["", "M3 13 13 3", "M2 11.5l9.5-9.5M4.5 14 14 4.5", "M1.5 11l9-9M3.5 13l9-9M5.5 15l9-9"][order] ?? ""}
    />
  );
}

function RingIcon({ size, aromatic = false }: { size: number; aromatic?: boolean }) {
  const corners = Array.from({ length: size }, (_, k) => {
    const angle = (2 * Math.PI * (k + (size === 4 ? 0.5 : 0))) / size;
    return `${(8 + 6 * Math.sin(angle)).toFixed(1)} ${(8.4 - 6 * Math.cos(angle)).toFixed(1)}`;
  });
  return <ToolIcon d={`M${corners.join("L")}z`} {...(aromatic && { dotted: "M8 5.4a3 3 0 1 1-.01 0z" })} />;
}

/** What is known about the chosen atom or bond. */
function Details({
  kind,
  value,
  at,
  onChange,
}: {
  kind: Kind;
  value: Drawn;
  at: Place | null;
  onChange: (value: Drawn) => void;
}) {
  const t = useT();
  if (!at) {
    return <p className="editor-details small soft">{value.atoms.length > 0 ? t("editor.choose") : ""}</p>;
  }
  if ("bond" in at) {
    const bond = value.bonds[at.bond];
    const orders = kind === "fragment" ? [1, 2, 3, AROMATIC, ANY] : [1, 2, 3];
    return (
      <div className="editor-details">
        <h4>{t("editor.bondTitle", { a: (bond?.a ?? 0) + 1, b: (bond?.b ?? 0) + 1 })}</h4>
        <Choose
          label={t("editor.order")}
          value={String(bond?.order ?? 1)}
          options={orders.map(o => ({ key: String(o), text: t(ORDER_NAMES[o] as Key) }))}
          onChange={o => onChange(setOrder(value, at.bond, Number(o)))}
        />
      </div>
    );
  }
  const atom = value.atoms[at.atom] as DrawnAtom;
  const change = (next: Partial<DrawnAtom>) => onChange(setAtom(value, at.atom, next));
  return (
    <div className="editor-details">
      <h4>{t("editor.atomTitle", { n: at.atom + 1, element: atom.element === MARK_ANY ? "" : atom.element })}</h4>
      {kind === "structure" ? (
        <Several
          label={t("editor.charge")}
          single
          options={[-1, 0, 1].map(c => ({ key: String(c), text: c < 0 ? "−" : c > 0 ? "+" : "0" }))}
          value={[String(atom.charge ?? 0)]}
          onChange={([c]) => change({ charge: Number(c ?? 0) })}
        />
      ) : (
        <>
          <Several
            label={t("editor.hydrogens")}
            hint={atom.hydrogens.length === 0 ? t("editor.open") : ""}
            options={[0, 1, 2, 3].map(h => ({ key: String(h), text: h === 0 ? "0" : `H${h > 1 ? subscript(h) : ""}` }))}
            value={atom.hydrogens.map(String)}
            onChange={list => change({ hydrogens: list.map(Number).sort() })}
          />
          <Several
            label={t("editor.hybridisation")}
            hint={atom.hybrid.length === 0 ? t("editor.open") : ""}
            options={(["sp3", "sp2", "sp"] as const).map(h => ({ key: h, text: superscript(h) }))}
            value={atom.hybrid}
            onChange={list => change({ hybrid: list as Hybrid[] })}
          />
          <div className="editor-signal">
            <span className="choose-name">{t("editor.signal")}</span>
            <AtomPick
              label={t("editor.signal")}
              empty={t("editor.noSignal")}
              clearable
              value={atom.is ? [atom.is] : []}
              only={a =>
                (atom.element === MARK_ANY || a.element === atom.element) &&
                !value.atoms.some((other, i) => i !== at.atom && other.is === a.id)
              }
              onChange={([is]) => change({ is: is ?? null })}
            />
          </div>
        </>
      )}
    </div>
  );
}

function Several({
  label,
  hint,
  options,
  value,
  single = false,
  onChange,
}: {
  label: string;
  hint?: string;
  options: readonly { key: string; text: string }[];
  value: readonly string[];
  single?: boolean;
  onChange: (value: string[]) => void;
}) {
  return (
    <div className="several">
      <span className="choose-name" aria-hidden="true">
        {label}
      </span>
      <ToggleButtonGroup
        aria-label={label}
        className="segments"
        selectionMode={single ? "single" : "multiple"}
        disallowEmptySelection={single}
        selectedKeys={value}
        onSelectionChange={keys => onChange([...keys].map(String))}
      >
        {options.map(o => (
          <ToggleButton key={o.key} id={o.key} className="segment">
            {o.text}
          </ToggleButton>
        ))}
      </ToggleButtonGroup>
      {hint ? <span className="small soft">{hint}</span> : null}
    </div>
  );
}

function Keys({ kind }: { kind: Kind }) {
  const t = useT();
  const open = kind === "fragment";
  const lines: [string, Key][] = [
    ["← → ↑ ↓", "editor.keyGo"],
    ["↵", "editor.keyUse"],
    ["1 2 3", "editor.keyGrow"],
    [open ? "0 – 4" : "1 2 3", open ? "editor.keyOrder" : "editor.keyOrderPlain"],
    [open ? "C N O S P F L B I *" : "C N O S P F L B I", open ? "editor.keyElement" : "editor.keyElementPlain"],
    ["⌫", "editor.keyRemove"],
    ["⌥ + ← → ↑ ↓", "editor.keyMove"],
  ];
  return (
    <Disclose
      label={t("editor.keys")}
      button={
        <Button look="quiet" small>
          {t("editor.keys")}
        </Button>
      }
    >
      {() => (
        <dl className="editor-keys">
          {lines.map(([keys, what]) => (
            <div key={what}>
              <dt>{keys}</dt>
              <dd>{t(what)}</dd>
            </div>
          ))}
        </dl>
      )}
    </Disclose>
  );
}
