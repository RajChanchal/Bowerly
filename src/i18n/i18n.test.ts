import { execFileSync } from "node:child_process";
import { readdirSync } from "node:fs";
import { join } from "node:path";
import i18n, { LANGUAGES, applyDocumentLanguage, changeLanguage, getLanguage } from "@/i18n";

describe("languages registry", () => {
  it("has a locale file for every registered language and vice versa", () => {
    const files = readdirSync(join(__dirname, "../locales")).map((f) => f.replace(/\.json$/, ""));
    expect(files.sort()).toEqual(LANGUAGES.map((l) => l.code).sort());
  });

  it("declares a valid direction and Intl locale for each language", () => {
    for (const l of LANGUAGES) {
      expect(["ltr", "rtl"]).toContain(l.dir);
      expect(() => new Intl.NumberFormat(l.intlLocale)).not.toThrow();
    }
  });

  it("falls back to English for unknown codes", () => {
    expect(getLanguage("xx").code).toBe("en");
  });
});

describe("i18n key coverage", () => {
  it("passes the i18n-check script (no keys missing in English)", () => {
    expect(() =>
      execFileSync("node", ["scripts/i18n-check.mjs", "--strict"], { cwd: join(__dirname, "../.."), stdio: "pipe" }),
    ).not.toThrow();
  });
});

describe("switching language", () => {
  afterEach(async () => changeLanguage("en"));

  it("switches to Sindhi with RTL and back", async () => {
    await changeLanguage("sd");
    expect(document.documentElement.dir).toBe("rtl");
    expect(document.documentElement.lang).toBe("sd");
    expect(i18n.t("nav.settings")).toBe("سيٽنگون");
    await changeLanguage("en");
    expect(document.documentElement.dir).toBe("ltr");
    expect(i18n.t("nav.settings")).toBe("Settings");
  });

  it("falls back to English for a key missing in Sindhi", async () => {
    i18n.addResource("en", "translation", "test.onlyEnglish", "Only English");
    await changeLanguage("sd");
    expect(i18n.t("test.onlyEnglish")).toBe("Only English");
  });

  it("sets the font stack from the registry", () => {
    applyDocumentLanguage("sd");
    expect(document.documentElement.style.getPropertyValue("--font-app")).toContain("Noto Naskh Arabic");
    // Latin first: Naskh ships Latin glyphs too, which would render brand names in serif.
  });

  it("sets the heading font from the registry, defaulting to the body stack", () => {
    applyDocumentLanguage("sd");
    expect(document.documentElement.style.getPropertyValue("--font-heading-app")).toContain("AMBILE Ubaid");
    applyDocumentLanguage("en");
    expect(document.documentElement.style.getPropertyValue("--font-heading-app")).toBe(
      document.documentElement.style.getPropertyValue("--font-app"),
    );
  });
});

describe("native menu labels", () => {
  it("lists exactly the shell.* keys of en.json (shell.rs parses the same section)", async () => {
    const { SHELL_LABEL_KEYS } = await import("@/lib/api");
    const en = (await import("../locales/en.json")).default as { shell: Record<string, string> };
    expect([...SHELL_LABEL_KEYS].sort()).toEqual(Object.keys(en.shell).sort());
  });
});
