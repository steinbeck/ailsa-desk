/** Plays the page of the releases on this computer, so that the untouched app can be updated without any release. */
import { execFileSync } from "node:child_process";
import { createHash, X509Certificate } from "node:crypto";
import { createReadStream, existsSync, mkdtempSync, readFileSync, statSync } from "node:fs";
import { createServer } from "node:https";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";

/** `files`: name of a file of the release to its path. `damage`: this one is sent with one bit changed. `gone`: nothing is there. */
export async function playGitHub(files) {
  const folder = mkdtempSync(join(tmpdir(), "ailsa-github-"));
  const [key, certificate] = [join(folder, "key.pem"), join(folder, "certificate.pem")];
  execFileSync(
    "openssl",
    [
      "req",
      "-x509",
      "-newkey",
      "ec",
      "-pkeyopt",
      "ec_paramgen_curve:P-256",
      "-nodes",
      "-days",
      "2",
      "-subj",
      "/CN=github.com",
      "-addext",
      "subjectAltName=DNS:github.com",
      "-keyout",
      key,
      "-out",
      certificate,
    ],
    { stdio: "ignore" },
  );
  const state = { asked: [], damage: null, gone: false };
  const server = createServer({ key: readFileSync(key), cert: readFileSync(certificate) }, (request, answer) => {
    state.asked.push(`${request.headers.host}${request.url}`);
    const path = files[basename(new URL(request.url, "https://github.com").pathname)];
    if (state.gone || !path || !existsSync(path)) return answer.writeHead(404).end();
    if (state.damage && path.endsWith(state.damage)) {
      const bytes = readFileSync(path);
      bytes[bytes.length >> 1] ^= 1;
      return answer.writeHead(200, { "content-length": bytes.length }).end(bytes);
    }
    const from = Number(/bytes=(\d+)-/.exec(request.headers.range ?? "")?.[1] ?? 0);
    answer.writeHead(from ? 206 : 200, { "content-length": statSync(path).size - from });
    createReadStream(path, { start: from }).pipe(answer);
  });
  await new Promise(done => server.listen(0, "127.0.0.1", done));
  const open = new X509Certificate(readFileSync(certificate)).publicKey.export({
    type: "spki",
    format: "der",
  });
  return {
    state,
    /** Leads the app here and lets it accept this one certificate. */
    switches: [
      `--host-resolver-rules=MAP github.com 127.0.0.1:${server.address().port}`,
      `--ignore-certificate-errors-spki-list=${createHash("sha256").update(open).digest("base64")}`,
    ],
    end() {
      server.closeAllConnections();
      server.close();
    },
  };
}
