import { emulatorUpdates, getSettings, playingGame, type EmulatorUpdate, type InstallProgress } from "../api";
import { startWaits } from "../starts";
import { store } from "../state";
import { INSTALL, isReason, percentOf, STAGE } from "./emulatorInstall";
import { t } from "../language";

/// Updates the emulators without asking, once each time Omoio starts, unless
/// Settings says not to.
export async function updateEmulatorsInBackground(): Promise<void> {
  try {
    if ((await getSettings()).auto_update_emulators) await updateEmulators(false);
  } catch (err) {
    console.warn("Couldn't check for emulator updates:", err);
  }
}

/// Brings every installed emulator up to its newest official release and
/// says how many were behind. It never begins one while a game runs. An
/// RPCS3 the player went back to is updated only when they `asked`.
export async function updateEmulators(asked: boolean): Promise<number> {
  const behind = await emulatorUpdates(asked);
  let noRuntime = false;
  for (const update of behind) {
    // A No to Windows answers for every emulator of this round.
    if (noRuntime && INSTALL[update.console].runtime) continue;
    let held = false;
    do {
      // A game being started, or waiting for its player to read the guide or
      // answer a question, would meet its own emulator being replaced.
      while (startWaits()) await new Promise((after) => setTimeout(after, 1000));
      // The store hears of a game only once its window is there.
      if (store.get().playing || (await playingGame())) return behind.length;
      // The player can have gone back to an older RPCS3 while the ones before
      // it were downloading.
      held = !asked && update.console === "ps3" && (await getSettings()).hold_rpcs3;
      // Play can have been pressed while those two were answered.
    } while (startWaits());
    if (!held && (await updateOne(update)) === "no runtime") noRuntime = true;
  }
  return behind.length;
}

async function updateOne(update: EmulatorUpdate): Promise<"no runtime" | void> {
  const how = INSTALL[update.console];

  const box = document.createElement("div");
  box.className = "emu-updating";
  box.setAttribute("role", "status");
  box.innerHTML = `
    <div class="progress-label"><span class="stage"></span><span class="pct"></span></div>
    <div class="progress"><div class="progress-fill indeterminate"></div></div>
    <button class="link-btn">${t("Stop")}</button>
  `;
  const stage = box.querySelector<HTMLElement>(".stage")!;
  const pct = box.querySelector<HTMLElement>(".pct")!;
  const fill = box.querySelector<HTMLElement>(".progress-fill")!;
  box.querySelector<HTMLButtonElement>(".link-btn")!.onclick = () => void how.cancel();
  stage.textContent = t("Updating {name}", { name: update.name });
  document.body.appendChild(box);

  let last = "checking" as InstallProgress["stage"];
  const unlisten = await how.progress((progress) => {
    last = progress.stage;
    stage.textContent = t("Updating {name} · {stage}", { name: update.name, stage: STAGE[progress.stage] });
    const percent = percentOf(progress);
    fill.classList.toggle("indeterminate", percent === null);
    fill.style.width = percent === null ? "" : `${percent}%`;
    pct.textContent = percent === null ? "" : t("{percent}%", { percent });
  });

  let said: string;
  let failed = false;
  try {
    const version = await how.install();
    if (update.console === "ps3") store.setRpcs3Version(version);
    said = t("{name} is updated to {version}.", { name: update.name, version });
    store.redraw();
  } catch (err) {
    console.warn(`Couldn't update ${update.name}:`, err);
    failed = err !== "cancelled";
    // A stop comes during the download, before anything is replaced.
    said =
      err === "cancelled"
        ? t("Stopped. {name} stays as it was.", { name: update.name })
        : `${t("Couldn't update {name}.", { name: update.name })} ${isReason(err) ? err : t("Omoio tries again next time it starts.")}`;
  } finally {
    unlisten();
  }

  box.replaceChildren(Object.assign(document.createElement("div"), { textContent: said }));
  // A reason takes longer to read.
  setTimeout(() => box.remove(), failed ? 12000 : 6000);
  if (failed && last === "runtime") return "no runtime";
}
