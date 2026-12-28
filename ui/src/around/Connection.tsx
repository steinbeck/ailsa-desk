/** The details of one connection: state, model, key, address. */
import { type FormEvent, useState } from "react";
import {
  Button as AriaButton,
  ComboBox,
  Input,
  Label,
  ListBox,
  ListBoxItem,
  Popover,
  TextField,
} from "react-aria-components";
import { usePreferences } from "../core/preferences";
import { shell } from "../core/transport";
import type { ModelChoice } from "../generated/ModelChoice";
import type { OwnPrice } from "../generated/OwnPrice";
import type { Service } from "../generated/Service";
import { type Key, said, useT } from "../i18n";
import { Button } from "../parts";
import { Choose } from "../parts/Choose";
import { NumberLine, OnOff, TextLine } from "../parts/fields";
import { check, keep, remove, removeKey, setKey, tryModel, useAccess } from "./access";

const KEY_PAGES: Record<string, string> = {
  claude_api: "https://platform.claude.com/settings/keys",
  open_ai: "https://platform.openai.com/api-keys",
  open_router: "https://openrouter.ai/settings/keys",
};

const USUAL_ADDRESS: Record<string, string> = {
  claude_api: "https://api.anthropic.com",
  open_ai: "https://api.openai.com/v1",
  open_router: "https://openrouter.ai/api/v1",
  ollama: "http://localhost:11434/v1",
  lm_studio: "http://localhost:1234/v1",
  vllm: "http://localhost:8000/v1",
};

const EFFORTS: Record<string, Key> = {
  low: "access.low",
  medium: "access.medium",
  high: "access.high",
  xhigh: "access.xhigh",
  max: "access.max",
};

/** Where the data go and who says what happens to them there. */
function whereTo({ way }: Service): Key {
  if (way.by === "claude_code") return "access.toClaudeCode";
  if (way.by === "claude_api") return way.address === null ? "access.toClaudeApi" : "access.toOther";
  const own = way.address === null ? ["ollama", "lm_studio", "vllm"].includes(way.profile) : isHere(way.address);
  return own ? "access.toHere" : "access.toOther";
}

function isHere(address: string): boolean {
  return /^https?:\/\/(localhost|127\.[\d.]+|\[::1\])([:/]|$)/.test(address);
}

export function Connection({ id, service }: { id: string; service: Service }) {
  const t = useT();
  const { way } = service;
  const checked = useAccess(s => s.checked[id]);
  const busy = useAccess(s => s.busy[id]) ?? false;
  const tried = useAccess(s => s.tried[id]);
  const trouble = useAccess(s => s.trouble[id]);
  const [sure, setSure] = useState(false);
  const change = (part: Partial<Service>) => void keep(id, service, { ...service, ...part });
  const profile = way.by === "open_ai" ? way.profile : way.by;
  const page = KEY_PAGES[profile];
  const remote = way.by === "open_ai" && whereTo(service) !== "access.toHere";
  return (
    <div className="access-details">
      <p className="small">{t(whereTo(service))}</p>
      {trouble ? (
        <p role="alert" className="alarm">
          {trouble}
        </p>
      ) : null}
      {page ? <KeyLine id={id} name={service.name} page={page} /> : null}
      {way.by === "open_ai" ? (
        <TextLine
          label={t("access.address")}
          hint={t("access.addressHint")}
          value={way.address ?? ""}
          placeholder={USUAL_ADDRESS[way.profile] ?? ""}
          onCommit={value => change({ way: { ...way, address: value || null } })}
        />
      ) : null}
      {way.by === "claude_api" ? (
        <TextLine
          label={t("access.address")}
          hint={t("access.gatewayHint")}
          value={way.address ?? ""}
          placeholder={USUAL_ADDRESS["claude_api"] ?? ""}
          onCommit={value => change({ way: { ...way, address: value || null } })}
        />
      ) : null}
      {way.by === "claude_code" && (way.program !== null || checked?.ready === false) ? (
        <TextLine
          label={t("access.program")}
          hint={t("access.programHint")}
          value={way.program ?? ""}
          onCommit={value => change({ way: { ...way, program: value || null } })}
        />
      ) : null}
      <Model id={id} service={service} models={checked?.models ?? []} onChange={change} />
      {way.by === "open_ai" ? (
        <div className="set-line">
          <span />
          <div className="access-try">
            <Button small isDisabled={busy || !service.model} onPress={() => void tryModel(id, service.model)}>
              {t("access.try")}
            </Button>
            {tried ? (
              <p role="status" className={`small ${tried.usable ? "" : "attention"}`}>
                {said(tried.text)}
              </p>
            ) : (
              <p className="small soft">{t("access.tryHint")}</p>
            )}
          </div>
        </div>
      ) : null}
      {remote && way.by === "open_ai" && way.profile !== "open_router" ? (
        <Price value={way.price} onChange={price => change({ way: { ...way, price } })} />
      ) : null}
      {page || way.by === "claude_code" ? null : <KeyLine id={id} name={service.name} />}
      <TextLine label={t("access.name")} value={service.name} onCommit={name => name && change({ name })} />
      <div className="form-end">
        <Button small isDisabled={busy} onPress={() => void check(id)}>
          {t("access.check")}
        </Button>
        {sure ? (
          <span className="access-sure">
            {t("access.sure", { name: service.name })}
            <Button small onPress={() => void remove(id)}>
              {t("access.removeNow")}
            </Button>
            <Button small look="quiet" onPress={() => setSure(false)}>
              {t("access.keep")}
            </Button>
          </span>
        ) : (
          <Button small look="quiet" onPress={() => setSure(true)}>
            {t("access.remove")}
          </Button>
        )}
      </div>
    </div>
  );
}

/** `page`: where to get a key. Without one the service usually works without a key. */
function KeyLine({ id, name, page }: { id: string; name: string; page?: string }) {
  const t = useT();
  const isThere = usePreferences(s => s.ai.services[id]?.key_for != null);
  const [key, setText] = useState("");
  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (await setKey(id, key)) setText("");
  };
  if (isThere) {
    return (
      <div className="set-line">
        <span className="set-label">{t("access.key")}</span>
        <div className="access-key">
          <span>{t("access.keyThere")}</span>
          <Button small onPress={() => void removeKey(id)}>
            {t("access.keyRemove")}
          </Button>
        </div>
      </div>
    );
  }
  return (
    <form className="set-line" onSubmit={event => void submit(event)} autoComplete="off">
      <TextField className="access-field" type="password" value={key} onChange={setText} autoComplete="off">
        <Label className="set-label">{t("access.key")}</Label>
        <div className="access-key">
          <Input className="field" spellCheck={false} data-1p-ignore data-lpignore="true" />
          <Button small type="submit" isDisabled={key.trim() === ""}>
            {t("access.keySave")}
          </Button>
        </div>
      </TextField>
      <p className="set-hint small soft">
        {page ? null : t("access.keyRarely")} {t("access.keyHint")}{" "}
        {page ? (
          <Button small look="quiet" className="link" onPress={() => shell.openExternal(page)}>
            {t("access.keyPage", { name })}
          </Button>
        ) : null}
      </p>
    </form>
  );
}

function Model({
  id,
  service,
  models,
  onChange,
}: {
  id: string;
  service: Service;
  models: ModelChoice[];
  onChange: (part: Partial<Service>) => void;
}) {
  const t = useT();
  const prices = useAccess(s => s.checked[id]?.prices_of);
  const chosen = models.find(m => m.id === service.model);
  const efforts = chosen?.efforts ?? (service.effort ? [service.effort] : []);
  // Another model may not know the same steps.
  const choose = (model: string) => {
    const next = models.find(m => m.id === model);
    const fits = !service.effort || !next || next.efforts.includes(service.effort);
    onChange({ model, effort: fits ? service.effort : null });
  };
  const named = (m: ModelChoice) => (m.recommended ? t("access.recommended", { name: m.name }) : m.name);
  const known = service.way.by !== "open_ai";
  return (
    <>
      <div className="set-line">
        {known ? (
          <>
            <span className="set-label">{t("access.model")}</span>
            <Choose
              label={t("access.model")}
              hideLabel
              value={service.model}
              options={[
                ...models.map(m => ({ key: m.id, text: named(m) })),
                ...(chosen || !service.model ? [] : [{ key: service.model, text: service.model }]),
              ]}
              onChange={choose}
            />
          </>
        ) : (
          <Named models={models} value={service.model} onChange={choose} />
        )}
        {chosen?.price ? (
          <p className="set-hint small soft">
            {t("access.price", {
              input: String(chosen.price.input),
              output: String(chosen.price.output),
              date: prices ?? "",
            })}
          </p>
        ) : null}
      </div>
      {efforts.length > 0 ? (
        <div className="set-line">
          <span className="set-label">{t("access.effort")}</span>
          <Choose
            label={t("access.effort")}
            hideLabel
            value={service.effort ?? "usual"}
            options={[
              { key: "usual", text: t("access.effortUsual") },
              ...efforts.map(e => ({ key: e, text: EFFORTS[e] ? t(EFFORTS[e]) : e })),
            ]}
            onChange={value => onChange({ effort: value === "usual" ? null : value })}
          />
          <p className="set-hint small soft">{t("access.effortHint")}</p>
        </div>
      ) : null}
    </>
  );
}

/** A model by name: from the list of the service, or typed if it is not there. */
function Named({
  models,
  value,
  onChange,
}: {
  models: ModelChoice[];
  value: string;
  onChange: (value: string) => void;
}) {
  const t = useT();
  const [text, setText] = useState(value);
  const commit = (next: string) => {
    if (next.trim() && next.trim() !== value) onChange(next.trim());
  };
  return (
    <ComboBox
      className="access-field"
      allowsCustomValue
      menuTrigger="focus"
      inputValue={text}
      onInputChange={setText}
      onSelectionChange={key => {
        if (key === null) return;
        setText(String(key));
        commit(String(key));
      }}
      items={models.map(m => ({ id: m.id, name: m.name }))}
      onBlur={() => commit(text)}
    >
      <Label className="set-label">{t("access.model")}</Label>
      <div className="access-key">
        <Input className="field" spellCheck={false} />
        {models.length > 0 ? (
          <AriaButton className="button small" aria-label={t("access.models")}>
            <span aria-hidden="true" className="choose-arrow" />
          </AriaButton>
        ) : null}
      </div>
      <Popover className="popover">
        <ListBox className="menu access-models">
          {(m: { id: string; name: string }) => (
            <ListBoxItem id={m.id} className="menu-item" textValue={m.name}>
              {m.name}
            </ListBoxItem>
          )}
        </ListBox>
      </Popover>
    </ComboBox>
  );
}

function Price({ value, onChange }: { value: OwnPrice | null; onChange: (value: OwnPrice | null) => void }) {
  const t = useT();
  const line = (label: Key, part: "input" | "output", price: OwnPrice) => (
    <NumberLine
      label={t(label)}
      unit={t("access.perMillion")}
      value={price[part]}
      min={0}
      max={1000}
      step={0.01}
      onChange={next => onChange({ ...price, [part]: next })}
    />
  );
  return (
    <>
      <OnOff
        label={t("access.ownPrice")}
        hint={t("access.ownPriceHint")}
        value={value !== null}
        onChange={on => onChange(on ? { input: 1, output: 5 } : null)}
      />
      {value ? (
        <>
          {line("access.priceInput", "input", value)}
          {line("access.priceOutput", "output", value)}
        </>
      ) : null}
    </>
  );
}
