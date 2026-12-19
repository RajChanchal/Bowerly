import { brand, brandLinks, brandText, helpUrl } from "@/lib/brand";
import { FALLBACK_LANGUAGE } from "@/i18n";

// Long-form pages live in /content/<lang>/<page>.md, picked up automatically.
const pages = import.meta.glob<string>("../../content/*/*.md", { query: "?raw", import: "default", eager: true });

export type ContentPage = "privacy" | "help";

export interface Content {
  markdown: string;
  /** Language the text is actually in (English when the page isn't translated yet). */
  lang: string;
  /** From the front matter: a translation still waiting for a native speaker. */
  needsNativeReview: boolean;
}

/**
 * `{{name}}` in content files is replaced with values from /branding, so names and links are
 * written in one place. A link with an empty URL is "", and its section is left out.
 */
export const placeholders = (lang: string): Record<string, string> => ({
  appName: brand.appName,
  bundleId: brand.bundleId,
  license: brand.license,
  publisher: brandText("publisher", lang),
  repoUrl: brandLinks.repo,
  issuesUrl: brandLinks.issues,
  translateUrl: brandLinks.translate,
  contactUrl: brandLinks.contact,
  helpUrl,
});

/** Splits an optional `---` front-matter block (flat `key: value` lines) from the body. */
export function parseFrontMatter(raw: string): { meta: Record<string, string>; body: string } {
  const m = /^---\r?\n([\s\S]*?)\r?\n---\r?\n?/.exec(raw);
  if (!m) return { meta: {}, body: raw };
  const meta: Record<string, string> = {};
  for (const line of m[1]!.split(/\r?\n/)) {
    const i = line.indexOf(":");
    if (i > 0) meta[line.slice(0, i).trim()] = line.slice(i + 1).trim();
  }
  return { meta, body: raw.slice(m[0].length) };
}

/**
 * Fills `{{name}}`, after keeping or dropping sections: `{{#name}}…{{/name}}` stays only when the
 * value is non-empty, `{{^name}}…{{/name}}` only when it is empty, so a sentence goes away with its
 * link instead of pointing nowhere. Sections may nest (different names); unknown names are left.
 */
export function fillPlaceholders(text: string, values: Record<string, string> = placeholders(FALLBACK_LANGUAGE)): string {
  const section = /\{\{([#^])(\w+)\}\}([\s\S]*?)\{\{\/\2\}\}/g;
  let prev: string;
  do {
    prev = text;
    text = text.replace(section, (all, kind: string, key: string, body: string) =>
      !(key in values) ? all : Boolean(values[key]) === (kind === "#") ? body : "",
    );
  } while (text !== prev);
  return text.replace(/\{\{(\w+)\}\}/g, (all, key: string) => values[key] ?? all);
}

export function getContent(page: ContentPage, lang: string): Content {
  const find = (l: string) => pages[`../../content/${l}/${page}.md`];
  const own = find(lang);
  const used = own ? lang : FALLBACK_LANGUAGE;
  const { meta, body } = parseFrontMatter(own ?? find(FALLBACK_LANGUAGE) ?? "");
  return { markdown: fillPlaceholders(body, placeholders(used)), lang: used, needsNativeReview: meta.needsNativeReview === "true" };
}

export interface HelpQuestion {
  id: string;
  question: string;
  answer: string;
}
export interface HelpSection {
  id: string;
  title: string;
  intro: string;
  questions: HelpQuestion[];
}

/**
 * Help files are `# Title`, then `## Section` headings, each with `### Question`
 * entries whose bodies are Markdown. Text before the first `##` is the page intro.
 * Ids are positional (s1, s1-q2…), so they're stable across languages.
 */
export function parseHelp(markdown: string): { intro: string; sections: HelpSection[] } {
  const sections: HelpSection[] = [];
  const intro: string[] = [];
  let section: HelpSection | null = null;
  let question: HelpQuestion | null = null;
  const body: string[] = [];
  const flush = () => {
    const text = body.splice(0).join("\n").trim();
    if (question) question.answer = text;
    else if (section) section.intro = text;
    else intro.push(text);
  };
  for (const line of markdown.split(/\r?\n/)) {
    if (/^#\s/.test(line)) continue; // the page title comes from the UI
    const h2 = /^##\s+(.+)$/.exec(line);
    const h3 = /^###\s+(.+)$/.exec(line);
    if (h2) {
      flush();
      question = null;
      section = { id: `s${sections.length + 1}`, title: h2[1]!.trim(), intro: "", questions: [] };
      sections.push(section);
    } else if (h3 && section) {
      flush();
      question = { id: `${section.id}-q${section.questions.length + 1}`, question: h3[1]!.trim(), answer: "" };
      section.questions.push(question);
    } else body.push(line);
  }
  flush();
  return { intro: intro.join("\n").trim(), sections };
}
