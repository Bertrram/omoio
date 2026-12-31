import { checkFiles, onFilesChecked, stopCheckingFiles } from "../api";
import { fileSize } from "../sizeText";
import { t } from "../language";
import { tellReads } from "./figureRead";

/// How far reading all of a game's files has come, or how the last time
/// ended. Kept here rather than with a button, since it goes on while pages
/// come and go. `followRead` draws it again at every step.
export interface FilesCheck {
  running: boolean;
  percent: number;
  said: string;
}

const checks = new Map<string, FilesCheck>();

export function filesCheck(titleId: string): FilesCheck {
  return checks.get(titleId) ?? { running: false, percent: 0, said: "" };
}

/// Starts reading, or stops it while it runs.
export async function pressFilesCheck(titleId: string): Promise<void> {
  if (filesCheck(titleId).running) return stopCheckingFiles();
  const change = (next: Partial<FilesCheck>) => {
    checks.set(titleId, { running: false, percent: 0, said: "", ...next });
    tellReads();
  };
  change({ running: true });
  const unlisten = onFilesChecked(({ title_id, done, of }) => {
    // Never 100 while it still runs.
    if (title_id === titleId && filesCheck(titleId).running) change({ running: true, percent: Math.min(99, Math.floor((done / of) * 100)) });
  });
  try {
    const size = fileSize(await checkFiles(titleId));
    change({ said: t("Omoio read all {size}, and the drive gave no errors. That doesn't tell whether the copy itself is right.", { size }) });
  } catch (err) {
    change({ said: err === "cancelled" ? "" : typeof err === "string" ? err : t("Couldn't check the game's files. Try again.") });
  } finally {
    void unlisten.then((stop) => stop());
  }
}
