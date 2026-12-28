/** Access to AI services. Keys never go into the settings; see `docs/dev/interface.md`. */
import { useT } from "../i18n";

export function AiAccess() {
  const t = useT();
  return <p>{t("settings.aiText")}</p>;
}
