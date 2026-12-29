/** Everything that can leave the app from the report. The same actions stand in the menu and in the search for actions. */
import { Header, Menu, MenuItem, MenuSection, MenuTrigger, Popover } from "react-aria-components";
import { actionOf } from "../../core/actionList";
import "../../core/output";
import { useT } from "../../i18n";
import { Button } from "../../parts";
import { pictureActions } from "../../spectrum/picture";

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
  const pictures = pictureActions();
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
            disabledKeys={[...items, ...pictures].filter(a => a.can && !a.can()).map(a => a.id)}
          >
            {items.map(a => (
              <MenuItem key={a.id} id={a.id} className="menu-item">
                {a.name()}
              </MenuItem>
            ))}
            {pictures.length > 0 ? (
              <MenuSection>
                <Header className="menu-title">{t("picture.all")}</Header>
                {pictures.map(a => (
                  <MenuItem key={a.id} id={a.id} className="menu-item">
                    {a.name()}
                  </MenuItem>
                ))}
              </MenuSection>
            ) : null}
          </Menu>
        </Popover>
      </MenuTrigger>
    </div>
  );
}
