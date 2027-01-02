/** A program from outside waits for an answer. The question stays until it is answered or the program gives up. If somebody
    else is asking already, it comes after that. */
import { useTurn } from "../core/asking";
import { said, useT } from "../i18n";
import { Button } from "../parts";
import { admit, decline, useVisitors } from "./state";

export function VisitorQuestion() {
  const t = useT();
  const visitor = useVisitors(s => s.all.find(v => v.needs !== null));
  const mine = useTurn("visitor", visitor !== undefined);
  if (!visitor?.needs || !mine) return null;
  return (
    <section className="visitor" role="alert">
      <div>
        {said(visitor.needs.text)
          .split("\n")
          .map(line => (
            <p key={line}>{line}</p>
          ))}
        {visitor.needs.elsewhere ? <p>{said(visitor.needs.elsewhere)}</p> : null}
      </div>
      <div className="visitor-answer">
        <Button onPress={() => void admit(visitor)}>{t("outside.admit")}</Button>
        <Button look="quiet" onPress={() => void decline(visitor)}>
          {t("outside.decline")}
        </Button>
      </div>
    </section>
  );
}
