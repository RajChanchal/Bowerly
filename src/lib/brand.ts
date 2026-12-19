import raw from "@branding/branding.json";

type Translatable = "publisher" | "publisherFull" | "copyrightHolder";

export interface Brand {
  appName: string;
  tagline: string;
  shortTagline: string;
  bundleId: string;
  publisher: string;
  publisherFull?: string;
  copyrightHolder: string;
  license: string;
  repoUrl?: string;
  issuesUrl?: string;
  translateUrl?: string;
  supportUrl?: string;
  supportEmail?: string;
  i18n?: Record<string, Partial<Record<Translatable, string>>>;
}

/** /branding/branding.json: Bowerly's name, publisher and links (see TRADEMARKS.md). */
export const brand: Brand = raw;

const url = (u?: string) => (u ?? "").trim();
const email = url(brand.supportEmail);

/**
 * The links the app may show. Empty means "hide it": a link is never shown
 * broken.
 */
export const brandLinks = {
  repo: url(brand.repoUrl),
  issues: url(brand.issuesUrl),
  translate: url(brand.translateUrl),
  contact: url(brand.supportUrl) || (email ? `mailto:${email}` : ""),
};

/** Where to send someone who needs help: the issue tracker, else Contact / Support. */
export const helpUrl = brandLinks.issues || brandLinks.contact;

/** A brand name in the UI language (branding.json → i18n.<lang>), else the English value. */
export function brandText(field: Translatable, lang: string): string {
  const own = brand.i18n?.[lang]?.[field] || brand[field];
  // Without a long form, the short name is used, translated too.
  return own || (field === "publisherFull" ? brandText("publisher", lang) : "");
}
