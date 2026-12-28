/** Lines of a form: a name on the left, a control on the right, an explanation below. */
import { type ReactNode, useEffect, useState } from "react";
import {
  Button as AriaButton,
  Group,
  Input,
  Label,
  NumberField,
  Radio,
  RadioGroup,
  Switch,
  Text,
  TextField,
} from "react-aria-components";

/** One of a few possibilities, all visible. */
export function Choice<T extends string>({
  label,
  hint,
  options,
  value,
  onChange,
}: {
  label: string;
  hint?: ReactNode;
  options: readonly { key: T; text: string; lang?: string }[];
  value: T;
  onChange: (value: T) => void;
}) {
  return (
    <RadioGroup className="set-line" value={value} onChange={v => onChange(v as T)} orientation="horizontal">
      <Label className="set-label">{label}</Label>
      <div className="segments">
        {options.map(o => (
          <Radio key={o.key} value={o.key} className="segment segment-radio" {...(o.lang ? { lang: o.lang } : {})}>
            {o.text}
          </Radio>
        ))}
      </div>
      {hint ? (
        <Text slot="description" className="set-hint small soft">
          {hint}
        </Text>
      ) : null}
    </RadioGroup>
  );
}

export function OnOff({
  label,
  hint,
  value,
  onChange,
}: {
  label: string;
  hint?: ReactNode;
  value: boolean;
  onChange: (value: boolean) => void;
}) {
  return (
    <div className="set-line">
      <Switch className="switch" isSelected={value} onChange={onChange}>
        <span className="switch-track" aria-hidden="true">
          <span className="switch-knob" />
        </span>
        <span>{label}</span>
      </Switch>
      {hint ? <p className="set-hint small soft">{hint}</p> : null}
    </div>
  );
}

export function NumberLine({
  label,
  hint,
  unit,
  value,
  min,
  max,
  step = 1,
  onChange,
}: {
  label: string;
  hint?: ReactNode;
  unit?: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  onChange: (value: number) => void;
}) {
  return (
    <NumberField
      className="set-line"
      value={value}
      minValue={min}
      maxValue={max}
      step={step}
      onChange={v => Number.isFinite(v) && v !== value && onChange(v)}
    >
      <Label className="set-label">{label}</Label>
      <Group className="number">
        <Input className="field short" />
        <AriaButton slot="decrement" className="button small">
          −
        </AriaButton>
        <AriaButton slot="increment" className="button small">
          +
        </AriaButton>
        {unit ? <span className="soft">{unit}</span> : null}
      </Group>
      {hint ? (
        <Text slot="description" className="set-hint small soft">
          {hint}
        </Text>
      ) : null}
    </NumberField>
  );
}

/** A text that counts when it is finished: with Enter, or when the field is left. Esc returns to what was there. */
export function TextLine({
  label,
  hint,
  value,
  placeholder,
  onCommit,
}: {
  label: string;
  hint?: ReactNode;
  value: string;
  placeholder?: string;
  onCommit: (value: string) => void;
}) {
  const [text, setText] = useState(value);
  useEffect(() => setText(value), [value]);
  const commit = () => {
    if (text.trim() !== value) onCommit(text.trim());
  };
  return (
    <TextField className="set-line" value={text} onChange={setText} onBlur={commit}>
      <Label className="set-label">{label}</Label>
      <Input
        className="field"
        spellCheck={false}
        {...(placeholder ? { placeholder } : {})}
        onKeyDown={event => {
          if (event.key === "Enter") commit();
          if (event.key === "Escape" && text !== value) {
            event.stopPropagation();
            setText(value);
          }
        }}
      />
      {hint ? (
        <Text slot="description" className="set-hint small soft">
          {hint}
        </Text>
      ) : null}
    </TextField>
  );
}
