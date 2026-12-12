// Builds the extension for each browser family into artifacts/extension/<target>:
// the shared sources plus that family's manifest, stamped with the version
// git gives (as Nerdbank.GitVersioning computes it for the Rust build:
// major.minor from version.json, then the commit height since it changed).

import { execFileSync } from "node:child_process";
import {
  cpSync,
  mkdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const git = (...args) =>
  execFileSync("git", args, { cwd: root, encoding: "utf8" }).trim();

function version() {
  const [major, minor] = JSON.parse(
    readFileSync(join(root, "version.json"), "utf8"),
  ).version.split(".");
  const changed = git("log", "-1", "--format=%H", "--", "version.json");
  const height = changed
    ? Number(git("rev-list", "--count", "HEAD", `^${changed}`)) + 1
    : 0;
  return `${major}.${minor ?? 0}.${height}`;
}

const stamped = version();
for (const target of ["chromium", "firefox"]) {
  const out = join(root, "artifacts", "extension", target);
  rmSync(out, { recursive: true, force: true });
  mkdirSync(out, { recursive: true });
  cpSync(join(root, "extension", "src"), out, { recursive: true });
  const manifest = JSON.parse(
    readFileSync(join(root, "extension", `manifest.${target}.json`), "utf8"),
  );
  manifest.version = stamped;
  writeFileSync(
    join(out, "manifest.json"),
    JSON.stringify(manifest, null, 2) + "\n",
  );
  console.log(`${target}: ${out} (version ${stamped})`);
}
