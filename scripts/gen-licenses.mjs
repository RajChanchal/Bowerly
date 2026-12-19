#!/usr/bin/env node
/**
 * Generates src/generated/third-party.json: every package that ships inside Bowerly,
 * with its version, license and source link. Shown under About → Third-party licenses.
 *
 *   node scripts/gen-licenses.mjs        (also runs as part of `npm run build`)
 *
 * Sources:
 *   - Rust: `cargo metadata`, normal (non-dev, non-build) dependencies reachable from the
 *     app crate, for the platforms we ship (macOS arm64/x64, Windows x64).
 *   - JavaScript: `npm query .prod` (production dependencies only).
 *   - Bundled things that are not packages (llama.cpp's own license, fonts):
 *     scripts/third-party.extra.json.
 *   - Downloadable AI models are listed by the app at runtime (third_party_models).
 *
 * If cargo or npm can't run (e.g. offline before the first cargo fetch), the previous
 * list for that ecosystem is kept and a warning is printed.
 */
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const outFile = join(root, "src/generated/third-party.json");
const PLATFORMS = ["aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-pc-windows-msvc"];

const previous = existsSync(outFile) ? JSON.parse(readFileSync(outFile, "utf8")) : { rust: [], js: [] };

/** git+https://github.com/a/b.git, git@github.com:a/b → https://github.com/a/b */
function cleanUrl(u) {
  if (!u) return null;
  let url = typeof u === "string" ? u : u.url;
  if (!url) return null;
  url = url
    .replace(/^git\+/, "")
    .replace(/^git:\/\//, "https://")
    .replace(/^ssh:\/\/git@/, "https://")
    .replace(/^git@([^:]+):/, "https://$1/")
    .replace(/\.git$/, "");
  if (/^github:/.test(url)) url = url.replace(/^github:/, "https://github.com/");
  if (/^[\w.-]+\/[\w.-]+$/.test(url)) url = `https://github.com/${url}`; // "owner/repo" shorthand
  return /^https?:\/\//.test(url) ? url : null;
}

const byName = (a, b) => a.name.localeCompare(b.name, "en") || a.version.localeCompare(b.version, "en");

function rustPackages() {
  const args = ["metadata", "--format-version", "1", "--manifest-path", join(root, "src-tauri/Cargo.toml")];
  for (const p of PLATFORMS) args.push("--filter-platform", p);
  const meta = JSON.parse(execFileSync("cargo", args, { maxBuffer: 256 * 1024 * 1024, stdio: ["ignore", "pipe", "ignore"] }));
  const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
  const pkgs = new Map(meta.packages.map((p) => [p.id, p]));
  const seen = new Set();
  const stack = [meta.resolve.root];
  while (stack.length) {
    const id = stack.pop();
    for (const d of nodes.get(id)?.deps ?? []) {
      const normal = d.dep_kinds.some((k) => k.kind === null);
      if (normal && !seen.has(d.pkg)) {
        seen.add(d.pkg);
        stack.push(d.pkg);
      }
    }
  }
  return [...seen]
    .map((id) => pkgs.get(id))
    .filter(Boolean)
    .map((p) => ({
      name: p.name,
      version: p.version,
      license: p.license ?? (p.license_file ? "SEE LICENSE FILE" : "UNKNOWN"),
      url: cleanUrl(p.repository) ?? cleanUrl(p.homepage) ?? `https://crates.io/crates/${p.name}`,
    }))
    .sort(byName);
}

function jsPackages() {
  const all = JSON.parse(execFileSync("npm", ["query", ".prod"], { cwd: root, shell: process.platform === "win32", maxBuffer: 64 * 1024 * 1024, stdio: ["ignore", "pipe", "ignore"] }));
  const own = JSON.parse(readFileSync(join(root, "package.json"), "utf8")).name;
  const unique = new Map();
  for (const p of all) {
    if (p.name === own || p.dev) continue;
    const license = typeof p.license === "string" ? p.license : (p.license?.type ?? "UNKNOWN");
    unique.set(`${p.name}@${p.version}`, {
      name: p.name,
      version: p.version,
      license,
      url: cleanUrl(p.repository) ?? cleanUrl(p.homepage) ?? `https://www.npmjs.com/package/${p.name}`,
    });
  }
  return [...unique.values()].sort(byName);
}

function attempt(label, fn, fallback) {
  try {
    return fn();
  } catch (e) {
    console.warn(`⚠ ${label}: ${e.message.split("\n")[0]}. Keeping the previous list (${fallback.length}).`);
    return fallback;
  }
}

const rust = attempt("cargo metadata", rustPackages, previous.rust);
const js = attempt("npm query", jsPackages, previous.js);
const bundled = JSON.parse(readFileSync(join(root, "scripts/third-party.extra.json"), "utf8")).items;

mkdirSync(join(root, "src/generated"), { recursive: true });
writeFileSync(outFile, `${JSON.stringify({ bundled, rust, js }, null, 1)}\n`);
console.log(`✔ third-party.json: ${bundled.length} bundled, ${rust.length} Rust crates, ${js.length} JavaScript packages`);
