import { convertFileSrc } from "@tauri-apps/api/core";
import type { Game, Trophies, Trophy } from "../api";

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
    new Date(trophy.unlocked_at * 1000).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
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

function trophyRow(titleId: string, set: string, trophy: Trophy): HTMLElement {
  const secret = trophy.hidden && !trophy.unlocked;
  const row = document.createElement(secret ? "button" : "div");
  const draw = (shown: boolean) => {
    row.className = trophy.unlocked ? "trophy" : "trophy locked";
    const words = document.createElement("span");
    words.className = "trophy-words";
    const { name, detail } = shown ? trophy : HIDDEN_TROPHY;
    for (const [className, text] of [
      ["setting-k", name],
      ["setting-hint", detail],
    ]) {
      const line = document.createElement("span");
      line.className = className;
      line.textContent = text;
      words.append(line);
    }
    const facts = document.createElement("span");
    facts.className = "trophy-facts";
    facts.textContent = trophyFacts(trophy);
    const picture = shown ? trophyPicture(titleId, set, trophy) : document.createElement("span");
    picture.classList.add("trophy-art");
    row.replaceChildren(picture, words, facts);
  };
  draw(!secret);
  if (secret) {
    let shown = false;
    row.onclick = () => draw((shown = !shown));
  }
  return row;
}

export function openTrophies(game: Game, trophies: Trophies): void {
  const scrim = document.createElement("div");
  scrim.className = "scrim";
  const sheet = document.createElement("div");
  sheet.className = "sheet wide";
  scrim.append(sheet);
  document.body.append(scrim);
  requestAnimationFrame(() => scrim.classList.add("on"));
  const close = () => {
    scrim.classList.remove("on");
    setTimeout(() => scrim.remove(), 200);
  };
  scrim.onclick = (e) => {
    if (e.target === scrim) close();
  };

  const { percent } = trophyProgress(trophies);
  sheet.innerHTML = `
    <div class="sheet-h">Trophies</div>
    <div class="sheet-p"></div>
    <div class="progress trophy-progress"><div class="progress-fill" style="width:${percent}%"></div></div>
    <div class="settings-scroll"></div>
    <div class="sheet-foot"><div class="sheet-actions"><button class="btn solid">Done</button></div></div>
  `;
  sheet.querySelector<HTMLElement>(".sheet-p")!.textContent = `${game.title}. ${trophyNote(trophies)}`;
  sheet.querySelector(".trophy-progress")!.classList.toggle("gone", trophies.sets.length === 0);
  sheet.querySelector<HTMLButtonElement>(".btn")!.onclick = close;
  const list = sheet.querySelector<HTMLElement>(".settings-scroll")!;
  for (const group of trophyGroups(trophies)) {
    const heading = document.createElement("div");
    heading.className = "sec-h trophy-h";
    heading.textContent = group.heading;
    list.append(heading, ...group.trophies.map((trophy) => trophyRow(game.title_id, group.set, trophy)));
  }
}
