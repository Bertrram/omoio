import {
  changeFigure,
  figureChange,
  figureCopies,
  restoreFigure,
  type ChangedFigure,
  type FigureChange,
  type FigureCopy,
  type FigureRefused,
  type SkylanderUpgrade,
  type UsedSkylander,
} from "../api";
import type { Kit } from "../bigpicture/kit";
import { choosePath, draftOf, maxOut, press, upgradesTurned, wantedOf, type Draft, type Side } from "../figureDraft";
import { capital, locale, plural, t } from "../language";
import { node } from "../menu/dom";
import { coverPlace, findUpgrades, isCovered, paintUpgrades, tells, upgradeLanded, upgradesPage, type Found } from "./upgrades";
import { select } from "./place";
import { onePressAtATime } from "./settingRow";
import { openSheet } from "./sheet";

/// Changing one of the player's own Skylanders: its upgrades page with the
/// parts made pressable, on the desktop and in Big Picture alike. Nothing is
/// written before Save changes.

const isSensei = (figure: UsedSkylander) => figure.class?.endsWith("sensei") === true;

/// Only Imaginators takes a Sensei.
const highest = (figure: UsedSkylander) =>
  isSensei(figure) ? t("Imaginators goes to level 20.") : t("Spyro's Adventure goes to level 10 and Giants to 15. Later games go to 20.");
const GEM_STAYS = t("Omoio can't change a Sensei's Soul Gem.");
/// What a pad can pick between, since it can't type.
const GOLD = [0, 1000, 5000, 10_000, 25_000, 50_000];

const written = (gold: number) => gold.toLocaleString(locale);

export function changeLabel(figure: UsedSkylander): string {
  return figure.half === "bottom" ? t("Change upgrades") : t("Change level and upgrades");
}

export const changedText = (name: string): string => t("{name} is changed. The copy from before is kept.", { name });
export const asItWasText = (name: string): string => t("{name} is as it was.", { name });

/// What a copy holds, and whether it was taken as the player changed the
/// figure. Empty for a trap or a vehicle, which keep none of it.
export function copyText({ level, gold, upgrades, before_change: before }: FigureCopy): string {
  return [
    level !== null && t("Level {level}", { level }),
    gold !== null && t("{gold} gold", { gold: written(gold) }),
    upgrades !== null && plural(upgrades, "1 upgrade", "{n} upgrades"),
    before && t("Before you changed it"),
  ]
    .filter(Boolean)
    .join(" · ");
}

/// What is around the page: a whole place on the desktop, or a screen of Big
/// Picture's when there is a `kit`.
interface Around {
  kit?: Kit;
  /// The page is another one, or in Big Picture says something else. `land`
  /// is the key of what to go to.
  drawn(land?: string): void;
  /// Leaves the page, and asks nothing.
  close(): void;
  /// The figure is changed, or null when it was so already.
  saved(done: ChangedFigure | null): void;
  /// It is as it was, after a change that broke off.
  putBack(): void;
  openCopies(): void;
}

export interface Editor {
  page(): HTMLElement;
  /// What it opens on.
  first(): string;
  /// Asks before what was chosen is lost, and then does `go`. False when
  /// there is nothing to ask about.
  asks(go: () => void): boolean;
}

/// Why a change was refused, whatever came back.
function reason(err: unknown, name: string): FigureRefused {
  const refused = err as Partial<FigureRefused> | null;
  if (refused && typeof refused === "object" && refused.why && refused.said) return refused as FigureRefused;
  return { why: "as_it_was", said: t("Couldn't change {name}. It is as it was. Try again.", { name }) };
}

function figureEditor(first: Found, asked: FigureChange, around: Around): Editor {
  const { kit } = around;
  const { name, file } = first.figure;
  let found = first;
  let change = asked;
  let from: Draft;
  let draft: Draft;
  let page: HTMLElement;
  let saving = false;
  let gone = false;
  /// Said in place of what is changed, until the next change.
  let note: { text: string; bad?: boolean; action?: HTMLElement } | null = null;

  const line = node("p", "up-changes");
  line.setAttribute("role", "status");
  const button = (look: "small" | "ghost" | "solid", key: string, label: string, run: () => void) => {
    const desktop = look === "small" ? "small-btn" : `btn ${look}`;
    const made = node("button", kit ? `bp-btn nav${look === "solid" ? " primary" : ""}` : desktop, label);
    made.dataset.key = `change:${key}`;
    made.onclick = run;
    return made;
  };
  const cancel = button("ghost", "cancel", t("Cancel"), () => asks(around.close) || around.close());
  const save = button("solid", "save", t("Save changes"), () => void write());
  onePressAtATime(save);
  const foot = node("div", "up-do");
  foot.append(line, cancel, save);

  const max = button("small", "max", t("Max out"), () => {
    draft = maxOut(draft, change);
    changed(draft.path ? null : t("Choose a path to add its upgrades too."));
  });
  const fills = () => {
    if (!change.can_change_soul_gem) return t("Fills in the highest level, the most gold and every upgrade but the Soul Gem, with those on the chosen path. Nothing is saved yet.");
    if (change.most_level === null) return t("Fills in every upgrade, with those on the chosen path. Nothing is saved yet.");
    return t("Fills in the highest level, the most gold and every upgrade, with those on the chosen path. Nothing is saved yet.");
  };
  tells(max, t("Max out"), fills());
  const head = node("div", "up-set");
  /// Shows the level and the gold as they are to be.
  let paintHead = () => {};

  function levelField(most: number): HTMLElement {
    if (kit) {
      const pick = button("small", "level", "", async () => {
        const levels = Array.from({ length: most }, (_, at) => ({ value: String(at + 1), label: String(at + 1) }));
        const picked = await kit.pick(t("Level"), levels, String(draft.level), highest(first.figure));
        if (picked) setTo({ level: Number(picked) });
      });
      pick.dataset.hint = t("Choose");
      tells(pick, t("Level"), highest(first.figure));
      const before = paintHead;
      paintHead = () => {
        before();
        pick.textContent = t("Level {level}", { level: draft.level ?? "" });
      };
      return pick;
    }
    const field = select(t("Level"), Array.from({ length: most }, (_, at): [string, string] => [String(at + 1), String(at + 1)]), String(draft.level), (level) => setTo({ level: Number(level) }));
    field.dataset.key = "change:level";
    tells(field, t("Level"), highest(first.figure));
    const before = paintHead;
    paintHead = () => {
      before();
      field.value = String(draft.level);
    };
    return labelled(t("Level"), field);
  }

  function goldField(most: number): HTMLElement {
    const about = t("{most} is the most a Skylander can carry.", { most: written(most) });
    const before = paintHead;
    if (kit) {
      const pick = button("small", "gold", "", async () => {
        const amounts = [...new Set([from.gold!, ...GOLD.filter((gold) => gold < most), most])];
        const label = (gold: number) => (gold === from.gold ? t("{gold}, as it is now", { gold: written(gold) }) : written(gold));
        const picked = await kit.pick(t("Gold"), amounts.map((gold) => ({ value: String(gold), label: label(gold) })), String(draft.gold), about);
        if (picked) setTo({ gold: Number(picked) });
      });
      pick.dataset.hint = t("Choose");
      tells(pick, t("Gold"), about);
      paintHead = () => {
        before();
        pick.textContent = t("Gold {gold} ## how much a Skylander has", { gold: written(draft.gold!) });
      };
      return pick;
    }
    const field = node("input", "number");
    field.type = "text";
    field.inputMode = "numeric";
    field.autocomplete = "off";
    field.dataset.key = "change:gold";
    field.setAttribute("aria-label", t("Gold"));
    tells(field, t("Gold"), about);
    paintHead = () => {
      before();
      // Not under the player's hands.
      if (document.activeElement !== field) field.value = written(draft.gold!);
    };
    // Kept as it is typed, so Enter and Save changes take what is there.
    field.oninput = () => {
      const digits = field.value.replace(/\D/g, "");
      setTo({ gold: digits ? Math.min(Number(digits), most) : from.gold });
    };
    field.onblur = () => (field.value = written(draft.gold!));
    field.onkeydown = (event) => {
      if (event.key === "Enter") field.value = written(draft.gold!);
    };
    return labelled(t("Gold"), field);
  }

  function labelled(text: string, field: HTMLElement): HTMLElement {
    const label = node("label", "", text);
    label.append(field);
    return label;
  }

  function setTo(to: Partial<Draft>): void {
    draft = { ...draft, ...to };
    changed();
  }

  /// Draws what `draft` is. `says` is something to know about it.
  function changed(says: string | null = null, land?: string): void {
    note = null;
    paint(says);
    around.drawn(land);
  }

  function refuse(text: string): void {
    note = { text };
    paint();
    around.drawn();
  }

  const keepsGem = (one: SkylanderUpgrade) => one.kind === "soul_gem" && !change.can_change_soul_gem;

  function paint(says: string | null = null): void {
    paintHead();
    const bought = (of: Draft, one: SkylanderUpgrade) => {
      const at = one.order - 1;
      if (one.kind === "basic") return of.basic[at] ?? false;
      if (one.kind === "soul_gem") return of.gem;
      if (one.kind === "wow_pow") return one.bought;
      return one.path === of.path ? (of.way[at] ?? false) : of.path !== null && change.now.upgrades!.other_path[at] === true;
    };
    paintUpgrades(page, draft.path, (one) => ({ was: bought(from, one), is: bought(draft, one), fixed: one.kind === "wow_pow" || keepsGem(one) }));
    const parts = changes();
    if (note) line.replaceChildren(note.text, ...(note.action ? [note.action] : []));
    else if (parts.length === 0) line.replaceChildren([t("Press an upgrade to add it or take it away."), ...(change.can_change_soul_gem ? [] : [GEM_STAYS])].join(" "), ...(says ? [` ${says}`] : []));
    else line.replaceChildren(node("b", "", `${capital(parts.join(", "))}.`), ` ${says ?? t("Omoio keeps a copy of {name} as it is now.", { name })}`);
    line.classList.toggle("bad", note?.bad === true);
    save.textContent = saving ? t("Saving…") : t("Save changes");
    save.setAttribute("aria-disabled", String(saving));
  }

  /// "level 8 to 20", "2 upgrades added".
  function changes(): string[] {
    const { added, taken } = upgradesTurned(from, draft);
    return [
      draft.level !== from.level && t("level {from} to {to} ## in a list of changes", { from: from.level ?? 0, to: draft.level ?? 0 }),
      draft.gold !== from.gold && t("gold {from} to {to} ## in a list of changes", { from: written(from.gold ?? 0), to: written(draft.gold ?? 0) }),
      draft.path !== from.path && t("{path} chosen ## one of the two upgrade paths", { path: found.known.paths[draft.path === "left" ? 0 : 1].name }),
      added > 0 && plural(added, "1 upgrade added", "{n} upgrades added"),
      taken > 0 && plural(taken, "1 upgrade taken away", "{n} upgrades taken away"),
    ].filter((part) => part !== false);
  }

  function build(): void {
    from = draftOf(change.now);
    draft = from;
    // Nothing is paid here.
    found = { figure: { ...found.figure, ...change.now }, known: { ...found.known, upgrades: found.known.upgrades.map((one) => ({ ...one, price: null })) } };
    paintHead = () => {};
    head.replaceChildren(max);
    if (change.most_level !== null) head.append(levelField(change.most_level));
    if (change.most_gold !== null) head.append(goldField(change.most_gold));
    layOut();
  }

  /// The page around the same choices, as when its pictures have come.
  function layOut(): void {
    const keepsPath = change.can_change_path ? null : t("It has a Wow Pow or upgrades on both paths, so Omoio can't change its path.");
    page = upgradesPage(found, () => void named(), kit !== undefined, {
      head,
      foot,
      keepsPath,
      press(one, card) {
        if (keepsGem(one)) return refuse(GEM_STAYS);
        const next = press(draft, one);
        if (next === "path") return refuse(t("Choose this path first."));
        if (next === "basic") return refuse(t("The path needs all the basic upgrades."));
        if (next === "pow") return refuse(t("Omoio can't change this one."));
        draft = next;
        changed();
        upgradeLanded(card);
      },
      choose(path: Side) {
        if (keepsPath) return refuse(keepsPath);
        draft = choosePath(draft, path);
        // The button is gone with the press.
        changed(null, `upgrade:path:${path}:1`);
      },
    });
    page.classList.add("changing");
    page.setAttribute("aria-label", t("Change {name}", { name }));
    upgradeLanded(head.querySelector<HTMLElement>("[data-key='change:level']") ?? max);
    paint();
  }

  async function named(): Promise<void> {
    const next = await findUpgrades(found.figure);
    if (!next || !page.isConnected) return;
    found = { ...next, known: { ...next.known, upgrades: next.known.upgrades.map((one) => ({ ...one, price: null })) } };
    layOut();
    around.drawn(opensOn());
  }

  const opensOn = () => (change.most_level === null ? "upgrade:basic::1" : "change:level");

  async function write(): Promise<void> {
    if (saving) return;
    const wanted = wantedOf(from, draft);
    if (!wanted || gone) return around.close();
    saving = true;
    note = null;
    paint();
    try {
      const done = await changeFigure(file, change.sum, wanted);
      saving = false;
      around.saved(done);
    } catch (err) {
      saving = false;
      await failed(reason(err, name));
    }
  }

  async function failed({ why, said }: FigureRefused): Promise<void> {
    note = { text: said, bad: true };
    if (why === "played") {
      const now = await figureChange(file).catch(() => null);
      if (now) {
        change = now;
        build();
        return around.drawn(opensOn());
      }
    }
    if (why === "gone") gone = true;
    if (why === "broken") note.action = button("small", "back", t("Put it back"), () => void backToNewest());
    if (why === "unreadable") {
      gone = true;
      note.action = button("small", "copies", t("Earlier copies"), around.openCopies);
    }
    paint();
    around.drawn(note.action?.dataset.key);
  }

  async function backToNewest(): Promise<void> {
    try {
      const [newest] = await figureCopies(file);
      await restoreFigure(file, newest.path);
      around.putBack();
    } catch (err) {
      note = { text: typeof err === "string" ? err : t("Couldn't put that copy back."), bad: true };
      paint();
      around.drawn();
    }
  }

  function asks(go: () => void): boolean {
    // Done in a moment, and it closes by itself.
    if (saving) return true;
    if (gone || !wantedOf(from, draft)) return false;
    const [title, text] = [t("Leave without saving?"), t("{name} stays as it is.", { name })];
    if (kit) kit.ask({ title, text, confirm: t("Leave ## a page"), run: go, other: { label: t("Keep changing"), run: () => {} } });
    else askToLeave(title, text, go);
    return true;
  }

  build();
  return { page: () => page, first: opensOn, asks };
}

function askToLeave(title: string, text: string, go: () => void): void {
  const { sheet, close } = openSheet(title, () => close());
  const actions = node("div", "sheet-actions");
  const leave = node("button", "btn ghost", t("Leave ## a page"));
  leave.onclick = () => {
    close();
    go();
  };
  const stay = node("button", "btn solid", t("Keep changing"));
  stay.onclick = close;
  actions.append(leave, stay);
  sheet.append(node("div", "sheet-h", title), node("div", "sheet-p", text), actions);
  stay.focus();
}

/// Looks at the figure as it is now and makes the page. Null when it can't be
/// changed after all, which what opened it says.
export async function openEditor(figure: UsedSkylander, around: Around): Promise<Editor | null> {
  const change = await figureChange(figure.file).catch(() => null);
  if (!change || change.blocked) return null;
  const found = await findUpgrades({ ...figure, ...change.now });
  return found && figureEditor(found, change, around);
}

/// Opens it over a whole place on the desktop. `closed` puts the focus back,
/// since what is under it may have been drawn anew.
export async function changeOver(
  over: HTMLElement,
  figure: UsedSkylander,
  { closed, ...then }: { saved(done: ChangedFigure | null): void; putBack(): void; openCopies(): void; closed(): void }
): Promise<boolean> {
  const editor = await openEditor(figure, {
    drawn: (land) => {
      if (editor && !cover.sheet.contains(editor.page())) cover.show(editor.page());
      if (land) editor?.page().querySelector<HTMLElement>(`[data-key="${land}"]`)?.focus();
    },
    close: leave,
    saved: (done) => (leave(), then.saved(done)),
    putBack: () => (leave(), then.putBack()),
    openCopies: () => (leave(), then.openCopies()),
  });
  if (!editor || isCovered(over)) return editor !== null;
  const cover = coverPlace(over, t("Close"), () => editor.asks(leave) || leave());
  function leave(): void {
    cover.close();
    closed();
  }
  cover.show(editor.page());
  editor.page().querySelector<HTMLElement>(`[data-key="${editor.first()}"]`)!.focus({ preventScroll: true });
  return true;
}
