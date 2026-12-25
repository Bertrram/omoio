import {
  EMULATOR_OF,
  emulatorVersions,
  finishSetup,
  getAccount,
  getFirmwareVersion,
  listRegions,
  needsSetup,
  oldEmulators,
  setRegion,
  setUsername,
  toyVersions,
  type Console,
  type OldEmulator,
  type ToyVersion,
} from "../api";
import { store } from "../state";
import { aboutOld, BRINGABLE, openBringOver, pickOldEmulator } from "./bringOverSheet";
import { EMULATORS, INSTALL, installEmulator, installer, isInstalling, onInstalls } from "./emulatorInstall";
import { chooseFirmware, firmwareBar, firmwareFailed, openSonyPage } from "./firmware";
import { icon } from "./icons";
import { openImportSheet } from "./importSheet";
import { PAD_STEP, padStep, padStepLine } from "./padStep";
import { row, select } from "./settingRow";
import { openSheet } from "./sheet";
import { said, t } from "../language";

/// What a step came to. A skipped emulator, firmware or first game turns up
/// again in the library, in the card for what is left to set up. The
/// controller is on the Controllers page, and bringing over is in Settings,
/// under Emulators, as its step says.
type Ended = "done" | "skipped";

interface Step {
  name: string;
  /// Only PS3 games need Sony's firmware, and the name and region are the
  /// PS3's, so nobody else is asked for them.
  ps3?: boolean;
  /// Whether there is nothing left to do in it.
  skip?: () => boolean;
  run: (body: HTMLElement) => Promise<Ended>;
}

const installed = (kind: Console) => store.get().emulators?.some((one) => one.console === kind && one.version) ?? false;

/// Brought over, or dropped on the window at any step.
const hasGames = () => (store.get().games?.length ?? 0) > 0;

/// Asked once, on the first run. It does the work rather than listing it, a
/// step at a time.
export async function openSetupIfNeeded(): Promise<void> {
  if (!(await needsSetup())) return;
  store.setEmulators(await emulatorVersions());

  const chosen = new Set<Console>();
  // Looked for from the start, and waited for only where it is shown.
  const old = oldEmulators().catch(() => []);
  const steps: Step[] = [
    { name: t("What you play"), run: (body) => whatYouPlay(body, chosen) },
    { name: t("Emulators"), run: (body) => emulators(body, chosen) },
    { name: t("PS3 firmware"), ps3: true, run: firmware },
    { name: t("Name and region"), ps3: true, run: nameAndRegion },
    { name: t("Controller"), run: (body) => controller(body, chosen) },
    {
      name: t("Bring over"),
      run: (body) => bringOver(body, BRINGABLE.filter((kind) => chosen.has(kind) && installed(kind)), old),
    },
    { name: t("First game"), skip: hasGames, run: (body) => firstGame(body, () => (importNext = true)) },
  ];
  let importNext = false;

  // Left only by its own buttons.
  const { sheet, close } = openSheet(t("Set up Omoio"), () => {}, "setup");
  sheet.setAttribute("aria-labelledby", "setup-h");
  sheet.innerHTML = `<ol class="setup-steps"></ol><div class="setup-body"></div>`;
  const list = sheet.querySelector<HTMLElement>(".setup-steps")!;
  const body = sheet.querySelector<HTMLElement>(".setup-body")!;

  const ended = new Map<Step, Ended>();
  try {
    for (const step of steps) {
      // Without a PS3 game among them its two steps go once that is known.
      if ((step.ps3 && !chosen.has("ps3")) || step.skip?.()) continue;
      const shown = steps.filter((one) => (!one.ps3 || ended.size === 0 || chosen.has("ps3")) && !one.skip?.());
      list.replaceChildren(...shown.map((one, at) => stepItem(one.name, at + 1, one === step ? "now" : ended.get(one))));
      body.replaceChildren();
      body.scrollTop = 0;
      ended.set(step, await step.run(body));
    }
    await finishSetup();
  } catch (err) {
    // Asked again next time, which beats a sheet that can't be left.
    console.error("Couldn't finish setting up:", err);
    store.setNotice(t("Couldn't finish setting up. What is missing is listed here, and Omoio asks again next time it starts."));
  }
  close();
  if (importNext) openImportSheet();
}

function stepItem(name: string, number: number, state?: "now" | Ended): HTMLElement {
  const item = document.createElement("li");
  if (state) item.className = state;
  if (state === "now") item.setAttribute("aria-current", "step");
  const mark = state === "done" ? `<span class="setup-n" role="img" aria-label="${t("Done")}">${icon("check")}</span>` : `<span class="setup-n">${number}</span>`;
  item.innerHTML = `${mark}<span>${name}</span>`;
  if (state === "skipped") {
    const said = document.createElement("span");
    said.className = "setup-skipped";
    said.textContent = t("Skipped");
    item.append(said);
  }
  return item;
}

/// The heading, a line under it, what the step is about and its buttons.
/// Focus goes to the heading, so a new step is read out from its top.
function show(body: HTMLElement, heading: string, line: string, middle: HTMLElement[], buttons: HTMLElement[]): void {
  body.innerHTML = `<h2 class="setup-h" id="setup-h" tabindex="-1"></h2><p class="sheet-p"></p><div class="setup-mid"></div><div class="setup-foot"></div>`;
  body.querySelector(".setup-h")!.textContent = heading;
  body.querySelector(".sheet-p")!.textContent = line;
  body.querySelector(".setup-mid")!.append(...middle);
  body.querySelector(".setup-foot")!.append(...buttons);
  body.querySelector<HTMLElement>(".setup-h")!.focus();
}

function action(label: string, look: "solid" | "ghost", run: () => void): HTMLButtonElement {
  const button = document.createElement("button");
  button.className = `btn ${look}`;
  button.textContent = label;
  button.onclick = run;
  return button;
}

const FIRMWARE = t("It also needs Sony's firmware, two steps on.");

/// Which consoles to play, and so which emulators to get. Only what is
/// already installed is chosen beforehand, and without an emulator Omoio
/// could start nothing, so at least one it has to be. Somebody here for a toy
/// game can tick the games instead, and get the consoles that play them best.
async function whatYouPlay(body: HTMLElement, chosen: Set<Console>): Promise<Ended> {
  const toys = await toyVersions();
  const games = new Set<ToyVersion>();
  for (const { console: kind } of EMULATORS) if (installed(kind)) chosen.add(kind);

  return new Promise((done) => {
    /// The consoles ticked and those of the games ticked.
    const goOn = () => {
      for (const game of games) chosen.add(game.console);
      done("done");
    };
    const alsoChose = (names: string[]) => (names.length > 0 ? ` ${t("You also chose: {names}.", { names: names.join(", ") })}` : "");

    const byConsole = () => {
      const next = action(t("Continue"), "solid", goOn);
      const nothing = () => chosen.size === 0 && games.size === 0;
      const picks = EMULATORS.map(({ console: kind, games }) =>
        tick(
          games,
          kind === "ps3" ? `${t("Played with {emulator}.", { emulator: "RPCS3" })} ${FIRMWARE}` : t("Played with {emulator}.", { emulator: EMULATOR_OF[kind] }),
          chosen.has(kind),
          (on) => {
            if (on) chosen.add(kind);
            else chosen.delete(kind);
            next.disabled = nothing();
          }
        )
      );
      next.disabled = nothing();
      const toyRow = row(t("Here for Skylanders, Disney Infinity or LEGO Dimensions?"), t("See which version of each game to play."));
      toyRow.right.append(action(t("Choose by game"), "ghost", byGame));
      show(
        body,
        t("What do you want to play?"),
        t("Choose at least one. Omoio gets the emulator for each, and you can add more later.") +
          alsoChose([...games].map((game) => `${game.name} (${game.console_name})`)),
        [toyRow.row, ...picks],
        [next]
      );
    };

    const byGame = () => {
      const next = action(t("Continue"), "solid", goOn);
      next.disabled = games.size === 0;
      // Downloaded too, so it is said here. Back unticks them.
      const also = EMULATORS.filter((one) => chosen.has(one.console) && !installed(one.console)).map((one) => one.games);
      const picks = toys.map((game) =>
        tick(`${game.name} · ${game.console_name}`, said(game.why), games.has(game), (on) => {
          if (on) games.add(game);
          else games.delete(game);
          next.disabled = games.size === 0;
        })
      );
      show(
        body,
        t("Which games do you want to play?"),
        t("Omoio gets the emulators for the games you tick. Each is listed with the version it recommends. Your figures go in from a menu in Omoio, which doesn't work in every version. PS3 games also need Sony's firmware, two steps on.") +
          alsoChose(also),
        picks,
        [action(t("Back"), "ghost", byConsole), next]
      );
      body.scrollTop = 0;
    };

    byConsole();
  });
}

function tick(name: string, about: string, on: boolean, changed: (on: boolean) => void): HTMLElement {
  const pick = document.createElement("label");
  pick.className = "pick";
  pick.innerHTML = `<input type="checkbox"><span><span class="setting-k"></span><span class="setting-hint"></span></span>`;
  pick.querySelector(".setting-k")!.textContent = name;
  pick.querySelector(".setting-hint")!.textContent = about;
  const box = pick.querySelector("input")!;
  box.checked = on;
  box.onchange = () => changed(box.checked);
  return pick;
}

/// The chosen emulators, all at once. They are Omoio's own downloads of
/// official builds, so there is nothing more to decide and they start by
/// themselves.
function emulators(body: HTMLElement, chosen: Set<Console>): Promise<Ended> {
  const wanted = EMULATORS.filter((one) => chosen.has(one.console));
  const missing = wanted.map((one) => one.console).filter((kind) => !installed(kind));
  if (missing.length === 0) return Promise.resolve("done");

  return new Promise((done) => {
    const rows = wanted.map(({ console: kind, games }) => {
      const line = row(EMULATOR_OF[kind], t("For {games}", { games }));
      const ready = document.createElement("span");
      ready.className = "install-said";
      ready.textContent = t("Installed");
      const get = installer(kind, t("Install"));
      line.right.append(ready, get);
      return { kind, row: line.row, ready, get };
    });

    const next = action("", "solid", () => {
      stopListening();
      for (const kind of missing.filter(isInstalling)) void INSTALL[kind].cancel();
      done(missing.every(installed) ? "done" : "skipped");
    });
    const refresh = () => {
      const busy = missing.some(isInstalling);
      next.textContent = busy ? t("Skip for now") : t("Continue");
      next.className = `btn ${busy ? "ghost" : "solid"}`;
      for (const { kind, ready, get } of rows) {
        ready.classList.toggle("gone", !installed(kind));
        get.classList.toggle("gone", installed(kind));
      }
    };
    const stopListening = onInstalls(refresh);
    missing.forEach((kind) => void installEmulator(kind));
    show(
      body,
      wanted.length === 1 ? t("Getting the emulator") : t("Getting the emulators"),
      t("Omoio downloads what is needed and keeps it up to date."),
      rows.map((line) => line.row),
      [next]
    );
    refresh();
  });
}

/// Firmware is the one thing Omoio doesn't fetch. Sony publishes it free, the
/// user downloads it and Omoio takes the file from there.
async function firmware(body: HTMLElement): Promise<Ended> {
  // RPCS3 does the installing.
  if (!installed("ps3")) return "skipped";
  if (await getFirmwareVersion()) return "done";

  return new Promise((done) => {
    const tasks = document.createElement("ol");
    tasks.className = "setup-tasks";
    tasks.innerHTML = `
      <li><span>${t("Download the file from Sony's page.")}</span><button class="small-btn">${t("Open Sony's page")}</button></li>
      <li><span>${t("Show Omoio where it is. It is named PS3UPDAT.PUP.")}</span><button class="small-btn">${t("Choose the file")}</button></li>
    `;
    const [sony, choose] = tasks.querySelectorAll("button");
    const doing = document.createElement("div");
    doing.setAttribute("role", "status");
    sony.onclick = openSonyPage;
    choose.onclick = async () => {
      const added = await chooseFirmware(() => {
        choose.disabled = true;
        doing.replaceChildren(firmwareBar());
      });
      if (added) return done("done");
      choose.disabled = false;
      doing.innerHTML = `<div class="progress-error"></div>`;
      doing.querySelector(".progress-error")!.textContent = firmwareFailed();
    };
    show(body, t("PS3 firmware"), t("PS3 games need it. Sony publishes it free, and you download it yourself."), [tasks, doing], [
      action(t("Skip for now"), "ghost", () => done("skipped")),
    ]);
  });
}

async function nameAndRegion(body: HTMLElement): Promise<Ended> {
  if (!installed("ps3")) return "skipped";
  const [account, regions] = await Promise.all([getAccount(), listRegions()]);

  return new Promise((done) => {
    const name = document.createElement("input");
    name.className = "text-in";
    name.maxLength = 16;
    name.spellcheck = false;
    name.value = account.username || t("User");
    name.setAttribute("aria-label", t("Username"));
    const nameRow = row(t("Username"), t("The name PS3 games show for you. Use A to Z, numbers, spaces, - and _."));
    nameRow.right.append(name);

    const region = select(
      regions.map((one) => ({ value: one.id, label: t("{name} · {language}", { name: one.name, language: one.language }) })),
      account.region || "eu-en"
    );
    region.setAttribute("aria-label", t("Region"));
    const regionRow = row(t("Region"), t("For PS3 games. Also their language, unless you pick one in Settings."));
    regionRow.right.append(region);

    let told = false;
    const next = action(t("Continue"), "solid", async () => {
      next.disabled = true;
      try {
        const kept = await setUsername(name.value);
        if (kept !== name.value.trim()) {
          // Shown before going on, so nobody finds another name in a game.
          name.value = kept;
          nameRow.say(t("Some characters can't be used. This is the name PS3 games will show."));
          next.disabled = false;
          next.focus();
          return;
        }
        nameRow.say("");
      } catch (err) {
        nameRow.say(typeof err === "string" ? err : t("Couldn't save that name."), name);
        next.disabled = false;
        name.focus();
        return;
      }
      try {
        if (!told) await setRegion(region.value);
        done("done");
      } catch (err) {
        // RPCS3 may not have written its settings yet, and there is nothing
        // the user could do about that here.
        console.warn("Couldn't set the region:", err);
        told = true;
        regionRow.say(t("RPCS3 can't take a region until it has run a game. Pick it then in Settings, General."));
        next.disabled = false;
      }
    });
    show(body, t("Name and region"), t("Both can be changed later in Settings."), [nameRow.row, regionRow.row], [next]);
  });
}

function controller(body: HTMLElement, chosen: Set<Console>): Promise<Ended> {
  return new Promise((done) => {
    let joined = false;
    const next = action(t("Skip for now"), "ghost", () => done(joined ? "done" : "skipped"));
    const step = padStep(chosen, (anyone) => {
      joined = anyone;
      next.textContent = anyone ? t("Continue") : t("Skip for now");
      next.className = `btn ${anyone ? "solid" : "ghost"}`;
    });
    show(body, PAD_STEP, padStepLine(chosen), [step], [next]);
  });
}

/// The way over for someone who played before Omoio, for the emulators in
/// `kinds`, which Omoio has now. RPCS3 is often a folder nothing on the PC
/// points at, so it is asked about when none is found too. The sheet it opens
/// is the one on the Emulators screen.
async function bringOver(body: HTMLElement, kinds: Console[], old: Promise<OldEmulator[]>): Promise<Ended> {
  if (kinds.length === 0) return "skipped";
  let found = (await old).filter((one) => kinds.includes(one.console));
  // Azahar is asked about with Citra, which it was made from.
  const theOne = kinds.length === 1 && kinds[0] !== "n3ds" ? t("Choose {emulator}'s folder", { emulator: EMULATOR_OF[kinds[0]] }) : t("Choose the old emulator");
  return new Promise((done) => {
    const draw = () => {
      const problem = document.createElement("div");
      problem.className = "progress-error";
      problem.setAttribute("role", "status");
      const skip = (look: "solid" | "ghost") => action(t("Skip for now"), look, () => done("skipped"));
      const open = async () => {
        if (await openBringOver(true)) done("done");
        else draw();
      };
      // Whoever never had one of these goes on with the button that stands out.
      const buttons =
        found.length > 0
          ? [skip("ghost"), action(t("Bring over"), "solid", () => void open())]
          : [
              action(theOne, "ghost", async () => {
                problem.textContent = "";
                try {
                  const picked = await pickOldEmulator();
                  if (!picked) return;
                  found = [picked];
                } catch (err) {
                  problem.textContent = typeof err === "string" ? err : t("Couldn't read that folder.");
                  return;
                }
                await open();
              }),
              skip("solid"),
            ];
      const line = t("{aboutOld} You can also do this later in Settings, under Emulators.", { aboutOld: aboutOld(found, kinds) });
      show(body, t("Bring over what you have"), line, [problem], buttons);
    };
    draw();
  });
}

function firstGame(body: HTMLElement, importIt: () => void): Promise<Ended> {
  return new Promise((ended) => {
    const done = (how: Ended) => {
      stopListening();
      ended(how);
    };
    // Dropped on the window, it is in without the button here.
    const stopListening = store.subscribe(() => {
      if (hasGames()) done("done");
    });
    show(
      body,
      t("Your first game"),
      t("Point Omoio at a game you already have: its folder, a disc image, a decrypted 3DS game, or a .7z or .zip archive."),
      [],
      [
        action(t("Skip for now"), "ghost", () => done("skipped")),
        action(t("Import game"), "solid", () => {
          importIt();
          done("done");
        }),
      ]
    );
  });
}
