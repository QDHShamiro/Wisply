import { copyFileSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
const STYLES = ["app.css", "glass.css", "agents.css"];
const DESK = ["list.css", "look.css", "tokens.css", "sessions.css", "motion.css", "overlay.css"];
if (process.argv[2] === "clean") {
  for (const f of readdirSync("dist")) if (f.endsWith(".js")) rmSync(`dist/${f}`);
  rmSync("dist/phone", { recursive: true, force: true });
} else {
  for (const f of ["index.html", "overlay.html", ...STYLES, ...DESK, "icon.svg", ...readdirSync("static").filter((f) => f.startsWith("film-"))]) copyFileSync(`static/${f}`, `dist/${f}`);
  copyFileSync("node_modules/@xterm/xterm/css/xterm.css", "dist/xterm.css");
  mkdirSync("dist/phone", { recursive: true });
  copyFileSync("static/phone.html", "dist/phone/phone.html");
  writeFileSync("dist/phone/phone.css", [...STYLES, "list.css", "look.css", "sessions.css", "motion.css", "phone.css"].map((f) => readFileSync(`static/${f}`, "utf8")).join(""));
  copyFileSync("static/icon.svg", "dist/phone/icon.svg");
}
