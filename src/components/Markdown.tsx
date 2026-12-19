import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { openExternal } from "@/lib/api";

const components: Components = {
  h1: ({ children }) => <h1 className="mb-4 text-2xl font-semibold tracking-tight text-balance">{children}</h1>,
  h2: ({ children }) => <h2 className="mt-8 mb-3 text-lg font-semibold text-balance">{children}</h2>,
  h3: ({ children }) => <h3 className="mt-6 mb-2 font-semibold">{children}</h3>,
  p: ({ children }) => <p className="my-3 leading-relaxed text-pretty text-foreground/90">{children}</p>,
  ul: ({ children }) => <ul className="my-3 list-disc space-y-1.5 ps-6 marker:text-brand">{children}</ul>,
  ol: ({ children }) => <ol className="my-3 list-decimal space-y-1.5 ps-6">{children}</ol>,
  li: ({ children }) => <li className="leading-relaxed">{children}</li>,
  strong: ({ children }) => <strong className="font-semibold text-foreground">{children}</strong>,
  code: ({ children }) => <code className="rounded bg-muted px-1.5 py-0.5 text-[0.9em]" dir="ltr">{children}</code>,
  blockquote: ({ children }) => (
    <blockquote className="my-4 rounded-xl border-s-4 border-warning bg-warning/10 px-4 py-2 text-sm">{children}</blockquote>
  ),
  table: ({ children }) => (
    <div className="my-4 overflow-x-auto rounded-xl border">
      <table className="w-full text-sm">{children}</table>
    </div>
  ),
  th: ({ children }) => <th className="bg-muted px-3 py-2 text-start font-semibold">{children}</th>,
  td: ({ children }) => <td className="border-t px-3 py-2 align-top">{children}</td>,
  hr: () => <hr className="my-8 border-border" />,
  a: ({ href, children }) => (
    <a
      href={href}
      className="font-medium text-brand underline underline-offset-2 hover:no-underline"
      onClick={(e) => {
        if (href && /^https?:/.test(href)) {
          e.preventDefault();
          void openExternal(href);
        }
      }}
    >
      {children}
    </a>
  ),
};

/** Renders trusted, bundled Markdown (no raw HTML is allowed through). */
export function Markdown({ children, lang }: { children: string; lang?: string }) {
  return (
    <div lang={lang} className="max-w-3xl">
      <ReactMarkdown components={components} remarkPlugins={[remarkGfm]} skipHtml>
        {children}
      </ReactMarkdown>
    </div>
  );
}
