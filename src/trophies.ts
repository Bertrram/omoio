import { convertFileSrc } from "@tauri-apps/api/core";
import type { Trophies, Trophy } from "./api";

/// A set the game holds in an encrypted disc image, before RPCS3 has
/// unpacked it.
const WAITING = "This disc image is encrypted, so its trophies show once the game has run.";
const MISSING = "Omoio can't find this game's files, so it can't list its trophies. Any you've unlocked are kept.";

/// "3 of 46 unlocked.", or why there is no list.
export function trophyNote(trophies: Trophies): string {
  if (trophies.sets.length > 0) return `${trophyProgress(trophies).text} unlocked.`;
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
  return { text: `${done} of ${all.length}`, percent: all.length ? (done / all.length) * 100 : 0 };
}

/// The trophies as they are listed: the unlocked ones, newest first, then
/// the rest in the game's order. A disc of several games has them by game.
export function trophyGroups(trophies: Trophies): { heading: string; set: string; trophies: Trophy[] }[] {
  return trophies.sets
    .flatMap((set) => {
      const name = trophies.sets.length > 1 ? `${set.title}, ` : "";
      const unlocked = set.trophies.filter((trophy) => trophy.unlocked);
      unlocked.sort((a, b) => (b.unlocked_at ?? 0) - (a.unlocked_at ?? 0));
      return [
        { heading: `${name}Unlocked`, set: set.id, trophies: unlocked },
        { heading: `${name}Locked`, set: set.id, trophies: set.trophies.filter((trophy) => !trophy.unlocked) },
      ];
    })
    .filter((group) => group.trophies.length > 0);
}

/// "Gold", and for an unlocked one the day it was unlocked.
export function trophyFacts(trophy: Trophy): string {
  const day =
    trophy.unlocked_at &&
    new Date(trophy.unlocked_at * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" });
  const grade = trophy.grade && trophy.grade[0].toUpperCase() + trophy.grade.slice(1);
  return [grade, day].filter(Boolean).join(" · ");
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
export const HIDDEN_TROPHY = { name: "Hidden trophy", detail: "Press to show what it is." };
