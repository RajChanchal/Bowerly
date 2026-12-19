import { describe, expect, it } from "vitest";
import { brand } from "./brand";
import { fillPlaceholders, getContent, parseFrontMatter, parseHelp } from "./content";

describe("content", () => {
  it("reads front matter", () => {
    const { meta, body } = parseFrontMatter("---\nneedsNativeReview: true\n---\n# Hi\n");
    expect(meta).toEqual({ needsNativeReview: "true" });
    expect(body).toBe("# Hi\n");
    expect(parseFrontMatter("# No meta").body).toBe("# No meta");
  });

  it("fills brand placeholders and leaves unknown ones", () => {
    expect(fillPlaceholders("{{bundleId}} {{nope}}")).toBe(`${brand.bundleId} {{nope}}`);
  });

  it("keeps or drops sections by whether the value is set", () => {
    const v = { url: "https://x.test", none: "" };
    expect(fillPlaceholders("A{{#url}} [link]({{url}}){{/url}}.", v)).toBe("A [link](https://x.test).");
    expect(fillPlaceholders("A{{#none}} [link]({{none}}){{/none}}.", v)).toBe("A.");
    expect(fillPlaceholders("{{^none}}fallback{{/none}}{{^url}}hidden{{/url}}", v)).toBe("fallback");
    expect(fillPlaceholders("{{#nope}}kept{{/nope}}", v)).toBe("{{#nope}}kept{{/nope}}");
  });

  it("leaves no unfilled placeholder or empty link in shipped content", () => {
    for (const page of ["help", "privacy"] as const)
      for (const lang of ["en", "sd"]) {
        const { markdown } = getContent(page, lang);
        expect(markdown, `${lang}/${page}`).not.toMatch(/\{\{/);
        expect(markdown, `${lang}/${page}`).not.toMatch(/\]\(\s*\)/);
      }
  });

  it("splits help into sections and questions", () => {
    const help = parseHelp("# Help\nIntro\n## A\nAbout A\n### Q1?\nOne\n\nmore\n### Q2?\nTwo\n## B\n### Q3?\nThree");
    expect(help.intro).toBe("Intro");
    expect(help.sections.map((s) => s.id)).toEqual(["s1", "s2"]);
    expect(help.sections[0]!.intro).toBe("About A");
    expect(help.sections[0]!.questions).toEqual([
      { id: "s1-q1", question: "Q1?", answer: "One\n\nmore" },
      { id: "s1-q2", question: "Q2?", answer: "Two" },
    ]);
    expect(help.sections[1]!.questions[0]!.answer).toBe("Three");
  });

  it("ships help and privacy in every language, with the same help structure", () => {
    for (const page of ["help", "privacy"] as const) {
      for (const lang of ["en", "sd"]) {
        const c = getContent(page, lang);
        expect(c.lang).toBe(lang);
        expect(c.markdown).not.toMatch(/\{\{\w+\}\}/);
      }
    }
    expect(getContent("help", "sd").needsNativeReview).toBe(true);
    expect(getContent("privacy", "sd").needsNativeReview).toBe(true);
    expect(getContent("help", "en").needsNativeReview).toBe(false);
    // Same sections and questions in the same order, so a translation can't silently drop one.
    const shape = (lang: string) => parseHelp(getContent("help", lang).markdown).sections.map((s) => s.questions.length);
    expect(shape("sd")).toEqual(shape("en"));
  });

  it("falls back to English for an untranslated language", () => {
    expect(getContent("help", "xx").lang).toBe("en");
  });
});
