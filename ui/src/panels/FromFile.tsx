/** The structure that stood in the opened file, above the candidates and never mistaken for one of them. */
import { act } from "../core/actionList";
import { useFromFile } from "../core/fromFile";
import type { Idea } from "../generated/Idea";
import { said, useT } from "../i18n";
import { testIdea, useIdea } from "../insight/idea";
import { asStructure, fromCandidate } from "../molecule/edits";
import { Structure } from "../molecule/Structure";
import { Button, Disclose } from "../parts";
import { Icon } from "../parts/icons";

export function FromFile() {
  const t = useT();
  const { file, idea, failure } = useFromFile();
  if (failure) return <p className="small attention from-file">{failure}</p>;
  if (!file) return null;
  const serious = file.remarks.filter(r => r.serious);
  const rest = file.remarks.filter(r => !r.serious);
  const look = () => {
    const drawing = fromCandidate(file.structure);
    useIdea.setState({ drawing });
    act("idea.test");
    void testIdea({ mol: asStructure(drawing) });
  };
  return (
    <section className="candidate from-file" aria-label={t("fromFile.title")}>
      <div className="candidate-text small">
        <h3>{t("fromFile.title")}</h3>
        <Verdict idea={idea} />
        {idea?.verdict === "excluded" || idea?.verdict === "other_atoms" ? (
          <Button look="quiet" small onPress={look}>
            {t("fromFile.why")}
          </Button>
        ) : null}
        {serious.map(r => (
          <p key={r.text.en} className="attention from-file-warning">
            <Icon name="warning" /> <span>{said(r.text)}</span>
          </p>
        ))}
        {rest.length > 0 ? (
          <Disclose
            label={t("fromFile.remarks", { n: rest.length })}
            button={
              <Button look="quiet" small>
                {t("fromFile.remarks", { n: rest.length })}
              </Button>
            }
          >
            {() => (
              <ul className="small remarks">
                {rest.map(r => (
                  <li key={r.text.en}>{said(r.text)}</li>
                ))}
              </ul>
            )}
          </Disclose>
        ) : null}
      </div>
      <Structure
        candidate={file.structure}
        label={t("fromFile.name", { name: file.name, smiles: file.structure.smiles })}
      />
    </section>
  );
}

function Verdict({ idea }: { idea: Idea | null }) {
  const t = useT();
  if (!idea) return null;
  const { rank } = idea.structure;
  const words = {
    among: rank > 0 ? t("fromFile.place", { n: rank, m: idea.total }) : t("fromFile.among", { m: idea.total }),
    fits: t("fromFile.fits"),
    excluded: t("fromFile.excluded", { n: idea.at_least }),
    other_atoms: t("fromFile.otherAtoms"),
    unknown: t("idea.unknown"),
  }[idea.verdict];
  return <p className={idea.verdict === "excluded" ? "attention" : undefined}>{words}</p>;
}
