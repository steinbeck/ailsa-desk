/** The settings of the app. Everything takes effect at once and is kept by the core. */
import { Tab, TabList, TabPanel, Tabs } from "react-aria-components";
import { setPreferences, usePreferences } from "../core/preferences";
import { openDialog, useStage } from "../core/stage";
import { useT } from "../i18n";
import { Choice, NumberLine, OnOff } from "../parts/fields";
import { Window } from "../parts/Window";
import { AiAccess } from "./AiAccess";
import { KeysPage } from "./KeysPage";

const PAGES = ["general", "search", "keys", "ai", "updates"] as const;

export function SettingsWindow() {
  const t = useT();
  const page = useStage(s => s.page);
  return (
    <Window name="settings" title={t("settings.title")}>
      <Tabs
        orientation="vertical"
        className="settings"
        selectedKey={PAGES.find(p => p === page) ?? "general"}
        onSelectionChange={key => openDialog("settings", String(key))}
      >
        <TabList aria-label={t("settings.pages")} className="settings-pages">
          {PAGES.map(p => (
            <Tab key={p} id={p}>
              {t(`settings.${p}`)}
            </Tab>
          ))}
        </TabList>
        <TabPanel id="general" className="settings-page">
          <General />
        </TabPanel>
        <TabPanel id="search" className="settings-page">
          <Search />
        </TabPanel>
        <TabPanel id="keys" className="settings-page">
          <KeysPage />
        </TabPanel>
        <TabPanel id="ai" className="settings-page">
          <AiAccess />
        </TabPanel>
        <TabPanel id="updates" className="settings-page">
          <Updates />
        </TabPanel>
      </Tabs>
    </Window>
  );
}

function General() {
  const t = useT();
  const { language, appearance, spectra_appearance } = usePreferences();
  return (
    <>
      <Choice
        label={t("settings.language")}
        options={[
          { key: "system", text: t("settings.likeSystem") },
          { key: "en", text: "English", lang: "en" },
          { key: "de", text: "Deutsch", lang: "de" },
        ]}
        value={language ?? "system"}
        onChange={v => void setPreferences({ language: v === "system" ? null : v })}
      />
      <Choice
        label={t("settings.appearance")}
        options={[
          { key: "system", text: t("settings.likeSystem") },
          { key: "light", text: t("settings.light") },
          { key: "dark", text: t("settings.dark") },
        ]}
        value={appearance}
        onChange={v => void setPreferences({ appearance: v })}
      />
      <Choice
        label={t("settings.spectraAppearance")}
        hint={t("settings.spectraAppearanceHint")}
        options={[
          { key: "same", text: t("settings.likeWindow") },
          { key: "light", text: t("settings.light") },
          { key: "dark", text: t("settings.dark") },
        ]}
        value={spectra_appearance}
        onChange={v => void setPreferences({ spectra_appearance: v })}
      />
    </>
  );
}

function Search() {
  const t = useT();
  const { live, search } = usePreferences();
  return (
    <>
      <h3>{t("settings.live")}</h3>
      <OnOff
        label={t("action.liveSearch")}
        hint={t("settings.liveHint")}
        value={live.on}
        onChange={on => void setPreferences({ live: { on } })}
      />
      <NumberLine
        label={t("settings.liveSeconds")}
        unit="s"
        value={live.seconds}
        min={1}
        max={120}
        onChange={seconds => void setPreferences({ live: { seconds } })}
      />
      <NumberLine
        label={t("settings.liveSolutions")}
        value={live.solutions}
        min={10}
        max={50_000}
        step={10}
        onChange={solutions => void setPreferences({ live: { solutions } })}
      />
      <h3>{t("settings.fullSearch")}</h3>
      <p className="small soft">{t("settings.fullSearchHint")}</p>
      <NumberLine
        label={t("settings.seconds")}
        unit="s"
        value={search.seconds}
        min={1}
        max={86_400}
        onChange={seconds => void setPreferences({ search: { seconds } })}
      />
      <NumberLine
        label={t("settings.solutions")}
        value={search.solutions}
        min={1}
        max={200_000}
        onChange={solutions => void setPreferences({ search: { solutions } })}
      />
      <NumberLine
        label={t("settings.combinations")}
        hint={t("settings.combinationsHint")}
        value={search.combinations}
        min={1}
        max={10_000}
        onChange={combinations => void setPreferences({ search: { combinations } })}
      />
    </>
  );
}

function Updates() {
  const t = useT();
  const check = usePreferences(s => s.updates.check);
  return (
    <OnOff
      label={t("settings.updatesCheck")}
      hint={t("settings.updatesHint")}
      value={check}
      onChange={value => void setPreferences({ updates: { check: value } })}
    />
  );
}
