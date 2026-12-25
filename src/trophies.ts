import { convertFileSrc } from "@tauri-apps/api/core";
import type { Trophies, Trophy } from "./api";
import { icon } from "./components/icons";
import { whenLabel } from "./playTime";
import { t } from "./language";

/// A set the game holds in an encrypted disc image, before RPCS3 has
/// unpacked it.
const WAITING = t("This disc image is encrypted, so its trophies show once the game has run.");
const MISSING = t("Omoio can't find this game's files, so it can't list its trophies. Any you've earned are kept.");

export const TROPHIES_UNREAD = t("Couldn't read this game's trophies. Start the game once and look again.");

/// "3 of 46 earned.", or why there is no list.
export function trophyNote(trophies: Trophies): string {
  if (trophies.sets.length > 0) return t("{count} earned.", { count: trophyProgress(trophies).text });
  return trophies.missing ? MISSING : WAITING;
}

/// Whether the game's page has anything to say of trophies.
export function hasTrophies(trophies: Trophies): boolean {
  return trophies.sets.length > 0 || trophies.waiting || trophies.missing;
}

/// "3 of 46", and how far that is out of 100.
export function trophyProgress(trophies: Trophies): { text: string; percent: number } {
  const all = trophies.sets.flatMap((set) => set.trophies);
  const done = all.filter((trophy) => trophy.unlocked).length;
  return { text: t("{done} of {n}", { done, n: all.length }), percent: all.length ? (done / all.length) * 100 : 0 };
}

/// The trophies as they are listed: the earned ones, newest first, then
/// the rest in the game's order. A disc of several games has them by game.
export function trophyGroups(trophies: Trophies): { heading: string; set: string; trophies: Trophy[] }[] {
  return trophies.sets
    .flatMap((set) => {
      const name = trophies.sets.length > 1 ? `${set.title}, ` : "";
      const unlocked = set.trophies.filter((trophy) => trophy.unlocked);
      unlocked.sort((a, b) => (b.unlocked_at ?? 0) - (a.unlocked_at ?? 0));
      return [
        { heading: name + t("Earned ## the trophies in a list"), set: set.id, trophies: unlocked },
        { heading: name + t("Not earned ## the trophies in a list"), set: set.id, trophies: set.trophies.filter((trophy) => !trophy.unlocked) },
      ];
    })
    .filter((group) => group.trophies.length > 0);
}

const GRADES = { platinum: t("Platinum"), gold: t("Gold"), silver: t("Silver"), bronze: t("Bronze") };

/// Its grade as a cup and the word, never by colour alone.
export function trophyGrade(grade: NonNullable<Trophy["grade"]>): HTMLElement {
  const made = document.createElement("span");
  made.className = `tro-grade ${grade}`;
  made.innerHTML = `${icon("trophy")}<span>${GRADES[grade]}</span>`;
  return made;
}

/// How far a game is, out of 100.
export function trophyBar(share: number): HTMLElement {
  const track = document.createElement("span");
  track.className = "tro-bar";
  const fill = document.createElement("span");
  fill.style.width = `${share}%`;
  track.append(fill);
  return track;
}

/// How many of each grade, out of how many there are.
export function trophyGrades(all: Trophy[]): HTMLElement {
  const line = document.createElement("div");
  line.className = "tro-grades";
  for (const grade of ["platinum", "gold", "silver", "bronze"] as const) {
    const each = all.filter((trophy) => trophy.grade === grade);
    if (each.length === 0) continue;
    const one = trophyGrade(grade);
    const done = document.createElement("b");
    done.textContent = `${each.filter((trophy) => trophy.unlocked).length}/${each.length}`;
    one.append(done);
    line.append(one);
  }
  return line;
}

/// The day it was earned, or that it hasn't been.
export function trophyWhen(trophy: Trophy): string {
  if (!trophy.unlocked) return t("Not earned");
  if (!trophy.unlocked_at) return t("Earned");
  return whenLabel(trophy.unlocked_at);
}

/// The trophy's own picture, fetched as it comes into view.
export function trophyPicture(titleId: string, set: string, trophy: Trophy): HTMLImageElement {
  const picture = document.createElement("img");
  picture.src = convertFileSrc(`${titleId}.${set}.${trophy.id}`, "trophy");
  picture.alt = "";
  picture.loading = "lazy";
  return picture;
}

/// What a hidden trophy says until it is unlocked or pressed.
export const HIDDEN_TROPHY = { name: t("Hidden trophy"), detail: t("Press to show what it is.") };
