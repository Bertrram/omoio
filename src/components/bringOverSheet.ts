import { open } from "@tauri-apps/plugin-dialog";
import {
  bringOver,
  cancelImport,
  chooseOldEmulator,
  EMULATOR_OF,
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
import { momentText, playTimeText } from "../playTime";
import { fileSize } from "../sizeText";
import { store } from "../state";
import { installer, isInstalling, onInstalls } from "./emulatorInstall";
import { firmwareActions } from "./firmware";
import { icon } from "./icons";
import { button, row, select } from "./settingRow";
import { openSheet } from "./sheet";
import { list, orList, said, t } from "../language";

/// Left free on the drive, as bring_over.rs has it.
const KEPT_FREE = 1024 ** 3;

const plural = (n: number, one: string, many: string) => (n === 1 ? one : many.replace("{n}", String(n)));

/// Under Cemu's keys, wherever they are added.
export const KEYS_ARE_FOR =
  t("For Wii U disc images from discs you own. Omoio doesn't supply keys or say where to find them, and pirated or unlicensed games don't belong here. Keeping your copies legal is up to you.");

/// The emulators things can be brought over from.
export const BRINGABLE: Console[] = ["ps3", "wii", "wiiu", "n3ds"];

/// What bringing over is, by which of `kinds` were found. Those the player
/// has just said they play are asked about when they weren't.
export function aboutOld(found: OldEmulator[], kinds = BRINGABLE): string {
  const missing = kinds
    .filter((kind) => !found.some((one) => one.console === kind))
    .flatMap((kind) => (kind === "n3ds" ? [EMULATOR_OF[kind], t("Citra")] : EMULATOR_OF[kind]));
  const either = orList(missing);
  if (found.length === 0) {
    return kinds === BRINGABLE
      ? t("Played with {either} before? Choose the folder it is in.", { either })
      : t("If you played with {either} before, Omoio can copy your saves and more, and add your games from where they are. If not, skip this.", { either });
  }
  const names = list([...new Set(found.map((one) => one.name))]);
  const can = t("Omoio found {names} on this PC. It can copy your saves and more, and add your games from where they are.", { names });
  return missing.length > 0 && kinds !== BRINGABLE ? `${can} ${t("Had {either} too? Choose its folder once the list is open.", { either })}` : can;
}

/// Set while things are looked through or copied, which shares its Cancel
/// with an import.
let busy = false;

export function bringingOver(): boolean {
  return busy;
}

/// Asks for the folder of an old emulator. `null` when none was picked.
export async function pickOldEmulator(): Promise<OldEmulator | null> {
  const picked = await open({ multiple: false, directory: true, title: t("Choose the folder your old emulator is in") });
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
  { rows: card.keys, title: () => t("Wii U disc keys"), about: `${card.keys[0]?.name}. ${KEYS_ARE_FOR}` },
  { rows: card.games, title: (n) => plural(n, "1 game", "{n} games"), about: t("Added from where they are") },
  { rows: card.saves, title: (n) => plural(n, "1 game's saves", "{n} games' saves") },
  { rows: card.trophies, title: (n) => plural(n, "Trophies from 1 game", "Trophies from {n} games") },
  { rows: card.figures, title: (n) => plural(n, "1 figure", "{n} figures") },
  {
    rows: card.time,
    title: (n) => plural(n, "Play time for 1 game", "Play time for {n} games"),
    about: t("Added to the time Omoio has counted"),
  },
  {
    rows: card.packs,
    title: (n) => plural(n, "1 community pack", "{n} community packs"),
    about: card.packs.some((one) => one.unsure && !one.before)
      ? t("Switched on, as in {name}. Not ticked where you may have switched them off in Omoio.", { name: card.name })
      : t("Switched on, as in {name}", { name: card.name }),
  },
];

/// Under a thing with a tick of its own.
function factsOf(one: OldRow): string {
  if (one.seconds > 0) return playTimeText(one.seconds);
  return [one.bytes > 0 && fileSize(one.bytes), one.changed > 0 && momentText(one.changed)].filter(Boolean).join(" · ");
}

function el(className: string, text = "", tag = "div"): HTMLElement {
  const made = document.createElement(tag);
  made.className = className;
  made.textContent = text;
  return made;
}

/// Everything the player's old emulators have that Omoio lacks, all of it
/// ticked, and one press to bring it. Resolves once it is closed, to whether
/// it is dealt with: things came over, or there was nothing new to bring.
/// `inSetup` leaves out Wii U disc keys, which are taken on the Emulators
/// screen and nowhere else, and Sony's firmware, which set-up has asked for
/// by then.
export function openBringOver(inSetup = false): Promise<boolean> {
  return new Promise((ended) => {
    let brought = false;
    let nothingNew = false;
    let gone = false;
    const { sheet, close: takeAway } = openSheet(t("Bring over"), close, "wide");

    function close() {
      if (busy) return;
      gone = true;
      stopListening();
      takeAway();
      ended(brought || nothingNew);
    }

    const users = new Map<number, string>();
    const figures = new Map<number, string[]>();
    /// What was ticked or unticked by hand, and which save to play on with
    /// for a game with several: Omoio's (`KEEP`) or an old copy's, by its
    /// place. By key, so both are kept when the list is looked through again.
    const ticks = new Map<string, boolean>();
    const use = new Map<string, string>();
    const KEEP = "keep";
    const from = (card: OldCard, one: OldRow) => (one.place === null ? String(card.copy) : `${card.copy}, ${one.place}`);
    const nameOf = (card: OldCard, one: OldRow) => (one.place === null ? card.name : `${card.name}, ${one.place}`);
    const tag = (card: OldCard, one: OldRow) => `${from(card, one)}/${one.key}`;
    const isOn = (card: OldCard, one: OldRow) => ticks.get(tag(card, one)) ?? !(one.before || one.unlocked || one.unsure);
    /// The cards on screen, for the summary.
    let cards: OldCard[] = [];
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
      const bottom = el("sheet-foot apart");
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
        line.querySelector(".stage")!.textContent = total > 0 ? t("{stage} {done} of {total}", { stage: says[stage], done, total }) : says[stage];
        fill.classList.toggle("indeterminate", total === 0);
        fill.style.width = total > 0 ? `${Math.round((done / total) * 100)}%` : "";
      };
      show({ stage: "reading", done: 0, total: 0 });
      page(heading, "", [line], [
        action(stop, "ghost", (b) => {
          b.disabled = true;
          b.textContent = t("Stopping…");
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
      page(t("Close {name} first", { name }), t("{name} is open outside Omoio, and could be writing a save. Close it, then look again.", { name }), [], [
        action(t("Cancel"), "ghost", close),
        action(t("Look again"), "solid", () => void look()),
      ]);
    }

    async function look(said = ""): Promise<void> {
      waiting = [];
      const choices = [...new Set([...users.keys(), ...figures.keys()])].map((copy) => ({
        copy,
        user: users.get(copy) ?? null,
        figures: figures.get(copy) ?? [],
      }));
      const says = { reading: t("Reading your games…"), saves: t("Looking for saved games…"), games: "", trophies: "", figures: "", rest: "" };
      try {
        const found = await working(t("Looking at what you have"), t("Cancel"), says, () => lookOver(choices));
        if (gone) return;
        if (found.open) closeFirst(found.open);
        else {
          cards = found.cards;
          if (inSetup) {
            for (const card of cards.filter((one) => one.keys.length > 0)) {
              card.keys = [];
              card.left.push(t("Your Wii U disc keys. Bring them over in Settings, under Emulators."));
            }
          }
          list(found.drive, found.free, said);
        }
      } catch (err) {
        if (err === "cancelled") return close();
        console.error("Couldn't look through the old emulators:", err);
        page(t("Bring over"), typeof err === "string" ? err : t("Couldn't look through your old emulator."), [], [
          action(t("Close"), "ghost", close),
          action(t("Look again"), "solid", () => void look()),
        ]);
      }
    }

    /// The ticked saves of each game that has more than one to play on with,
    /// Omoio's own among them.
    function choices(): { key: string; ours: number | null; old: { card: OldCard; one: OldRow }[] }[] {
      const games = new Map<string, { card: OldCard; one: OldRow }[]>();
      for (const card of cards) {
        for (const one of card.saves.filter((save) => isOn(card, save))) {
          games.set(one.key, [...(games.get(one.key) ?? []), { card, one }]);
        }
      }
      const all = [...games].map(([key, old]) => ({ key, ours: old[0].one.ours, old }));
      return all.filter(({ ours, old }) => old.length > 1 || ours !== null);
    }

    type Choice = ReturnType<typeof choices>[number];
    const newestOf = ({ ours, old }: Choice): string => {
      const last = old.reduce((a, b) => (b.one.changed > a.one.changed ? b : a));
      return ours !== null && ours >= last.one.changed ? KEEP : from(last.card, last.one);
    };
    /// Omoio's until the player says otherwise, and without one the newest.
    const chosen = (game: Choice): string => {
      const said = use.get(game.key);
      const there = said === KEEP ? game.ours !== null : game.old.some(({ card, one }) => from(card, one) === said);
      return said !== undefined && there ? said : game.ours !== null ? KEEP : newestOf(game);
    };

    function list(drive: string, free: number | null, said: string): void {
      waiting = cards.filter((card) => !card.installed).map((card) => card.console);
      const all = cards.flatMap((card) => [...linesOf(card).flatMap((line) => line.rows), ...card.both_trophies].map((one) => ({ card, one })));
      const isNew = all.some(({ one }) => !one.before && !one.unlocked);
      nothingNew = !isNew && cards.length > 0 && cards.every((card) => card.installed && card.problems.length === 0);
      const ticked = () => all.filter(({ card, one }) => isOn(card, one));
      const note = el("cfg-v");
      const go = action(t("Bring over"), "solid", () => void bring(ticked().map(({ one }) => one.id)));

      /// Everything drawn from the ticks.
      const shows: (() => void)[] = [];
      const both = el("set-card old-card");
      const refresh = () => {
        shows.forEach((show) => show());
        drawChoices(both);
        const copied = ticked().filter(({ card, one }) => !card.games.includes(one));
        const bytes = copied.reduce((sum, { one }) => sum + one.bytes, 0);
        // A save in both places is there three times for a moment, as
        // bring_over.rs counts it.
        const needed = copied.reduce((sum, { one }) => sum + one.bytes * (one.ours === null ? 1 : 3), 0);
        const fits = free === null || needed === 0 || free >= needed + KEPT_FREE;
        go.disabled = ticked().length === 0 || !fits;
        note.textContent =
          ticked().length === 0 && !isNew
            ? t("Nothing new to bring over.")
            : bytes === 0 || free === null
              ? ""
              : fits
                ? t("{size} to copy · {free} free", { size: fileSize(bytes), free: fileSize(free) })
                : free > KEPT_FREE
                  ? t("{size} needed, and Omoio leaves 1 GB free. Drive {drive} has {free}. Untick something or make room.", { size: fileSize(needed), drive, free: fileSize(free) })
                  : t("{size} needed, and Omoio leaves 1 GB free. Drive {drive} has {free}. Make room, then look again.", { size: fileSize(needed), drive, free: fileSize(free) });
        note.className = fits ? "cfg-v" : "sheet-p";
      };

      const missing = row(t("Is one missing?"), t("Choose the folder your other old emulator is in."));
      const another = button(t("Choose a folder"), async () => {
        try {
          if (await pickOldEmulator()) await look();
        } catch (err) {
          saying.textContent = typeof err === "string" ? err : t("Couldn't read that folder.");
          saying.classList.remove("gone");
        }
      });
      missing.right.append(another);
      const others = el("set-card old-card");
      others.append(missing.row);
      const saying = el(said ? "notice" : "notice gone", said);
      saying.setAttribute("role", "status");
      page(
        t("Bring over"),
        t("Your games stay where they are, and the rest is copied. Nothing in your old emulators is changed."),
        [saying, both, ...cards.map((card) => cardOf(card, shows, refresh)), others],
        [action(t("Close"), "ghost", close), action(t("Look again"), "ghost", () => void look()), go],
        note
      );
      refresh();
    }

    function cardOf(card: OldCard, shows: (() => void)[], refresh: () => void): HTMLElement {
      const box = el("set-card old-card");
      const head = el("setting");
      const names = document.createElement("div");
      names.append(el("setting-k", card.name), el("setting-path", card.folder));
      head.append(names);
      box.append(head);

      if (!card.installed) {
        // Citra's things go to Azahar.
        const ours = EMULATOR_OF[card.console];
        const need = row(t("Install {ours} in Omoio first, then your things can be copied to it.", { ours }));
        need.right.append(installer(card.console, t("Install {ours}", { ours })));
        box.append(need.row);
        return box;
      }

      if (card.users.length > 1) {
        const who = row(t("{name} has saves for more than one user. Bring over:", { name: card.name }));
        const field = select(card.users.map(([value, label]) => ({ value, label })), card.user ?? "");
        field.setAttribute("aria-label", t("Whose saves to bring from {name}", { name: card.name }));
        field.onchange = () => {
          users.set(card.copy, field.value);
          // Those were about the other user's saves.
          for (const [key, place] of use) if (place === String(card.copy)) use.delete(key);
          void look();
        };
        who.right.append(field);
        box.append(who.row);
      }

      const lines = linesOf(card);
      const fresh = lines
        .map((line) => ({ ...line, rows: line.rows.filter((one) => !one.before) }))
        .filter((line) => line.rows.length > 0);
      for (const line of fresh) box.append(lineOf(card, line, shows, refresh));
      if (fresh.length === 0 && card.problems.length === 0) box.append(row(t("Nothing new to bring over from here.")).row);
      if (card.both_trophies.length > 0) {
        const choice = opened("", () => trophyChoices(card, refresh));
        const title = choice.querySelector("summary span")!;
        shows.push(() => {
          const all = card.both_trophies.length;
          const kept = all - card.both_trophies.filter((one) => isOn(card, one)).length;
          title.textContent =
            plural(all, "1 game has trophies in both places.", "{n} games have trophies in both places.") +
            " " +
            (kept === all ? t("Omoio's stay.") : kept === 0 ? t("The ones from {name} replace them.", { name: card.name }) : t("Omoio's stay in {n}.", { n: kept }));
        });
        box.append(choice);
      }
      const before = lines.flatMap((line) => line.rows.filter((one) => one.before));
      if (before.length > 0) {
        box.append(
          opened(t("Brought over before"), () => [
            el("", t("Omoio's have changed since, or were taken away. Tick one to bring it over again."), "p"),
            ...ticksOf(card, before, shows, refresh),
          ])
        );
      }

      if (card.portal) box.append(figuresRow(card));
      box.append(...card.problems.map((problem) => el("note", said(problem))));
      if (card.refused.length > 0) {
        const title = plural(card.refused.length, "1 game can't be added", "{n} games can't be added");
        box.append(opened(title, () => card.refused.map(([name, why]) => row(name, said(why)).row)));
      }
      if (card.left.length > 0) {
        const stay = row(t("Stays in your old {name}", { name: card.name })).row;
        stay.firstElementChild!.append(...card.left.map((one) => el("setting-hint", said(one))));
        box.append(stay);
      }
      if (card.stays.length > 0) {
        box.append(opened(card.left.length > 0 ? t("What else stays in {name}", { name: card.name }) : t("What stays in {name}", { name: card.name }), () => card.stays.map((stay) => el("", said(stay), "p"))));
      }
      return box;
    }

    function figuresRow(card: OldCard): HTMLElement {
      const ask = row(
        card.knows_figures ? t("More figures") : t("Figures"),
        card.no_figures
          ? t("No figure files in that folder. Choose the one they are in.")
          : card.knows_figures
            ? t("Kept some in another folder? {name} only remembers one.", { name: card.name })
            : t("{name} doesn't remember where yours are.", { name: card.name })
      );
      ask.right.append(
        button(t("Choose their folder"), async () => {
          const picked = await open({ multiple: false, directory: true, title: t("Choose the folder your figures are in") });
          if (typeof picked !== "string") return;
          figures.set(card.copy, [...(figures.get(card.copy) ?? []).filter((one) => one !== picked), picked]);
          await look();
        })
      );
      return ask.row;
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

    /// Each of these with a tick of its own.
    function ticksOf(card: OldCard, rows: OldRow[], shows: (() => void)[], refresh: () => void): HTMLElement[] {
      return rows.map((one) => {
        const own = tick(one.place === null ? one.name : `${one.name}, ${one.place}`, factsOf(one));
        own.box.onchange = () => {
          ticks.set(tag(card, one), own.box.checked);
          refresh();
        };
        const show = () => (own.box.checked = isOn(card, one));
        show();
        shows.push(show);
        return own.label;
      });
    }

    /// Everything of one kind, ticked together or one by one.
    function lineOf(card: OldCard, { rows, title, about }: Line, shows: (() => void)[], refresh: () => void): HTMLElement {
      const size = fileSize(rows.reduce((sum, one) => sum + one.bytes, 0));
      const both = rows.filter((one) => one.ours !== null).length;
      const says = about ?? (both > 0 ? `${size} · ${plural(both, "1 is in Omoio too, see above", "{n} are in Omoio too, see above")}` : size);
      // One alone has no list to be named in.
      const whole = tick("", rows.length === 1 && rows[0] !== card.keys[0] ? `${rows[0].name} · ${says}` : says);
      shows.push(() => {
        const on = rows.filter((one) => isOn(card, one)).length;
        whole.box.checked = on > 0;
        whole.box.indeterminate = on > 0 && on < rows.length;
        whole.title.textContent = title(on || rows.length);
      });
      whole.box.onchange = () => {
        rows.forEach((one) => ticks.set(tag(card, one), whole.box.checked));
        refresh();
      };
      const line = el("old-line");
      line.append(whole.label);
      if (rows.length > 1) line.append(opened(t("Choose which"), () => ticksOf(card, rows, shows, refresh)));
      return line;
    }

    /// Whose trophies to keep for each game where both have some.
    function trophyChoices(card: OldCard, refresh: () => void): HTMLElement[] {
      const rows = card.both_trophies.map((one) => {
        const [theirs, ours] = one.unlocked!;
        const line = row(one.name, t("Omoio {ours} unlocked · {name} {theirs} unlocked", { ours, name: card.name, theirs }));
        const field = select(
          [
            { value: KEEP, label: t("Keep Omoio's") },
            { value: "old", label: t("Use the ones from {name}", { name: card.name }) },
          ],
          isOn(card, one) ? "old" : KEEP
        );
        field.setAttribute("aria-label", t("Which trophies of {name} to keep", { name: one.name }));
        field.onchange = () => {
          ticks.set(tag(card, one), field.value !== KEEP);
          refresh();
        };
        line.right.append(field);
        return line.row;
      });
      return [el("", t("Omoio's stay unless you choose the others, which then replace them. This can't be undone in Omoio."), "p"), ...rows];
    }

    /// The games with a save in more than one place, and which to play on
    /// with.
    function drawChoices(box: HTMLElement): void {
      const games = choices();
      box.classList.toggle("gone", games.length === 0);
      const head = row(t("Saves in more than one place"), t("The ones you don't use are kept under Saved games on the game's page."));
      const fields = games.map((game) => {
        const { key, ours, old } = game;
        const same = new Set(old.map(({ card, one }) => nameOf(card, one))).size < old.length;
        const dates = old.map(({ card, one }) => `${nameOf(card, one)} ${momentText(one.changed)}`);
        const line = row(old[0].one.name, [...(ours === null ? [] : [t("Omoio {momentText}", { momentText: momentText(ours) })]), ...dates].join(" · "));
        if (same) {
          const folders = old.map(({ card, one }) => el("setting-path", `${momentText(one.changed)} · ${card.folder}`));
          line.row.firstElementChild!.append(...folders);
        }
        const field = select(
          [
            ...(ours === null ? [] : [{ value: KEEP, label: t("Keep Omoio's in use") }]),
            ...old.map(({ card, one }) => ({
              value: from(card, one),
              label: t("Use the one from {name}", { name: same ? `${nameOf(card, one)}, ${momentText(one.changed)}` : nameOf(card, one) }),
            })),
          ],
          chosen(game)
        );
        field.setAttribute("aria-label", t("Which save of {name} to use", { name: old[0].one.name }));
        field.onchange = () => use.set(key, field.value);
        line.right.append(field);
        return { game, field, row: line.row };
      });
      head.right.append(
        button(t("Use the newest of each"), () => {
          for (const { game, field } of fields) {
            field.value = newestOf(game);
            use.set(game.key, field.value);
          }
        })
      );
      box.replaceChildren(head.row, ...fields.map((one) => one.row));
    }

    async function bring(picked: number[]): Promise<void> {
      const useTheirs = choices().flatMap((game) =>
        game.old.filter(({ card, one }) => from(card, one) === chosen(game)).map(({ one }) => one.id)
      );
      useTheirs.push(...cards.flatMap((card) => card.both_trophies.filter((one) => isOn(card, one)).map((one) => one.id)));
      const says = {
        reading: t("Getting ready…"),
        games: t("Adding your games…"),
        saves: t("Copying saved games…"),
        trophies: t("Copying trophies…"),
        figures: t("Copying figures…"),
        rest: t("Adding play time and community packs…"),
      };
      try {
        const done = await working(t("Bringing over"), t("Stop"), says, () => bringOver(picked, useTheirs));
        if (done.open) return closeFirst(done.open);
        brought = true;
        store.setGames(await listGames());
        summary(done);
      } catch (err) {
        console.error("Couldn't bring things over:", err);
        await look(typeof err === "string" ? err : t("Couldn't bring your things over. Nothing in your old emulator was changed."));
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
        done.time > 0 && plural(done.time, "Play time added for 1 game.", "Play time added for {n} games."),
        done.packs > 0 && plural(done.packs, "1 community pack switched on.", "{n} community packs switched on."),
      ].filter((line): line is string => Boolean(line));
      const middle = said.length > 0 ? said.map((line) => el("sheet-p", line)) : [el("sheet-p", t("Nothing was copied."))];
      if (done.why) middle.push(el("notice", done.why));
      if (done.stopped) middle.push(el("notice", t("What was copied is in place. Press Look again for the rest.")));
      if (done.failed.length > 0) {
        middle.push(el("sheet-k", t("Not brought over")), ...done.failed.map(([name, why]) => row(name, why).row));
      }
      const stay = new Map<string, string[]>();
      const stays = (name: string, lines: string[]) => stay.set(name, [...(stay.get(name) ?? []), ...lines]);
      for (const [name, games] of done.inside) {
        stays(name, [
          plural(
            games,
            "1 of your games is inside its folder. Deleting it would delete the game too.",
            "{n} of your games are inside its folder. Deleting it would delete them too."
          ),
        ]);
      }
      for (const card of cards) {
        const { name, left, problems, refused } = card;
        const games = refused.length;
        const trophies = card.both_trophies.filter((one) => !isOn(card, one)).length;
        stays(name, [
          ...(trophies > 0
            ? [
                plural(
                  trophies,
                  "1 game has trophies there that Omoio doesn't. Omoio's own were kept.",
                  "{n} games have trophies there that Omoio doesn't. Omoio's own were kept."
                ),
              ]
            : []),
          ...left,
          ...problems,
          ...(games > 0 ? [plural(games, "1 game couldn't be added to Omoio.", "{n} games couldn't be added to Omoio.")] : []),
        ]);
      }
      for (const [name, lines] of stay) {
        if (lines.length > 0) {
          middle.push(el("sheet-k", t("Before you delete your old {name}", { name })), ...lines.map((line) => el("sheet-p", line)));
        }
      }
      if (done.ps3_saves) {
        middle.push(el("sheet-k", t("Next")));
        if (!inSetup && store.get().firmwareVersion === null) {
          const firmware = row(t("PS3 games need Sony's firmware."));
          firmware.right.append(firmwareActions());
          middle.push(firmware.row);
        }
        middle.push(el("sheet-p", t("Some games may have updates. See Settings, under Game updates.")));
      }
      const isAll = !done.stopped && done.why === null && done.failed.length === 0;
      const heading = done.stopped ? t("Stopped") : isAll ? t("Brought over") : t("Not everything came over");
      page(heading, "", middle, [...(!isAll ? [action(t("Look again"), "ghost", () => void look())] : []), action(t("Done"), "solid", close)]);
    }

    void look();
  });
}
