/** Everything that can leave the app from the report. */
import { useState } from "react";
import { Menu, MenuItem, MenuTrigger, Popover } from "react-aria-components";
import { saveClean, savedText, saveExport } from "../../core/output";
import type { Export } from "../../generated/Export";
import type { Report } from "../../generated/Report";
import { type Key, useT } from "../../i18n";
import { Button } from "../../parts";
import { JournalButton } from "./JournalSheet";

interface Item {
  key: Key;
  file: Key;
  what: Export;
  endings: string[];
}

function items(report: Report): Item[] {
  const key = report.structure?.key ?? null;
  const list: Item[] = [
    { key: "export.shifts", file: "export.fileShifts", what: { what: "shifts" }, endings: ["csv"] },
  ];
  if (key) {
    list.push(
      {
        key: "export.structure",
        file: "export.fileStructure",
        what: { what: "structures", key },
        endings: ["sdf", "smi"],
      },
      {
        key: "export.structures",
        file: "export.fileStructures",
        what: { what: "structures", key: null },
        endings: ["sdf", "smi"],
      },
      {
        key: "export.nmredata",
        file: "export.fileNmredata",
        what: { what: "nmredata", key },
        endings: ["sdf"],
      },
      {
        key: "export.drawing",
        file: "export.fileStructure",
        what: { what: "structure", key },
        endings: ["svg", "png"],
      },
    );
  }
  return list;
}

export function SaveBar({ report }: { report: Report }) {
  const t = useT();
  const [done, setDone] = useState<string | null>(null);
  const all = items(report);
  const save = async (key: string) => {
    if (key === "export.clean") {
      setDone(await saveClean(t("export.fileClean")));
      return;
    }
    const item = all.find(i => i.key === key);
    if (!item) return;
    const name = await saveExport(item.what, t(item.file), item.endings);
    setDone(name ? savedText(name) : null);
  };
  return (
    <div className="save-bar">
      <JournalButton />
      <MenuTrigger>
        <Button>{t("export.more")}</Button>
        <Popover className="popover" placement="bottom start" offset={4}>
          <Menu className="menu" aria-label={t("export.more")} onAction={key => void save(String(key))}>
            {all.map(item => (
              <MenuItem key={item.key} id={item.key} className="menu-item">
                {t(item.key)}
              </MenuItem>
            ))}
            <MenuItem id="export.clean" className="menu-item">
              {t("export.clean")}
            </MenuItem>
          </Menu>
        </Popover>
      </MenuTrigger>
      <p className="small soft" role="status">
        {done}
      </p>
    </div>
  );
}
