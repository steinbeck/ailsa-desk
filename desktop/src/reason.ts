/**
 * Why something did not work, in both languages, as part of a sentence. Node and Chromium speak English only, and their words
 * hold paths and addresses. What happens often is said in words of our own; the rest keeps its code in brackets, so that it
 * can be looked up. The core does the same in crates/desk-app/src/why.rs and users_file.rs.
 */
export interface Text {
  en: string;
  de: string;
}

/** An error the shell finds itself. Its message, for the log, is the English text. */
export class Said extends Error {
  readonly text: Text;

  constructor(en: string, de: string) {
    super(en);
    this.text = { en, de };
  }
}

const GONE: Text = {
  en: "the file or its folder is no longer there",
  de: "die Datei oder ihren Ordner gibt es nicht mehr",
};
const NOT_ALLOWED: Text = {
  en: "the system does not allow writing there",
  de: "das System erlaubt dort kein Schreiben",
};
const IN_USE: Text = {
  en: "the file is open in another program",
  de: "die Datei ist in einem anderen Programm geöffnet",
};
/** Windows gives the same codes for a file that is open elsewhere and for a missing right. */
const EITHER: Text = {
  en: "the file is open in another program, or the system does not allow writing there",
  de: "die Datei ist in einem anderen Programm geöffnet, oder das System erlaubt dort kein Schreiben",
};
const FULL: Text = { en: "the disk is full", de: "der Datenträger ist voll" };
const TAKEN: Text = {
  en: "a folder of this name is already there",
  de: "dort liegt schon ein Ordner dieses Namens",
};
const NOT_FOUND: Text = {
  en: "the server cannot be found; perhaps there is no connection to the internet",
  de: "der Server ist nicht zu finden, vielleicht fehlt die Verbindung zum Internet",
};
const OFFLINE: Text = { en: "there is no connection to the internet", de: "es gibt keine Verbindung zum Internet" };
const REFUSED: Text = { en: "the server refuses the connection", de: "der Server weist die Verbindung ab" };
const BROKEN: Text = { en: "the connection was interrupted", de: "die Verbindung wurde unterbrochen" };
const TOO_LONG: Text = { en: "the server took too long to answer", de: "der Server hat zu lange nicht geantwortet" };
const PROXY: Text = {
  en: "the proxy set in the system does not answer",
  de: "der im System eingestellte Proxy antwortet nicht",
};

const COMMON: Readonly<Record<string, Text>> = {
  ENOENT: GONE,
  ENOTDIR: GONE,
  EACCES: NOT_ALLOWED,
  EPERM: NOT_ALLOWED,
  EBUSY: IN_USE,
  ETXTBSY: IN_USE,
  ENOSPC: FULL,
  EDQUOT: FULL,
  EROFS: { en: "the disk can only be read", de: "der Datenträger lässt sich nur lesen" },
  EISDIR: TAKEN,
  EEXIST: TAKEN,
  ENOTEMPTY: TAKEN,
  ENAMETOOLONG: { en: "the name is too long", de: "der Name ist zu lang" },

  ENOTFOUND: NOT_FOUND,
  EAI_AGAIN: NOT_FOUND,
  ERR_NAME_NOT_RESOLVED: NOT_FOUND,
  ENETUNREACH: OFFLINE,
  EHOSTUNREACH: OFFLINE,
  ENETDOWN: OFFLINE,
  ERR_INTERNET_DISCONNECTED: OFFLINE,
  ERR_ADDRESS_UNREACHABLE: OFFLINE,
  ECONNREFUSED: REFUSED,
  ERR_CONNECTION_REFUSED: REFUSED,
  ECONNRESET: BROKEN,
  EPIPE: BROKEN,
  ERR_CONNECTION_RESET: BROKEN,
  ERR_CONNECTION_CLOSED: BROKEN,
  ERR_CONNECTION_ABORTED: BROKEN,
  ERR_EMPTY_RESPONSE: BROKEN,
  ERR_NETWORK_CHANGED: BROKEN,
  ERR_NETWORK_IO_SUSPENDED: BROKEN,
  ETIMEDOUT: TOO_LONG,
  ERR_TIMED_OUT: TOO_LONG,
  ERR_CONNECTION_TIMED_OUT: TOO_LONG,
  ERR_PROXY_CONNECTION_FAILED: PROXY,
  ERR_TUNNEL_CONNECTION_FAILED: PROXY,
  // Refused by the shell itself, see update.ts. A network that wants a sign-in first sends everybody elsewhere.
  ERR_BLOCKED_BY_CLIENT: {
    en: "the answer leads away from GitHub; perhaps this network wants a sign-in first",
    de: "die Antwort führt von GitHub weg, vielleicht verlangt dieses Netz erst eine Anmeldung",
  },
};

const HELD_ON_WINDOWS = new Set(["EPERM", "EACCES", "EBUSY"]);

export function codeOf(error: unknown): string | number | null {
  if (typeof error !== "object" || error === null) return null;
  const { code, name, message, cause } = error as Partial<Record<"code" | "name" | "message" | "cause", unknown>>;
  // It has a number as its code as well, which is that of an old list and means nothing here.
  if (name === "TimeoutError") return "ETIMEDOUT";
  if (typeof code === "string" && /^[A-Z][A-Z0-9_]+$/.test(code)) return code;
  if (typeof code === "number") return code;
  const ofChromium = typeof message === "string" ? /\b(ERR_[A-Z0-9_]+)/.exec(message)?.[1] : undefined;
  return ofChromium ?? (cause === undefined ? null : codeOf(cause));
}

export function reasonOf(error: unknown, platform: string = process.platform): Text {
  if (error instanceof Said) return error.text;
  const code = codeOf(error);
  if (code === null) return { en: "the reason is not known", de: "der Grund ist nicht bekannt" };
  if (typeof code === "number")
    return {
      en: `a program of the system reports error ${code}`,
      de: `ein Programm des Systems meldet Fehler ${code}`,
    };
  if (platform === "win32" && HELD_ON_WINDOWS.has(code)) return EITHER;
  // A certificate that has run out and one nobody vouches for are different matters, so its name stays.
  if (/^ERR_(CERT|SSL)_/.test(code))
    return {
      en: `the connection is not secure, so nothing was loaded (${code})`,
      de: `die Verbindung ist nicht sicher, deshalb wurde nichts geladen (${code})`,
    };
  return (
    COMMON[code] ?? { en: `the system reports an error (${code})`, de: `das System meldet einen Fehler (${code})` }
  );
}
