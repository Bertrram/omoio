import "../styles/duel.css";
import type { FigureElement } from "../api";
import { image, node, svg } from "../menu/dom";
import { ELEMENT_MARKS, ELEMENT_NAMES, ELEMENTS } from "../menu/elements";
import type { Duel, DuelCard, DuelPress } from "./types";
import type { Strip } from "./words";
import { list, plural, said, t } from "../language";

/// A duel between two friends in a Skylanders game's own versus mode or race, as the
/// host's menu and the friend's window both show it: what there is to choose
/// now, with everything a player can press in one row of choices. What the
/// duel is comes from Rust (src-tauri/src/core/duel_table.rs).

/// What can be banned, in Rust's order from 1. Light and dark came later than
/// the games with fights.
const BANNED = ELEMENTS.slice(0, 8);

export const DUEL_LINE = t("Best of three, with Skylanders Omoio lends you both.");

export const FORMATS: { format: Duel["format"]; line: string; offered: (name: string) => string }[] = [
  {
    format: "two-random",
    line: t("Two random Skylanders each"),
    offered: (name) => t("{name} wants a duel. Two random Skylanders each, best of three.", { name }),
  },
  {
    format: "one-of-three",
    line: t("Pick one of three before each match"),
    offered: (name) => t("{name} wants a duel. Pick one of three before each match, best of three.", { name }),
  },
];

/// Where the game keeps its fights or races, and what makes one fair. From
/// the games' manuals and their own menus. Imaginators' manuals (PS4, Xbox
/// 360) have racing on the main menu too, and Activision's "Skylanders
/// Imaginators Racing FAQ" has the split screen on every console.
const PLACE: Record<Duel["game"], string> = {
  spyro: t("In the game, choose Battle Mode, then Arena Rumble. Turn Restore Health on and Fair Fight off."),
  giants: t("In the game, choose Battle Mode, then Arena Rumble. Turn Restore Health on and Fair Fight off."),
  swapforce: t("In the game, choose Arena Modes, then Battle Arena. Leave Fair Fight off."),
  superchargers: t("In the game, choose Racing, then Split Screen and Single Race."),
  imaginators: t("In the game, choose Racing from the main menu, then Single Race and a track. Player 2 joins at Team Selection, and you both drive the game's own vehicle."),
};

/// The two latest games have races between players and no fights.
const races = (duel: Duel) => duel.game === "superchargers" || duel.game === "imaginators";

/// Imaginators has a vehicle for each of its own (core/duel_draw.rs).
const lendsVehicle = (duel: Duel) => duel.game === "superchargers";

const DRIVE = {
  land: (vehicle: string) => t("You both drive {vehicle}, on land.", { vehicle }),
  sea: (vehicle: string) => t("You both drive {vehicle}, on the sea.", { vehicle }),
  sky: (vehicle: string) => t("You both drive {vehicle}, in the sky.", { vehicle }),
};

/// What this player has to do now, or null while it is the other's turn.
/// `other` is the other player's name.
export function asked(duel: Duel, other: string): string | null {
  const { me } = duel;
  const theirs = duel.answers[1 - me];
  if (duel.stage === "banning" && !duel.banned[me]) return me === 1 ? t("{other} wants a duel.", { other }) : t("Ban an element for the duel.");
  if (duel.stage === "picking" && !duel.picked[me]) return races(duel) ? t("Choose who drives next.") : t("Choose who fights next.");
  if (duel.stage === "placing" && me === 0 && !duel.placing) return t("Put the Skylanders on when the game asks for them.");
  if (duel.stage === "fighting" && theirs !== null && duel.answers[me] === null) return theirs === "won" ? t("{other} says they won. Is that right?", { other }) : t("{other} says it was a draw. Is that right?", { other });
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
  if (now.stage === "over" && was.stage !== "over") return { text: endWords(now, other), stays: false };
  if (now.stage === "fighting") {
    if (was.stage !== "fighting") return { text: races(now) ? t("Race. Whoever finishes behind the other says so in the menu.") : t("Fight. Whoever loses says so in the menu."), stays: false };
    if (now.asked > was.asked) return { text: `${t("You don't agree on who won. Answer again.")} ${open}`, stays: false };
  }
  if (now.played.length > was.played.length) {
    const n = now.played.length;
    return { text: now.played[n - 1].winner === now.me ? t("You won match {n}.", { n }) : t("{other} won match {n}.", { other, n }), stays: false };
  }
  if (now.startedOver && !was.startedOver) return { text: t("Match {n} starts over.", { n: now.round }), stays: false };
  return null;
}

function score(duel: Duel): string {
  const won = (who: number) => duel.played.filter((match) => match.winner === who).length;
  return `${won(duel.me)}-${won(1 - duel.me)}`;
}

function endWords(duel: Duel, other: string): string {
  switch (duel.end) {
    case "won":
      return duel.who === duel.me ? t("You won {score}.", { score: score(duel) }) : t("{other} won. It was {score}.", { other, score: score(duel) });
    case "left":
      return duel.who === duel.me ? t("You left the duel.") : duel.hands === null ? t("{other} said not now.", { other }) : t("{other} left. The score was {score}.", { other, score: score(duel) });
    case "broken":
      return t("The roll didn't add up, so this duel doesn't count.");
    case "lost":
      return t("No answer came in time, so the duel is over.");
    default:
      return t("Nobody won. The score was {score}.", { score: score(duel) });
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
  let problem = "";
  let sure = false;
  let busy = false;
  let choices: Choice[] = [];
  let choosing = "";
  const pictures = new Map<number, string[]>();
  const box = node("div", "duel");

  const press = (what: DuelPress) => () => does.press(what);
  const leave = (words = t("End the duel")): Choice => ({
    words: sure ? t("Sure? End the duel") : words,
    run() {
      if (sure) return does.press("leave").then(does.close);
      sure = true;
      draw();
    },
  });

  function question(): { line: string; more?: string; choices: Choice[] } {
    const { me } = now;
    const waits = t("{other} is choosing.", { other });
    const end = leave();
    switch (now.stage) {
      case "banning": {
        const offer = me === 1 ? `${FORMATS.find(({ format }) => format === now.format)?.offered(other) ?? ""} ` : "";
        if (now.banned[me]) return { line: waits, choices: [end] };
        return {
          line: offer + t("Ban an element, and nobody gets a Skylander from it."),
          more: [
            lendsVehicle(now)
              ? t("Omoio lends you both the Skylanders, fully upgraded, and one vehicle you share. They are gone after the duel, and your own aren't used.")
              : t("Omoio lends you both the Skylanders, fully upgraded. They are gone after the duel, and your own aren't used."),
            me === 0 ? t("The game may still count them in your collection.") : "",
          ].join(" ").trim(),
          choices: [
            { words: t("No ban"), run: press({ ban: 0 }), first: true },
            ...BANNED.map(([element, words], index) => ({ words, element, run: press({ ban: index + 1 }) })),
            me === 1 ? { words: t("Not now"), run: () => does.press("leave").then(does.close) } : end,
          ],
        };
      }
      case "picking": {
        if (now.picked[me]) return { line: waits, choices: [end] };
        const cards = now.hands?.[me] ?? [];
        return {
          line: now.format === "two-random" && now.round === 1 ? (races(now) ? t("Who drives first?") : t("Who fights first?")) : t("Match {n}. Pick one.", { n: now.round }),
          choices: [
            ...cards.map((card, index) => ({ words: card.name, card, run: press({ pick: { card: index, path: right ? "right" : "left" } }) })),
            // The upgrades are for fights on foot.
            ...(races(now)
              ? []
              : [
                  {
                    words: right ? t("Upgrades: right path") : t("Upgrades: left path"),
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
        if (now.placing) return { line: t("Putting the Skylanders on."), choices: [] };
        if (me === 1) return { line: t("{other} puts the Skylanders on when the game asks for them.", { other }), choices: [end] };
        return {
          line: PLACE[now.game],
          more: [
            lendsVehicle(now)
              ? t("When the game asks for your Skylanders, open this menu again and put them on. Yours and the vehicle go first, then {name}'s. Anything else comes off the portal.", { name: other })
              : now.game === "spyro" || race
                ? t("When the game asks for your Skylanders, open this menu again and put them on. Yours goes first, then {name}'s. Anything else comes off the portal.", { name: other })
                : t("When the game asks for a champion, open this menu again and put them on. Yours goes first, then {name}'s. Anything else comes off the portal.", { name: other }),
            now.game === "imaginators" && now.played.length > 0
              ? t("Choose Another Track leads to Team Selection. Race Again keeps the Skylanders from before.")
              : race
              ? t("If the game asks for a Skylander from before, go to its main menu and start the race again.")
              : t("If the game asks for a Skylander from before, go to its main menu and start the fight again."),
            now.played.length === 0 ? "" : race ? t("Whoever lost the last match chooses the track.") : t("Whoever lost the last match chooses the arena."),
          ].join(" ").trim(),
          choices: [
            { words: t("Put them on"), run: () => does.putOn?.(), first: true },
            { words: t("Back to the game"), run: does.play },
            end,
          ],
        };
      }
      case "fighting": {
        const theirs = now.answers[1 - me];
        if (now.answers[me] !== null) return { line: t("You have answered. {other} hasn't yet.", { other }), choices: [end] };
        const asks = theirs === "won" ? t("{other} says they won. Is that right?", { other }) : theirs === "draw" ? t("{other} says it was a draw. Is that right?", { other }) : "";
        // After a second time the match starts over, and there is nothing to
        // answer again. A race may have computer drivers in it, ahead of both.
        const who = races(now) ? t("Who won? Whoever finished behind the other lost, and says so.") : t("Who won? Whoever lost says so.");
        const line = asks || (now.asked === 1 ? t("You don't agree. Talk it over, then answer again.") : who);
        const back: Choice = { words: t("Back to the game"), run: does.play };
        const again: Choice[] = me === 0 ? [{ words: now.placing ? t("Putting them on") : t("Put them on again"), run: () => does.putOn?.() }] : [];
        return {
          line,
          more: t("The lent Skylanders come off after 15 minutes without an answer."),
          choices: [...(asks ? [] : [back]), { words: t("I lost"), run: press({ answer: "lost" }) }, { words: t("I won"), run: press({ answer: "won" }) }, { words: t("It was a draw"), run: press({ answer: "draw" }) }, ...(asks ? [back] : []), ...again, end],
        };
      }
      case "over": {
        const close: Choice = { words: t("Close"), run: () => does.press("leave").then(does.close) };
        const may = (now.end === "won" || now.end === "no-winner") && !now.left[1 - me];
        const asked = now.rematch[1 - me] ? t("{other} wants a rematch.", { other }) : now.left[1 - me] && now.end !== "left" ? t("{other} has left the duel.", { other }) : "";
        return {
          line: endWords(now, other),
          more: now.rematch[me] ? t("Waiting for {other}.", { other }) : asked,
          choices: may && !now.rematch[me] ? [{ words: t("Rematch"), run: press("rematch") }, close] : [close],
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
      side.append(node("b", "duel-name", who === now.me ? t("You") : other), node("span", "duel-wins", plural(wins, "1 won", "{n} won")));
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
    if (bans.length > 0 && now.stage !== "over") parts.push(node("p", "duel-more", t("Banned: {elements}.", { elements: list([...new Set(bans)] as string[]) })));
    if (now.vehicle && now.stage !== "over") parts.push(node("p", "duel-more", DRIVE[now.vehicle.terrain](now.vehicle.name)));
    const wrong = problem || said(now.said ?? "");
    if (wrong) {
      const alert = node("p", "duel-said", wrong);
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

  const timeWords = () => (now.secondsLeft === null ? "" : t("{n} s left to choose", { n: now.secondsLeft }));

  function run() {
    const choice = choices[at];
    if (!choice || busy) return;
    problem = "";
    const going = choice.run();
    if (!going) return;
    busy = true;
    going
      .catch((why) => (problem = typeof why === "string" ? why : t("That didn't work. Try again.")))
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
