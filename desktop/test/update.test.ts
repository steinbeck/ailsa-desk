import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash, generateKeyPairSync, sign } from "node:crypto";
import {
  chmodSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { afterStart, atStart, install, wayFor } from "../src/update/install.ts";
import { Damaged, load } from "../src/update/load.ts";
import { newer, readManifest, Untrusted } from "../src/update/manifest.ts";
import { lineFor } from "../src/update/words.ts";

const folder = () => mkdtempSync(join(tmpdir(), "Prüfung "));
const pair = () => {
  const { publicKey, privateKey } = generateKeyPairSync("ed25519");
  return {
    open: Buffer.from(publicKey.export({ format: "jwk" }).x as string, "base64url").toString("base64"),
    privateKey,
  };
};
const sha = (bytes: Uint8Array) => createHash("sha512").update(bytes).digest("base64");

const release = {
  format: 1,
  version: "0.2.0",
  date: "2027-01-10",
  notes: { en: "New", de: "Neu" },
  files: { "darwin-arm64": { name: "Ailsa-Desk-0.2.0-mac-arm64.zip", bytes: 5, sha512: sha(Buffer.from("hello")) } },
};

test("only a release signed with a key of ours is believed", () => {
  const [ours, reserve, theirs] = [pair(), pair(), pair()];
  const bytes = Buffer.from(JSON.stringify(release));
  const by = (p: ReturnType<typeof pair>, what = bytes) => sign(null, what, p.privateKey).toString("base64");
  const keys = [ours.open, reserve.open];
  assert.equal(readManifest(bytes, by(ours), keys).version, "0.2.0");
  assert.equal(readManifest(bytes, `${by(reserve)}\n`, keys).version, "0.2.0");
  assert.throws(() => readManifest(bytes, by(theirs), keys), Untrusted);
  assert.throws(() => readManifest(Buffer.from(bytes.toString().replace("0.2.0", "0.3.0")), by(ours), keys), Untrusted);
  assert.throws(() => readManifest(bytes, "", keys), Untrusted);
  // Signed, but leading out of the folder of downloads.
  const odd = Buffer.from(
    JSON.stringify({ ...release, files: { x: { name: "../evil", bytes: 1, sha512: sha(bytes) } } }),
  );
  assert.throws(() => readManifest(odd, by(ours, odd), keys), Untrusted);
});

test("newer means newer, number by number", () => {
  for (const [a, b] of [
    ["0.2.0", "0.1.9"],
    ["0.10.0", "0.9.9"],
    ["1.0.0", "0.99.0"],
  ] as const) {
    assert.ok(newer(a, b));
    assert.ok(!newer(b, a));
  }
  assert.ok(!newer("0.1.0", "0.1.0"));
  assert.ok(!newer("nonsense", "0.1.0"));
});

/** A server for one file. `cut`: it breaks off after so many bytes, once. `whole`: it knows nothing of ranges. */
async function serving(
  bytes: Buffer,
  how: { cut?: number; whole?: boolean },
  act: (url: string, asked: string[]) => Promise<void>,
) {
  const asked: string[] = [];
  const server = createServer((request, answer) => {
    const from = how.whole ? 0 : Number(/bytes=(\d+)-/.exec(request.headers.range ?? "")?.[1] ?? 0);
    asked.push(request.headers.range ?? "all");
    answer.writeHead(from > 0 ? 206 : 200);
    if (how.cut) {
      const end = how.cut;
      delete how.cut;
      answer.write(bytes.subarray(from, end), () => answer.destroy());
    } else answer.end(bytes.subarray(from));
  });
  await new Promise<void>(done => server.listen(0, "127.0.0.1", done));
  try {
    await act(`http://127.0.0.1:${(server.address() as AddressInfo).port}/x`, asked);
  } finally {
    server.closeAllConnections();
    server.close();
  }
}

const payload = Buffer.alloc(3_000_000, "abcdefghij");
const wanted = { name: "x", bytes: payload.length, sha512: sha(payload) };
const never = new AbortController().signal;

test("an interrupted download goes on where it stopped", () =>
  serving(payload, { cut: 1_000_000 }, async (url, asked) => {
    const target = join(folder(), "deep", "x");
    await assert.rejects(load(url, wanted, target, fetch, never, () => {}));
    const have = statSync(`${target}.part`).size;
    assert.ok(have > 0 && have <= 1_000_000);
    let last = 0;
    await load(url, wanted, target, fetch, never, part => {
      last = part;
    });
    assert.deepEqual(asked, ["all", `bytes=${have}-`]);
    assert.equal(last, 1);
    assert.ok(readFileSync(target).equals(payload));
    await load(url, wanted, target, fetch, never, () => {});
    assert.equal(asked.length, 2, "what is there already is not loaded again");
  }));

test("a server without ranges sends everything again", () =>
  serving(payload, { cut: 900_000, whole: true }, async url => {
    const target = join(folder(), "x");
    await assert.rejects(load(url, wanted, target, fetch, never, () => {}));
    await load(url, wanted, target, fetch, never, () => {});
    assert.ok(readFileSync(target).equals(payload));
  }));

test("a package that is not the announced one is refused and leaves nothing to use", async () => {
  const other = Buffer.from(payload);
  other[1_234_567] = 0;
  await serving(other, {}, async url => {
    const target = join(folder(), "x");
    await assert.rejects(
      load(url, wanted, target, fetch, never, () => {}),
      Damaged,
    );
    assert.ok(!existsSync(target));
    assert.equal(statSync(`${target}.part`).size, 0);
  });
  await serving(Buffer.concat([payload, Buffer.from("more")]), {}, async url => {
    await assert.rejects(
      load(url, wanted, join(folder(), "x"), fetch, never, () => {}),
      Damaged,
    );
  });
});

test("an app that cannot change its own place only points to the page", () => {
  assert.equal(wayFor("linux", "/opt/Ailsa-Desk/ailsa-desk", {}).kind, "visit");
  assert.equal(wayFor("darwin", "/Volumes/Ailsa-Desk/Ailsa-Desk.app/Contents/MacOS/Ailsa-Desk", {}).kind, "visit");
  assert.equal(wayFor("win32", "C:\\x.exe", {}).kind, "windows");
});

const posix = { skip: process.platform === "win32" };

test("an AppImage is exchanged; the old one goes only after the new one has started", posix, async () => {
  const place = folder();
  const file = join(place, "Ailsa Desk.AppImage");
  const note = join(place, "update.json");
  writeFileSync(file, "old");
  const packed = join(place, "loaded");
  writeFileSync(packed, "new");
  await install({ kind: "appimage", file }, packed, "0.1.0", "0.2.0", note);
  assert.equal(readFileSync(file, "utf8"), "new");
  assert.ok(statSync(file).mode & 0o100);
  assert.equal(readFileSync(`${file}.old`, "utf8"), "old");
  assert.equal(await atStart(note, "0.2.0"), null);
  assert.equal(await afterStart(note, "0.2.0"), true);
  assert.ok(!existsSync(`${file}.old`));
  assert.ok(!existsSync(note));
});

test("a version that does not get going twice gives its place back", posix, async () => {
  const place = folder();
  const file = join(place, "x.AppImage");
  const note = join(place, "update.json");
  writeFileSync(file, "old");
  writeFileSync(join(place, "loaded"), "broken");
  await install({ kind: "appimage", file }, join(place, "loaded"), "0.1.0", "0.2.0", note);
  assert.equal(await atStart(note, "0.2.0"), null);
  assert.equal(await atStart(note, "0.2.0"), null);
  assert.notEqual(await atStart(note, "0.2.0"), null);
  assert.equal(readFileSync(file, "utf8"), "old");
  assert.deepEqual(readdirSync(place).sort(), ["loaded", "x.AppImage"]);
});

test("a note that points elsewhere removes nothing", posix, async () => {
  const place = folder();
  const precious = join(place, "precious");
  writeFileSync(precious, "");
  const note = join(place, "update.json");
  writeFileSync(
    note,
    JSON.stringify({ from: "0.1.0", to: "0.2.0", place: "/Applications/x.app", old: precious, starts: 0 }),
  );
  assert.equal(await afterStart(note, "0.2.0"), false);
  assert.ok(existsSync(precious));
});

/** The smallest thing the Mac takes for an app. */
function macApp(where: string, text: string, signed = true): string {
  const app = join(where, "Tiny.app");
  mkdirSync(join(app, "Contents", "MacOS"), { recursive: true });
  const program = join(app, "Contents", "MacOS", "Tiny");
  writeFileSync(program, `#!/bin/sh\n# ${text}\n`);
  chmodSync(program, 0o755);
  writeFileSync(
    join(app, "Contents", "Info.plist"),
    `<?xml version="1.0"?><plist version="1.0"><dict><key>CFBundleExecutable</key><string>Tiny</string><key>CFBundleIdentifier</key><string>org.example.tiny</string></dict></plist>`,
  );
  if (signed) execFileSync("/usr/bin/codesign", ["--force", "--sign", "-", app], { stdio: "ignore" });
  return app;
}

test("on the Mac the app is exchanged as a whole, and not at all if its signature is broken", {
  skip: process.platform !== "darwin",
}, async () => {
  const place = folder();
  const app = macApp(place, "old");
  const program = join(app, "Contents", "MacOS", "Tiny");
  const note = join(folder(), "update.json");
  const pack = (text: string, damage: boolean) => {
    const made = macApp(folder(), text);
    if (damage) writeFileSync(join(made, "Contents", "MacOS", "Tiny"), "#!/bin/sh\n# evil\n");
    const zip = join(folder(), "new.zip");
    execFileSync("/usr/bin/ditto", ["-c", "-k", "--keepParent", made, zip]);
    return zip;
  };
  await assert.rejects(install({ kind: "mac", app }, pack("new", true), "0.1.0", "0.2.0", note));
  assert.match(readFileSync(program, "utf8"), /old/);
  assert.deepEqual(readdirSync(place), ["Tiny.app"], "nothing is left of the attempt");

  await install({ kind: "mac", app }, pack("new", false), "0.1.0", "0.2.0", note);
  assert.match(readFileSync(program, "utf8"), /new/);
  assert.equal(readdirSync(place).length, 2, "the old one waits beside it");
  assert.equal(await afterStart(note, "0.2.0"), true);
  assert.deepEqual(readdirSync(place), ["Tiny.app"]);
});

test("a release is looked at as a whole before anybody can see it", () => {
  const { open, privateKey } = pair();
  const place = folder();
  const [release, key, keys, notes] = ["release", "key.pem", "keys.json", "notes.md"].map(n => join(place, n)) as [
    string,
    string,
    string,
    string,
  ];
  mkdirSync(release);
  writeFileSync(key, privateKey.export({ type: "pkcs8", format: "pem" }));
  writeFileSync(keys, JSON.stringify({ keys: [open] }));
  writeFileSync(notes, "New");
  const app = join(release, "Ailsa-Desk-0.2.0");
  for (const end of ["mac-arm64.dmg", "mac-arm64.zip", "win-x64.exe", "linux-x86_64.AppImage", "linux-amd64.deb"])
    writeFileSync(`${app}-${end}`, end);
  for (const part of ["core", "page", "programs"])
    writeFileSync(`${app}-${part}.cdx.json`, JSON.stringify({ bomFormat: "CycloneDX", components: [{ name: "a" }] }));
  writeFileSync(join(release, "lsd-3.5.3-corresponding-source.tar.gz"), "source");
  const tool = (name: string, ...more: string[]) =>
    execFileSync(process.execPath, [join(import.meta.dirname, "..", name), "--version", "0.2.0", ...more], {
      encoding: "utf8",
      stdio: "pipe",
    });
  tool("describe.mjs", "--packages", release, "--en", notes, "--de", notes, "--key", key, "--out", release);
  const look = (known: string, ...more: string[]) => {
    try {
      return tool("verify-release.mjs", "--folder", release, "--keys", known, ...more);
    } catch (e) {
      return (e as { stdout: string }).stdout;
    }
  };

  assert.match(look(keys), /linux-x86_64\.rpm is missing/);
  writeFileSync(`${app}-linux-x86_64.rpm`, "rpm");
  assert.match(look(keys), /Everything is there/);
  // The real keys of the app do not know this one.
  assert.match(look(join(import.meta.dirname, "..", "update-keys.json")), /would not believe update\.json/);

  // The engines, as they lie in a package laid open.
  const unpacked = join(place, "unpacked");
  const engines = join(unpacked, "mac", "Ailsa-Desk.app", "Contents", "Resources", "engines");
  mkdirSync(join(engines, "bin"), { recursive: true });
  writeFileSync(join(engines, "bin", "lsd"), "program");
  const sha256 = createHash("sha256").update("program").digest("hex");
  writeFileSync(join(engines, "SOURCES.json"), JSON.stringify({ engines: [{ files: [{ path: "bin/lsd", sha256 }] }] }));
  assert.match(look(keys, "--unpacked", unpacked), /The engines are the files their list names \(mac\)/);
  writeFileSync(join(engines, "bin", "lsd"), "program, signed again");
  assert.match(look(keys, "--unpacked", unpacked), /mac: engines\/bin\/lsd is not the file that SOURCES\.json names/);
  writeFileSync(join(engines, "bin", "lsd"), "program");

  writeFileSync(`${app}-win-x64.exe`, "win-x64.exe, changed");
  assert.match(look(keys), /win-x64\.exe is not what update\.json says/);
});

test("a failure leaves its reason in the log, on one line", () => {
  const line = lineFor({
    kind: "failed",
    why: "unreachable",
    reason: { en: "a", de: "b" },
    detail: "net::ERR_NAME_NOT_RESOLVED\n at fetch",
  });
  assert.equal(line, "no new version (unreachable): net::ERR_NAME_NOT_RESOLVED at fetch");
  assert.equal(lineFor({ kind: "current", version: "0.1.0" }), null);
});
