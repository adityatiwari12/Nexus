// Writes the license notices that the installer puts next to Nexus.
// Needs cargo-about (https://github.com/EmbarkStudios/cargo-about) and `npm ci` in apps/desktop.
// Run from the repository root: node tools/notices/notices.mjs
import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const OUTPUT = "apps/desktop/src-tauri/installer/THIRD-PARTY-NOTICES.txt";
const MODULES = "apps/desktop/node_modules";
const RULE = "=".repeat(80);

// With every package at hand the rest needs no network.
execFileSync("cargo", ["fetch", "--locked"], { stdio: "inherit" });
const rust = execFileSync(
  "cargo-about",
  ["generate", "--frozen", "--fail", "--workspace", "-c", "tools/notices/about.toml", "tools/notices/notices.hbs"],
  { encoding: "utf8", maxBuffer: 64 * 1024 * 1024, stdio: ["ignore", "pipe", "inherit"] },
);

// Tailwind is a build tool, but parts of its style sheet end up in the interface.
const lock = JSON.parse(readFileSync("apps/desktop/package-lock.json", "utf8")).packages;
const shipped = Object.entries(lock).filter(
  ([path, { dev, optional }]) =>
    path === "node_modules/tailwindcss" || (path !== "" && !dev && !optional),
);
const texts = new Map();
for (const [path, { version, license }] of shipped) {
  const folder = join(MODULES, path.slice("node_modules/".length));
  const files = readdirSync(folder).filter((name) => /^(licen[sc]e|notice)/i.test(name));
  const text = files.map((name) => readFileSync(join(folder, name), "utf8").trim()).join("\n\n");
  const key = text || `Published under the ${license} license without a copy of its text.`;
  const name = `${path.slice(path.lastIndexOf("node_modules/") + "node_modules/".length)} ${version}`;
  texts.set(key, [...(texts.get(key) ?? []), name]);
}
const web = [...texts].map(
  ([text, names]) => `${RULE}\nUsed by:\n${names.map((name) => `  ${name}\n`).join("")}\n${text}\n`,
);

const notices = `Nexus contains the following open source software.

Packages under the Mozilla Public License 2.0 are used unchanged. Their source code is at the addresses given with them.

${rust.trim()}

${web.join("\n")}`;
writeFileSync(OUTPUT, notices.replace(/\r\n?/g, "\n").replace(/[ \t]+$/gm, ""));
console.log(`${OUTPUT}: ${shipped.length} npm packages`);
