// Trial only: times `wisply open` of 5.9.0 (A) against this build (B), alternating, and compares the answers.
import { spawnSync, spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const MODE = process.argv[2]; // windows | brave | own
const ROUNDS = Number(process.env.ROUNDS || 4);
const T = process.env.RUNNER_TEMP;
const win = process.platform === "win32";
const PAGES = [
  "https://news.ycombinator.com/", "https://www.bbc.com/news", "https://www.tagesschau.de/",
  "https://books.toscrape.com/", "https://www.ikea.com/de/de/", "https://webscraper.io/test-sites/e-commerce/allinone",
  "https://docs.python.org/3/library/asyncio.html", "https://developer.mozilla.org/en-US/docs/Web/JavaScript",
  "https://github.com/rust-lang/rust", "https://en.wikipedia.org/wiki/Web_browser",
  "https://todomvc.com/examples/react/dist/", "https://react.dev/learn", "https://httpbin.org/delay/3",
  "https://www.timeanddate.com/worldclock/", "https://www.theguardian.com/international",
];
const sleep = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
const say = (...a) => console.log(...a);

function run(v, args, ms = 90000) {
  const r = spawnSync(v.bin, args, { env: v.env, encoding: "utf8", timeout: ms });
  return (r.stdout || "") + (r.stderr || "") + (r.error ? " " + r.error.message : "");
}

const exe = (n) => n + (win ? ".exe" : "");
const src = { A: path.resolve("v590"), B: path.resolve(".") };
const programs = { A: path.resolve("old"), B: path.resolve("target/ci") };

function version(k, home) {
  const env = { ...process.env, WISPLY_SOURCE: src[k] };
  if (!win) env.HOME = home;
  return { k, home, env, bin: path.join(programs[k], exe("wisply")), state: path.join(win ? process.env.USERPROFILE : home, ".wisply") };
}

function connected(v) {
  for (let i = 0; i < 120; i++) {
    if ((MODE === "own" ? /^browser .*\| ext /m : new RegExp(`^browser ${MODE === "windows" ? "chrome" : "brave"} .*\\| ext `, "m")).test(run(v, ["status"]))) return true;
    sleep(500);
  }
  return false;
}

function startLinux(v, n) {
  fs.mkdirSync(path.join(v.home, ".config/BraveSoftware/Brave-Browser"), { recursive: true });
  spawn("Xvfb", [`:${99 - n}`, "-screen", "0", "1600x1000x24"], { detached: true, stdio: "ignore" }).unref();
  sleep(1500);
  v.env.DISPLAY = `:${99 - n}`;
  say(run(v, ["setup", "--manual"], 200000));
  v.bin = path.join(v.state, "bin", "wisply");
  if (MODE === "own") return say(run(v, ["browser", "use", "wisply"]));
  const log = fs.openSync(path.join(T, `browser-${v.k}.log`), "w");
  spawn("brave-browser", ["--no-sandbox", `--user-data-dir=${v.home}/.config/BraveSoftware/Brave-Browser`, "--no-first-run",
    "--no-default-browser-check", `--load-extension=${v.state}/extension`, "--window-size=1300,900", "about:blank"],
    { env: v.env, detached: true, stdio: ["ignore", log, log] }).unref();
  if (!connected(v)) throw new Error("no extension in " + v.k + "\n" + run(v, ["status"]));
  say(run(v, ["browser", "use", "brave"]));
}

// Windows has one Chrome and one native host: each version's files are kept aside and put in place in turn.
const chrome = () => ["C:/Program Files", "C:/Program Files (x86)", process.env.LOCALAPPDATA]
  .map((d) => `${d}/Google/Chrome/Application/chrome.exe`).find((p) => fs.existsSync(p));
const kill = () => spawnSync("taskkill", ["/F", "/IM", "chrome.exe"]);

function installWindows(v) {
  say(run(v, ["setup", "chrome"], 500000));
  v.bin = path.join(v.state, "bin", "wisply.exe");
  say(run(v, ["status"]));
  run(v, ["stop"]);
  kill();
  sleep(2000);
  for (const d of ["bin", "extension"]) fs.cpSync(path.join(v.state, d), path.join(T, "keep", v.k, d), { recursive: true });
}

function useWindows(v) {
  kill();
  run(v, ["stop"]);
  sleep(1500);
  v.bin = path.join(v.state, "bin", "wisply.exe");
  for (const d of ["bin", "extension"]) {
    fs.rmSync(path.join(v.state, d), { recursive: true, force: true });
    fs.cpSync(path.join(T, "keep", v.k, d), path.join(v.state, d), { recursive: true });
  }
  spawn(chrome(), ["--no-first-run", "--no-default-browser-check", "--window-size=1300,900", "about:blank"], { detached: true, stdio: "ignore" }).unref();
  if (!connected(v)) throw new Error("no extension in " + v.k + "\n" + run(v, ["status"]));
  run(v, ["reload-extension"]);
  sleep(2000);
  if (!connected(v)) throw new Error("no extension after reload in " + v.k);
  say(run(v, ["browser", "use", "chrome"]));
}

const results = [];
function open(v, url, round) {
  const t0 = process.hrtime.bigint();
  const out = run(v, ["open", url]);
  const ms = Number(process.hrtime.bigint() - t0) / 1e6;
  sleep(2500);
  const later = run(v, ["snap", "--all"]);
  results.push({ v: v.k, url, round, ms, out, later });
  say(`r${round} ${v.k} ${Math.round(ms)} ms ${url} | ${out.split("\n")[0].slice(0, 90)}`);
}

const A = version("A", path.join(T, "home-a"));
const B = version("B", path.join(T, "home-b"));
if (MODE === "windows") {
  installWindows(B);
  installWindows(A);
} else {
  startLinux(A, 0);
  startLinux(B, 1);
}
for (let round = 1; round <= ROUNDS; round++) {
  const order = round % 2 ? [A, B] : [B, A];
  if (MODE === "windows") {
    for (const v of order) {
      useWindows(v);
      run(v, ["open", "https://example.com"]);
      for (const url of PAGES) open(v, url, round);
    }
  } else {
    if (round === 1) for (const v of order) run(v, ["open", "https://example.com"]);
    for (const url of PAGES) for (const v of order) open(v, url, round);
  }
}

// Lines an answer lists: elements and said text, without refs, counts and link targets.
const lines = (text) => new Set(text.split("\n").filter((l) => /^(f\d+\.)?e\d+ /.test(l)).map((l) =>
  l.replace(/^(f\d+\.)?e\d+ /, "").replace(/ ->\S*/, "").replace(/ \*$/, "").replace(/\d+/g, "0").trim()));
const title = (text) => (text.split("\n")[0].match(/^\[t\d+\] (.*?) - /) || [, ""])[1];
const pct = (a, p) => { const s = [...a].sort((x, y) => x - y); const i = (s.length - 1) * p; return s[Math.floor(i)] + (s[Math.ceil(i)] - s[Math.floor(i)]) * (i % 1); };
const of = (v, url) => results.filter((r) => r.v === v && (!url || r.url === url));
const report = [];
for (const url of PAGES) {
  const a = of("A", url), b = of("B", url);
  const stable = [...lines(a[0].out)].filter((l) => a.every((r) => lines(r.out).has(l)));
  const have = (r) => stable.filter((l) => lines(r.out).has(l)).length;
  const lost = stable.filter((l) => !b.every((r) => lines(r.out).has(l)));
  const cover = stable.length ? Math.round((100 * b.reduce((n, r) => n + have(r), 0)) / (stable.length * b.length)) : 100;
  report.push(`${url}\n  median A ${Math.round(pct(a.map((r) => r.ms), 0.5))} B ${Math.round(pct(b.map((r) => r.ms), 0.5))} | A lines ${stable.length}, B has ${cover}% | titles ${title(a.at(-1).out) === title(b.at(-1).out) ? "same" : `differ: ${title(a.at(-1).out)} / ${title(b.at(-1).out)}`}` +
    (lost.length ? "\n  missing: " + lost.slice(0, 6).join(" ; ") : ""));
}
for (const p of [0.5, 0.9]) {
  const a = pct(of("A").map((r) => r.ms), p), b = pct(of("B").map((r) => r.ms), p);
  report.push(`${p === 0.5 ? "median" : "p90"}: A ${Math.round(a)} ms, B ${Math.round(b)} ms, ${Math.round(100 * (1 - b / a))}% lower`);
}
say(report.join("\n"));
const out = path.join(T, "bench");
fs.mkdirSync(out, { recursive: true });
fs.writeFileSync(path.join(out, "results.json"), JSON.stringify(results, null, 1));
for (const v of [A, B]) {
  const log = path.join(v.state, "open-steps.log");
  if (fs.existsSync(log)) fs.copyFileSync(log, path.join(out, `steps-${v.k}.log`));
}
if (MODE === "windows") kill();
for (const v of [A, B]) run(v, ["stop"]);
