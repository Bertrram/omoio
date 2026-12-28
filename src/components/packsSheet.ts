import { open } from "@tauri-apps/plugin-dialog";
import {
  ADDED_BY_YOU,
  addCommunityPack,
  cancelCommunity,
  communityPacks,
  keptPacksTold,
  onCommunityProgress,
  openKeptPacks,
  refreshCommunity,
  removeCommunityPack,
  setCommunityPack,
  type Console,
  type InstallProgress,
  type Pack,
  type Packs,
} from "../api";
import { button, confirming } from "./settingRow";
import { openSheet } from "./sheet";
import { plural, said, saidAs, t } from "../language";
import { dialogExtensions } from "../system";

const STAGE: Record<InstallProgress["stage"], string> = {
  checking: t("Finding the newest packs…"),
  runtime: t("Installing Microsoft's Visual C++ runtime…"),
  downloading: t("Downloading…"),
  verifying: t("Checking the download…"),
  extracting: t("Unpacking…"),
  copying: t("Copying…"),
  done: t("Done"),
};

function toggle(on: boolean): HTMLButtonElement {
  const button = document.createElement("button");
  button.className = on ? "switch on" : "switch";
  button.setAttribute("role", "switch");
  button.setAttribute("aria-checked", String(on));
  const dot = document.createElement("span");
  dot.className = "switch-dot";
  button.appendChild(dot);
  return button;
}

function line(className: string, text: string): HTMLElement {
  const el = document.createElement("div");
  el.className = className;
  el.textContent = text;
  return el;
}

/// The packs that are on, of those that can be: "1 of 4 on".
export function packCount({ have_list, waiting, with_emulator, packs }: Packs): string {
  if (!have_list && packs.length === 0) return with_emulator ? t("Not installed") : t("Not downloaded");
  if (waiting) return t("After first play");
  const fits = packs.filter((pack) => pack.applies);
  const on = fits.filter((pack) => pack.on).length;
  if (fits.length === 0) return t("None");
  return on === 0 ? plural(fits.length, "{n} available", "{n} available") : t("{on} of {n} on", { on, n: fits.length });
}

/// Who made a pack, with "by" in Omoio's language and the names as they are.
export function saidBy(by: string): string {
  return by.split(" · ").map((piece) => saidAs(piece, "pack")).join(" · ");
}

/// By the source Rust gives, which stays English.
function madeBy(source: string, title: string): string {
  switch (source) {
    case "the RPCS3 community":
      return t("Fixes and changes to {title}, made by the RPCS3 community or Omoio.", { title });
    case "the Cemu community":
      return t("Fixes and changes to {title}, made by the Cemu community.", { title });
    case "the Dolphin community":
      return t("Fixes and changes to {title}, made by the Dolphin community.", { title });
    default:
      return t("Fixes and changes to {title}, made by the emulator's community.", { title });
  }
}

function packRow(
  pack: Pack,
  change: (on: boolean, choices: Record<string, string>) => Promise<void>,
  remove: () => Promise<void>
): HTMLElement {
  const row = document.createElement("div");
  row.className = pack.applies ? "setting pack" : "setting pack spare";
  const left = document.createElement("div");
  left.className = "pack-words";
  left.appendChild(line("setting-k", pack.name));
  // One Omoio turns on by itself keeps its line once switched off, saying
  // what that costs, so it stands out as a warning then.
  if (pack.on_because) {
    left.appendChild(line(pack.on || !pack.applies ? "setting-hint" : "setting-hint warn", said(pack.on_because)));
  }
  if (pack.warning) left.appendChild(line("setting-hint warn", said(pack.warning)));
  if (pack.about) left.appendChild(line("setting-hint", pack.about));
  if (pack.by) left.appendChild(line("setting-hint", saidBy(pack.by)));
  if (pack.needs) left.appendChild(line("setting-hint warn", said(pack.needs)));

  // A pack's own choices, such as its frame rate, show while it is on.
  const picked = Object.fromEntries(pack.choices.map((choice) => [choice.name, choice.chosen]));
  if (pack.on && pack.choices.length > 0) {
    const choices = document.createElement("div");
    choices.className = "pack-choices";
    for (const choice of pack.choices) {
      const label = document.createElement("label");
      label.className = "pack-choice";
      label.append(choice.name.replace(/:$/, "") || t("Preset"));
      const select = document.createElement("select");
      select.className = "select";
      for (const option of choice.options) select.add(new Option(option, option));
      select.value = choice.chosen;
      select.onchange = () => void change(true, { ...picked, [choice.name]: select.value });
      label.append(select);
      choices.append(label);
    }
    left.appendChild(choices);
  }

  const right = document.createElement("div");
  right.className = "row-actions";
  if (pack.added) {
    const gone = confirming(t("Remove"), t("Delete for good?"), t("Removing…"), remove);
    gone.setAttribute("aria-description", pack.name);
    right.appendChild(gone);
  }
  if (pack.applies) {
    const control = toggle(pack.on);
    control.setAttribute("aria-label", pack.name);
    control.onclick = async () => {
      control.disabled = true;
      // The switch moves at once, and back if the change can't be saved.
      control.classList.toggle("on", !pack.on);
      try {
        await change(!pack.on, picked);
      } catch {
        control.classList.toggle("on", pack.on);
      } finally {
        control.disabled = false;
      }
    };
    right.appendChild(control);
  }
  row.append(left, right);
  return row;
}

/// The sheet on the screen, to read its packs again when one is dropped on
/// the window over it.
let showing: (() => Promise<void>) | null = null;

export async function packsChanged(): Promise<void> {
  await showing?.();
}

export async function openPacks(titleId: string, title: string, console: Console, onChanged: () => void): Promise<void> {
  const { sheet, close: takeAway } = openSheet(t("Community packs"), close, "wide");

  /// Set while packs are downloaded or one is added, which share the bar.
  let busy = false;
  let closed = false;
  function close() {
    closed = true;
    if (busy) void cancelCommunity();
    if (showing === show) showing = null;
    takeAway();
  }

  const head = document.createElement("div");
  head.innerHTML = `<div class="sheet-h">${t("Community packs")}</div><div class="sheet-p"></div>`;
  const intro = head.querySelector<HTMLElement>(".sheet-p")!;
  sheet.appendChild(head);

  const bar = document.createElement("div");
  bar.className = "progress-row pack-progress gone";
  bar.innerHTML = `
    <div class="progress-label"><span class="stage"></span><span class="pct"></span></div>
    <div class="progress"><div class="progress-fill"></div></div>
  `;
  sheet.appendChild(bar);

  const body = document.createElement("div");
  body.className = "settings-scroll";
  sheet.appendChild(body);

  const foot = document.createElement("div");
  foot.className = "sheet-foot";
  const note = document.createElement("span");
  note.className = "cfg-v";
  note.setAttribute("role", "status");
  const actions = document.createElement("div");
  actions.className = "sheet-actions";
  const get = document.createElement("button");
  get.className = "btn ghost";
  const done = document.createElement("button");
  done.className = "btn solid";
  done.textContent = t("Done");
  done.onclick = close;
  actions.append(get, done);
  foot.append(note, actions);
  sheet.appendChild(foot);

  /// A sentence where the count stands, in the face sentences have.
  const say = (text: string, bad = false) => {
    note.className = bad ? "setting-said bad" : "setting-said";
    note.textContent = text;
  };
  const empty = (text: string) => body.appendChild(line("sheet-p", text));

  // Reads can overlap, and an older answer would put back a pack changed since.
  let reads = 0;
  /// Told once, and then there for as long as this sheet is.
  let keptAside = false;
  showing = show;
  async function show() {
    const mine = ++reads;
    const packs = await communityPacks(titleId, console);
    // Closed, there is nobody to tell of the old packs yet.
    if (mine !== reads || closed) return;
    body.textContent = "";
    intro.textContent = `${madeBy(packs.source, title)} ${t("Most games play without them. A pack that is on without being asked says why; the rest stay off until you turn them on.")}`;
    // While something runs it is the Cancel for it.
    if (!busy) get.textContent = packs.have_list ? t("Check for new packs") : t("Download packs");
    // Packs that come with the emulator have nothing to download.
    get.classList.toggle("gone", packs.with_emulator);
    note.className = "cfg-v";
    note.textContent = packCount(packs);
    if (packs.kept_aside) {
      keptAside = true;
      void keptPacksTold(console).catch(() => {});
    }
    if (keptAside) body.appendChild(keptNotice());
    if (packs.waiting) empty(said(packs.waiting));
    else if (!packs.have_list) empty(t("Download the packs to see what has been made for this game."));
    else if (packs.packs.length === 0) empty(t("Nobody has made a pack for this game yet."));
    // Grouped by kind, with a heading once there is more than one.
    const kinds = [...new Set(packs.packs.map((pack) => pack.kind))];
    for (const kind of kinds) {
      const those = packs.packs.filter((each) => each.kind === kind);
      if (kinds.length > 1 || kind === ADDED_BY_YOU) body.appendChild(line("sec-h pack-kind", said(kind)));
      for (const pack of those) {
        const change = async (on: boolean, choices: Record<string, string>) => {
          try {
            await setCommunityPack(titleId, { id: pack.id, on, choices });
          } catch (err) {
            say(typeof err === "string" ? err : t("Couldn't change that pack."), true);
            throw err;
          }
          onChanged();
          await show();
        };
        const remove = async () => {
          try {
            await removeCommunityPack(titleId, pack.id);
          } catch (err) {
            say(typeof err === "string" ? err : t("Couldn't remove that pack."), true);
            throw err;
          }
          onChanged();
          await show();
        };
        body.appendChild(packRow(pack, change, remove));
      }
    }
    if (packs.can_add) body.appendChild(addRow());
  }

  function keptNotice(): HTMLElement {
    const notice = document.createElement("div");
    notice.className = "notice plain pack-kept";
    const open = button(t("Open folder"), async () => {
      try {
        await openKeptPacks(console);
      } catch (err) {
        say(typeof err === "string" ? err : t("Couldn't open that folder."), true);
      }
    });
    notice.append(line("", t("Omoio kept your old packs in a folder of their own. If you had changed one or put files in it, that is off now, and your files are in there. Packs you added whole are still in the list.")), open);
    return notice;
  }

  /// Where the player puts in a pack they have themselves.
  function addRow(): HTMLElement {
    const row = document.createElement("div");
    row.className = "setting pack-add";
    const left = document.createElement("div");
    left.className = "pack-words";
    left.append(
      line("setting-k", t("Add a pack of your own")),
      line("setting-hint", t("A Cemu graphic pack you have as a .zip, a .7z or a folder. Omoio checks that it is for this game, but can't tell what it does. It is off until you turn it on."))
    );
    const right = document.createElement("div");
    right.className = "row-actions";
    const file = button(t("Choose a file"), async () => {
      const picked = await open({
        multiple: false,
        directory: false,
        title: t("Choose a pack"),
        filters: [{ name: t("Packs"), extensions: dialogExtensions(["zip", "7z"]) }],
      });
      if (typeof picked === "string") await add(picked);
    });
    const folder = button(t("Choose a folder"), async () => {
      const picked = await open({ multiple: false, directory: true, title: t("Choose the pack's folder") });
      if (typeof picked === "string") await add(picked);
    });
    file.disabled = folder.disabled = busy;
    right.append(file, folder);
    row.append(left, right);
    return row;
  }

  async function add(path: string) {
    if (busy) return;
    const added = await run(
      t("Looking through the pack…"),
      () => addCommunityPack(path, titleId),
      t("Stopped. Nothing was added."),
      t("Couldn't add that pack.")
    );
    if (added) say(t("Added. Turn it on when you want it."));
  }

  const stage = bar.querySelector<HTMLElement>(".stage")!;
  const pct = bar.querySelector<HTMLElement>(".pct")!;
  const fill = bar.querySelector<HTMLElement>(".progress-fill")!;
  get.onclick = async () => {
    if (busy) {
      await cancelCommunity();
      return;
    }
    await run(
      STAGE.checking,
      () => refreshCommunity(console),
      t("Stopped. The packs you had are as they were."),
      t("Couldn't download the packs.")
    );
  };

  /// Runs one of the two long jobs with its progress and its Cancel, and says
  /// whether it was done.
  async function run(first: string, job: () => Promise<unknown>, stopped: string, failed: string): Promise<boolean> {
    busy = true;
    const was = get.textContent;
    body.querySelectorAll<HTMLButtonElement>(".pack-add button").forEach((each) => (each.disabled = true));
    get.textContent = t("Cancel");
    stage.textContent = first;
    pct.textContent = "";
    fill.style.width = "0%";
    bar.classList.remove("gone");
    const unlisten = onCommunityProgress((progress) => {
      stage.textContent = progress.stage === "checking" ? first : STAGE[progress.stage];
      if (progress.total > 0 && ["downloading", "extracting", "copying"].includes(progress.stage)) {
        const share = Math.min(100, Math.round((progress.bytes / progress.total) * 100));
        fill.style.width = `${share}%`;
        pct.textContent = t("{share}%", { share });
      } else {
        pct.textContent = "";
      }
    });
    try {
      await job();
      busy = false;
      onChanged();
      await show();
      return true;
    } catch (err) {
      if (err === "cancelled") say(stopped);
      else say(typeof err === "string" ? err : failed, true);
      get.textContent = was;
      return false;
    } finally {
      busy = false;
      body.querySelectorAll<HTMLButtonElement>(".pack-add button").forEach((each) => (each.disabled = false));
      bar.classList.add("gone");
      void unlisten.then((stop) => stop());
    }
  }

  await show();
}
