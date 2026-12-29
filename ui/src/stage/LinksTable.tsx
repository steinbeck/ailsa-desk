/**
 * The cross table: a row for every atom that is observed, a column for every atom that carries protons. Each cell is the
 * place where a cross-peak would lie, so what is missing can be seen as well as what is there.
 */
import { type KeyboardEvent, useEffect, useMemo, useRef, useState } from "react";
import { Radio, RadioGroup } from "react-aria-components";
import { create } from "zustand";
import { actionForKey } from "../core/actionList";
import { run } from "../core/client";
import { chosenLinks, judge } from "../core/links";
import { attempt } from "../core/notice";
import { inOrder, useAll, useProject } from "../core/project";
import { hover, pick, useHoverLit, useLit, useSelection } from "../core/selection";
import type { Atom } from "../generated/Atom";
import type { Link } from "../generated/Link";
import type { LinkKind } from "../generated/LinkKind";
import type { LinkStatus } from "../generated/LinkStatus";
import { ppm, useT } from "../i18n";
import { PartnerCount, partnersOf, partnerWords, TooManyMark, tooManyPartners, useSorted } from "../panels/Atoms";
import { describeLink, Legend, LinkBar, LinkMark } from "./LinkBar";
import { LinksList } from "./LinksList";

interface Cell {
  hmbc: Link | null;
  cosy: Link | null;
  /** The correlation over one bond, on the diagonal. */
  one: Link | null;
}

/** What a cell can hold, in the order in which clicks go through it. */
const inCell = (cell: Cell | null): Link[] => (cell ? [cell.hmbc, cell.cosy, cell.one].filter(l => l !== null) : []);

const useShown = create<{ as: "table" | "list"; kind: LinkKind | "all" }>(() => ({ as: "table", kind: "all" }));

/** The correlations as a cross table or as a list, with what can be done with the chosen ones below. */
export function Links() {
  const t = useT();
  const { as, kind } = useShown();
  const links = useAll("link");
  const entities = useProject(s => s.entities);
  const picked = useSelection(s => s.picked);
  const chosen = chosenLinks(picked, entities);
  const kinds = (["one_bond", "hmbc", "cosy"] as const).filter(k => links.some(l => l.kind === k));
  return (
    <div className="links">
      <div className="links-head">
        <RadioGroup
          className="segments small"
          aria-label={t("links.as")}
          orientation="horizontal"
          value={as}
          onChange={v => useShown.setState({ as: v as "table" | "list" })}
        >
          <Radio value="table" className="segment segment-radio">
            {t("links.asTable")}
          </Radio>
          <Radio value="list" className="segment segment-radio">
            {t("links.asList")}
          </Radio>
        </RadioGroup>
        {as === "list" && kinds.length > 1 ? (
          <RadioGroup
            className="segments small"
            aria-label={t("links.kinds")}
            orientation="horizontal"
            value={kind}
            onChange={v => useShown.setState({ kind: v as LinkKind | "all" })}
          >
            {(["all", ...kinds] as const).map(k => (
              <Radio key={k} value={k} className="segment segment-radio">
                {`${k === "all" ? t("links.all") : t(`kind.${k}`)} (${countOf(links, k)})`}
              </Radio>
            ))}
          </RadioGroup>
        ) : null}
      </div>
      <div className="scroll">
        {as === "list" && links.length > 0 ? <LinksList kind={kind === "all" ? null : kind} /> : <LinksTable />}
      </div>
      {chosen.length > 0 ? <LinkBar links={chosen} /> : <Legend />}
    </div>
  );
}

const countOf = (links: readonly Link[], kind: LinkKind | "all") =>
  kind === "all" ? links.length : links.filter(l => l.kind === kind).length;

function LinksTable() {
  const t = useT();
  const sorted = useSorted();
  const atoms = useAll("atom");
  const links = useAll("link");
  const rows = useMemo(
    () => inOrder(atoms).filter(a => a.element === "C" || links.some(l => l.a.includes(a.id))),
    [atoms, links],
  );
  const columns = useMemo(
    () =>
      inOrder(atoms).filter(
        a => Math.max(...a.hydrogens.allowed) > 0 && (a.element === "C" || a.proton_shifts.length > 0),
      ),
    [atoms],
  );
  const cells = useMemo(() => {
    const map = new Map<string, Cell>();
    const at = (row: string, column: string) => {
      const key = `${row} ${column}`;
      let cell = map.get(key);
      if (!cell) {
        cell = { hmbc: null, cosy: null, one: null };
        map.set(key, cell);
      }
      return cell;
    };
    for (const link of links) {
      for (const a of link.a) {
        for (const b of link.b) {
          if (link.kind === "hmbc") at(a, b).hmbc = link;
          if (link.kind === "one_bond") at(a, b).one = link;
          if (link.kind === "cosy") {
            at(a, b).cosy = link;
            at(b, a).cosy = link;
          }
        }
      }
    }
    return map;
  }, [links]);
  const [focus, setFocus] = useState<[number, number]>([0, 0]);
  const grid = useRef<HTMLTableElement>(null);
  // What was chosen elsewhere is brought into sight, and Tab leads there.
  const picked = useSelection(s => s.picked);
  // biome-ignore lint/correctness/useExhaustiveDependencies: only another choice moves the table, not every change of the case
  useEffect(() => {
    if (grid.current?.contains(document.activeElement)) return;
    const link = links.find(l => picked.has(l.id) || (l.peak !== null && picked.has(l.peak)));
    const [row, column] = [rows.findIndex(a => link?.a.includes(a.id)), columns.findIndex(a => link?.b.includes(a.id))];
    if (row < 0 || column < 0) return;
    setFocus([row, column]);
    grid.current
      ?.querySelector(`[data-cell="${row} ${column}"]`)
      ?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [picked]);

  if (rows.length === 0 || columns.length === 0) return <p className="empty soft">{t("links.none")}</p>;

  const move = (row: number, column: number) => {
    const next: [number, number] = [
      Math.max(0, Math.min(rows.length - 1, row)),
      Math.max(0, Math.min(columns.length - 1, column)),
    ];
    setFocus(next);
    grid.current?.querySelector<HTMLElement>(`[data-cell="${next[0]} ${next[1]}"]`)?.focus();
  };
  const onKeyDown = (e: KeyboardEvent) => {
    const [r, c] = focus;
    const steps: Record<string, [number, number]> = {
      ArrowUp: [r - 1, c],
      ArrowDown: [r + 1, c],
      ArrowLeft: [r, c - 1],
      ArrowRight: [r, c + 1],
      Home: [r, 0],
      End: [r, columns.length - 1],
    };
    const step = steps[e.key];
    if (step) {
      e.preventDefault();
      move(...step);
      return;
    }
    const here = inCell(cells.get(`${rows[r]?.id} ${columns[c]?.id}`) ?? null);
    if ((e.key === "Enter" || e.key === " ") && here.length > 0) {
      e.preventDefault();
      pickNext(here);
      return;
    }
    const { picked } = useSelection.getState();
    const link = here.find(l => picked.has(l.id)) ?? here[0];
    // The keys of the actions for the picked correlation, here for the cell with the focus.
    const wanted = actionForKey(e, "correlation")?.id.match(/^link\.(used|held|rejected)$/)?.[1] as
      | LinkStatus
      | undefined;
    if (wanted && link) {
      e.preventDefault();
      void judge([link], wanted);
    } else if (wanted && rows[r] && columns[c] && rows[r] !== columns[c]) {
      e.preventDefault();
      void attempt(run("links.add", { kind: "hmbc", a: [rows[r].id], b: [columns[c].id], status: wanted }));
    }
  };

  return (
    <>
      <table ref={grid} className="grid" role="grid" aria-label={t("links.tableLabel")} onKeyDown={onKeyDown}>
        <thead>
          <tr>
            <td />
            {columns.map(c => (
              <ColumnHead key={c.id} atom={c} />
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((row, r) => (
            <tr key={row.id}>
              <RowHead atom={row} />
              {columns.map((column, c) => (
                <GridCell
                  key={column.id}
                  cell={cells.get(`${row.id} ${column.id}`) ?? null}
                  row={row}
                  column={column}
                  place={`${r} ${c}`}
                  current={focus[0] === r && focus[1] === c}
                  onFocus={() => setFocus([r, c])}
                />
              ))}
            </tr>
          ))}
        </tbody>
        <tfoot>
          <tr>
            <th scope="row" className="grid-foot">
              {t("atoms.partners")}
            </th>
            {columns.map(c => {
              const partners = partnersOf(c.id, links);
              const { sure, doubtful } = sorted(partners);
              const many = tooManyPartners(c, sure);
              return (
                <td
                  key={c.id}
                  className={`grid-foot ${many ? "attention" : ""}`}
                  title={partnerWords(t, sure.length, doubtful.length, many) || undefined}
                >
                  <PartnerCount sure={sure.length} doubtful={doubtful.length} many={many} />
                </td>
              );
            })}
          </tr>
        </tfoot>
      </table>
      <TooManyMark atoms={columns} links={links} />
    </>
  );
}

/** One click chooses what is in a cell; where there are several, the next click takes the next one. */
function pickNext(here: readonly Link[]): void {
  const { picked } = useSelection.getState();
  const next = here[(here.findIndex(l => picked.has(l.id)) + 1) % here.length];
  if (next) pick(next.id);
}

function ColumnHead({ atom }: { atom: Atom }) {
  const lit = useLit().has(atom.id);
  const near = useHoverLit().has(atom.id);
  const shifts = atom.proton_shifts.map(s => ppm(s)).join(" ");
  return (
    <th scope="col" className="grid-column" data-lit={lit || undefined} data-near={near || undefined}>
      <button
        type="button"
        onClick={() => pick(atom.id)}
        onPointerEnter={() => hover(atom.id)}
        onPointerLeave={() => hover(null)}
      >
        <span>{shifts || (atom.shift === null ? atom.label : `H ${ppm(atom.shift, 1)}`)}</span>
      </button>
    </th>
  );
}

function RowHead({ atom }: { atom: Atom }) {
  const lit = useLit().has(atom.id);
  const near = useHoverLit().has(atom.id);
  return (
    <th scope="row" className="grid-row" data-lit={lit || undefined} data-near={near || undefined}>
      <button
        type="button"
        onClick={() => pick(atom.id)}
        onPointerEnter={() => hover(atom.id)}
        onPointerLeave={() => hover(null)}
      >
        {atom.shift === null ? atom.label : ppm(atom.shift)}
      </button>
    </th>
  );
}

function GridCell({
  cell,
  row,
  column,
  place,
  current,
  onFocus,
}: {
  cell: Cell | null;
  row: Atom;
  column: Atom;
  place: string;
  current: boolean;
  onFocus: () => void;
}) {
  const lit = useLit();
  const link = cell?.hmbc ?? null;
  const own = row.id === column.id;
  const here = inCell(cell);
  const parts: string[] = [];
  if (cell?.one) parts.push(`HSQC ${describeLink(cell.one)}`);
  else if (own) parts.push("HSQC");
  if (link) parts.push(`HMBC ${describeLink(link)}`);
  if (cell?.cosy) parts.push(`COSY ${describeLink(cell.cosy)}`);
  const name = `${row.shift === null ? row.label : ppm(row.shift)} / ${column.proton_shifts.map(s => ppm(s)).join(", ") || column.label}: ${parts.join("; ") || "–"}`;
  return (
    // biome-ignore lint/a11y/useKeyWithClickEvents: the table handles the keys for all its cells
    <td
      role="gridcell"
      className="grid-cell"
      data-cell={place}
      data-own={own || undefined}
      data-lit={here.some(l => lit.has(l.id)) || undefined}
      data-cross={(here.length === 0 && (lit.has(row.id) || lit.has(column.id))) || undefined}
      tabIndex={current ? 0 : -1}
      aria-label={name}
      title={name}
      onFocus={onFocus}
      onClick={() => pickNext(here)}
      onPointerEnter={() => hover(here[0]?.id ?? null)}
      onPointerLeave={() => hover(null)}
      onDoubleClick={() => {
        if (!link && !own)
          void attempt(run("links.add", { kind: "hmbc", a: [row.id], b: [column.id], status: "used" }));
      }}
    >
      <LinkMark link={link} cosy={cell?.cosy ?? null} own={own} />
    </td>
  );
}
