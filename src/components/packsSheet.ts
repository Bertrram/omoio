import {
  cancelCommunity,
  communityPacks,
  onCommunityProgress,
  refreshCommunity,
  setCommunityPack,
  type Console,
  type InstallProgress,
  type Pack,
  type Packs,
} from "../api";
import { openSheet } from "./sheet";
import { plural, said, saidAs, t } from "../language";

const STAGE: Record<InstallProgress["stage"], string> = {
  checking: t("Finding the newest packs…"),
  runtime: t("Installing Microsoft's Visual C++ runtime…"),
  downloading: t("Downloading…"),
  verifying: t("Checking the download…"),
  extracting: t("Unpacking…"),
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
  if (!have_list) return with_emulator ? t("Not installed") : t("Not downloaded");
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
      return t("Fixes and changes to {title}, made by the RPCS3 community.", { title });
    case "the Cemu community":
      return t("Fixes and changes to {title}, made by the Cemu community.", { title });
    case "the Dolphin community":
      return t("Fixes and changes to {title}, made by the Dolphin community.", { title });
    default:
      return t("Fixes and changes to {title}, made by the emulator's community.", { title });
  }
}

function packRow(pack: Pack, change: (on: boolean, choices: Record<string, string>) => Promise<void>): HTMLElement {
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

export async function openPacks(titleId: string, title: string, console: Console, onChanged: () => void): Promise<void> {
  const { sheet, close: takeAway } = openSheet(t("Community packs"), close, "wide");

  let downloading = false;
  function close() {
    if (downloading) void cancelCommunity();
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

  const empty = (text: string) => body.appendChild(line("sheet-p", text));

  // Reads can overlap, and an older answer would put back a pack changed since.
  let reads = 0;
  async function show() {
    const mine = ++reads;
    const packs = await communityPacks(titleId, console);
    if (mine !== reads) return;
    body.textContent = "";
    intro.textContent = `${madeBy(packs.source, title)} ${t("Most games play without them. A pack that is on without being asked says why; the rest stay off until you turn them on.")}`;
    get.textContent = packs.have_list ? t("Check for new packs") : t("Download packs");
    // Packs that come with the emulator have nothing to download.
    get.classList.toggle("gone", packs.with_emulator);
    note.textContent = packCount(packs);
    if (!packs.have_list) {
      empty(packs.waiting ? said(packs.waiting) : t("Download the packs to see what has been made for this game."));
      return;
    }
    if (packs.waiting) {
      empty(said(packs.waiting));
      return;
    }
    if (packs.packs.length === 0) {
      empty(t("Nobody has made a pack for this game yet."));
      return;
    }
    // Grouped by kind, with a heading once there is more than one.
    const kinds = [...new Set(packs.packs.map((pack) => pack.kind))];
    for (const kind of kinds) {
      if (kinds.length > 1) body.appendChild(line("sec-h pack-kind", said(kind)));
      for (const pack of packs.packs.filter((each) => each.kind === kind)) {
        body.appendChild(
          packRow(pack, async (on, choices) => {
            try {
              await setCommunityPack(titleId, { id: pack.id, on, choices });
            } catch (err) {
              note.textContent = typeof err === "string" ? err : t("Couldn't change that pack.");
              throw err;
            }
            onChanged();
            await show();
          })
        );
      }
    }
  }

  const stage = bar.querySelector<HTMLElement>(".stage")!;
  const pct = bar.querySelector<HTMLElement>(".pct")!;
  const fill = bar.querySelector<HTMLElement>(".progress-fill")!;
  get.onclick = async () => {
    if (downloading) {
      await cancelCommunity();
      return;
    }
    downloading = true;
    const was = get.textContent;
    get.textContent = t("Cancel");
    stage.textContent = STAGE.checking;
    pct.textContent = "";
    fill.style.width = "0%";
    bar.classList.remove("gone");
    const unlisten = onCommunityProgress((progress) => {
      stage.textContent = STAGE[progress.stage];
      if (progress.stage === "downloading" && progress.total > 0) {
        const share = Math.min(100, Math.round((progress.bytes / progress.total) * 100));
        fill.style.width = `${share}%`;
        pct.textContent = t("{share}%", { share });
      } else {
        pct.textContent = "";
      }
    });
    try {
      await refreshCommunity(console);
      onChanged();
      await show();
    } catch (err) {
      note.textContent =
        err === "cancelled" ? t("Stopped. The packs you had are as they were.") : typeof err === "string" ? err : t("Couldn't download the packs.");
      get.textContent = was;
    } finally {
      downloading = false;
      bar.classList.add("gone");
      void unlisten.then((stop) => stop());
    }
  };

  await show();
}
