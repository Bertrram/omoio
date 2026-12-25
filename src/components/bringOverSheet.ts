import { open } from "@tauri-apps/plugin-dialog";
import {
  bringOver,
  cancelImport,
  chooseOldEmulator,
  listGames,
  lookOver,
  onBringOverProgress,
  type BringOverProgress,
  type Brought,
  type Console,
  type OldCard,
  type OldEmulator,
  type OldRow,
} from "../api";
import { momentText } from "../playTime";
import { fileSize } from "../sizeText";
import { store } from "../state";
import { installer, isInstalling, onInstalls } from "./emulatorInstall";
import { firmwareActions } from "./firmware";
import { icon } from "./icons";
import { button, row, select } from "./settingRow";
import { openSheet } from "./sheet";

/// Left free on the drive, as bring_over.rs has it.
const KEPT_FREE = 1024 ** 3;

const plural = (n: number, one: string, many: string) => (n === 1 ? one : many.replace("{n}", String(n)));

/// "RPCS3 and Dolphin".
export function namesOf(old: { name: string }[]): string {
  return new Intl.ListFormat("en-GB").format(new Set(old.map((one) => one.name)));
}

/// Set while things are looked through or copied, which shares its Cancel
/// with an import.
let busy = false;

export function bringingOver(): boolean {
  return busy;
}

/// Asks for the folder of an old emulator. `null` when none was picked.
export async function pickOldEmulator(): Promise<OldEmulator | null> {
  const picked = await open({ multiple: false, directory: true, title: "Choose the folder your old emulator is in" });
  return typeof picked === "string" ? chooseOldEmulator(picked) : null;
}

/// What a line of a card is called, by how many things are ticked in it.
interface Line {
  rows: OldRow[];
  title: (n: number) => string;
  /// Under it. Its size when nothing else is said.
  about?: string;
}

const linesOf = (card: OldCard): Line[] => [
  { rows: card.keys, title: () => "Wii U disc keys", about: card.keys[0]?.name },
  { rows: card.games, title: (n) => plural(n, "1 game", "{n} games"), about: "Added from where they are" },
  { rows: card.saves, title: (n) => plural(n, "1 game's saves", "{n} games' saves") },
  { rows: card.trophies, title: (n) => plural(n, "Trophies from 1 game", "Trophies from {n} games") },
  { rows: card.figures, title: (n) => plural(n, "1 figure", "{n} figures") },
];

function el(className: string, text = "", tag = "div"): HTMLElement {
  const made = document.createElement(tag);
  made.className = className;
  made.textContent = text;
  return made;
}

/// Everything the player's old emulators have that Omoio lacks, all of it
/// ticked, and one press to bring it. Resolves once it is closed, to what
/// came over, or `null` when nothing was brought.
export function openBringOver(): Promise<Brought | null> {
  return new Promise((ended) => {
    let brought: Brought | null = null;
    let gone = false;
    const { sheet, close: takeAway } = openSheet("Bring over", close, "wide");

    function close() {
      if (busy) return;
      gone = true;
      stopListening();
      takeAway();
      ended(brought);
    }

    const users = new Map<number, string>();
    const figures = new Map<number, string>();
    /// What is unticked, and the games whose old save is to be used.
    const left = new Set<number>();
    const useOld = new Set<number>();
    /// The emulators the list waits for.
    let waiting: Console[] = [];
    const stopListening = onInstalls(() => {
      const here = (kind: Console) =>
        !isInstalling(kind) && store.get().emulators?.some((one) => one.console === kind && one.version);
      if (!busy && waiting.some(here)) void look();
    });

    function page(heading: string, line: string, middle: HTMLElement[], buttons: HTMLElement[], foot?: HTMLElement): void {
      const scroll = el("settings-scroll");
      scroll.append(...middle);
      const bottom = el("sheet-foot");
      const actions = el("sheet-actions");
      actions.append(...buttons);
      bottom.append(...(foot ? [foot] : []), actions);
      sheet.replaceChildren(el("sheet-h", heading), ...(line ? [el("sheet-p", line)] : []), scroll, bottom);
    }

    function action(label: string, look: "solid" | "ghost", run: (b: HTMLButtonElement) => void): HTMLButtonElement {
      const made = document.createElement("button");
      made.className = `btn ${look}`;
      made.textContent = label;
      made.onclick = () => run(made);
      return made;
    }

    /// Runs `job` with a bar and a way to stop it.
    async function working<T>(heading: string, stop: string, says: Record<BringOverProgress["stage"], string>, job: () => Promise<T>): Promise<T> {
      busy = true;
      const line = el("progress-row");
      line.innerHTML = `
        <div class="progress-label" role="status"><span class="stage"></span></div>
        <div class="progress"><div class="progress-fill"></div></div>
      `;
      const fill = line.querySelector<HTMLElement>(".progress-fill")!;
      const show = ({ stage, done, total }: BringOverProgress) => {
        line.querySelector(".stage")!.textContent = total > 0 ? `${says[stage]} ${done} of ${total}` : says[stage];
        fill.classList.toggle("indeterminate", total === 0);
        fill.style.width = total > 0 ? `${Math.round((done / total) * 100)}%` : "";
      };
      show({ stage: "reading", done: 0, total: 0 });
      page(heading, "", [line], [
        action(stop, "ghost", (b) => {
          b.disabled = true;
          b.textContent = "Stopping…";
          void cancelImport();
        }),
      ]);
      const unlisten = await onBringOverProgress(show);
      try {
        return await job();
      } finally {
        unlisten();
        busy = false;
      }
    }

    function closeFirst(name: string): void {
      page(`Close ${name} first`, `The ${name} you had is open, and could be writing a save. Close it, then look again.`, [], [
        action("Cancel", "ghost", close),
        action("Look again", "solid", () => void look()),
      ]);
    }

    async function look(said = ""): Promise<void> {
      left.clear();
      useOld.clear();
      waiting = [];
      const choices = [...new Set([...users.keys(), ...figures.keys()])].map((copy) => ({
        copy,
        user: users.get(copy) ?? null,
        figures: figures.get(copy) ?? null,
      }));
      const says = { reading: "Reading your games…", saves: "Looking for saved games…", games: "", trophies: "", figures: "" };
      try {
        const found = await working("Looking at what you have", "Cancel", says, () => lookOver(choices));
        if (gone) return;
        if (found.open) closeFirst(found.open);
        else list(found.cards, found.drive, found.free, said);
      } catch (err) {
        if (err === "cancelled") return close();
        console.error("Couldn't look through the old emulators:", err);
        page("Bring over", typeof err === "string" ? err : "Couldn't look through your old emulator.", [], [
          action("Close", "ghost", close),
          action("Look again", "solid", () => void look()),
        ]);
      }
    }

    function list(cards: OldCard[], drive: string, free: number | null, said: string): void {
      waiting = cards.filter((card) => !card.installed).map((card) => card.console);
      const all = cards.flatMap((card) => linesOf(card).flatMap((line) => line.rows));
      const note = el("cfg-v");
      const go = action("Bring over", "solid", () => void bring(all.map((one) => one.id).filter((id) => !left.has(id))));

      const count = () => {
        const ticked = all.filter((one) => !left.has(one.id));
        const bytes = cards
          .flatMap((card) => [...card.saves, ...card.trophies, ...card.figures])
          .filter((one) => !left.has(one.id))
          .reduce((sum, one) => sum + one.bytes, 0);
        const fits = free === null || bytes === 0 || free >= bytes + KEPT_FREE;
        go.disabled = ticked.length === 0 || !fits;
        note.textContent =
          all.length === 0
            ? "Nothing new to bring over."
            : bytes === 0 || free === null
              ? ""
              : fits
                ? `${fileSize(bytes)} to copy · ${fileSize(free)} free`
                : `${fileSize(bytes)} to copy, ${fileSize(free)} free on drive ${drive}. Untick something or make room.`;
      };

      const another = button("Choose another folder", async () => {
        try {
          if (await pickOldEmulator()) await look();
        } catch (err) {
          saying.textContent = typeof err === "string" ? err : "Couldn't read that folder.";
          saying.classList.remove("gone");
        }
      });
      const saying = el(said ? "notice" : "notice gone", said);
      saying.setAttribute("role", "status");
      page(
        "Bring over",
        "Your games stay where they are, and the rest is copied. Nothing in your old emulators is changed.",
        [saying, ...cards.map((card) => cardOf(card, count)), another],
        [action("Close", "ghost", close), go],
        note
      );
      count();
    }

    function cardOf(card: OldCard, count: () => void): HTMLElement {
      const box = el("set-card old-card");
      const head = el("setting");
      const names = document.createElement("div");
      names.append(el("setting-k", card.name), el("setting-path", card.folder));
      head.append(names);
      box.append(head);

      if (!card.installed) {
        const need = row(`Install ${card.name} in Omoio first, then your things can be copied to it.`);
        need.right.append(installer(card.console, `Install ${card.name}`));
        box.append(need.row);
        return box;
      }

      if (card.users.length > 1) {
        const who = row(`${card.name} has saves for more than one user. Bring over:`);
        const field = select(card.users.map(([value, label]) => ({ value, label })), card.user ?? "");
        field.setAttribute("aria-label", `Whose saves to bring from ${card.name}`);
        field.onchange = () => {
          users.set(card.copy, field.value);
          void look();
        };
        who.right.append(field);
        box.append(who.row);
      }

      const lines = linesOf(card).filter((line) => line.rows.length > 0);
      for (const line of lines) box.append(...lineOf(line, count));
      const both = card.saves.filter((one) => one.both);
      if (both.length > 0) box.append(bothOf(card, both));
      if (lines.length === 0 && card.problems.length === 0) box.append(row("Everything here is in Omoio already.").row);

      if (card.ask_figures) {
        const ask = row("Figures", `${card.name} doesn't remember where yours are.`);
        ask.right.append(
          button("Choose their folder", async () => {
            const picked = await open({ multiple: false, directory: true, title: "Choose the folder your figures are in" });
            if (typeof picked !== "string") return;
            figures.set(card.copy, picked);
            await look();
          })
        );
        box.append(ask.row);
      }
      if (card.trophies_stay > 0) {
        const stay = plural(card.trophies_stay, "1 game has", "{n} games have");
        box.append(el("note plain", `${stay} trophies in both places. Omoio's stay.`));
      }
      box.append(...card.problems.map((problem) => el("note", problem)));
      if (card.stays.length > 0) {
        box.append(opened(`What stays in ${card.name}`, () => card.stays.map((stay) => el("", stay, "p"))));
      }
      return box;
    }

    /// A line that opens, and draws what is in it only then.
    function opened(title: string, inside: () => HTMLElement[]): HTMLElement {
      const more = document.createElement("details");
      more.className = "more";
      more.innerHTML = `<summary>${icon("chevron-right")}<span></span></summary>`;
      more.querySelector("span")!.textContent = title;
      more.addEventListener("toggle", () => more.append(...inside()), { once: true });
      return more;
    }

    function tick(name: string, about: string): { label: HTMLElement; box: HTMLInputElement; title: HTMLElement } {
      const label = el("setting ticked", "", "label");
      const box = document.createElement("input");
      box.type = "checkbox";
      box.className = "tick";
      const words = document.createElement("span");
      const title = el("setting-k", name, "span");
      words.append(title, el("setting-hint", about, "span"));
      label.append(box, words);
      return { label, box, title };
    }

    /// Everything of one kind, ticked together or one by one.
    function lineOf({ rows, title, about }: Line, count: () => void): HTMLElement[] {
      const whole = tick(title(rows.length), about ?? fileSize(rows.reduce((sum, one) => sum + one.bytes, 0)));
      let each: HTMLInputElement[] = [];
      const show = () => {
        const on = rows.filter((one) => !left.has(one.id)).length;
        whole.box.checked = on > 0;
        whole.box.indeterminate = on > 0 && on < rows.length;
        whole.title.textContent = title(on || rows.length);
        each.forEach((box, at) => (box.checked = !left.has(rows[at].id)));
        count();
      };
      const set = (one: OldRow, on: boolean) => (on ? left.delete(one.id) : left.add(one.id));
      whole.box.onchange = () => {
        rows.forEach((one) => set(one, whole.box.checked));
        show();
      };
      show();
      if (rows.length === 1) return [whole.label];

      const names = opened("Choose which", () => {
        const ticks = rows.map((one) => {
          const own = tick(one.name, fileSize(one.bytes));
          own.box.onchange = () => {
            set(one, own.box.checked);
            show();
          };
          return own;
        });
        each = ticks.map((own) => own.box);
        show();
        return ticks.map((own) => own.label);
      });
      return [whole.label, names];
    }

    /// The games with a save in Omoio too, and which of the two to play on
    /// with. Omoio's, until the player says otherwise.
    function bothOf(card: OldCard, rows: OldRow[]): HTMLElement {
      const box = document.createElement("div");
      const head = row("In both places", "The one you don't use is kept under Saved games on the game's page.");
      box.append(head.row);
      const fields = rows.map((one) => {
        const [ours, theirs] = one.both!;
        const line = row(one.name, `Omoio ${momentText(ours)} · ${card.name} ${momentText(theirs)}`);
        const field = select(
          [
            { value: "keep", label: "Keep Omoio's in use" },
            { value: "old", label: `Use the one from ${card.name}` },
          ],
          "keep"
        );
        field.setAttribute("aria-label", `Which save of ${one.name} to use`);
        field.onchange = () => (field.value === "old" ? useOld.add(one.id) : useOld.delete(one.id));
        line.right.append(field);
        box.append(line.row);
        return field;
      });
      head.right.append(
        button("Use the newest of each", () => {
          rows.forEach((one, at) => {
            const [ours, theirs] = one.both!;
            fields[at].value = theirs > ours ? "old" : "keep";
            fields[at].dispatchEvent(new Event("change"));
          });
        })
      );
      return box;
    }

    async function bring(picked: number[]): Promise<void> {
      const says = {
        reading: "Getting ready…",
        games: "Adding your games…",
        saves: "Copying saved games…",
        trophies: "Copying trophies…",
        figures: "Copying figures…",
      };
      try {
        const done = await working("Bringing over", "Stop", says, () => bringOver(picked, [...useOld]));
        if (done.open) return closeFirst(done.open);
        brought = done;
        store.setGames(await listGames());
        summary(done);
      } catch (err) {
        console.error("Couldn't bring things over:", err);
        await look(typeof err === "string" ? err : "Couldn't bring your things over. Nothing in your old emulator was changed.");
      }
    }

    function summary(done: Brought): void {
      const said = [
        done.keys > 0 && plural(done.keys, "1 disc key added.", "{n} disc keys added."),
        done.games > 0 && plural(done.games, "1 game added.", "{n} games added."),
        done.saves > 0 && plural(done.saves, "1 game's saves copied.", "{n} games' saves copied."),
        done.kept > 0 &&
          plural(
            done.kept,
            "1 game's old saves are under Saved games on its page.",
            "{n} games' old saves are under Saved games on their pages."
          ),
        done.trophies > 0 && plural(done.trophies, "Trophies from 1 game copied.", "Trophies from {n} games copied."),
        done.figures > 0 && plural(done.figures, "1 figure copied.", "{n} figures copied."),
      ].filter((line): line is string => Boolean(line));
      const middle = said.length > 0 ? said.map((line) => el("sheet-p", line)) : [el("sheet-p", "Nothing was copied.")];
      if (done.why) middle.push(el("notice", done.why));
      if (done.stopped) middle.push(el("notice", "What was copied is in place. Press Bring over again for the rest."));
      if (done.failed.length > 0) {
        middle.push(el("sheet-k", "Not brought over"), ...done.failed.map(([name, why]) => row(name, why).row));
      }
      for (const [name, games] of done.inside) {
        middle.push(
          el("sheet-k", `Before you delete your old ${name}`),
          el(
            "sheet-p",
            plural(
              games,
              "1 of your games is inside its folder. Deleting it would delete the game too.",
              "{n} of your games are inside its folder. Deleting it would delete them too."
            )
          )
        );
      }
      if (done.ps3_saves) {
        middle.push(el("sheet-k", "Next"));
        if (store.get().firmwareVersion === null) {
          const firmware = row("PS3 games need Sony's firmware.");
          firmware.right.append(firmwareActions());
          middle.push(firmware.row);
        }
        middle.push(el("sheet-p", "Some games may have updates. See Game updates."));
      }
      const heading = done.stopped ? "Stopped" : done.why || done.failed.length > 0 ? "Not everything came over" : "Brought over";
      page(heading, "", middle, [action("Done", "solid", close)]);
    }

    void look();
  });
}
