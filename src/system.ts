/// Which system Omoio runs on, as the backend says before any page's script
/// runs (src-tauri/src/system.rs), and the words that differ between the two.

export const linux = (window as { __OMOIO_SYSTEM__?: string }).__OMOIO_SYSTEM__ === "linux";

/// On Linux, GTK file filters are case-sensitive, so Sony's `PS3UPDAT.PUP` or
/// uppercase disc dumps would be hidden without uppercase variants.
export function dialogExtensions(extensions: readonly string[]): string[] {
  if (!linux) return [...extensions];
  const out: string[] = [];
  for (const ext of extensions) {
    if (!out.includes(ext)) out.push(ext);
    const upper = ext.toUpperCase();
    if (!out.includes(upper)) out.push(upper);
    const lower = ext.toLowerCase();
    if (!out.includes(lower)) out.push(lower);
  }
  return out;
}
