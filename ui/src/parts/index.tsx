/** Small parts used everywhere, on top of React Aria so that keyboard and screen readers work. */
import type { CSSProperties, ReactNode } from "react";
import {
  Button as AriaButton,
  type ButtonProps,
  Dialog,
  DialogTrigger,
  Popover,
  Tooltip,
  TooltipTrigger,
} from "react-aria-components";

type Look = "plain" | "primary" | "quiet";

export function Button({
  look = "plain",
  small = false,
  hint,
  ...props
}: ButtonProps & { look?: Look; small?: boolean; hint?: string | undefined }) {
  const button = (
    <AriaButton
      {...props}
      className={`button ${look === "plain" ? "" : look} ${small ? "small" : ""} ${typeof props.className === "string" ? props.className : ""}`}
    />
  );
  if (!hint) return button;
  return (
    <TooltipTrigger delay={500}>
      {button}
      <Tooltip className="popover hint" offset={6}>
        {hint}
      </Tooltip>
    </TooltipTrigger>
  );
}

/** A button that opens a small dialog next to it. */
export function Disclose({
  label,
  button,
  beside = false,
  children,
}: {
  label: string;
  button: ReactNode;
  /** To the right of the button, for a long form: there it has the whole height of the window. */
  beside?: boolean;
  children: (close: () => void) => ReactNode;
}) {
  return (
    <DialogTrigger>
      {button}
      <Popover className="popover" placement={beside ? "right top" : "bottom start"} offset={4}>
        <Dialog className="dialog" aria-label={label}>
          {({ close }) => children(close)}
        </Dialog>
      </Popover>
    </DialogTrigger>
  );
}

export function Section({
  title,
  end,
  children,
  grow = 1,
  help,
}: {
  title: string;
  /** Place for the help, if it differs from that of the column. */
  help?: string;
  end?: ReactNode;
  children: ReactNode;
  grow?: number;
}) {
  return (
    <section className="section" data-help={help} style={{ "--grow": grow } as CSSProperties}>
      <header>
        <h2>{title}</h2>
        {end ? <div className="end">{end}</div> : null}
      </header>
      {children}
    </section>
  );
}
