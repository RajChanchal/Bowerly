import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import en from "@/locales/en.json";
import { brand, brandLinks, brandText, helpUrl } from "./brand";

// Vitest runs from the repo root.
const read = (rel: string) => readFileSync(resolve(process.cwd(), rel), "utf8");
const tauriConf = JSON.parse(read("src-tauri/tauri.conf.json")) as { identifier: string; productName: string };
const pkg = JSON.parse(read("package.json")) as { license: string };

// Branding is swapped by editing /branding/branding.json; these keep the copies elsewhere in step.
describe("branding", () => {
  it("matches the Tauri config", () => {
    expect(tauriConf.identifier).toBe(brand.bundleId);
    expect(tauriConf.productName).toBe(brand.appName);
  });

  it("matches the package licenses and repository", () => {
    const cargo = read("src-tauri/Cargo.toml");
    if (brand.repoUrl) expect(cargo).toContain(`repository = "${brand.repoUrl}"`);
    expect(cargo).toContain(`license = "${brand.license}"`);
    expect(pkg.license).toBe(brand.license);
  });

  it("is the source of the English taglines", () => {
    expect(en.about.tagline).toBe(brand.tagline);
    expect(en.app.tagline).toBe(brand.shortTagline);
  });

  it("has only https links and a plain support email", () => {
    for (const url of [brand.repoUrl, brand.issuesUrl, brand.translateUrl, brand.supportUrl]) if (url) expect(url).toMatch(/^https:\/\//);
    if (brand.supportEmail) expect(brand.supportEmail).toMatch(/^[^\s@:/]+@[^\s@:/]+\.[^\s@:/]+$/);
  });

  it("links to the source code and issues, and builds the help link", () => {
    expect(brandLinks.repo).toBe(brand.repoUrl);
    expect(brandLinks.issues).toBe(brand.issuesUrl);
    expect(helpUrl).toBe(brandLinks.issues || brandLinks.contact);
    expect(brandLinks.contact).toBe(brand.supportUrl || (brand.supportEmail ? `mailto:${brand.supportEmail}` : ""));
  });

  it("falls back to English for untranslated names", () => {
    expect(brandText("publisher", "xx")).toBe(brand.publisher);
    expect(brandText("copyrightHolder", "xx")).toBe(brand.copyrightHolder);
    expect(brandText("publisherFull", "en")).toBe(brand.publisherFull || brand.publisher);
    // No long form: the translated short name, not the English one.
    if (!brand.publisherFull && !brand.i18n?.sd?.publisherFull) expect(brandText("publisherFull", "sd")).toBe(brandText("publisher", "sd"));
  });
});
