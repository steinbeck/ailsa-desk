/**
 * The cross table: a row for every atom that is observed, a column for every atom that carries protons. Each cell is the
 * place where a cross-peak would lie, so what is missing can be seen as well as what is there.
 */
import { type KeyboardEvent, useMemo, useRef, useState } from "react";
import { actionForKey, keyHint } from "../core/actionList";
import { run } from "../core/client";
import { attempt } from "../core/notice";
import { inOrder, useAll, useIsPast } from "../core/project";
import { hover, pick, useHoverLit, useLit } from "../core/selection";
import type { Atom } from "../generated/Atom";
import type { Link } from "../generated/Link";
import type { LinkStatus } from "../generated/LinkStatus";
import { ppm, said, tr, useT } from "../i18n";
import { isAmbiguous, partnersOf, TooManyMark, tooManyPartners } from "../panels/Atoms";
import { Button } from "../parts";

interface Cell {
  own: boolean;
  hmbc: Link | null;
  cosy: Link | null;
}

function usualReach(link: Link): boolean {
  return link.reach === null || link.reach[1] <= 3;
}

export function describeLink(link: Link): string {
  const status = tr(`links.${link.status}`);
  const further = usualReach(link) || !link.reach ? "" : `, ${tr("links.further", { n: link.reach[1] })}`;
  return `${status}${further}${isAmbiguous(link) ? `, ${tr("links.either")}` : ""}`;
}

export function LinksTable() {
  const t = useT();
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
        cell = { own: row === column, hmbc: null, cosy: null };
        map.set(key, cell);
      }
      return cell;
    };
    for (const link of links) {
      for (const a of link.a) {
        for (const b of link.b) {
          if (link.kind === "hmbc") at(a, b).hmbc = link;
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
  const picked = useLit();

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
    const link = cells.get(`${rows[r]?.id} ${columns[c]?.id}`)?.hmbc;
    if ((e.key === "Enter" || e.key === " ") && link) {
      e.preventDefault();
      pick(link.id);
      return;
    }
    // The keys of the actions for the picked correlation, here for the cell with the focus.
    const wanted = actionForKey(e, "correlation")?.id.match(/^link\.(used|held|rejected)$/)?.[1] as
      | LinkStatus
      | undefined;
    if (wanted && link) {
      e.preventDefault();
      void attempt(run("links.set", { links: [link.id], status: wanted }));
    } else if (wanted && rows[r] && columns[c] && rows[r] !== columns[c]) {
      e.preventDefault();
      void attempt(run("links.add", { kind: "hmbc", a: [rows[r].id], b: [columns[c].id], status: wanted }));
    }
  };

  const chosen = links.find(l => picked.has(l.id) && l.kind === "hmbc") ?? null;
  return (
    <div className="links">
      <div className="scroll">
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
                const many = tooManyPartners(c, partners);
                return (
                  <td key={c.id} className={`grid-foot ${many ? "attention" : ""}`}>
                    {partners.length || ""}
                    {many ? "!" : ""}
                  </td>
                );
              })}
            </tr>
          </tfoot>
        </table>
      </div>
      <TooManyMark atoms={columns} links={links} />
      <LinkBar link={chosen} />
    </div>
  );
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
  const parts: string[] = [];
  if (own) parts.push("HSQC");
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
      data-lit={(link && lit.has(link.id)) || undefined}
      data-cross={(!link && (lit.has(row.id) || lit.has(column.id))) || undefined}
      tabIndex={current ? 0 : -1}
      aria-label={name}
      title={name}
      onFocus={onFocus}
      onClick={() => link && pick(link.id)}
      onPointerEnter={() => hover(link?.id ?? null)}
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

/** The kind of line tells how certain a link is. */
export function LinkMark({ link, cosy, own = false }: { link: Link | null; cosy?: Link | null; own?: boolean }) {
  return (
    <svg viewBox="0 0 24 24" className="mark" aria-hidden="true">
      {own ? <path d="M3 21 L21 3" className="mark-own" /> : null}
      {cosy ? <path d="M4 21 H20" className="mark-cosy" data-status={cosy.status} /> : null}
      {link ? (
        <g
          data-status={link.status}
          data-far={!usualReach(link) || undefined}
          data-either={isAmbiguous(link) || undefined}
        >
          <rect x="5.5" y="3.5" width="13" height="13" rx="6.5" className="mark-hmbc" />
          {isAmbiguous(link) && link.status === "used" ? <circle cx="12" cy="10" r="3" className="mark-core" /> : null}
          {link.status === "rejected" ? <path d="M5 17 L19 3" className="mark-strike" /> : null}
        </g>
      ) : null}
    </svg>
  );
}

function LinkBar({ link }: { link: Link | null }) {
  const t = useT();
  const past = useIsPast();
  if (!link) return <Legend />;
  const set = (status: LinkStatus) => void attempt(run("links.set", { links: [link.id], status }));
  return (
    <div className="link-bar" role="toolbar" aria-label={t("stage.links")}>
      <LinkMark link={link} />
      <span>{describeLink(link)}</span>
      {said(link.basis) ? <span className="soft small">{said(link.basis)}</span> : null}
      <span className="link-actions" hidden={past}>
        <Button small isDisabled={link.status === "used"} onPress={() => set("used")} hint={keyHint("link.used")}>
          {t("links.use")}
        </Button>
        <Button small isDisabled={link.status === "held"} onPress={() => set("held")} hint={keyHint("link.held")}>
          {t("links.hold")}
        </Button>
        <Button
          small
          isDisabled={link.status === "rejected"}
          onPress={() => set("rejected")}
          hint={keyHint("link.rejected")}
        >
          {t("links.reject")}
        </Button>
        <Button
          small
          onPress={() =>
            void attempt(
              run("links.set", { links: [link.id], status: "used", reach: usualReach(link) ? [2, 4] : [2, 3] }),
            )
          }
        >
          {usualReach(link) ? t("links.reachFour") : t("links.reachUsual")}
        </Button>
      </span>
    </div>
  );
}

function Legend() {
  const t = useT();
  const sample = (status: LinkStatus, reach: [number, number] | null = null): Link => ({
    id: status,
    kind: "hmbc",
    peak: null,
    a: [],
    b: [],
    status,
    reach,
    basis: { en: "", de: "" },
    origin: { from: "human" },
  });
  return (
    <div className="link-bar small soft">
      {(["used", "held", "rejected"] as const).map(s => (
        <span key={s} className="legend">
          <LinkMark link={sample(s)} /> {t(`links.${s}`)}
        </span>
      ))}
      <span className="legend">
        <LinkMark link={sample("used", [2, 4])} /> {t("links.further", { n: 4 })}
      </span>
      <span className="legend">
        <LinkMark link={{ ...sample("used"), a: ["1", "2"] }} /> {t("links.either")}
      </span>
      <span className="legend">
        <LinkMark link={null} own /> HSQC
      </span>
      <span className="legend">
        <LinkMark link={null} cosy={sample("used")} /> COSY
      </span>
    </div>
  );
}
