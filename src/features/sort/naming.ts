/**
 * Mirrors the Rust naming rules (`core::naming`) for the conflict dialog's
 * previews. The backend decides the real names.
 */
export function splitName(name: string): [string, string | null] {
  const i = name.lastIndexOf(".");
  return i > 0 && i < name.length - 1 ? [name.slice(0, i), name.slice(i + 1)] : [name, null];
}

export const numberedName = (name: string, n: number) => {
  const [stem, ext] = splitName(name);
  return `${stem}-${String(n).padStart(2, "0")}${ext ? `.${ext}` : ""}`;
};

export const duplicatesFolderName = (name: string) => `${splitName(name)[0]}-duplicates`;
