/** What is assumed beside the correlations, and what the result would be without it, counted on request. */
import { useEffect, useState } from "react";
import { useConditions, useCounting, useWords } from "../conditions/data";
import { Basis, Carries } from "../conditions/parts";
import { useProject } from "../core/project";
import { hover, pick } from "../core/selection";
import { openDialog } from "../core/stage";
import type { Named } from "../generated/Named";
import { said, useT } from "../i18n";
import { Button } from "../parts";
import "./insight.css";

export function AssumptionsSection() {
  const t = useT();
  const names = useConditions(s => s.names);
  const opened = useProject(s => s.opened);
  const byHand = useProject(s => s.live?.state.is === "by_hand");
  const [asked, setAsked] = useState(false);
  // biome-ignore lint/correctness/useExhaustiveDependencies: another project, another question
  useEffect(() => setAsked(false), [opened]);
  const atoms = useProject(s => [...s.entities.values()].some(e => e.type === "atom"));
  // The rule about bridgeheads is there from the start and may carry a lot: it is shown even if it is the only one.
  if (byHand || !atoms || names.length === 0) return null;
  return (
    <section aria-labelledby="assumptions">
      <h2 id="assumptions">{t("assumed.title")}</h2>
      <p className="small soft">{t("assumed.text")}</p>
      <ul className="assumed">
        {names.map(name => (
          <Item key={name.id} name={name} counted={asked} />
        ))}
      </ul>
      {asked ? <Counting /> : null}
      <p className="stability-act">
        {asked ? null : (
          <Button small onPress={() => setAsked(true)}>
            {t("assumed.count")}
          </Button>
        )}
        <Button look="quiet" small onPress={() => openDialog("conditions")}>
          {t("assumed.change")}
        </Button>
      </p>
    </section>
  );
}

/** Counts for as long as it is there, again after every change. */
function Counting() {
  useCounting();
  return null;
}

/** The bond of a C=O is half of the assumption; the other half is that the oxygen is sp2. */
function Whole({ id }: { id: string }) {
  const t = useT();
  const words = useWords();
  const together = useConditions(s => s.together.get(id));
  const without = useConditions(s => s.without.get(id));
  const counting = useConditions(s => s.counting);
  if (!together || together.without.structures === without?.structures) return null;
  return (
    <span className="carries small" data-old={counting || undefined}>
      {t("assumed.nor", { what: said(together.text) })}{" "}
      {words(together.without, { some: "assumed.some", more: "assumed.more", none: "assumed.none" })}
    </span>
  );
}

function Item({ name, counted }: { name: Named; counted: boolean }) {
  const entity = useProject(s => s.entities.get(name.id));
  const entry = entity?.type === "bond" || entity?.type === "rule" || entity?.type === "fragment" ? entity : null;
  return (
    <li>
      <span>
        {entry ? (
          <button
            type="button"
            className="plain-link"
            onClick={() => pick(entry.id)}
            onPointerEnter={() => hover(entry.id)}
            onPointerLeave={() => hover(null)}
          >
            {said(name.text)}
          </button>
        ) : (
          said(name.text)
        )}
        {entry ? <Basis basis={entry.basis} origin={entry.origin} /> : null}
      </span>
      {counted ? (
        <span className="assumed-without">
          <Carries id={name.id} />
          <Whole id={name.id} />
        </span>
      ) : null}
    </li>
  );
}
