/**
 * What is to be said about the person's file: why it cannot be written, or that a second one was made. A strip below the top
 * bar, because a sentence with two file names does not fit beside the name of the project.
 */
import { useState } from "react";
import { saveAs, saveOverProtection } from "../core/actions";
import { useProject } from "../core/project";
import { said, useT } from "../i18n";
import { Button } from "../parts";
import { Icon } from "../parts/icons";

export function SaveNews() {
  const t = useT();
  const saved = useProject(s => s.saved);
  // Read once is enough, until there is something else to say.
  const [read, setRead] = useState<string | null>(null);
  const text = saved?.problem ? said(saved.problem) : null;
  if (!saved || !text || (saved.up_to_date && read === text)) return null;
  return (
    <section className="visitor" role="alert" data-saving={saved.up_to_date ? "news" : "failed"}>
      <p className="selectable">{text}</p>
      <div className="visitor-answer">
        {saved.up_to_date ? (
          <Button look="quiet" small aria-label={t("close")} onPress={() => setRead(text)}>
            <Icon name="close" />
          </Button>
        ) : (
          <Button onPress={() => void saveAs()}>{t("save.as")}</Button>
        )}
        {saved.protected ? (
          <Button onPress={() => void saveOverProtection()}>{t("save.replaceProtected")}</Button>
        ) : null}
      </div>
    </section>
  );
}
