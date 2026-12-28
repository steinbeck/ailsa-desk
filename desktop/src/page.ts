/** The page comes from the app's own files under an address of its own; nothing else can be loaded, sent or run. */
import { readFile } from "node:fs/promises";
import { extname, join, normalize, sep } from "node:path";
import { protocol, type Session } from "electron";
import { isPage, SCHEME } from "./links.ts";

const POLICY = [
  "default-src 'none'",
  "script-src 'self'",
  // React Aria adds one small style element of its own, named here by its content. If an update changes it, the log of the
  // app says so and the end-to-end test fails.
  "style-src 'self' 'sha256-38RhXrc7EdReTKsOm23ZPOCUgniTUUcjky8QOOrQx6o='",
  "img-src 'self' data: blob:",
  "font-src 'self'",
  "connect-src 'self'",
  "base-uri 'none'",
  "form-action 'none'",
  "frame-ancestors 'none'",
  "object-src 'none'",
].join("; ");

const TYPES: Record<string, string> = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".woff2": "font/woff2",
  ".wasm": "application/wasm",
  ".txt": "text/plain; charset=utf-8",
};

export function announcePage(): void {
  protocol.registerSchemesAsPrivileged([
    { scheme: SCHEME, privileges: { standard: true, secure: true, supportFetchAPI: true } },
    // Of the invisible window that prints, see pdf.ts.
    { scheme: "document", privileges: { standard: true, secure: true } },
  ]);
}

export function servePage(folder: string, session: Session): void {
  session.protocol.handle(SCHEME, async request => {
    const url = new URL(request.url);
    const file = normalize(join(folder, decodeURIComponent(url.pathname)));
    if (request.method !== "GET" || !isPage(request.url) || !file.startsWith(folder + sep)) {
      return new Response(null, { status: 404 });
    }
    const type = TYPES[extname(file)];
    const found = type ? await readFile(file).catch(() => null) : null;
    if (!type || !found) return new Response(null, { status: 404 });
    return new Response(new Uint8Array(found), {
      headers: {
        "Content-Type": type,
        "Content-Security-Policy": POLICY,
        "X-Content-Type-Options": "nosniff",
        "Cross-Origin-Opener-Policy": "same-origin",
      },
    });
  });
}

/**
 * For every session as soon as it exists: Chromium fetches dictionaries for its spelling checker from Google at each start,
 * whether or not a window checks spelling. Nothing of the app does.
 */
export function keepQuiet(session: Session): void {
  session.setSpellCheckerEnabled(false);
  session.setSpellCheckerLanguages([]);
}

/** Refuses everything the page has no use for, so that even a flaw in it leads nowhere. */
export function confine(session: Session): void {
  // Copying structures and tables is the only right the page needs.
  session.setPermissionRequestHandler((_page, right, answer) => answer(right === "clipboard-sanitized-write"));
  session.setPermissionCheckHandler((_page, right) => right === "clipboard-sanitized-write");
  session.setDevicePermissionHandler(() => false);
  session.on("will-download", event => event.preventDefault());
  session.webRequest.onBeforeRequest((request, answer) => {
    const own = ["app:", "blob:", "data:", "devtools:"].some(s => request.url.startsWith(s));
    answer({ cancel: !own });
  });
}
