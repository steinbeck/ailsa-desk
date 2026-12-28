/** The panel beside the plots: everything that is about one spectrum. */
import { Tab, TabList, TabPanel, Tabs } from "react-aria-components";
import type { Spectrum } from "../generated/Spectrum";
import { useT } from "../i18n";
import { openPanel, type Panel, useViews } from "../spectrum/views";
import { About } from "./About";
import { IntegralsPanel } from "./Integrals";
import { Processing } from "./Processing";
import { Signals } from "./Signals";

const PANELS: readonly Panel[] = ["signals", "integrals", "process", "about"];

export function Workbench({ spectrum }: { spectrum: Spectrum }) {
  const t = useT();
  const panel = useViews(s => s.panel);
  if (!panel) return null;
  return (
    <aside className="workbench" aria-label={t("panel.title", { spectrum: spectrum.label })}>
      <Tabs className="workbench-tabs" selectedKey={panel} onSelectionChange={key => openPanel(key as Panel)}>
        <TabList aria-label={t("panel.title", { spectrum: spectrum.label })} className="workbench-list">
          {PANELS.map(p => (
            <Tab key={p} id={p} className="workbench-tab">
              {t(`panel.${p}`)}
            </Tab>
          ))}
        </TabList>
        <TabPanel id="signals" className="workbench-panel">
          <Signals spectrum={spectrum} />
        </TabPanel>
        <TabPanel id="integrals" className="workbench-panel">
          <IntegralsPanel spectrum={spectrum} />
        </TabPanel>
        <TabPanel id="process" className="workbench-panel">
          <Processing spectrum={spectrum} />
        </TabPanel>
        <TabPanel id="about" className="workbench-panel">
          <About spectrum={spectrum} />
        </TabPanel>
      </Tabs>
    </aside>
  );
}
