/** Everything that can leave the app from the report. The same actions stand in the menu and in the search for actions. */
import { Menu, MenuItem, MenuTrigger, Popover } from "react-aria-components";
import { actionOf } from "../../core/actionList";
import "../../core/output";
import { useT } from "../../i18n";
import { Button } from "../../parts";

const MORE = [
  "report.shifts",
  "report.structure",
  "report.structures",
  "report.drawing",
  "report.nmredata",
  "report.html",
  "project.save_clean",
];

export function SaveBar() {
  const t = useT();
  const act = (id: string) => void actionOf(id)?.act();
  const items = MORE.map(actionOf).filter(a => a !== undefined);
  return (
    <div className="save-bar">
      <Button look="primary" onPress={() => act("report.pdf")}>
        {t("export.pdf")}
      </Button>
      <Button onPress={() => act("report.journal")}>{t("export.journal")}</Button>
      <MenuTrigger>
        <Button>{t("export.more")}</Button>
        <Popover className="popover" placement="bottom start" offset={4}>
          <Menu
            className="menu"
            aria-label={t("export.more")}
            onAction={key => act(String(key))}
            disabledKeys={items.filter(a => a.can && !a.can()).map(a => a.id)}
          >
            {items.map(a => (
              <MenuItem key={a.id} id={a.id} className="menu-item">
                {a.name()}
              </MenuItem>
            ))}
          </Menu>
        </Popover>
      </MenuTrigger>
    </div>
  );
}
