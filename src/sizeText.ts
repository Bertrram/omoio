/// "34 MB", for files small enough that one may round to nothing.
export function fileSize(bytes: number): string {
  return bytes > 0 && bytes < 1024 ** 2 ? "Under 1 MB" : sizeText(bytes);
}

/// "19.4 GB", or nothing for a size that isn't known.
export function sizeText(bytes: number): string {
  if (bytes <= 0) return "";
  const gb = bytes / 1024 ** 3;
  if (gb >= 1000) return `${(gb / 1024).toFixed(1)} TB`;
  return gb >= 1 ? `${gb.toFixed(1)} GB` : `${Math.round(bytes / 1024 ** 2)} MB`;
}
