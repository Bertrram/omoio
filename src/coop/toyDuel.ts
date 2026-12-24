import "../styles/duel.css";
import type { FigureElement } from "../api";
import { image, node, svg } from "../menu/dom";
import { ELEMENT_MARKS, ELEMENT_NAMES, ELEMENTS } from "../menu/elements";
import type { Duel, DuelCard, DuelPress } from "./types";
import type { Strip } from "./words";

/// A duel between two friends in a Skylanders game's own versus mode or race, as the
/// host's menu and the friend's window both show it: what there is to choose
/// now, with everything a player can press in one row of choices. What the
/// duel is comes from Rust (src-tauri/src/core/duel_table.rs).

/// What can be banned, in Rust's order from 1. Light and dark came later than
/// the games with fights.
const BANNED = ELEMENTS.slice(0, 8);

export const DUEL_LINE = "Best of three, with Skylanders Omoio lends you both.";

export const FORMATS: { format: Duel["format"]; line: string }[] = [
  { format: "two-random", line: "Two random Skylanders each" },
  { format: "one-of-three", line: "Pick one of three before each match" },
];

/// Where the game keeps its fights or races, and what makes one fair. From
/// the games' manuals and Giants' own menu. Imaginators' manuals (PS4, Xbox
/// 360) have racing on the main menu too, and Activision's "Skylanders
/// Imaginators Racing FAQ" has the split screen on every console.
const PLACE: Record<Duel["game"], string> = {
  spyro: "In the game, choose Battle Mode, then Arena Rumble. Turn Restore Health on and Fair Fight off.",
  giants: "In the game, choose Battle Mode, then Arena Rumble. Turn Restore Health on and Fair Fight off.",
  swapforce: "In the game, choose Arena Modes, then Battle Arena. Leave Fair Fight off.",
  superchargers: "In the game, choose Racing, then Split Screen and Single Race.",
  imaginators: "In the game, choose Racing from the main menu, then a single race on a split screen.",
};

/// The two latest games have races between players and no fights.
const races = (duel: Duel) => duel.game === "superchargers" || duel.game === "imaginators";

const WHERE = { land: "on land", sea: "on the sea", sky: "in the sky" };

/// What this player has to do now, or null while it is the other's turn.
/// `other` is the other player's name.
export function asked(duel: Duel, other: string): string | null {
  const { me } = duel;
  const theirs = duel.answers[1 - me];
  if (duel.stage === "banning" && !duel.banned[me]) return me === 1 ? `${other} wants a duel.` : "Ban an element for the duel.";
  if (duel.stage === "picking" && !duel.picked[me]) return races(duel) ? "Choose who drives next." : "Choose who fights next.";
  if (duel.stage === "placing" && me === 0 && !duel.placing) return "Put the Skylanders on when the game asks for them.";
  if (duel.stage === "fighting" && theirs !== null && duel.answers[me] === null) return `${other} ${theirs === "won" ? "says they won" : "says it was a draw"}. Is that right?`;
  return null;
}

/// What to say of the duel over the game, with `open` for how the player gets
/// to it. What the player has to do stays until it is done, and the rest is
/// said once, as `was` turns into `now`.
export function duelSays(was: Duel | null, now: Duel | null, other: string, open: string): Strip | null {
  if (!now) return null;
  const ask = asked(now, other);
  if (ask) return { text: `${ask} ${open}`, stays: true };
  if (was === now || !was) return null;
  if (now.stage === "over" && was.stage !== "over") return { text: `${endWords(now, other)}.`, stays: false };
  if (now.stage === "fighting") {
    if (was.stage !== "fighting") return { text: races(now) ? "Race. Whoever finishes behind the other says so in the menu." : "Fight. Whoever loses says so in the menu.", stays: false };
    if (now.asked > was.asked) return { text: `You don't agree on who won. Answer again. ${open}`, stays: false };
  }
  if (now.played.length > was.played.length) {
    return { text: `${now.played[now.played.length - 1].winner === now.me ? "You" : other} won match ${now.played.length}.`, stays: false };
  }
  if (now.startedOver && !was.startedOver) return { text: `Match ${now.round} starts over.`, stays: false };
  return null;
}

function score(duel: Duel): string {
  const won = (who: number) => duel.played.filter((match) => match.winner === who).length;
  return `${won(duel.me)}-${won(1 - duel.me)}`;
}

function endWords(duel: Duel, other: string): string {
  switch (duel.end) {
    case "won":
      return duel.who === duel.me ? `You won ${score(duel)}` : `${other} won. It was ${score(duel)}`;
    case "left":
      return duel.who === duel.me ? "You left the duel" : duel.hands === null ? `${other} said not now` : `${other} left. The score was ${score(duel)}`;
    case "broken":
      return "The roll didn't add up, so this duel doesn't count";
    case "lost":
      return "No answer came in time, so the duel is over";
    default:
      return `Nobody won. The score was ${score(duel)}`;
  }
}

export interface DuelPage {
  box: HTMLElement;
  /// A press of a place on the pad, or of the key for it.
  press(place: string): void;
  told(now: Duel): void;
}

interface Choice {
  words: string;
  run: () => Promise<unknown> | void;
  element?: FigureElement;
  card?: DuelCard;
  /// What the player should find first.
  first?: true;
}

export interface Does {
  press(what: DuelPress): Promise<void>;
  /// Has the figures put on. The host's only.
  putOn?(): Promise<void>;
  /// Each one's picture, a swapper's bottom under its top. Empty for one
  /// without.
  pictures(cards: DuelCard[]): Promise<string[][]>;
  /// Goes to the game.
  play(): void;
  /// Goes back to where this was opened from.
  close(): void;
}

export function duelPage(first: Duel, other: string, does: Does): DuelPage {
  let now = first;
  let at = 0;
  let right = false;
  let said = "";
  let sure = false;
  let busy = false;
  let choices: Choice[] = [];
  let choosing = "";
  const pictures = new Map<number, string[]>();
  const box = node("div", "duel");

  const press = (what: DuelPress) => () => does.press(what);
  const leave = (words: string): Choice => ({
    words: sure ? `Sure? ${words}` : words,
    run() {
      if (sure) return does.press("leave").then(does.close);
      sure = true;
      draw();
    },
  });

  function question(): { line: string; more?: string; choices: Choice[] } {
    const { me } = now;
    const waits = `${other} is choosing.`;
    const end = leave("End the duel");
    switch (now.stage) {
      case "banning": {
        const offer = me === 1 ? `${other} wants a duel. ${FORMATS.find(({ format }) => format === now.format)?.line}, best of three. ` : "";
        if (now.banned[me]) return { line: waits, choices: [end] };
        return {
          line: `${offer}Ban an element, and nobody gets a Skylander from it.`,
          more: `Omoio lends you both the Skylanders, fully upgraded${races(now) ? ", and one vehicle you share" : ""}. They are gone after the duel, and your own aren't used.` + (me === 0 ? " The game may still count them in your collection." : ""),
          choices: [
            { words: "No ban", run: press({ ban: 0 }), first: true },
            ...BANNED.map(([element, words], index) => ({ words, element, run: press({ ban: index + 1 }) })),
            me === 1 ? { words: "Not now", run: () => does.press("leave").then(does.close) } : end,
          ],
        };
      }
      case "picking": {
        if (now.picked[me]) return { line: waits, choices: [end] };
        const cards = now.hands?.[me] ?? [];
        return {
          line: now.format === "two-random" && now.round === 1 ? (races(now) ? "Who drives first?" : "Who fights first?") : `Match ${now.round}. Pick one.`,
          choices: [
            ...cards.map((card, index) => ({ words: card.name, card, run: press({ pick: { card: index, path: right ? "right" : "left" } }) })),
            // The upgrades are for fights on foot.
            ...(races(now)
              ? []
              : [
                  {
                    words: `Upgrades: ${right ? "right" : "left"} path`,
                    run() {
                      right = !right;
                      draw();
                    },
                  },
                ]),
            end,
          ],
        };
      }
      case "placing": {
        const race = races(now);
        const champion = race || now.game === "spyro" ? "your Skylanders" : "a champion";
        if (now.placing) return { line: "Putting the Skylanders on.", choices: [] };
        if (me === 1) return { line: `${other} puts the Skylanders on when the game asks for them.`, choices: [end] };
        return {
          line: PLACE[now.game],
          more: `When the game asks for ${champion}, open this menu again and put them on. ${race ? "Yours and the vehicle go" : "Yours goes"} first, then ${other}'s. Anything else comes off the portal. If the game asks for a Skylander from before, go to its main menu and start the ${race ? "race" : "fight"} again.${now.played.length > 0 ? ` Whoever lost the last match chooses the ${race ? "track" : "arena"}.` : ""}`,
          choices: [
            { words: "Put them on", run: () => does.putOn?.(), first: true },
            { words: "Back to the game", run: does.play },
            end,
          ],
        };
      }
      case "fighting": {
        const theirs = now.answers[1 - me];
        if (now.answers[me] !== null) return { line: `You have answered. ${other} hasn't yet.`, choices: [end] };
        const asks = theirs === "won" ? `${other} says they won. Is that right?` : theirs === "draw" ? `${other} says it was a draw. Is that right?` : "";
        // After a second time the match starts over, and there is nothing to
        // answer again. A race may have computer drivers in it, ahead of both.
        const lost = races(now) ? "Whoever finished behind the other lost, and says so." : "Whoever lost says so.";
        const line = asks || (now.asked === 1 ? "You don't agree. Talk it over, then answer again." : `Who won? ${lost}`);
        const back: Choice = { words: "Back to the game", run: does.play };
        const again: Choice[] = me === 0 ? [{ words: now.placing ? "Putting them on" : "Put them on again", run: () => does.putOn?.() }] : [];
        return {
          line,
          more: "The lent Skylanders come off after 15 minutes without an answer.",
          choices: [...(asks ? [] : [back]), { words: "I lost", run: press({ answer: "lost" }) }, { words: "I won", run: press({ answer: "won" }) }, { words: "It was a draw", run: press({ answer: "draw" }) }, ...(asks ? [back] : []), ...again, end],
        };
      }
      case "over": {
        const close: Choice = { words: "Close", run: () => does.press("leave").then(does.close) };
        const may = (now.end === "won" || now.end === "no-winner") && !now.left[1 - me];
        const asked = now.rematch[1 - me] ? `${other} wants a rematch.` : now.left[1 - me] && now.end !== "left" ? `${other} has left the duel.` : "";
        return {
          line: `${endWords(now, other)}.`,
          more: now.rematch[me] ? `Waiting for ${other}.` : asked,
          choices: may && !now.rematch[me] ? [{ words: "Rematch", run: press("rematch") }, close] : [close],
        };
      }
    }
  }

  function face(card: DuelCard, className: string): HTMLElement {
    const spot = node("span", `${className} tint-${card.element ?? "none"}`);
    const layers = pictures.get(card.id) ?? [];
    if (layers.length > 0) spot.append(...layers.map(image));
    else spot.innerHTML = svg(ELEMENT_MARKS[card.element ?? "figure"] ?? ELEMENT_MARKS.figure);
    return spot;
  }

  /// Who has whom, once there is something to see, and how each match went.
  function hands(): HTMLElement | null {
    if (!now.hands) return null;
    const table = node("div", "duel-hands");
    for (const who of [now.me, 1 - now.me]) {
      const side = node("div", "duel-side");
      const wins = now.played.filter((match) => match.winner === who).length;
      side.append(node("b", "duel-name", who === now.me ? "You" : other), node("span", "duel-wins", `${wins} won`));
      const row = node("div", "duel-row");
      for (const card of now.hands[who]) {
        const each = node("div", `duel-card${now.fighters[who]?.id === card.id ? " fights" : ""}`);
        each.append(face(card, "duel-face"), node("span", "duel-card-name", card.name));
        row.append(each);
      }
      side.append(row);
      table.append(side);
    }
    return table;
  }

  function draw() {
    const { line, more, choices: all } = question();
    // Another question than before, so what was chosen or nearly pressed isn't
    // carried into it.
    const asks = JSON.stringify([now.stage, now.round, now.asked, now.answers, now.banned, now.picked, now.rematch, now.placing]);
    if (asks !== choosing) {
      choosing = asks;
      if (sure) {
        sure = false;
        return draw();
      }
      at = Math.max(0, all.findIndex((choice) => choice.first));
    }
    choices = all;
    at = Math.min(at, Math.max(0, all.length - 1));
    const words = node("p", "duel-line", line);
    words.setAttribute("role", "status");
    const parts: HTMLElement[] = [words];
    if (more) parts.push(node("p", "duel-more", more));
    const bans = (now.bans ?? []).flatMap((ban) => (ban ? [ELEMENT_NAMES.get(ban)] : []));
    if (bans.length > 0 && now.stage !== "over") parts.push(node("p", "duel-more", `Banned: ${[...new Set(bans)].join(" and ")}.`));
    if (now.vehicle && now.stage !== "over") parts.push(node("p", "duel-more", `You both drive ${now.vehicle.name}, ${WHERE[now.vehicle.terrain]}.`));
    const problem = said || now.said;
    if (problem) {
      const alert = node("p", "duel-said", problem);
      alert.setAttribute("role", "alert");
      parts.push(alert);
    }
    const table = hands();
    if (table) parts.push(table);
    const row = node("div", "duel-choices");
    choices.forEach((choice, index) => {
      const button = node("button", `duel-choice${choice.card ? " with-card" : ""}${index === at ? " sel" : ""}`);
      if (choice.card) button.append(face(choice.card, "duel-face"));
      if (choice.element) {
        const mark = node("span", `duel-mark tint-${choice.element}`);
        mark.innerHTML = svg(ELEMENT_MARKS[choice.element]);
        button.append(mark);
      }
      button.append(choice.words);
      button.onclick = (event) => {
        if (event.detail > 1) return;
        at = index;
        run();
      };
      row.append(button);
    });
    parts.push(row, node("p", "duel-time", timeWords()));
    box.replaceChildren(...parts);
    row.querySelector<HTMLElement>(".sel")?.focus({ preventScroll: true });
  }

  const timeWords = () => (now.secondsLeft === null ? "" : `${now.secondsLeft} s left to choose`);

  function run() {
    const choice = choices[at];
    if (!choice || busy) return;
    said = "";
    const going = choice.run();
    if (!going) return;
    busy = true;
    going
      .catch((why) => (said = typeof why === "string" ? why : "That didn't work. Try again."))
      .finally(() => {
        busy = false;
        draw();
      });
  }

  function select(to: number) {
    if (sure) {
      sure = false;
      at = Math.max(0, Math.min(choices.length - 1, to));
      return draw();
    }
    at = Math.max(0, Math.min(choices.length - 1, to));
    const rows = [...box.querySelectorAll<HTMLElement>(".duel-choice")];
    rows.forEach((row, index) => row.classList.toggle("sel", index === at));
    rows[at]?.focus({ preventScroll: true });
    rows[at]?.scrollIntoView({ block: "nearest" });
  }

  /// The choice nearest above or below, since they wrap over lines.
  function beside(down: boolean) {
    const rows = [...box.querySelectorAll<HTMLElement>(".duel-choice")];
    const from = rows[at];
    if (!from) return;
    const middle = (one: HTMLElement) => one.offsetLeft + one.offsetWidth / 2;
    const beyond = rows.filter((one) => (down ? one.offsetTop >= from.offsetTop + from.offsetHeight : one.offsetTop + one.offsetHeight <= from.offsetTop));
    if (beyond.length === 0) return;
    const line = down ? Math.min(...beyond.map((one) => one.offsetTop)) : Math.max(...beyond.map((one) => one.offsetTop));
    const near = beyond.filter((one) => one.offsetTop === line).sort((a, b) => Math.abs(middle(a) - middle(from)) - Math.abs(middle(b) - middle(from)));
    select(rows.indexOf(near[0]));
  }

  /// Gets the pictures there aren't yet, and draws again with them.
  function look() {
    const cards = (now.hands ?? []).flat().filter((card) => !pictures.has(card.id));
    if (cards.length === 0) return;
    for (const card of cards) pictures.set(card.id, []);
    does.pictures(cards).then(
      (found) => {
        cards.forEach((card, index) => pictures.set(card.id, found[index] ?? []));
        draw();
      },
      () => {},
    );
  }

  look();
  draw();
  return {
    box,
    press(place) {
      if (place === "South") run();
      else if (place === "Left") select(at - 1);
      else if (place === "Right") select(at + 1);
      else if (place === "Up" || place === "Down") beside(place === "Down");
    },
    told(next) {
      const same = JSON.stringify({ ...now, secondsLeft: 0 }) === JSON.stringify({ ...next, secondsLeft: 0 });
      now = next;
      // Only the clock: drawing it all again each second would take the
      // press that is under way.
      const time = box.querySelector(".duel-time");
      if (same && time) {
        time.textContent = timeWords();
        return;
      }
      look();
      draw();
    },
  };
}
