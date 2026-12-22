// Gets the packed add-on signed by addons.mozilla.org (unlisted: Mozilla signs, the file lies in our release).
//   node scripts/firefox-sign.mjs <add-on folder> <source zip> <out.xpi>
// Mozilla takes each version once, so a second run for a tag takes the file that was signed before.
import { spawnSync } from "node:child_process";
import { createHmac, randomUUID } from "node:crypto";
import { mkdtempSync, readFileSync, readdirSync, writeFileSync, copyFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const [addon, source, out] = process.argv.slice(2);
const { AMO_KEY: key, AMO_SECRET: secret } = process.env;
const base = process.env.AMO_BASE || "https://addons.mozilla.org/api/v5/";
const APPROVAL_MS = process.env.AMO_APPROVAL_MS || "1500000";

const notice = (text) => console.log(`::notice::${text}`);
const later = (why) => notice(`Firefox add-on not in this release yet: ${why}. -> try: re-run the job "firefox" later`);

function jwt() {
  const part = (value) => Buffer.from(JSON.stringify(value)).toString("base64url");
  const now = Math.floor(Date.now() / 1000);
  const head = `${part({ alg: "HS256", typ: "JWT" })}.${part({ iss: key, jti: randomUUID(), iat: now, exp: now + 60 })}`;
  return `${head}.${createHmac("sha256", secret).update(head).digest("base64url")}`;
}

const get = (url) => fetch(url, { headers: { Authorization: `JWT ${jwt()}` } });

// What Mozilla has of this version: null when it was never sent.
async function sent(id, version) {
  const answer = await get(new URL(`addons/addon/${id}/versions/v${version}/`, base));
  if (answer.status === 404) return null;
  if (!answer.ok) throw new Error(`addons.mozilla.org answered ${answer.status}: ${await answer.text()}`);
  return (await answer.json()).file;
}

async function take(file) {
  if (file.status === "disabled") throw new Error("Mozilla rejected this version, see the developer page of the add-on");
  if (file.status !== "public") return later("Mozilla is still checking it");
  const answer = await get(file.url);
  if (!answer.ok) throw new Error(`download of the signed file answered ${answer.status}`);
  writeFileSync(out, Buffer.from(await answer.arrayBuffer()));
  console.log(`signed file of an earlier run -> ${out}`);
}

async function sign(id, version) {
  const artifacts = mkdtempSync(join(tmpdir(), "signed-"));
  const [program, ...first] = (process.env.WEB_EXT || "web-ext").split(" ");
  const args = [...first, "sign", "--channel=unlisted", "--source-dir", addon, "--artifacts-dir", artifacts];
  args.push("--upload-source-code", source, "--amo-base-url", base);
  args.push("--timeout", "600000", "--approval-timeout", APPROVAL_MS);
  const env = { ...process.env, WEB_EXT_API_KEY: key, WEB_EXT_API_SECRET: secret };
  const run = spawnSync(program, args, { env, encoding: "utf8", maxBuffer: 1 << 26 });
  const said = `${run.stdout ?? ""}${run.stderr ?? ""}${run.error ?? ""}`;
  console.log(said);
  const signed = readdirSync(artifacts).find((name) => name.endsWith(".xpi"));
  if (signed) return copyFileSync(join(artifacts, signed), out);
  if (said.includes("timeout exceeded")) return later("Mozilla's check takes longer than the time limit");
  // Another run may have sent it in between.
  const file = await sent(id, version);
  if (file) return take(file);
  throw new Error("web-ext did not sign the add-on, see its lines above");
}

async function main() {
  if (!key || !secret) {
    return notice("Firefox add-on not signed: the secrets AMO_KEY and AMO_SECRET are not set, setup uses the temporary add-on");
  }
  const manifest = JSON.parse(readFileSync(join(addon, "manifest.json"), "utf8"));
  const id = manifest.browser_specific_settings.gecko.id;
  const file = await sent(id, manifest.version);
  return file ? take(file) : sign(id, manifest.version);
}

main().catch((error) => {
  console.log(`::error::Firefox add-on: ${error.message}`);
  process.exitCode = 1;
});
