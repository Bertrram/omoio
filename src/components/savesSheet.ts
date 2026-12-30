import { open } from "@tauri-apps/plugin-dialog";
import {
  backUpSaves,
  bringInBackup,
  EMULATOR_OF,
  forgetBackup,
  gameSaves,
  getSettings,
  keepBackup,
  onSavesCopied,
  restoreSaves,
  startSavesOver,
  takeOutBackup,
  type Game,
  type SaveBackup,
} from "../api";
import { momentText } from "../playTime";
import { asksFirst, row } from "./settingRow";
import { openSheet } from "./sheet";
import { number, plural, t } from "../language";

function formatSize(bytes: number): string {
  if (bytes < 1024) return t("{n} B", { n: bytes });
  const mb = bytes / 1024 ** 2;
  return mb >= 1 ? t("{n} MB", { n: number(mb, 1) }) : t("{n} KB", { n: number(bytes / 1024) });
}

/// What to know about the copies, on the desktop and in Big Picture.
/// `afterPlay` is whether Omoio takes them by itself.
export function aboutCopies(emulator: string, beforeUpdates: boolean, afterPlay: boolean): string {
  if (afterPlay) {
    return t("Omoio copies them after you play. It keeps the newest 10, and the last one from each of the latest 4 days you played. Copies you make yourself stay until you delete them.");
  }
  const stay = t("Reinstalling {emulator} doesn't touch the copies.", { emulator });
  return beforeUpdates ? `${t("Omoio takes a copy before every update.")} ${stay}` : stay;
}

/// What starting a game over does, in both places it is offered. The figures'
/// own files hold their progress, not the game's saves.
export function aboutStartingOver(game: Game): string {
  const does = t("Clears the game's saves, so it begins as new. Omoio copies them first, so you can put them back.");
  // Pokémon X and Y keep some of it in one place (azahar/saves.rs).
  if (game.console === "n3ds") return `${does} ${t("What it shares with another of your games stays.")}`;
  return game.toy === "skylanders" ? `${does} ${t("Your Skylanders keep their levels and gold.")}` : does;
}

/// Why Omoio took this copy by itself, if it did, or where it came from.
export function copiedWhen(backup: SaveBackup, emulator: string): string | undefined {
  if (backup.brought) return t("From your old {emulator}", { emulator });
  return backup.replaced ? t("Before a copy was put back") : backup.automatic ? t("After playing") : undefined;
}

export async function openSaves(game: Game, onChanged: () => void): Promise<void> {
  const titleId = game.title_id;
  const afterPlay = await getSettings().then((settings) => settings.copy_saves_after_play).catch(() => false);
  // A copy is taken before an update only where Omoio installs updates.
  const beforeUpdates = game.features.updates;
  const { sheet, close: takeAway } = openSheet(t("Saved games"), close, "wide");

  // One taken for the last time it was played can still be on its way.
  const copied = onSavesCopied((id) => {
    if (id === titleId && !busy && !list.querySelector(".armed, :disabled")) void show();
  });

  let busy = false;
  function close() {
    if (busy) return;
    takeAway();
    void copied.then((stop) => stop());
  }

  const head = document.createElement("div");
  head.innerHTML = `
    <div class="sheet-h">${t("Saved games")}</div>
    <div class="sheet-p"></div>
  `;
  const emulator = EMULATOR_OF[game.console];
  head.querySelector<HTMLElement>(".sheet-p")!.textContent = `${game.title}. ${aboutCopies(emulator, beforeUpdates, afterPlay)}`;
  sheet.appendChild(head);

  const list = document.createElement("div");
  list.className = "settings-scroll";
  sheet.appendChild(list);

  const foot = document.createElement("div");
  foot.className = "sheet-foot";
  const note = document.createElement("span");
  note.className = "cfg-v";
  const actions = document.createElement("div");
  actions.className = "sheet-actions";
  const backUp = document.createElement("button");
  backUp.className = "btn ghost";
  backUp.textContent = t("Back up now");
  const bringIn = document.createElement("button");
  bringIn.className = "btn ghost";
  bringIn.textContent = t("Bring in a copy");
  const done = document.createElement("button");
  done.className = "btn solid";
  done.textContent = t("Done");
  done.onclick = close;
  actions.append(bringIn, backUp, done);
  foot.append(note, actions);
  sheet.appendChild(foot);

  function message(text: string): HTMLElement {
    const line = document.createElement("div");
    line.className = "sheet-p";
    line.textContent = text;
    return line;
  }

  async function show(notice?: string) {
    list.textContent = "";
    if (notice) {
      const said = document.createElement("div");
      said.className = "notice";
      said.style.marginBottom = "14px";
      said.textContent = notice;
      list.appendChild(said);
    }

    let found: Awaited<ReturnType<typeof gameSaves>>;
    try {
      found = await gameSaves(titleId);
    } catch (err) {
      backUp.disabled = true;
      note.textContent = t("Couldn't be read");
      const again = document.createElement("button");
      again.className = "btn";
      again.textContent = t("Try again");
      again.onclick = () => void show();
      list.append(message(typeof err === "string" ? err : t("Couldn't read the saved games.")), again);
      return;
    }
    const [hasSaves, backups, notTaken] = found;
    backUp.disabled = !hasSaves;
    if (notTaken) list.append(message(notTaken));

    if (backups.length === 0) {
      list.appendChild(
        message(
          !hasSaves
            ? t("Omoio found no saves of this game yet, so there is nothing to copy.")
            : afterPlay
              ? t("No copies kept yet. Omoio makes one the next time you play, or back up now.")
              : beforeUpdates
              ? t("No copies kept yet. Back up now, or let the next update do it.")
              : t("No copies kept yet. Back up now to keep one.")
        )
      );
      note.textContent = hasSaves ? t("Nothing kept yet") : t("No saves yet");
    } else {
      note.textContent = plural(backups.length, "1 copy kept", "{n} copies kept");
      list.append(message(t("If the game begins as new, or stops when it loads your save, put back a copy from before that.")));
      for (const backup of backups) {
        list.appendChild(backupRow(backup));
      }
    }
    if (hasSaves) list.appendChild(startOverRow());
  }

  function startOverRow(): HTMLElement {
    const { row: line, right } = row(t("Start over"), aboutStartingOver(game));
    const over = document.createElement("button");
    over.className = "small-btn";
    over.textContent = t("Start over");
    asksFirst(over, t("Clear the saves?"), t("Clearing…"), async () => {
      if (busy) return;
      busy = true;
      try {
        const kept = await startSavesOver(titleId);
        busy = false;
        onChanged();
        await show(
          kept
            ? t("Saves cleared. The game begins as new the next time you play. What you had is the newest copy here.")
            : t("Omoio found no saves of this game yet.")
        );
      } catch (err) {
        busy = false;
        await show(typeof err === "string" ? err : t("Couldn't clear the saves."));
      }
    });
    right.append(over);
    return line;
  }

  function backupRow(backup: SaveBackup): HTMLElement {
    const line = document.createElement("div");
    line.className = "setting";

    const left = document.createElement("div");
    const when = document.createElement("div");
    when.className = "setting-k";
    when.textContent = momentText(backup.made);
    const detail = document.createElement("div");
    detail.className = "setting-path";
    detail.textContent = [formatSize(backup.bytes), plural(backup.saves, "1 save", "{n} saves"), copiedWhen(backup, emulator)]
      .filter(Boolean)
      .join(" · ");
    left.append(when, detail);

    const right = document.createElement("div");
    right.className = "row-actions";

    const restore = document.createElement("button");
    restore.className = "small-btn";
    restore.textContent = t("Put it back");
    asksFirst(restore, t("Replace saves?"), t("Putting it back…"), async () => {
      if (busy) return;
      busy = true;
      try {
        await restoreSaves(titleId, backup.made);
        busy = false;
        onChanged();
        await show(t("Saves put back. What was there was copied aside first."));
      } catch (err) {
        busy = false;
        await show(typeof err === "string" ? err : t("Couldn't put that copy back."));
      }
    });

    const takeOut = document.createElement("button");
    takeOut.className = "small-btn";
    takeOut.textContent = t("Copy to a folder");
    takeOut.onclick = async () => {
      const folder = await open({ directory: true, multiple: false, title: t("Choose where to put the copy") });
      if (typeof folder !== "string") return;
      takeOut.disabled = true;
      takeOut.textContent = t("Copying…");
      try {
        const name = await takeOutBackup(titleId, backup.made, folder);
        await show(t("Copied to a folder called \"{name}\". Bring in a copy takes it back, here or on another PC.", { name }));
      } catch (err) {
        await show(typeof err === "string" ? err : t("Couldn't copy the saves there."));
      }
    };

    const forget = document.createElement("button");
    forget.className = "link-btn";
    forget.textContent = t("Delete ## remove for good");
    asksFirst(forget, t("Delete this copy?"), t("Deleting…"), async () => {
      if (busy) return;
      busy = true;
      try {
        await forgetBackup(titleId, backup.made);
        busy = false;
        onChanged();
        await show();
      } catch (err) {
        busy = false;
        await show(typeof err === "string" ? err : t("Couldn't delete that copy."));
      }
    });

    if (backup.automatic) {
      const keep = document.createElement("button");
      keep.className = "small-btn";
      keep.textContent = t("Keep");
      keep.title = t("Omoio never removes it then");
      keep.onclick = async () => {
        if (busy) return;
        keep.disabled = true;
        try {
          await keepBackup(titleId, backup.made);
          await show();
        } catch (err) {
          await show(typeof err === "string" ? err : t("Couldn't keep that copy."));
        }
      };
      right.append(keep);
    }
    right.append(restore, takeOut, forget);
    line.append(left, right);
    return line;
  }

  bringIn.onclick = async () => {
    const folder = await open({ directory: true, multiple: false, title: t("Choose a folder Copy to a folder made") });
    if (typeof folder !== "string") return;
    bringIn.disabled = true;
    try {
      await bringInBackup(titleId, folder);
      onChanged();
      await show(t("The copy is in the list. Put it back to have it in the game."));
    } catch (err) {
      await show(typeof err === "string" ? err : t("Couldn't bring that copy in."));
    } finally {
      bringIn.disabled = false;
    }
  };

  backUp.onclick = async () => {
    backUp.disabled = true;
    backUp.textContent = t("Backing up…");
    try {
      const made = await backUpSaves(titleId);
      onChanged();
      await show(made ? t("Copy taken.") : t("Omoio found no saves of this game yet."));
    } catch (err) {
      await show(typeof err === "string" ? err : t("Couldn't copy the saves."));
    } finally {
      backUp.textContent = t("Back up now");
      backUp.disabled = false;
    }
  };

  await show();
}
