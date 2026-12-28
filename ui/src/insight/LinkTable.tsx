/** The correlations that differ between the structures side by side: bonds spanned in each of them. */
import { useState } from "react";
import { useProject } from "../core/project";
import { hover, pick, useHoverLit, useLit } from "../core/selection";
import type { Cell } from "../generated/Cell";
import type { Compared } from "../generated/Compared";
import type { LinkRow } from "../generated/LinkRow";
import { useT } from "../i18n";
import { Button } from "../parts";
import { hasSignal, showSignal } from "./signal";
import "./insight.css";

/** The structures by the names they have above the drawings. */
export function LinkTable({ compared, names }: { compared: Compared; names: readonly string[] }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const { links, alike } = compared;
  const strong = links.filter(l => l.separates);
  const shown = open ? links : strong;
  const more = links.length - strong.length;
  return (
    <section className="differing" aria-labelledby="differing">
      <h3 id="differing">{t("pair.title")}</h3>
      <p className="small soft">
        {strong.length > 0 ? t("pair.text") : t("pair.none")} {t("pair.alike", { n: alike })}
      </p>
      {shown.length > 0 ? (
        <table className="compare-table link-table">
          <thead>
            <tr>
              <th scope="col">{t("doubts.correlation")}</th>
              {names.map(name => (
                <th scope="col" key={name}>
                  {name}
                </th>
              ))}
              <th scope="col" className="link-act">
                <span className="visually-hidden">{t("idea.signal")}</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {shown.map(row => (
              <Row key={row.id} row={row} names={names} />
            ))}
          </tbody>
        </table>
      ) : null}
      {more > 0 ? (
        <p>
          <Button look="quiet" small aria-expanded={open} onPress={() => setOpen(!open)}>
            {open ? t("rounds.fold") : t("pair.more", { n: more })}
          </Button>
        </p>
      ) : null}
    </section>
  );
}

function Row({ row, names }: { row: LinkRow; names: readonly string[] }) {
  const t = useT();
  const lit = useLit().has(row.id);
  const near = useHoverLit().has(row.id);
  const snr = useProject(s => {
    const link = s.entities.get(row.id);
    const peak = link?.type === "link" && link.peak ? s.entities.get(link.peak) : undefined;
    return peak?.type === "peak" ? peak.snr : null;
  });
  return (
    <tr
      data-lit={lit || undefined}
      data-near={near || undefined}
      onPointerEnter={() => hover(row.id)}
      onPointerLeave={() => hover(null)}
    >
      <th scope="row">
        <button type="button" className="plain-link" onClick={() => pick(row.id)}>
          {row.text}
        </button>
        <span className="small soft">
          {row.status === "held" ? t("pair.held") : t("pair.used")}
          {snr ? `, ${t("pair.strength", { n: Math.round(snr) })}` : ""}
        </span>
      </th>
      {row.cells.map((cell, i) => (
        <td key={names[i]}>
          <Bonds cell={cell} />
        </td>
      ))}
      <td className="link-act">
        {hasSignal(row.id) ? (
          <Button look="quiet" small onPress={() => showSignal(row.id)}>
            {t("idea.signal")}
          </Button>
        ) : null}
      </td>
    </tr>
  );
}

/** Out of reach is said with a sign, not with colour alone. */
function Bonds({ cell }: { cell: Cell }) {
  const t = useT();
  const number = cell.bonds === null ? t("idea.noProton") : t("pair.bonds", { n: cell.bonds });
  if (cell.within) return <span>{number}</span>;
  return (
    <span>
      <strong className="attention">{cell.bonds === null ? number : `${number}!`}</strong>
      {cell.otherwise !== null ? (
        <span className="small soft"> {t("pair.otherwise", { n: cell.otherwise })}</span>
      ) : null}
    </span>
  );
}
