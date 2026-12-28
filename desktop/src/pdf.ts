/**
 * A PDF from a complete document. The document contains names from data sets, so it is treated like a stranger: a window of its
 * own, without scripts, without a way out.
 */
import { randomUUID } from "node:crypto";
import { rename, rm, writeFile } from "node:fs/promises";
import { BrowserWindow, session } from "electron";

export async function pdfOf(html: string): Promise<Buffer> {
  const place = session.fromPartition(`pdf-${randomUUID()}`);
  const address = "document://report/";
  place.protocol.handle("document", request =>
    request.url === address
      ? new Response(html, {
          headers: {
            "Content-Type": "text/html; charset=utf-8",
            "Content-Security-Policy": "default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:",
          },
        })
      : new Response(null, { status: 404 }),
  );
  place.setPermissionRequestHandler((_page, _right, answer) => answer(false));
  place.setPermissionCheckHandler(() => false);
  place.webRequest.onBeforeRequest((request, answer) =>
    answer({ cancel: request.url !== address && !request.url.startsWith("data:") }),
  );
  const window = new BrowserWindow({
    show: false,
    webPreferences: {
      session: place,
      sandbox: true,
      contextIsolation: true,
      nodeIntegration: false,
      javascript: false,
    },
  });
  try {
    window.webContents.setWindowOpenHandler(() => ({ action: "deny" }));
    window.webContents.on("will-navigate", event => event.preventDefault());
    await window.loadURL(address);
    return await window.webContents.printToPDF({
      printBackground: true,
      preferCSSPageSize: true,
      generateTaggedPDF: true,
      generateDocumentOutline: true,
    });
  } finally {
    window.destroy();
  }
}

/** Whole or not at all: never half a file in place of an older one. */
export async function writeWhole(path: string, bytes: Uint8Array): Promise<void> {
  const beside = `${path}.${randomUUID().slice(0, 8)}.part`;
  try {
    await writeFile(beside, bytes, { flush: true });
    await rename(beside, path);
  } catch (e) {
    await rm(beside, { force: true });
    throw e;
  }
}
