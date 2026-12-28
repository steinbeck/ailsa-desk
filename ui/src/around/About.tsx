/** Who made what: LSD and its author first, then every component with its licence. */
import { useEffect, useMemo, useState } from "react";
import { Button as AriaButton, Disclosure, DisclosurePanel, Input, Label, SearchField } from "react-aria-components";
import { request } from "../core/client";
import { attempt } from "../core/notice";
import { shell } from "../core/transport";
import { useT } from "../i18n";
import { Button } from "../parts";
import { Window } from "../parts/Window";
import { rank } from "./findText";

interface Component {
  part: string;
  name: string;
  version: string | null;
  licence: string;
  home: string | null;
  texts: number[];
}
interface Licences {
  components: Component[];
  texts: string[];
}

export function AboutWindow() {
  const t = useT();
  return (
    <Window name="about" title={t("about.title")} size="text">
      <About />
    </Window>
  );
}

function About() {
  const t = useT();
  const [version, setVersion] = useState("");
  const [licences, setLicences] = useState<Licences | null>(null);
  useEffect(() => {
    void attempt(request<{ app: string }>("hello")).then(h => h && setVersion(h.app));
    void attempt(request<Licences | null>("about.licences")).then(setLicences);
  }, []);
  return (
    <div className="scroll window-body about">
      <section>
        <h3>LSD</h3>
        <p>{t("about.lsd")}</p>
        <p>
          <Link to="https://nuzillard.github.io/LSD/" />
        </p>
      </section>
      <section>
        <h3>
          Ailsa-Desk <span className="soft">{version}</span>
        </h3>
        <p>{t("about.app")}</p>
        <p>
          <Link to="https://github.com/steinbeck/ailsa-desk" />
        </p>
      </section>
      <section>
        <h3>{t("about.others")}</h3>
        <p>{t("about.chemistry")}</p>
        <p>{t("about.example")}</p>
        {licences ? <Components {...licences} /> : <p className="soft">{t("about.noList")}</p>}
      </section>
    </div>
  );
}

function Link({ to }: { to: string }) {
  return (
    <Button look="quiet" small className="link" onPress={() => shell.openExternal(to)}>
      {to.replace("https://", "")}
    </Button>
  );
}

function Components({ components, texts }: Licences) {
  const t = useT();
  const [text, setText] = useState("");
  const found = useMemo(() => rank(text, components, c => [c.name, c.licence, c.part]), [text, components]);
  return (
    <>
      <SearchField className="about-search" value={text} onChange={setText}>
        <Label className="visually-hidden">{t("about.search", { n: components.length })}</Label>
        <Input className="field" placeholder={t("about.search", { n: components.length })} />
      </SearchField>
      <ul className="components">
        {found.map(c => (
          <li key={`${c.part} ${c.name} ${c.version}`}>
            <Disclosure>
              {({ isExpanded }) => (
                <>
                  <AriaButton slot="trigger" className="component">
                    <span className="component-name">{c.name}</span>
                    <span className="soft">{c.version}</span>
                    <span className="small soft component-licence">{c.licence}</span>
                  </AriaButton>
                  <DisclosurePanel>
                    {isExpanded ? (
                      <div className="licence-text selectable">
                        {c.home ? <p>{c.home}</p> : null}
                        {c.texts.map(i => (
                          <pre key={i}>{texts[i]}</pre>
                        ))}
                      </div>
                    ) : null}
                  </DisclosurePanel>
                </>
              )}
            </Disclosure>
          </li>
        ))}
      </ul>
    </>
  );
}
