import { modesSetup, runStart, type Falls, type FigureElement, type Mode, type ModesSetup, type Picks, type Players, type Setup } from "../api";
import { node } from "../menu/dom";
import { MOVES } from "../menu/input";
import { notify, problem } from "../menu/notices";
import { act } from "../menu/turns";
import { enterCode } from "./code";
import { startDraw } from "./draw";
import { elementName, frame, here, host, take, turnTo, type Page } from "./host";
import { GAME_NAMES, MODES, RULES } from "./names";
import { getAhead, playNow, playsAlone, starters } from "./run";

/// Setting a run up: one sentence that says what will happen, whose words
/// can be changed.

interface Draft {
  team: number;
  falls: Falls;
  minutes: number | null;
  players: Players;
  element: FigureElement | null;
  picks: Picks;
  own: boolean;
  guests: boolean;
}

/// A word of the sentence that can be changed, and what it can be.
interface Choice {
  key: keyof Draft;
  now: string;
  options: { words: string; pick: (draft: Draft) => void }[];
}

const DEFAULTS: Draft = { team: 6, falls: "out", minutes: null, players: "one", element: null, picks: "you", own: false, guests: true };

const SEEDS = 2 ** 19;

/// How many saved Skylanders a run drawn from them needs, or `null` where it
/// draws from everyone all the same.
function needsSaved(mode: Mode, draft: Draft): number | null {
  if (mode === "last_standing") return draft.team * (draft.players === "team_each" ? 2 : 1);
  return mode === "surprise" ? 6 : null;
}

function choice<K extends keyof Draft>(draft: Draft, key: K, options: [Draft[K], string][]): Choice {
  return {
    key,
    now: options.find(([value]) => value === draft[key])?.[1] ?? options[0][1],
    options: options.map(([value, words]) => ({ words, pick: (into) => void (into[key] = value) })),
  };
}

/// The sentence of a mode, in plain words and choices.
function sentence(mode: Mode, draft: Draft, facts: ModesSetup): (string | Choice)[] {
  const players = (two: [Players, string][]) => choice(draft, "players", [["one", "One player"], ...two]);
  const short = (needsSaved(mode, draft) ?? 0) > facts.saved;
  const own = choice(draft, "own", short ? [[false, "new at level 1"]] : [[false, "new at level 1"], [true, "your saved ones"]]);
  const guests = choice(draft, "guests", [[true, "Guests are allowed"], [false, "No guests"]]);
  const together: [Players, string][] = [["one_team", "Two players together"]];
  switch (mode) {
    case "last_standing":
      return [
        "Draw", choice(draft, "team", [[6, "six Skylanders"], [3, "three Skylanders"], [1, "one Skylander"]]), ". Whoever falls is out.",
        players([["one_team", "Two players, one team"], ["team_each", "Two players, a team each"]]), ". They are", own, ".", guests, ".",
      ];
    case "unboxing":
      return [
        "Start with three. Each chapter opens a pack, and",
        choice(draft, "picks", [["you", "you pick"], ["friend", "a friend picks"], ["luck", "luck picks"]]),
        "one more. Whoever falls", choice(draft, "falls", [["rests", "rests until the next chapter"], ["out", "is out"]]), ".",
        players(together), ".", guests, ".",
      ];
    case "surprise":
      return [
        "One Skylander at a time. Someone new comes after a chapter or a fall",
        facts.timed && !draft.own
          ? choice(draft, "minutes", [[null, "and only then"], [3, "and every 3 minutes"], [5, "and every 5 minutes"], [10, "and every 10 minutes"]])
          : "",
        ".", players([["team_each", "Two players, one each"]]), ". They are", own, ".", guests, ".",
      ];
    case "one_element":
      return [
        "Play with",
        choice(draft, "element", [[null, "the element you draw"], ...facts.elements.map((each): [FigureElement, string] => [each, `${elementName(each)} only`])]),
        ".", choice(draft, "falls", [["nothing", "Nothing happens to whoever falls"], ["out", "Whoever falls is out"]]), ".", players(together), ". They are", own, ".", guests, ".",
      ];
    case "daily":
      return ["Three Skylanders, the same for everyone today. Whoever falls is out.", RULES[facts.daily.rule], players(together), "."];
  }
}

/// The page that sets `mode` up. With `code`, what a friend's code settles
/// is said and can't be changed.
export function setUp(mode: Mode, facts: ModesSetup, code: Setup | null = null) {
  const about = MODES.find((each) => each.mode === mode)!;
  const parts = frame(about.name, "modes-setup");
  const draft: Draft = { ...DEFAULTS, own: mode === "one_element" };
  if (mode === "unboxing") draft.falls = "rests";
  if (mode === "one_element") draft.falls = "nothing";
  // Two who are here already play as two, unless they say otherwise.
  const two = facts.two || host.friendOn() || host.skylanders().length > 1;
  if (two) {
    const players = sentence(mode, draft, facts).find((each): each is Choice => typeof each !== "string" && each.key === "players");
    players?.options[1].pick(draft);
  }
  if (code) Object.assign(draft, { team: code.team, falls: code.falls, minutes: code.minutes, players: code.players, element: code.element });
  /// The word picked, by what it settles: changing one can take another out
  /// of the sentence, which would move the rest along.
  let picked: Choice["key"] | null = null;

  /// A friend's code settles everything but who picks, whose figures, where
  /// that changes nobody drawn, and guests.
  const settled = ({ key }: Choice) =>
    Boolean(code) && key !== "picks" && key !== "guests" && !(key === "own" && needsSaved(mode, draft) === null);
  const choices = () => sentence(mode, draft, facts).filter((each): each is Choice => typeof each !== "string" && !settled(each));
  /// The first word, while none is picked or the picked one has left.
  const at = (words = choices()) => Math.max(0, words.findIndex((each) => each.key === picked));
  const step = (by: number) => {
    const words = choices();
    const each = words[at(words)];
    if (!each) return;
    picked = each.key;
    const now = each.options.findIndex((option) => option.words === each.now);
    each.options[(now + by + each.options.length) % each.options.length].pick(draft);
    // A larger team can need more saved ones than there are.
    if ((needsSaved(mode, draft) ?? 0) > facts.saved) draft.own = false;
    page.refresh();
  };

  async function begin() {
    const setup: Setup = {
      ...draft,
      mode,
      game: code?.game ?? facts.game,
      seed: code?.seed ?? Math.floor(Math.random() * SEEDS),
      minutes: draft.own ? null : draft.minutes,
    };
    try {
      if (mode === "daily") {
        const now = await modesSetup();
        if (now.daily.day !== facts.daily.day) {
          facts = now;
          page.refresh();
          return notify({ kind: "info", title: "A new day has begun", detail: "This is its rule, with another three." });
        }
      }
      // Before the run starts, so nobody left on is taken for one of its own.
      // New figures play with new traps and the like too.
      if (!(await host.clearPortal(!draft.own))) return;
      take(await runStart(setup, draft.picks, draft.own, draft.guests));
    } catch (err) {
      return notify(problem(err, "Couldn't start that. Try again."));
    }
    notify(null);
    host.show();
    const run = here.run!;
    if (two && !code && draft.players === "one") playsAlone(run);
    // Someone who picked their element has nothing to be drawn.
    if (mode === "one_element" && (draft.element || code)) return turnTo(null);
    const alone = mode === "one_element";
    startDraw(run, alone ? [] : run.members, !alone, (play) =>
      void act(async () => {
        if ((await getAhead(play)) && play) await playNow(starters());
      }),
    );
  }

  const page: Page = {
    element: parts.element,
    refresh() {
      const text = node("p", "modes-sentence");
      const selected = choices()[at()]?.key;
      for (const each of sentence(mode, draft, facts)) {
        if (typeof each === "string") {
          // A full stop sits against the word before it.
          if (each && !each.startsWith(".")) text.append(" ");
          text.append(each);
          continue;
        }
        text.append(" ");
        if (settled(each)) {
          text.append(node("b", "", each.now));
          continue;
        }
        const word = node("button", each.key === selected ? "modes-word sel" : "modes-word", each.now);
        word.onpointerdown = (event) => {
          if (event.button !== 0) return;
          event.preventDefault();
          picked = each.key;
          step(1);
        };
        text.appendChild(word);
      }
      const notes = node("div", "modes-notes");
      if (mode === "daily") {
        const next = new Date(facts.daily.next_at);
        const time = next.toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });
        if (facts.daily.tried) notes.append(node("p", "", "You have played today's. This one is practice."));
        notes.append(node("p", "", `The next three come at ${time}.`));
      } else {
        const needs = needsSaved(mode, draft);
        if (needs !== null && needs > facts.saved) {
          notes.append(node("p", "", `You have ${facts.saved} saved. Playing with your saved ones needs ${needs}.`));
        }
        if (code) notes.append(node("p", "", `From a code, with the Skylanders of ${GAME_NAMES[code.game]}.`));
        else if (facts.without_senseis) notes.append(node("p", "", "Senseis need the Signature Patch. See Community packs."));
      }
      notes.append(
        node("p", "", "Its Skylanders play until you leave it, which you can do in this menu whenever you like."),
        node("p", "", "Begin a new save in the game to play it from the start."),
      );
      const button = node("button", "modes-go", mode === "one_element" && draft.element ? "Start" : "Draw");
      button.onclick = () => void act(begin);
      parts.middle.replaceChildren(text, button, notes);
      const hints: [string, string][] = [["South", button.textContent!]];
      if (choices().length > 0) hints.push(["Dpad", "Change the words"]);
      if (mode !== "daily" && !code) hints.push(["North", "Enter a code"]);
      parts.hints([...hints, ["East", "Back"]]);
    },
    press(input) {
      const move = MOVES[input];
      const words = choices();
      if (move === "left") picked = words[Math.max(0, at(words) - 1)]?.key ?? null;
      else if (move === "right") picked = words[Math.min(words.length - 1, at(words) + 1)]?.key ?? null;
      else if (move === "up") return step(1);
      else if (move === "down") return step(-1);
      else if (input === "South") return void act(begin);
      else if (input === "North" && mode !== "daily" && !code) return enterCode(facts, page);
      else if (input === "East") return turnTo(null);
      page.refresh();
    },
  };
  turnTo(page);
}
