#!/usr/bin/env node
/**
 * Reports missing and unused translation keys per language.
 *   node scripts/i18n-check.mjs            → report, exit 1 if English is missing keys used in code
 *   node scripts/i18n-check.mjs --strict   → also exit 1 if any language is missing keys
 *
 * "Used" keys are found statically: t("a.b"), i18nKey="a.b", and template keys like
 * t(`nav.${x}`) count as a prefix that covers every key under it.
 */
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const localesDir = join(root, "src/locales");
const registry = JSON.parse(readFileSync(join(root, "src/i18n/languages.json"), "utf8"));
const strict = process.argv.includes("--strict");

const flatten = (obj, prefix = "") =>
  Object.entries(obj).flatMap(([k, v]) => {
    if (k === "_meta") return [];
    const key = prefix ? `${prefix}.${k}` : k;
    return v && typeof v === "object" ? flatten(v, key) : [key];
  });

// Plural suffixes (i18next v4 JSON) map back to their base key.
const PLURAL = /_(zero|one|two|few|many|other)$/;
const base = (k) => k.replace(PLURAL, "");

const walk = (dir) =>
  readdirSync(dir).flatMap((name) => {
    const p = join(dir, name);
    if (name === "node_modules" || name === "ui") return [];
    return statSync(p).isDirectory() ? walk(p) : /\.(tsx?|jsx?)$/.test(name) && !/\.test\./.test(name) ? [p] : [];
  });

const exact = new Set();
const prefixes = new Set();
for (const file of walk(join(root, "src"))) {
  const src = readFileSync(file, "utf8");
  for (const m of src.matchAll(/\bt\(\s*["']([\w.-]+)["']/g)) exact.add(m[1]);
  for (const m of src.matchAll(/i18nKey=["']([\w.-]+)["']/g)) exact.add(m[1]);
  for (const m of src.matchAll(/\bt\(\s*`([\w.-]*)\$\{/g)) prefixes.add(m[1]);
}

const isUsed = (key) => exact.has(base(key)) || [...prefixes].some((p) => p && key.startsWith(p));

let failed = false;
const en = new Set(flatten(JSON.parse(readFileSync(join(localesDir, "en.json"), "utf8"))).map(base));

const missingInEn = [...exact].filter((k) => !en.has(k));
if (missingInEn.length) {
  failed = true;
  console.log(`✖ en: ${missingInEn.length} key(s) used in code but not defined:`);
  missingInEn.forEach((k) => console.log(`    ${k}`));
}

for (const lang of registry.languages) {
  let data;
  try {
    data = JSON.parse(readFileSync(join(localesDir, `${lang.code}.json`), "utf8"));
  } catch {
    console.log(`✖ ${lang.code}: registered in languages.json but src/locales/${lang.code}.json is missing or invalid`);
    failed = true;
    continue;
  }
  const keys = new Set(flatten(data).map(base));
  const missing = [...en].filter((k) => !keys.has(k));
  const extra = [...keys].filter((k) => !en.has(k));
  const unused = lang.code === "en" ? [...en].filter((k) => !isUsed(k)) : [];
  const review = data._meta?.needsNativeReview ? "  (needs native-speaker review)" : "";
  console.log(`${missing.length ? "⚠" : "✔"} ${lang.code} (${lang.englishName}): ${keys.size}/${en.size} keys${review}`);
  missing.forEach((k) => console.log(`    missing: ${k}`));
  extra.forEach((k) => console.log(`    not in en (stale?): ${k}`));
  unused.forEach((k) => console.log(`    unused in code: ${k}`));
  if (strict && missing.length) failed = true;
}

const orphan = readdirSync(localesDir)
  .filter((f) => f.endsWith(".json"))
  .map((f) => f.replace(/\.json$/, ""))
  .filter((c) => !registry.languages.some((l) => l.code === c));
orphan.forEach((c) => console.log(`⚠ ${c}.json exists but is not in src/i18n/languages.json`));

// Long-form pages: content/<lang>/<page>.md. A missing page falls back to English in the app,
// so it's a warning (an error with --strict), like a missing key.
const contentDir = join(root, "content");
const pagesIn = (code) => {
  try {
    return readdirSync(join(contentDir, code)).filter((f) => f.endsWith(".md"));
  } catch {
    return [];
  }
};
const enPages = pagesIn("en");
for (const lang of registry.languages) {
  const have = pagesIn(lang.code);
  const missing = enPages.filter((p) => !have.includes(p));
  const review = have.filter((p) => /^---[\s\S]*?needsNativeReview:\s*true[\s\S]*?---/.test(readFileSync(join(contentDir, lang.code, p), "utf8")));
  const note = review.length ? `  (needs native-speaker review: ${review.join(", ")})` : "";
  console.log(`${missing.length ? "⚠" : "✔"} content/${lang.code}: ${have.length}/${enPages.length} pages${note}`);
  missing.forEach((p) => console.log(`    missing: content/${lang.code}/${p} (English is shown instead)`));
  if (strict && missing.length) failed = true;
}

console.log(`\nScanned ${relative(root, join(root, "src"))}: ${exact.size} keys + ${prefixes.size} dynamic prefixes.`);
process.exit(failed ? 1 : 0);
