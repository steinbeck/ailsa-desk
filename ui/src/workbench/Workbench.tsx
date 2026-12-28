/** The panel beside the plots: everything that is about one spectrum. */
import { Tab, TabList, TabPanel, Tabs } from "react-aria-components";
import { useProject } from "../core/project";
import type { Spectrum } from "../generated/Spectrum";
import { useT } from "../i18n";
import { openPanel, type Panel, useViews } from "../spectrum/views";
import { About } from "./About";
import { IntegralsPanel } from "./Integrals";
import { Processing } from "./Processing";
import { Scans } from "./Scans";
import { Signals } from "./Signals";

/** What there is to say depends on the kind of spectrum. */
function panelsOf(spectrum: Spectrum): readonly Panel[] {
  if (spectrum.axes[0]?.unit === "ppm" || spectrum.axes[0]?.unit === "s")
    return ["signals", "integrals", "process", "about"];
  return spectrum.kind === "mass_spectrum" ? ["signals", "scans", "about"] : ["signals", "about"];
}

export function Workbench({ spectrum }: { spectrum: Spectrum }) {
  const t = useT();
  const wanted = useViews(s => s.panel);
  const past = useProject(s => s.past !== null);
  if (!wanted) return null;
  // Settings are tried out on the present data.
  const panels = panelsOf(spectrum).filter(p => p !== "process" || !past);
  const panel = panels.includes(wanted) ? wanted : (panels[0] as Panel);
  return (
    <aside className="workbench" aria-label={t("panel.title", { spectrum: spectrum.label })}>
      <Tabs className="workbench-tabs" selectedKey={panel} onSelectionChange={key => openPanel(key as Panel)}>
        <TabList aria-label={t("panel.title", { spectrum: spectrum.label })} className="workbench-list">
          {panels.map(p => (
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
        <TabPanel id="scans" className="workbench-panel">
          <Scans spectrum={spectrum} />
        </TabPanel>
        <TabPanel id="about" className="workbench-panel">
          <About spectrum={spectrum} />
        </TabPanel>
      </Tabs>
    </aside>
  );
}
