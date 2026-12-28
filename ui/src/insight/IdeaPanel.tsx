/** The field for a structure of one's own and what the entries say about it. */
import { useId } from "react";
import { hover } from "../core/selection";
import type { Against } from "../generated/Against";
import type { Idea } from "../generated/Idea";
import { ppm, said, useT } from "../i18n";
import { Editor } from "../molecule/Editor";
import { asStructure, fromCandidate, NOTHING } from "../molecule/edits";
import { Button } from "../parts";
import { forgetIdea, testIdea, useIdea } from "./idea";
import { hasSignal, showSignal } from "./signal";
import "./insight.css";

export function IdeaPanel() {
  const t = useT();
  const id = useId();
  const { text, drawing, idea, busy, failure } = useIdea();
  const drawn = drawing !== null && drawing.atoms.length > 0;
  return (
    <section className="idea" aria-label={t("idea.title")}>
      <form
        className="idea-form"
        onSubmit={e => {
          e.preventDefault();
          void testIdea(drawing ? { mol: asStructure(drawing) } : { text });
        }}
      >
        <label htmlFor={id}>{t("idea.title")}</label>
        <input
          id={id}
          className="field idea-field"
          value={drawing ? "" : text}
          placeholder={t(drawing ? "idea.drawnBelow" : "idea.placeholder")}
          disabled={drawing !== null}
          autoComplete="off"
          spellCheck={false}
          onChange={e => useIdea.setState({ text: e.target.value })}
        />
        <Button
          isDisabled={busy}
          aria-expanded={drawing !== null}
          // What was tested last is the best start for the next idea.
          onPress={() => useIdea.setState({ drawing: drawing ? null : idea ? fromCandidate(idea.structure) : NOTHING })}
        >
          {t(drawing ? "idea.write" : "idea.draw")}
        </Button>
        <Button type="submit" isDisabled={!(drawing ? drawn : text.trim()) || busy}>
          {t(busy ? "idea.testing" : "idea.test")}
        </Button>
        {idea || failure || drawn ? (
          <Button look="quiet" onPress={forgetIdea}>
            {t("idea.away")}
          </Button>
        ) : null}
      </form>
      {drawing ? (
        <Editor
          kind="structure"
          label={t("idea.title")}
          value={drawing}
          onChange={next => useIdea.setState({ drawing: next })}
        />
      ) : null}
      <div aria-live="polite" aria-busy={busy}>
        {failure ? <p className="attention">{failure}</p> : null}
        {idea ? <Answer idea={idea} /> : null}
      </div>
    </section>
  );
}

function Answer({ idea }: { idea: Idea }) {
  const t = useT();
  const { structure: s, against, verdict } = idea;
  const place = s.rank > 0 ? t("idea.place", { n: s.rank, m: idea.total }) : t("idea.among", { m: idea.total });
  const words = {
    among: place,
    fits: t("idea.fits"),
    excluded: t("idea.excluded", { n: idea.at_least }),
    other_atoms: t("idea.otherAtoms"),
    unknown: t("idea.unknown"),
  }[verdict];
  return (
    <div className="idea-answer" data-verdict={verdict}>
      <p>
        <strong>{words}</strong>
      </p>
      {idea.differences.length > 0 ? (
        <ul>
          {idea.differences.map(d => (
            <li key={d.en}>{said(d)}</li>
          ))}
        </ul>
      ) : null}
      {against.map((group, i) => (
        <div key={group.map(a => a.id ?? a.text.en).join()}>
          {i > 0 ? <p className="small soft">{t("idea.or")}</p> : null}
          <ul className="against">
            {group.map(a => (
              <Entry key={a.id ?? a.text.en} entry={a} />
            ))}
          </ul>
        </div>
      ))}
      {verdict === "excluded" ? (
        <p className="small soft">{t(idea.complete ? "idea.either" : "idea.notShortest", { n: idea.at_least })}</p>
      ) : null}
      {s.mean !== null ? <Fit idea={idea} mean={s.mean} /> : null}
    </div>
  );
}

/** An excluded structure that fits the shifts better than all candidates casts doubt on the entries. */
function Fit({ idea, mean }: { idea: Idea; mean: number }) {
  const t = useT();
  const first = idea.first_mean;
  const lowest = idea.lowest_mean;
  const better = idea.verdict === "excluded" && lowest !== null && mean < lowest - 0.05;
  if (first === null || idea.verdict === "among") return null;
  return (
    <p className={better ? "attention" : "small soft"}>
      {better
        ? t("idea.better", { mean: ppm(mean, 1), lowest: ppm(lowest, 1) })
        : t("idea.shifts", { mean: ppm(mean, 1), first: ppm(first, 1) })}
    </p>
  );
}

function Entry({ entry }: { entry: Against }) {
  const t = useT();
  const { id, bonds, reach } = entry;
  const allowed = reach ? (reach[0] === reach[1] ? `${reach[0]}` : `${reach[0]}–${reach[1]}`) : "";
  return (
    <li onPointerEnter={() => hover(id)} onPointerLeave={() => hover(null)}>
      <span>{said(entry.text)}</span>
      {reach ? (
        <span className="soft small">
          {bonds === null ? t("idea.noProton") : t("idea.spans", { n: bonds, allowed })}
        </span>
      ) : null}
      {id && hasSignal(id) ? (
        <Button look="quiet" small onPress={() => showSignal(id)}>
          {t("idea.signal")}
        </Button>
      ) : null}
    </li>
  );
}
