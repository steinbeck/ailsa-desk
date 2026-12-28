import { language } from "../i18n";

/** `1.16 GB`, `412 MB`; decimal units, as systems and repositories show them. */
export function bytes(n: number): string {
  const [value, unit] = n >= 1e9 ? [n / 1e9, "GB"] : n >= 1e6 ? [n / 1e6, "MB"] : [n / 1e3, "kB"];
  const digits = unit === "GB" ? 2 : value < 10 ? 1 : 0;
  return `${value.toLocaleString(language(), { minimumFractionDigits: digits, maximumFractionDigits: digits })} ${unit}`;
}
