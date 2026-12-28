/** Access to AI services: which there are, which is used, how far a run may go. Keys never go into the settings. */
import { Menu, MenuItem, MenuTrigger, Popover, Radio, RadioGroup } from "react-aria-components";
import { setPreferences, usePreferences } from "../core/preferences";
import { openDialog } from "../core/stage";
import type { AiOffer } from "../generated/AiOffer";
import type { Service } from "../generated/Service";
import { said, useT } from "../i18n";
import { Outside } from "../outside/Outside";
import { Button } from "../parts";
import { NumberLine, OnOff } from "../parts/fields";
import { add, type Profile, toggle, useAccess } from "./access";
import { Connection } from "./Connection";
import { useOffers } from "./offers";

/** Names of programs and companies. */
const OFFERED: readonly [Profile, string][] = [
  ["ollama", "Ollama"],
  ["lm_studio", "LM Studio"],
  ["vllm", "vLLM"],
  ["open_ai", "OpenAI"],
  ["open_router", "OpenRouter"],
];

const CLAUDE: readonly [string, string][] = [
  ["claude_code", "Claude Code"],
  ["claude_api", "Claude API"],
];

export function AiAccess() {
  const t = useT();
  const { services, usual } = usePreferences(s => s.ai);
  // A connection that was just removed is still among the offers for a moment, and a new one is not yet.
  const all = (useOffers() ?? []).filter(o => services[o.id]);
  return (
    <>
      <p>{t("access.lead")}</p>
      <div className="access-head">
        <h3 id="access-connections">{t("access.connections")}</h3>
        <Add />
      </div>
      {Object.keys(services).length === 0 ? <p className="soft">{t("access.none")}</p> : null}
      <RadioGroup
        aria-labelledby="access-connections"
        className="access-list"
        value={usual}
        onChange={id => void setPreferences({ ai: { usual: id } })}
      >
        {all.map(offer => (
          <Row key={offer.id} offer={offer} service={services[offer.id] as Service} isUsual={offer.id === usual} />
        ))}
      </RadioGroup>
      <Limits />
      <div>
        <Button small onPress={() => openDialog("instructions")}>
          {t("ai.instructionsOpen")}
        </Button>
      </div>
      <Outside />
    </>
  );
}

function Row({ offer, service, isUsual }: { offer: AiOffer; service: Service; isUsual: boolean }) {
  const t = useT();
  const { id } = offer;
  const open = useAccess(s => s.open === id);
  const checked = useAccess(s => s.checked[id]);
  const busy = useAccess(s => s.busy[id]);
  const state = busy ? t("access.checking") : checked ? said(checked.text) : said(offer.says);
  return (
    <div className="access-row" data-open={open || undefined}>
      <div className="access-line">
        <Radio value={id} className="access-radio" aria-label={t("access.use", { name: service.name })}>
          <span className="access-dot" aria-hidden="true" />
        </Radio>
        <div className="access-name">
          <span>
            <b>{service.name}</b> {isUsual ? <span className="small soft">{t("access.usual")}</span> : null}
          </span>
          <span className={`small ${checked && !checked.ready && !busy ? "attention" : "soft"}`}>{state}</span>
        </div>
        <Button small aria-expanded={open} onPress={() => toggle(id)}>
          {t(open ? "access.close" : "access.setUp")}
        </Button>
      </div>
      {open ? <Connection offer={offer} service={service} /> : null}
    </div>
  );
}

function Add() {
  const t = useT();
  const empty = (name: string, way: Service["way"]) => ({ name, way, model: "", effort: null });
  const service = (profile: Profile, name: string) =>
    empty(name, {
      by: "open_ai",
      profile,
      address: profile === "other" ? "http://localhost:8080/v1" : null,
      price: null,
      images: true,
    });
  const choose = (key: string) => {
    if (key === "claude_code") {
      void add({ ...empty("Claude Code", { by: "claude_code", program: null }), model: "claude-opus-5-6" });
    } else if (key === "claude_api") {
      void add({ ...empty("Claude API", { by: "claude_api", address: null }), model: "claude-opus-5-6" });
    } else {
      const known = OFFERED.find(([profile]) => profile === key);
      void add(known ? service(...known) : service("other", t("access.other")));
    }
  };
  return (
    <MenuTrigger>
      <Button small>{t("access.add")}</Button>
      <Popover className="popover" offset={4} placement="bottom end">
        <Menu className="menu" aria-label={t("access.add")} onAction={key => choose(String(key))}>
          {[...CLAUDE, ...OFFERED].map(([key, name]) => (
            <MenuItem key={key} id={key} className="menu-item">
              {name}
            </MenuItem>
          ))}
          <MenuItem id="other" className="menu-item">
            {t("access.other")}
          </MenuItem>
        </Menu>
      </Popover>
    </MenuTrigger>
  );
}

function Limits() {
  const t = useT();
  const { usd, tokens } = usePreferences(s => s.ai.limits);
  const set = (limits: { usd?: number | null; tokens?: number | null }) => void setPreferences({ ai: { limits } });
  return (
    <>
      <h3>{t("access.limits")}</h3>
      <p className="small soft">{t("access.limitsText")}</p>
      <OnOff
        label={t("access.limitUsd")}
        hint={t("access.limitUsdHint")}
        value={usd !== null}
        onChange={on => set({ usd: on ? 5 : null })}
      />
      {usd === null ? null : (
        <NumberLine
          label={t("access.most")}
          unit="US$"
          value={usd}
          min={0.1}
          max={1000}
          step={0.1}
          onChange={value => set({ usd: value })}
        />
      )}
      <OnOff
        label={t("access.limitTokens")}
        hint={t("access.limitTokensHint")}
        value={tokens !== null}
        onChange={on => set({ tokens: on ? 1_000_000 : null })}
      />
      {tokens === null ? null : (
        <NumberLine
          label={t("access.most")}
          unit={t("access.tokens")}
          value={tokens}
          min={10_000}
          max={1_000_000_000}
          step={10_000}
          onChange={value => set({ tokens: value })}
        />
      )}
    </>
  );
}
