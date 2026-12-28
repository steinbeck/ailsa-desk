/** All candidates at once: what is settled, what is open, and the measurement that would divide them best. */
import { useMemo } from "react";
import { useProject } from "../core/project";
import { hover, pick, pickMany } from "../core/selection";
import type { Atom } from "../generated/Atom";
import type { Next } from "../generated/Next";
import type { Shared } from "../generated/Shared";
import { count, ppm, useT } from "../i18n";
import { Structure } from "../molecule/Structure";
import { Button } from "../parts";
import { useShared } from "./compare";
import { hasSignal, showPlace, showSignal } from "./signal";
import "./insight.css";

export function SharedView() {
  const t = useT();
  const { shared, busy } = useShared();
  if (!shared) return <p className="soft">{t(busy ? "shared.busy" : "shared.none")}</p>;
  return (
    <div className="shared" aria-busy={busy}>
      <Settled shared={shared} />
      <NextTable shared={shared} />
    </div>
  );
}

function Settled({ shared }: { shared: Shared }) {
  const t = useT();
  const { drawing, bonds, candidates, complete } = shared;
  const open = useMemo(() => new Set(bonds.filter(b => !b.everywhere).map(b => `${b.a}-${b.b}`)), [bonds]);
  return (
    <section className="shared-settled">
      <figure>
        <Structure
          candidate={drawing}
          label={t("shared.drawing", { smiles: drawing.smiles })}
          open={open}
          maxScale={1.5}
        />
        <figcaption className="small soft">{t("shared.lines")}</figcaption>
      </figure>
      <div>
        <h3>{t("shared.title", { n: candidates })}</h3>
        <p>
          {t("shared.settled", { n: shared.settled })}
          {complete ? null : <span className="attention"> {t("shared.incomplete")}</span>}
        </p>
        {shared.rings.length > 0 ? (
          <>
            <h4>{t("shared.rings")}</h4>
            <ul className="shared-rings">
              {shared.rings.map(r => (
                <li key={r.size}>
                  <span>{t("shared.ring", { n: r.size })}</span>
                  <span className="share" aria-hidden="true">
                    <span style={{ width: `${(100 * r.candidates) / candidates}%` }} />
                  </span>
                  <span className="soft">{count(r.candidates)}</span>
                </li>
              ))}
            </ul>
          </>
        ) : null}
        {shared.open.length > 0 ? (
          <>
            <h4>{t("shared.open")}</h4>
            <ul className="shared-open">
              {shared.open.slice(0, 8).map(o => (
                <li key={o.id}>
                  <AtomName id={o.id} /> <span className="soft">{count(o.surroundings)}</span>
                </li>
              ))}
            </ul>
          </>
        ) : null}
      </div>
    </section>
  );
}

const atomOf = (id: string) => (s: { entities: ReadonlyMap<string, { type: string }> }) => {
  const entity = s.entities.get(id);
  return entity?.type === "atom" ? (entity as unknown as Atom) : null;
};

function AtomName({ id }: { id: string }) {
  const atom = useProject(atomOf(id));
  if (!atom) return null;
  return (
    <button
      type="button"
      className="plain-link"
      onClick={() => pick(id)}
      onPointerEnter={() => hover(id)}
      onPointerLeave={() => hover(null)}
    >
      {atom.label}
      {atom.shift !== null ? ` (${ppm(atom.shift)})` : ""}
    </button>
  );
}

function NextTable({ shared }: { shared: Shared }) {
  const t = useT();
  if (shared.next.length === 0) return null;
  return (
    <section aria-labelledby="shared-next">
      <h3 id="shared-next">{t("shared.next")}</h3>
      <p className="small soft">{t("shared.nextText")}</p>
      <table className="compare-table link-table">
        <thead>
          <tr>
            <th scope="col">{t("doubts.correlation")}</th>
            <th scope="col">{t("shared.against")}</th>
            <th scope="col" className="link-act">
              <span className="visually-hidden">{t("idea.signal")}</span>
            </th>
          </tr>
        </thead>
        <tbody>
          {shared.next.map(next => (
            <NextRow key={`${next.kind} ${next.a} ${next.b}`} next={next} of={shared.candidates} />
          ))}
        </tbody>
      </table>
    </section>
  );
}

function NextRow({ next, of }: { next: Next; of: number }) {
  const t = useT();
  const a = useProject(atomOf(next.a));
  const b = useProject(atomOf(next.b));
  const held = next.held.find(hasSignal);
  if (!a || !b) return null;
  return (
    <tr onPointerEnter={() => hover(held ?? next.a)} onPointerLeave={() => hover(null)}>
      <th scope="row">
        <button type="button" className="plain-link" onClick={() => pickMany([next.a, next.b])}>
          {next.kind.toUpperCase()} H-{b.label} – {a.label}
        </button>
        <span className="small soft">{t(next.held.length > 0 ? "shared.held" : "shared.unseen")}</span>
      </th>
      <td>
        {t("shared.drop", { n: next.against, m: of })}
        {next.depends > 0 ? <span className="small soft"> {t("shared.depends", { n: next.depends })}</span> : null}
      </td>
      <td className="link-act">
        <Button look="quiet" small onPress={() => (held ? showSignal(held) : showPlace(next.kind, a, b))}>
          {t(held ? "idea.signal" : "shared.look")}
        </Button>
      </td>
    </tr>
  );
}
