/** All correlations one below the other: signal, atoms, state and where it comes from. Sorted by the head that is clicked. */
import { type KeyboardEvent, useEffect, useMemo, useRef, useState } from "react";
import { create } from "zustand";
import { actionForKey } from "../core/actionList";
import {
  COLUMNS,
  type Column,
  chosenLinks,
  grounds,
  judge,
  type Order,
  type Row,
  rowsOf,
  sorted,
  usualReach,
} from "../core/links";
import { useAll, useProject } from "../core/project";
import { hover, pick, pickMany, useHoverLit, useLit, useSelection } from "../core/selection";
import type { LinkKind } from "../generated/LinkKind";
import type { LinkStatus } from "../generated/LinkStatus";
import { ppm, useT } from "../i18n";
import { Icon } from "../parts/icons";
import { LinkMark } from "./LinkBar";

/** Kept while another view is on show. */
const useOrder = create<Order>(() => ({ by: "kind", down: false }));

const sortBy = (by: Column) => useOrder.setState(o => ({ by, down: o.by === by ? !o.down : false }));

export function LinksList({ kind }: { kind: LinkKind | null }) {
  const t = useT();
  const links = useAll("link");
  const entities = useProject(s => s.entities);
  const order = useOrder();
  const lit = useLit();
  const rows = useMemo(
    () =>
      sorted(
        rowsOf(
          links.filter(l => !kind || l.kind === kind),
          entities,
        ),
        order,
        entities,
      ),
    [links, entities, kind, order],
  );
  const [focus, setFocus] = useState<string | null>(null);
  const body = useRef<HTMLTableSectionElement>(null);
  const current = rows.some(r => r.link.id === focus) ? focus : (rows[0]?.link.id ?? null);
  // What was chosen in a spectrum or in the atom list is brought into sight.
  const first = rows.find(r => lit.has(r.link.id))?.link.id;
  useEffect(() => {
    if (first && !body.current?.contains(document.activeElement))
      body.current?.querySelector(`[data-link="${first}"]`)?.scrollIntoView({ block: "nearest" });
  }, [first]);

  const go = (index: number, extend: boolean) => {
    const row = rows[Math.max(0, Math.min(rows.length - 1, index))];
    if (!row) return;
    setFocus(row.link.id);
    if (extend) pickMany([...useSelection.getState().picked, row.link.id]);
    body.current?.querySelector<HTMLElement>(`[data-link="${row.link.id}"]`)?.focus();
  };
  const onKeyDown = (e: KeyboardEvent) => {
    const at = rows.findIndex(r => r.link.id === current);
    const steps: Record<string, number> = {
      ArrowUp: at - 1,
      ArrowDown: at + 1,
      PageUp: at - 10,
      PageDown: at + 10,
      Home: 0,
      End: rows.length - 1,
    };
    const step = steps[e.key];
    const row = rows[at];
    if (step !== undefined) {
      e.preventDefault();
      go(step, e.shiftKey);
    } else if ((e.key === "Enter" || e.key === " ") && row) {
      e.preventDefault();
      pick(row.link.id, e.metaKey || e.ctrlKey ? "toggle" : "only");
    } else {
      const wanted = actionForKey(e, "correlation")?.id.match(/^link\.(used|held|rejected)$/)?.[1];
      if (!wanted || !row) return;
      e.preventDefault();
      // One of several that are chosen stands for all of them.
      const chosen = chosenLinks(useSelection.getState().picked, entities);
      void judge(chosen.some(l => l.id === row.link.id) ? chosen : [row.link], wanted as LinkStatus);
    }
  };
  return (
    <table className="link-list" role="grid" aria-multiselectable aria-label={t("links.listLabel")}>
      <thead>
        <tr>
          {COLUMNS.map(column => (
            <th
              key={column}
              scope="col"
              data-column={column}
              aria-sort={order.by === column ? (order.down ? "descending" : "ascending") : "none"}
            >
              <button type="button" onClick={() => sortBy(column)}>
                {t(`links.column.${column}`)}
                {order.by === column ? <Icon name={order.down ? "down" : "up"} /> : null}
              </button>
            </th>
          ))}
        </tr>
      </thead>
      <tbody ref={body} onKeyDown={onKeyDown}>
        {rows.map(row => (
          <LinkLine
            key={row.link.id}
            row={row}
            lit={lit.has(row.link.id)}
            current={row.link.id === current}
            onFocus={() => setFocus(row.link.id)}
          />
        ))}
      </tbody>
    </table>
  );
}

function LinkLine({ row, lit, current, onFocus }: { row: Row; lit: boolean; current: boolean; onFocus: () => void }) {
  const t = useT();
  const near = useHoverLit().has(row.link.id);
  const { link, at, snr, ends, origin } = row;
  const { reason, measured } = grounds(link);
  const why = [reason, measured].filter(Boolean).join("; ");
  return (
    <tr
      data-link={link.id}
      data-lit={lit || undefined}
      data-near={near || undefined}
      aria-selected={lit}
      tabIndex={current ? 0 : -1}
      onFocus={onFocus}
      onClick={e => pick(link.id, e.metaKey || e.ctrlKey ? "toggle" : "only")}
      onPointerEnter={() => hover(link.id)}
      onPointerLeave={() => hover(null)}
    >
      <th scope="row">{t(`kind.${link.kind}`)}</th>
      <td className="figures">{at ? at.map(v => ppm(v)).join(" / ") : t("links.noPeak")}</td>
      <td className="figures">{snr === null ? "" : Math.round(snr)}</td>
      <td>{ends}</td>
      <td>
        <LinkMark link={link} /> {t(`links.${link.status}`)}
        {usualReach(link) || !link.reach ? "" : `, ${t("links.upTo", { n: link.reach[1] })}`}
      </td>
      <td title={why}>
        {origin}
        {why ? <span className="soft small"> {why}</span> : null}
      </td>
    </tr>
  );
}
