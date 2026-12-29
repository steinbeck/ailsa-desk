import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { promisify } from "node:util";
import { reasonOf } from "../src/reason.ts";
import { load } from "../src/update/load.ts";
import { readManifest } from "../src/update/manifest.ts";
import { writeWhole } from "../src/writeWhole.ts";

type Said = ReturnType<typeof reasonOf>;

/** What a promise is rejected with. */
const failure = (work: Promise<unknown>): Promise<unknown> =>
  work.then(
    () => assert.fail("it went well"),
    e => e,
  );

const ENGLISH =
  /\b(the|is|not|no|such|file|directory|operation|permitted|denied|busy|failed|error|connect|server answered)\b/i;

function inBoth(said: Said, of: string): void {
  assert.notEqual(said.en, said.de, of);
  assert.doesNotMatch(said.de, ENGLISH, of);
  // Neither a path nor an address: what the person chose stands in the sentence around it.
  assert.doesNotMatch(`${said.en} ${said.de}`, /[/\\]|\d+\.\d+\.\d+\.\d+/, of);
}

const node = (code: string) =>
  Object.assign(new Error(`${code}: resource busy or locked, rename '/a/b.part' -> '/a/b.pdf'`), { code });

test("what often keeps a file from being written has words in both languages, without a code", () => {
  for (const code of [
    "EBUSY",
    "EPERM",
    "EACCES",
    "ETXTBSY",
    "ENOSPC",
    "EDQUOT",
    "EROFS",
    "ENOENT",
    "ENOTDIR",
    "EISDIR",
  ])
    for (const platform of ["win32", "darwin", "linux"]) {
      const said = reasonOf(node(code), platform);
      inBoth(said, code);
      assert.ok(!said.de.includes(code), said.de);
    }
});

test("on Windows a refusal can mean that another program has the file open", () => {
  for (const code of ["EPERM", "EACCES", "EBUSY"])
    assert.match(reasonOf(node(code), "win32").de, /anderen Programm geöffnet/, code);
  assert.doesNotMatch(reasonOf(node("EACCES"), "linux").de, /Programm/);
});

test("what often keeps the network from answering has words in both languages, whoever reports it", () => {
  const pairs = [
    ["ENOTFOUND", "ERR_NAME_NOT_RESOLVED"],
    ["ECONNREFUSED", "ERR_CONNECTION_REFUSED"],
    ["ECONNRESET", "ERR_CONNECTION_RESET"],
    ["ETIMEDOUT", "ERR_CONNECTION_TIMED_OUT"],
    ["ENETUNREACH", "ERR_INTERNET_DISCONNECTED"],
  ];
  for (const [ofNode = "", ofChromium = ""] of pairs) {
    const [one, other] = [reasonOf(node(ofNode)), reasonOf(new Error(`net::${ofChromium}`))];
    inBoth(one, ofNode);
    assert.deepEqual(other, one, ofChromium);
    assert.ok(!one.de.includes(ofNode), one.de);
  }
  for (const code of ["ERR_CERT_DATE_INVALID", "ERR_CERT_AUTHORITY_INVALID", "ERR_SSL_PROTOCOL_ERROR"]) {
    const said = reasonOf(new Error(`net::${code}`));
    inBoth({ en: said.en, de: said.de.replace(code, "") }, code);
    assert.ok(said.de.includes(`(${code})`), "with a certificate it matters which fault it is");
  }
  inBoth(reasonOf(new Error("net::ERR_PROXY_CONNECTION_FAILED")), "proxy");
});

test("what is rare keeps its name in brackets, and nothing else of what the system said", () => {
  assert.match(reasonOf(node("EXDEV")).de, /\(EXDEV\)$/);
  assert.match(reasonOf(new Error("net::ERR_HTTP2_PROTOCOL_ERROR")).de, /\(ERR_HTTP2_PROTOCOL_ERROR\)$/);
  inBoth(reasonOf(new Error("fetch failed", { cause: node("ENOTFOUND") })), "the cause counts");
  assert.deepEqual(reasonOf(new Error("fetch failed", { cause: node("ENOTFOUND") })), reasonOf(node("ENOTFOUND")));
  for (const odd of [new Error("Failed to generate PDF"), "text", null, undefined, { code: "not a code" }])
    inBoth(reasonOf(odd), String(odd));
});

test("a server that takes too long is told apart from an unknown fault", async () => {
  const signal = AbortSignal.timeout(1);
  await new Promise(done => signal.addEventListener("abort", done));
  assert.deepEqual(reasonOf(signal.reason), reasonOf(node("ETIMEDOUT")));
});

test("real failures: a folder that is gone, a name that is taken, a port nobody listens on, a program that fails", async () => {
  const folder = mkdtempSync(join(tmpdir(), "reason "));
  const bytes = Buffer.from("%PDF");
  const gone = reasonOf(await failure(writeWhole(join(folder, "gone", "x.pdf"), bytes)));
  assert.match(gone.de, /Ordner gibt es nicht mehr/);
  mkdirSync(join(folder, "taken.pdf"));
  writeFileSync(join(folder, "taken.pdf", "inside"), "");
  inBoth(reasonOf(await failure(writeWhole(join(folder, "taken.pdf"), bytes))), "taken");

  const server = createServer();
  const port = await new Promise<number>(done =>
    server.listen(0, "127.0.0.1", () => done((server.address() as { port: number }).port)),
  );
  await new Promise(done => server.close(done));
  const refused = reasonOf(await failure(fetch(`http://127.0.0.1:${port}/`)));
  assert.deepEqual(refused, reasonOf(node("ECONNREFUSED")));

  inBoth(reasonOf(await failure(promisify(execFile)(process.execPath, ["-e", "process.exit(3)"]))), "a program");
});

test("what the app itself finds wrong with a new version is said in both languages", async () => {
  const folder = mkdtempSync(join(tmpdir(), "reason "));
  const wanted = { name: "a", bytes: 4, sha512: "x" };
  const answers = [
    new Response(null, { status: 404 }),
    new Response("ab"), // ends early
    new Response("abcd"), // not the package that was announced
  ];
  for (const answer of answers) {
    const work = load(
      "https://x",
      wanted,
      join(folder, "a"),
      async () => answer,
      new AbortController().signal,
      () => {},
    );
    inBoth(reasonOf(await failure(work)), String(answer.status));
  }
  const unsigned = await failure((async () => readManifest(Buffer.from("{}"), "", []))());
  inBoth(reasonOf(unsigned), "signature");
});

test("the shell throws no sentence in one language", () => {
  for (const name of [
    "update.ts",
    "update/load.ts",
    "update/install.ts",
    "update/manifest.ts",
    "writeWhole.ts",
    "pdf.ts",
  ]) {
    const source = readFileSync(join(import.meta.dirname, "../src", name), "utf8");
    assert.doesNotMatch(source, /new Error\(/, `${name}: use Said of reason.ts`);
  }
});
