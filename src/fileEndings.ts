import { ON_LINUX } from "./linux";

/// The endings a window for choosing a file shows. On Linux it takes capital
/// letters for others (rfd 0.16, gtk_file_filter_add_pattern), and a disc's
/// PS3_DISC.SFB or the console's PS3UPDAT.PUP wouldn't be there to choose.
export function endings(...names: string[]): string[] {
  return ON_LINUX ? names.flatMap((name) => [name, name.toUpperCase()]) : names;
}
