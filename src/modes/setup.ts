import { modesSetup, runStart, type Falls, type FigureElement, type Group, type Member, type Mode, type ModesSetup, type Pickable, type Picks, type Players, type Setup } from "../api";
import { node } from "../menu/dom";
import { MOVES } from "../menu/input";
import { notify, problem } from "../menu/notices";
import { act } from "../menu/turns";
import { enterCode } from "./code";
import { startDraw } from "./draw";
import { elementName, frame, here, host, take, turnTo, type Page } from "./host";
import { GAME_NAMES, MODES, ONLY, RULES } from "./names";
import { getAhead, playNow, playsAlone, starters } from "./run";
import { pickTeam } from "./team";
import { locale, parts, plural, t } from "../language";

/// Setting a run up: one sentence that says what will happen, whose words
/// can be changed.

interface Draft {
  /// The player picks the team rather than having it drawn.
  byHand: boolean;
  team: number;
  falls: Falls;
  minutes: number | null;
  players: Players;
  element: FigureElement | null;
  group: Group | null;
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

const DEFAULTS: Draft = { byHand: false, team: 6, falls: "out", minutes: null, players: "one", element: null, group: null, picks: "you", own: false, guests: true };

const SEEDS = 2 ** 19;

/// How many saved Skylanders a run drawn from them needs, or `null` where it
/// draws from everyone all the same.
function needsSaved(mode: Mode, draft: Draft): number | null {
  if (mode === "last_standing") return draft.team * (draft.players === "team_each" ? 2 : 1);
  return mode === "surprise" ? 6 : null;
}

const groupOf = (draft: Draft, facts: ModesSetup) => facts.groups.find((each) => each.group === draft.group);

/// How many of those who can be drawn or picked are saved.
const savedOf = (draft: Draft, facts: ModesSetup) =>
  draft.byHand ? facts.pickable.filter((one) => one.saved).length : (groupOf(draft, facts) ?? facts).saved;

/// The groups with enough in them for the draft.
const groupsFor = (mode: Mode, draft: Draft, facts: ModesSetup) => facts.groups.filter((each) => each.all >= (needsSaved(mode, draft) ?? 0));

function choice<K extends keyof Draft>(draft: Draft, key: K, options: [Draft[K], string][]): Choice {
  return {
    key,
    now: options.find(([value]) => value === draft[key])?.[1] ?? options[0][1],
    options: options.map(([value, words]) => ({ words, pick: (into) => void (into[key] = value) })),
  };
}

/// The sentence of a mode, in plain words and choices. Who can be drawn comes
/// last, by the line under it that says what a small group does.
function sentence(mode: Mode, draft: Draft, facts: ModesSetup): (string | Choice)[] {
  const said = clauses(mode, draft, facts);
  if (mode === "one_element" || mode === "daily" || draft.byHand || facts.groups.length === 0) return said;
  const groups = groupsFor(mode, draft, facts).map(({ group }): [Group, string] => [group, ONLY[group]]);
  return [...said, " ", choice(draft, "group", [[null, t("Anyone can be drawn")], ...groups]), "."];
}

function clauses(mode: Mode, draft: Draft, facts: ModesSetup): (string | Choice)[] {
  const pick = (options: [Players, string][]) => choice(draft, "players", [["one", t("One player")], ...options]);
  const short = (needsSaved(mode, draft) ?? 0) > savedOf(draft, facts);
  const fresh: [boolean, string] = [false, t("new at level 1 ## after They are")];
  const own = choice(draft, "own", short ? [fresh] : [fresh, [true, t("your saved ones ## after They are")]]);
  const guests = choice(draft, "guests", [[true, t("Guests are allowed")], [false, t("No guests")]]);
  const together: [Players, string][] = [["one_team", t("Two players together")]];
  switch (mode) {
    case "last_standing": {
      const team = choice(draft, "team", [[6, t("six Skylanders")], [3, t("three Skylanders")], [1, t("one Skylander")]]);
      const players = pick([["one_team", t("Two players, one team")], ["team_each", t("Two players, a team each")]]);
      const byHand = choice(draft, "byHand", [
        [false, t("Omoio draws ## before how many Skylanders, begins a sentence")],
        [true, t("You pick ## before how many Skylanders, begins a sentence")],
      ]);
      return parts("{byHand} {team}. Whoever falls is out. {players}. They are {own}. {guests}.", { byHand, team, players, own, guests });
    }
    case "unboxing": {
      const picks = choice(draft, "picks", [["you", t("you pick")], ["friend", t("a friend picks")], ["luck", t("luck picks")]]);
      const falls = choice(draft, "falls", [["rests", t("rests until the next chapter")], ["out", t("is out")]]);
      return parts("Start with three. Each chapter opens a pack, and {picks} one more. Whoever falls {falls}. {players}. {guests}.", { picks, falls, players: pick(together), guests });
    }
    case "surprise": {
      const players = pick([["team_each", t("Two players, one each")]]);
      // Nor does the timer bring a swapper (`Setup::tidy` in core/runs.rs).
      if (!facts.timed || draft.own || draft.group === "swappers") {
        return parts("One Skylander at a time. Someone new comes after a chapter or a fall. {players}. They are {own}. {guests}.", { players, own, guests });
      }
      const minutes = choice(draft, "minutes", [[null, t("and only then")], [3, t("and every 3 minutes")], [5, t("and every 5 minutes")], [10, t("and every 10 minutes")]]);
      return parts("One Skylander at a time. Someone new comes after a chapter or a fall {minutes}. {players}. They are {own}. {guests}.", { minutes, players, own, guests });
    }
    case "one_element": {
      const element = choice(draft, "element", [
        [null, t("the element you draw")],
        ...facts.elements.map((each): [FigureElement, string] => [each, t("{element} only ## in the middle of a sentence, after Play with", { element: elementName(each) })]),
      ]);
      const falls = choice(draft, "falls", [["nothing", t("Nothing happens to whoever falls")], ["out", t("Whoever falls is out")]]);
      return parts("Play with {element}. {falls}. {players}. They are {own}. {guests}.", { element, falls, players: pick(together), own, guests });
    }
    case "daily":
      return parts("Three Skylanders, the same for everyone today. Whoever falls is out. {rule} {players}.", { rule: RULES[facts.daily.rule], players: pick(together) });
  }
}

/// What a group chosen does to the run: how soon everyone in it has been.
function groupNotes(mode: Mode, draft: Draft, facts: ModesSetup): string[] {
  if (draft.byHand) return [];
  const group = groupOf(draft, facts);
  if (!group) {
    const giants = facts.groups.find((each) => each.group === "giants");
    if (mode !== "last_standing" || !giants || giants.all >= needsSaved(mode, draft)!) return [];
    return [t("There are {n} Giants, too few for two teams of six.", { n: giants.all })];
  }
  if (mode === "surprise") {
    return [t("There are {n} to draw. Once you have met them all, they come again.", { n: draft.own ? group.saved : group.all })];
  }
  if (mode !== "unboxing") return [];
  // Three to start with, and each pack gives one to each player.
  const n = Math.ceil((group.all - 3) / (draft.players === "one" ? 1 : 2));
  return [
    t("There are {all} to draw, so the packs can run out after {n} chapters.", { all: group.all, n }),
    ...(draft.falls === "out" ? [t("It is over when they have all fallen, so this can be a short run.")] : []),
  ];
}

/// The page that sets `mode` up. With `code`, what a friend's code settles
/// is said and can't be changed.
export function setUp(mode: Mode, facts: ModesSetup, code: Setup | null = null) {
  const about = MODES.find((each) => each.mode === mode)!;
  const panel = frame(about.name, "modes-setup");
  const draft: Draft = { ...DEFAULTS, own: mode === "one_element" };
  if (mode === "unboxing") draft.falls = "rests";
  if (mode === "one_element") draft.falls = "nothing";
  // Two who are here already play as two, unless they say otherwise.
  const two = facts.two || host.friendOn() || host.skylanders().length > 1;
  if (two) {
    const players = sentence(mode, draft, facts).find((each): each is Choice => typeof each !== "string" && each.key === "players");
    players?.options[1].pick(draft);
  }
  if (code) Object.assign(draft, { team: code.team, falls: code.falls, minutes: code.minutes, players: code.players, element: code.element, group: code.group });
  /// What the player chose of these, which comes back when another word has
  /// left no room for it for a while.
  const wanted = { group: draft.group, own: draft.own };
  /// The team picked by hand so far.
  const places: (Pickable | null)[] = [];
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
    // A larger team can need more than a group has, or more saved ones than
    // there are.
    if (each.key === "group") wanted.group = draft.group;
    if (each.key === "own") wanted.own = draft.own;
    draft.group = !draft.byHand && groupsFor(mode, draft, facts).some((one) => one.group === wanted.group) ? wanted.group : null;
    draft.own = wanted.own && (needsSaved(mode, draft) ?? 0) <= savedOf(draft, facts);
    page.refresh();
  };

  /// What the button does: starts, or has the team picked first.
  function go() {
    if (!draft.byHand) return void act(() => begin());
    const everyone = draft.own ? facts.pickable.filter((one) => one.saved) : facts.pickable;
    const players = draft.players === "team_each" ? 2 : 1;
    notify(null);
    pickTeam(everyone, { size: draft.team, players, own: draft.own, places }, page, (team) => void act(() => begin(team)));
  }

  /// With nobody in `team` it is drawn.
  async function begin(team: Member[] = []) {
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
          return notify({ kind: "info", title: t("A new day has begun"), detail: t("This is its rule, with another three.") });
        }
      }
      // Before the run starts, so nobody left on is taken for one of its own.
      // New figures play with new traps and the like too.
      if (!(await host.clearPortal(!draft.own))) return;
      take(await runStart(setup, team, draft.picks, draft.own, draft.guests));
    } catch (err) {
      return notify(problem(err, t("Couldn't start that. Try again.")));
    }
    notify(null);
    host.show();
    const run = here.run!;
    if (two && !code && draft.players === "one") playsAlone(run);
    // Someone who picked their element or their team has nothing to be drawn.
    if (team.length > 0 || (mode === "one_element" && (draft.element || code))) return turnTo(null);
    const alone = mode === "one_element";
    startDraw(run, alone ? [] : run.members, !alone, (play) =>
      void act(async () => {
        if ((await getAhead(play)) && play) await playNow(starters());
      }),
    );
  }

  const page: Page = {
    element: panel.element,
    refresh() {
      const text = node("p", "modes-sentence");
      const selected = choices()[at()]?.key;
      for (const each of sentence(mode, draft, facts)) {
        if (typeof each === "string") {
          text.append(each);
          continue;
        }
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
        const time = next.toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" });
        if (facts.daily.tried) notes.append(node("p", "", t("You have played today's. This one is practice.")));
        notes.append(node("p", "", t("The next three come at {time}.", { time })));
      } else {
        notes.append(...groupNotes(mode, draft, facts).map((each) => node("p", "", each)));
        const needs = needsSaved(mode, draft);
        const saved = savedOf(draft, facts);
        if (needs !== null && needs > saved) {
          notes.append(
            node(
              "p",
              "",
              draft.group
                ? t("Of those you have {n} saved. Playing with your saved ones needs {needed}.", { n: saved, needed: needs })
                : plural(saved, "You have 1 saved. Playing with your saved ones needs {needed}.", "You have {n} saved. Playing with your saved ones needs {needed}.", { needed: needs }),
            ),
          );
        }
        if (code) notes.append(node("p", "", t("From a code, with the Skylanders of {game}.", { game: GAME_NAMES[code.game] })));
        else if (facts.never_senseis) notes.append(node("p", "", t("Senseis made in an emulator don't work in the PS3 version.")));
        else if (facts.without_senseis) notes.append(node("p", "", t("Senseis need the Signature Patch. See Community packs.")));
      }
      notes.append(
        node("p", "", t("Its Skylanders play until you leave it, which you can do in this menu whenever you like.")),
        node("p", "", t("Begin a new save in the game to play it from the start.")),
      );
      const starts = mode === "one_element" && draft.element ? t("Start ## begin a game mode") : t("Draw ## draw lots, begins a game mode");
      const button = node("button", "modes-go", draft.byHand ? t("Pick your team") : starts);
      button.onclick = go;
      panel.middle.replaceChildren(text, button, notes);
      const hints: [string, string][] = [["South", button.textContent!]];
      if (choices().length > 0) hints.push(["Dpad", t("Change the words")]);
      if (mode !== "daily" && !code) hints.push(["North", t("Enter a code")]);
      panel.hints([...hints, ["East", t("Back")]]);
    },
    press(input) {
      const move = MOVES[input];
      const words = choices();
      if (move === "left") picked = words[Math.max(0, at(words) - 1)]?.key ?? null;
      else if (move === "right") picked = words[Math.min(words.length - 1, at(words) + 1)]?.key ?? null;
      else if (move === "up") return step(1);
      else if (move === "down") return step(-1);
      else if (input === "South") return go();
      else if (input === "North" && mode !== "daily" && !code) return enterCode(facts, page);
      else if (input === "East") return turnTo(null);
      page.refresh();
    },
  };
  turnTo(page);
}
