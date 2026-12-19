import logoSvg from "@branding/logo.svg?raw";
import { cn } from "@/lib/utils";

/**
 * Renders /branding/logo.svg inline so it follows the *app* theme (not just the OS).
 * The theme overrides for the placeholder's `.bw-*` classes live in globals.css;
 * a replacement logo without those classes simply renders as drawn.
 */
export function Logo({ className, title }: { className?: string; title?: string }) {
  return (
    <span
      role="img"
      aria-label={title}
      aria-hidden={title ? undefined : true}
      className={cn("bowerly-logo inline-block [&>svg]:size-full", className)}
      // Trusted, build-time asset from the repo's /branding folder.
      dangerouslySetInnerHTML={{ __html: logoSvg.replace(/<title[^>]*>.*?<\/title>/s, "") }}
    />
  );
}
