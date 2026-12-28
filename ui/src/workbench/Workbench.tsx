/** The panel beside the plots: everything that is about one spectrum. */
import type { Spectrum } from "../generated/Spectrum";
import { useT } from "../i18n";
import { Button } from "../parts";
import { Icon } from "../parts/icons";
import { openPanel, useViews } from "../spectrum/views";
import { Processing } from "./Processing";

export function Workbench({ spectrum }: { spectrum: Spectrum }) {
  const t = useT();
  const panel = useViews(s => s.panel);
  if (!panel) return null;
  return (
    <aside className="workbench" aria-label={t("panel.title", { spectrum: spectrum.label })}>
      <header className="workbench-head">
        <h3>{t(`panel.${panel}`)}</h3>
        <span className="soft">{spectrum.label}</span>
        <Button look="quiet" small aria-label={t("close")} onPress={() => openPanel(null)}>
          <Icon name="close" />
        </Button>
      </header>
      <Processing spectrum={spectrum} />
    </aside>
  );
}
