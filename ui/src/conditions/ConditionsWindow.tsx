/** The window with everything that is demanded beside the correlations. */
import { Tab, TabList, TabPanel, Tabs } from "react-aria-components";
import { openDialog, useStage } from "../core/stage";
import { useT } from "../i18n";
import { Window } from "../parts/Window";
import { useCounting } from "./data";
import { FragmentsPage } from "./FragmentsPage";
import { InputPage } from "./InputPage";
import { Now } from "./parts";
import { RulesPage } from "./RulesPage";
import { SearchPage } from "./SearchPage";
import "./conditions.css";

export const PAGES = ["rules", "fragments", "search", "input"] as const;
export type ConditionsPage = (typeof PAGES)[number];

const CONTENT: Record<ConditionsPage, () => React.JSX.Element | null> = {
  rules: RulesPage,
  fragments: FragmentsPage,
  search: SearchPage,
  input: InputPage,
};

export function ConditionsWindow() {
  const t = useT();
  const open = useStage(s => s.dialog === "conditions");
  return (
    <Window name="conditions" title={t("conditions.title")} size="large">
      {open ? <Pages /> : null}
    </Window>
  );
}

function Pages() {
  const t = useT();
  const page = useStage(s => s.page);
  useCounting();
  return (
    <Tabs
      orientation="vertical"
      className="settings"
      selectedKey={PAGES.find(p => p === page) ?? "rules"}
      onSelectionChange={key => openDialog("conditions", String(key))}
    >
      <div className="settings-pages conditions-side">
        <TabList aria-label={t("conditions.pages")}>
          {PAGES.map(p => (
            <Tab key={p} id={p}>
              {t(`conditions.${p}`)}
            </Tab>
          ))}
        </TabList>
        <Now />
      </div>
      {PAGES.map(p => {
        const Content = CONTENT[p];
        return (
          <TabPanel key={p} id={p} className="settings-page conditions-page">
            <Content />
          </TabPanel>
        );
      })}
    </Tabs>
  );
}
