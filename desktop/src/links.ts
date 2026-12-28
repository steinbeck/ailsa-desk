/** Addresses: the page itself, and what may be opened in the browser. A link can come from a data set, so an address alone is no reason to trust it. */

/** The address of the page inside the app. */
export const SCHEME = "app";
export const HOME = `${SCHEME}://ailsa-desk`;

/** Node calls the origin of such an address "null", so the parts are compared. */
export function isPage(address: string): boolean {
  const url = URL.parse(address);
  return url !== null && url.protocol === `${SCHEME}:` && url.host === "ailsa-desk";
}

const PLACES: readonly { host: string; path?: string }[] = [
  { host: "github.com", path: "/steinbeck/ailsa-desk" },
  { host: "steinbeck.github.io", path: "/ailsa-desk" },
  { host: "doi.org" },
  { host: "nmrxiv.org" },
  { host: "nuzillard.github.io" },
  { host: "code.claude.com" },
  { host: "platform.claude.com" },
  { host: "creativecommons.org" },
  { host: "coconut.naturalproducts.net" },
  { host: "nmrshiftdb.nmr.uni-koeln.de" },
  { host: "api.anthropic.com" },
  { host: "api.openai.com" },
  { host: "openrouter.ai" },
  { host: "platform.openai.com" },
];

/** The part between `https://` and the path is the name of the host and nothing else: no account in front of it, no port behind. */
const isPlain = (url: URL) => url.href.startsWith(`https://${url.hostname}/`);

export function mayOpen(address: string): boolean {
  const url = URL.parse(address);
  if (!url || !isPlain(url)) return false;
  return PLACES.some(
    p => url.hostname === p.host && (!p.path || url.pathname === p.path || url.pathname.startsWith(`${p.path}/`)),
  );
}
