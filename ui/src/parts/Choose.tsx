/** One of several, in a list that opens. */
import { Button, Label, ListBox, ListBoxItem, Popover, Select, SelectValue } from "react-aria-components";

export function Choose<T extends string>({
  label,
  hideLabel = false,
  value,
  options,
  onChange,
  isDisabled = false,
}: {
  label: string;
  hideLabel?: boolean;
  value: T;
  options: readonly { key: T; text: string }[];
  onChange: (value: T) => void;
  isDisabled?: boolean;
}) {
  return (
    <Select className="choose" selectedKey={value} onSelectionChange={k => onChange(k as T)} isDisabled={isDisabled}>
      <Label className={hideLabel ? "visually-hidden" : "choose-name"}>{label}</Label>
      <Button className="button choose-button">
        <SelectValue />
        <span aria-hidden="true" className="choose-arrow" />
      </Button>
      <Popover className="popover" offset={2}>
        <ListBox className="menu" items={options.map(o => ({ id: o.key, text: o.text }))}>
          {o => <ListBoxItem className="menu-item">{o.text}</ListBoxItem>}
        </ListBox>
      </Popover>
    </Select>
  );
}
