/** Help beside the work: the article for the place one is at, all others, the glossary, and a search over everything. */
import { useMemo, useState } from "react";
import { Input, Label, SearchField } from "react-aria-components";
import { createPortal } from "react-dom";
import { useStage } from "../core/stage";
import { shell } from "../core/transport";
import { useLanguage, useT } from "../i18n";
import { Button } from "../parts";
import { Icon } from "../parts/icons";
import { article, articles, find } from "./articles";
import { Markdown } from "./markdown";
import { closeHelp, followHelp } from "./state";

export function Help() {
  const name = useStage(s => s.help);
  return name === null ? null : <Panel name={name} />;
}

function Panel({ name }: { name: string }) {
  const t = useT();
  const language = useLanguage(s => s.language);
  const [query, setQuery] = useState("");
  const shown = article(language, name) ?? articles(language)[0];
  const found = useMemo(() => (query.trim() ? find(language, query) : null), [language, query]);
  const follow = (to: string) => {
    setQuery("");
    followHelp(to, shell.openExternal);
  };
  if (!shown) return null;
  return createPortal(
    <aside
      className="help"
      // Can be read and left while a window is open. That keeps everything on the page out of reach, so help stands beside it.
      data-react-aria-top-layer="true"
      aria-label={t("help.title")}
      onKeyDown={e => {
        if (e.key !== "Escape") return;
        e.stopPropagation();
        closeHelp();
      }}
    >
      <div className="help-head">
        <SearchField className="help-search" value={query} onChange={setQuery}>
          <Label className="visually-hidden">{t("help.search")}</Label>
          <Input className="field" placeholder={t("help.search")} />
        </SearchField>
        <Button look="quiet" small aria-label={t("help.close")} onPress={closeHelp}>
          <Icon name="close" />
        </Button>
      </div>
      {found ? (
        <div className="scroll help-body" role="status">
          {found.terms.map(term => (
            <section key={term.id} className="help-term">
              <h3>{term.term}</h3>
              <p>{term.text}</p>
            </section>
          ))}
          <ul className="help-list">
            {found.articles.map(a => (
              <li key={a.name}>
                <button type="button" className="text-link" onClick={() => follow(`${a.name}.md`)}>
                  {a.title}
                </button>
              </li>
            ))}
          </ul>
          {found.terms.length + found.articles.length === 0 ? <p className="soft">{t("help.nothing")}</p> : null}
        </div>
      ) : (
        <div className="scroll help-body selectable" key={shown.name}>
          <h2 tabIndex={-1}>{shown.title}</h2>
          <Markdown blocks={shown.blocks} follow={follow} />
          <nav className="help-more" aria-label={t("help.all")}>
            <h3>{t("help.all")}</h3>
            <ul className="help-list">
              {articles(language)
                .filter(a => a !== shown)
                .map(a => (
                  <li key={a.name}>
                    <button type="button" className="text-link" onClick={() => follow(`${a.name}.md`)}>
                      {a.title}
                    </button>
                  </li>
                ))}
            </ul>
          </nav>
        </div>
      )}
    </aside>,
    document.body,
  );
}
