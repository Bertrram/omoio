import { convertFileSrc } from "@tauri-apps/api/core";
import {
  collectedHats,
  skylanderFinds,
  skylanderHats,
  addFigures,
  figureChange,
  restoreFigure,
  showsSkylanders,
  skylandersCollection,
  usedSkylanders,
  villains as listVillains,
  type ChangedFigure,
  type CollectedFigure,
  type CollectedHats,
  type FigureChange,
  type FigureClass,
  type FigureElement,
  type FigureKind,
  type FigureRefused,
  type SkylanderFinds,
  type SkylandersCollection,
  type SkylandersGame,
  type UsedSkylander,
  type Villain,
} from "../api";
import {
  FIND_ICONS,
  FIND_KINDS,
  FIND_WORDS,
  findCount,
  findDetails,
  findGroups,
  findKey,
  findLocked,
  findNote,
  findsCount,
  findSays,
  findSources,
  findThing,
  NO_FINDS,
  sortFinds,
  type FindGroup,
  type FindKind,
  type FindRow,
  type FindSort,
} from "../components/finds";
import { gamesWith, HAT_ICON, HAT_SORTS, hatDetails, hatRows, hatsCount, hatsHad, hatsIn, hatsNote, hatThing, isHatOf, neverWords, NO_HATS, sortHats, thingTile, type HatRow, type HatsFound, type HatSort } from "../components/hats";
import { howFar, type Far } from "../components/howFar";
import { pickFigureFiles, tellAdded } from "../components/addedFigures";
import { openCopies } from "../components/earlierCopies";
import { asItWasText, changedText, changeLabel, changeOver } from "../components/figureEditor";
import { onceRead } from "../components/figureRead";
import { hatsRead, noHatPictures, readHatsByItself } from "../components/hatsRead";
import { icon } from "../components/icons";
import { keepFocus, place, railItem, roving, searchField, segmented, select, stageHead } from "../components/place";
import { upgradePath } from "../components/upgradePath";
import { isCovered, openUpgrades } from "../components/upgrades";
import { figureLayers, image, node, svg } from "../menu/dom";
import { ELEMENT_MARKS, ELEMENT_NAMES, ELEMENTS, withKaos } from "../menu/elements";
import { KIND_MARKS } from "../menu/kinds";
import { playTimeText, whenText } from "../playTime";
import { dayOf, SKYLANDER_GAMES as GAMES, SKYLANDER_SORTS, skylanderFacts, skylanderNote, type SkylanderFact, type SkylanderSort } from "../skylanders";
import { store } from "../state";
import { emptyState } from "./view";
import { whereCredit } from "../where/credit";
import { placeName, placeWords } from "../where/where";
import { capital, locale, parts, plural, t } from "../language";

/// Every Skylander there is, the ones the player has saved lit and with how
/// far each has come, read from its own file. The files and pictures come
/// from the player's own games.

type Kept = "all" | "saved" | "not";
type Section = "every" | "hats" | FindKind | FigureElement | Exclude<FigureKind, "character"> | "villain";

const NEWEST_FIRST = (Object.keys(GAMES) as SkylandersGame[]).reverse();

/// One tile: a figure, or a villain of Trap Team's.
interface Entry {
  key: string;
  name: string;
  section: Section[];
  tint: string;
  picture: string | null;
  /// Its icon, for one with no picture.
  mark: string;
  saved: boolean;
  /// How far each of its files has come, the most played first.
  used: UsedSkylander[];
  figure?: CollectedFigure;
  villain?: Villain;
}

const CLASSES: Record<FigureClass, string> = {
  giant: t("Giant"),
  trap_master: t("Trap Master"),
  mini: t("Mini"),
  supercharger: t("SuperCharger"),
  sensei: t("Sensei"),
  villain_sensei: t("Villain Sensei"),
};

/// What is listed under "Also": what each is called in the rail, and one of
/// them alone.
const ALSO: [Exclude<FigureKind, "character"> | "villain", string, string][] = [
  ["villain", t("Villains"), t("Villain")],
  ["trap", t("Traps"), t("Trap")],
  ["vehicle", t("Vehicles"), t("Vehicle")],
  ["item", t("Items"), t("Item")],
  ["adventure", t("Adventure packs"), t("Adventure pack")],
  ["trophy", t("Racing trophies"), t("Racing trophy")],
  ["crystal", t("Creation Crystals"), t("Creation Crystal")],
];

let collection: SkylandersCollection | null = null;
let entries: Entry[] = [];
/// With the trinkets and Legendary Treasures, which come with them.
let hats: HatsFound & { finds: SkylanderFinds } = { hats: NO_HATS, collected: [], finds: NO_FINDS };
/// The figures could not be read at all, which is not the same as none.
let unread = false;
let query = "";
let game: SkylandersGame | "" = "";
let kept: Kept = "all";
let section: Section = "every";
let sort: SkylanderSort = "time";
let hatSort: HatSort = "have";
let findSort: FindSort = "have";
/// The tile open in the drawer, and which of its files, by path: two can
/// have one name, as Spyro.sky and Spyro.bin.
let open: string | null = null;
let file: string | null = null;
/// The hat or trinket a figure in the drawer was opened from, by its tile.
let fromHat: string | null = null;

/// What was done to the figure in the drawer, said there until another is
/// shown or the page comes up again. `undo` is the copy it was before.
let told: { file: string; text: string; undo?: ChangedFigure } | null = null;

/// Whether the figure in the drawer can be changed now: `is` is null for one
/// that can't be at all, and `blocked` says why not yet. Asked as it is shown.
let change: { file: string; is: Pick<FigureChange, "blocked"> | null } | null = null;
let asking = "";

async function askChange(file: string, entry: Entry): Promise<void> {
  if (asking === file) return;
  asking = file;
  const is = await figureChange(file).catch((err: Partial<FigureRefused>) => ({ blocked: err?.said ?? t("Couldn't look at that figure. Close it and try again.") }));
  if (asking !== file) return;
  asking = "";
  change = { file, is };
  if (open === entry.key) fillDrawer(entry);
}

/// Its element's symbol, the game's own once Omoio has read it.
function symbol(element: string): HTMLElement {
  const spot = node("span", `fig-symbol tint-${element}`);
  const picture = collection?.pictures[`element-${element}`];
  if (picture) spot.style.maskImage = `url("${convertFileSrc(picture)}")`;
  else spot.innerHTML = svg(ELEMENT_MARKS[element] ?? ELEMENT_MARKS.figure);
  spot.classList.toggle("drawn", !picture);
  return spot;
}

function kindMark(kind: (typeof ALSO)[number][0]): HTMLElement {
  const mark = node("span", `fig-symbol drawn tint-${kind}`);
  mark.innerHTML = svg(kind === "crystal" ? ELEMENT_MARKS.crystal : KIND_MARKS[kind]);
  return mark;
}

function readEntries(found: SkylandersCollection, used: UsedSkylander[], villains: Villain[]): Entry[] {
  const progress = new Map(used.map((each) => [each.file, each]));
  const figures = found.figures.map(withKaos).map((figure): Entry => {
    const files = figure.saved.flatMap(({ file }) => progress.get(file) ?? []);
    files.sort((a, b) => (b.seconds ?? 0) - (a.seconds ?? 0));
    const { kind, element } = figure;
    const mark = kind === "crystal" ? ELEMENT_MARKS.crystal : (KIND_MARKS as Record<string, string>)[element === "kaos" ? "" : kind];
    return {
      key: `${figure.id}-${figure.variant}`,
      name: figure.name,
      section: kind === "character" ? ["every", ...(element ? [element] : [])] : [kind],
      tint: element ?? (kind === "character" ? "none" : kind),
      picture: figure.picture,
      mark: mark ?? ELEMENT_MARKS[element ?? "figure"],
      saved: figure.saved.length > 0,
      used: files,
      figure,
    };
  });
  const caught = villains.filter((villain) => !villain.trap?.older).map((villain, at): Entry => {
    const own = found.pictures[`villain-${villain.id}`];
    const loose = villain.caught && !villain.trap ? found.pictures[`villain-${villain.id}-loose`] : undefined;
    return {
      key: `villain-${villain.id}-${at}`,
      name: villain.name,
      section: ["villain"],
      tint: villain.element ?? "kaos",
      picture: loose ?? own ?? null,
      mark: KIND_MARKS.villain,
      saved: villain.caught,
      used: [],
      villain,
    };
  });
  return [...figures, ...caught];
}

/// Whether the chosen game takes it, or any of the player's games when none
/// is chosen. What is saved shows whichever games are in the library.
function inGame(entry: Entry): boolean {
  const mine = mineNow();
  if (entry.villain) return game ? game === "trapteam" : mine.includes("trapteam") || entry.saved;
  const { games, saved } = entry.figure!;
  return game ? games.includes(game) : saved.length > 0 || games.some((each) => mine.includes(each));
}

/// The best first, then the ones saved, then the rest from the oldest game.
function inOrder(a: Entry, b: Entry): number {
  const rank = ({ used: [best], figure, villain }: Entry): number => {
    if (sort === "time") return -(best?.seconds ?? -1);
    if (sort === "level") return -(best?.experience ?? -1);
    if (sort === "used") return best?.last_used ? -dayOf(best.last_used).getTime() : 0;
    if (sort === "element") return ELEMENTS.findIndex(([element]) => element === (figure ?? villain)?.element) + 1 || ELEMENTS.length + 1;
    return 0;
  };
  const byWorth =
    sort === "name" || sort === "element"
      ? 0
      : Number(b.saved) - Number(a.saved) || (b.figure?.games.length ?? 0) - (a.figure?.games.length ?? 0);
  return rank(a) - rank(b) || byWorth || a.name.localeCompare(b.name);
}

function lastUsed({ last_used: day }: UsedSkylander): string | null {
  return day && whenText(dayOf(day));
}

/// "Level 12 · 2 h 5 min".
function progressText(used: UsedSkylander): string {
  const time = used.seconds !== null && used.seconds >= 60 ? playTimeText(used.seconds) : null;
  return [used.level && t("Level {level}", { level: used.level }), time].filter(Boolean).join(" · ") || t("Saved ## a vehicle, crystal or Sensei you have");
}

function tileFacts({ saved, used, villain }: Entry): string {
  if (villain?.trap) return villain.trap.evolved ? t("Evolved, in {name}", { name: villain.trap.name }) : t("In {name}", { name: villain.trap.name });
  if (villain) return villain.caught ? t("Caught, not in a trap") : t("Not caught yet");
  if (!saved) return t("Not saved yet");
  return used[0] ? progressText(used[0]) : t("Saved ## a vehicle, crystal or Sensei you have");
}

/// A swapper's bottom half has its top half's number and 1000 less.
function otherHalf({ figure }: Entry): Entry | undefined {
  if (!figure?.half) return undefined;
  const key = `${figure.id + (figure.half === "top" ? -1000 : 1000)}-${figure.variant}`;
  return entries.find((entry) => entry.key === key);
}

/// Its picture on its element's light, or its icon over a portal.
function art(entry: Entry, className: string): HTMLElement {
  const spot = node("span", `${className} tint-${entry.tint}${entry.saved ? "" : " not"}`);
  const drawing = `<svg viewBox="0 0 100 100" aria-hidden="true"><ellipse class="ring" cx="50" cy="79" rx="31" ry="8.5"/><svg x="29" y="24" width="42" height="42" viewBox="0 0 24 24">${entry.mark}</svg></svg>`;
  if (!entry.picture) {
    spot.innerHTML = drawing;
    return spot;
  }
  // A swapper is a whole Skylander with its other half faint behind it. The
  // two are drawn to meet only in one and the same game's pictures.
  const other = otherHalf(entry)?.picture;
  const folder = (path: string) => path.replace(/[^\\/]+$/, "");
  const meet = other && other !== entry.picture && folder(other) === folder(entry.picture);
  const layers = figureLayers([...(meet ? [other] : []), entry.picture].map((path) => convertFileSrc(path)));
  for (const layer of layers) layer.loading = "lazy";
  const picture = layers[layers.length - 1];
  picture.onerror = () => {
    picture.remove();
    spot.insertAdjacentHTML("afterbegin", drawing);
  };
  if (meet) layers[0].className = "fig-other";
  spot.append(...layers);
  return spot;
}

function tile(entry: Entry): HTMLButtonElement {
  const made = node("button", `fig${entry.saved ? "" : " not"}`);
  made.tabIndex = -1;
  made.dataset.key = entry.key;
  made.setAttribute("aria-pressed", String(entry.key === open));
  const picture = art(entry, "fig-art");
  if (entry.saved) picture.insertAdjacentHTML("beforeend", `<span class="fig-have">${icon("check")}</span>`);
  made.append(picture, node("span", "fig-name", entry.name), node("span", "fig-facts", tileFacts(entry)));
  made.title = entry.name;
  made.onclick = () => show(entry.key === open ? null : entry);
  return made;
}

/// The Skylander played the most, over everything else.
function hero(entry: Entry): HTMLElement {
  const best = entry.used[0];
  const made = node("button", `fig-hero tint-${entry.tint}`);
  const words = node("span", "fig-hero-words");
  const facts = node("span", "fig-hero-facts");
  const fact = (pieces: (string | Node)[]) => {
    const one = node("span", "");
    one.append(...pieces.map((piece) => (typeof piece === "string" ? piece.trim() : piece)));
    facts.append(one);
  };
  if (best.seconds !== null) fact(parts("{time} played", { time: node("b", "", playTimeText(best.seconds)) }));
  if (best.level !== null) {
    fact(parts("Level {level}", { level: node("b", "", String(best.level)) }));
  }
  if (best.gold !== null) fact(parts("{gold} gold", { gold: node("b", "", best.gold.toLocaleString(locale)) }));
  words.append(node("span", "fig-label", t("Most played ## over one Skylander")), node("span", "fig-hero-name", best.nickname ?? entry.name), about(entry), facts);
  made.append(words, art(entry, "fig-hero-art"));
  made.onclick = () => show(entry);
  return made;
}

/// Its element and what it is.
function about({ figure, villain, tint }: Entry): HTMLElement {
  const element = (figure ?? villain)?.element ?? null;
  const line = node("span", `fig-about tint-${tint}`);
  if (element) line.append(symbol(element), node("span", "fig-element", ELEMENT_NAMES.get(element)));
  const kind = villain ? t("Villain") : ALSO.find(([each]) => each === figure!.kind)?.[2];
  const half = figure?.half && (figure.half === "top" ? t("Top half") : t("Bottom half"));
  const rest = [kind, figure?.class && CLASSES[figure.class], half, figure?.series && t("Series {series}", { series: figure.series })].filter(Boolean);
  if (rest.length > 0) line.append(node("span", "", rest.join(" · ")));
  return line;
}

function facts(rows: SkylanderFact[]): HTMLElement {
  const list = node("dl", "fig-rows");
  for (const [label, value, more, file] of rows) {
    const row = node("div", "");
    const says = node("dd", "", value);
    if (more) says.append(node("small", "", more));
    row.append(node("dt", "", label), says);
    if (file) {
      const picture = image(convertFileSrc(file));
      picture.className = "fig-row-pic";
      picture.onerror = () => picture.remove();
      row.append(picture);
    }
    list.append(row);
  }
  return list;
}

/// Whether a villain's quest is done, which only the trap it is in can say,
/// and where the quest is.
function questRows({ quest, trap }: Villain): [string, string][] {
  const { place, chapter, giver } = quest;
  return [
    ...(trap ? [[t("Quest"), trap.evolved ? t("Done, evolved") : t("Not done in this trap")] as [string, string]] : []),
    [t("Quest is in"), [place, chapter !== null && t("Chapter {n}", { n: chapter })].filter(Boolean).join(" · ")],
    ...(giver ? [[t("Given by"), giver] as [string, string]] : []),
  ];
}

/// The one of a figure's files the drawer shows.
function shownFile({ figure, used }: Entry): CollectedFigure["saved"][number] | undefined {
  const saved = figure?.saved ?? [];
  return saved.find((one) => one.file === file) ?? saved.find((one) => one.file === used[0]?.file) ?? saved[0];
}

/// Everything about one: its picture large, how far it has come, its files
/// and the games that take it.
function details(entry: Entry): HTMLElement[] {
  const { figure, villain } = entry;
  const top = art(entry, "fig-big");
  const other = otherHalf(entry);

  const body = node("div", "fig-body");
  body.append(node("h2", "", entry.name), about(entry));
  if (villain) {
    const { trap } = villain;
    if (!trap) {
      body.append(node("p", "fig-note", villain.caught ? t("Caught before, and in none of your traps now.") : t("Not caught yet. Beat it in Trap Team with a trap of its element on the portal.")));
    }
    body.append(
      facts([
        ...(trap ? [[t("Trap"), trap.name] as [string, string]] : []),
        ...(trap?.variant_form ? [[t("Form"), t("Variant")] as [string, string]] : []),
        ...questRows(villain),
      ])
    );
    if (trap && !trap.evolved) body.append(node("p", "fig-note", t("Switch to the villain there to start its quest. It evolves in this trap only.")));
    return [top, body];
  }

  const { saved, games, nintendo_only: nintendo } = figure!;
  const chosen = shownFile(entry);
  const used = entry.used.find((one) => one.file === chosen?.file);
  const said = told && told.file === chosen?.file ? toldLine(entry, told) : null;
  const canChange = used && change?.file === used.file ? change.is : null;
  if (used && change?.file !== used.file) void askChange(used.file, entry);
  if (used) {
    const stats = node("div", "fig-stats");
    for (const [label, value] of [
      [t("Level"), used.level?.toString()],
      [t("Gold"), used.gold?.toLocaleString(locale)],
      [t("Played"), used.seconds === null ? undefined : playTimeText(used.seconds)],
    ]) {
      if (!value) continue;
      const stat = node("div", "");
      stat.append(node("span", "fig-label", label), node("b", "", value));
      stats.append(stat);
    }
    if (stats.childElementCount > 0) body.append(stats);
    const note = node("p", "fig-note", canChange?.blocked ?? skylanderNote(used) ?? t("Read from its saved figure."));
    note.setAttribute("role", "status");
    if (said) body.append(said);
    if (!said || canChange?.blocked) body.append(note);
    if (canChange) body.append(changeButton(entry, used, canChange.blocked, note));
    const path = upgradePath(used);
    if (path) {
      const see = node("button", "small-btn wide", t("Show upgrades"));
      see.onclick = () => void openUpgrades(root, used);
      body.append(node("h3", "", t("Upgrade path")), path, see);
    }
    const shown = new Set([t("Level"), t("Gold"), t("Time played"), t("Last used")]);
    const rest = skylanderFacts(used).filter(([label]) => !shown.has(label));
    const trinket = groupsOf("trinket", "").flatMap(({ rows }) => rows).find(({ worn }) => worn.includes(used));
    if (trinket) rest.push([t("Trinket"), trinket.find.name, undefined, trinket.find.picture]);
    if (used.upgrades?.wow_pow) rest.push([figure!.class?.endsWith("sensei") ? t("Sky-Chi") : "Wow Pow", t("Bought")]);
    const day = lastUsed(used);
    if (day) rest.push([t("Last on a portal"), capital(day)]);
    if (rest.length > 0) body.append(facts(rest));
  } else if (said) {
    body.append(said);
  } else if (saved.length === 0) {
    body.append(node("p", "fig-note", t("Not saved yet. Pick it in the portal menu while a game that takes it is running, and it is saved here.")));
  } else if (figure!.kind === "character") {
    // Those of the two latest games can't be changed.
    const later = ["supercharger", "sensei", "villain_sensei"].includes(figure!.class ?? "");
    body.append(node("p", "fig-note", later ? t("Its level and time played show here once a game has saved to it.") : t("Its level and time played show here once a game has saved to it, and it can be changed then.")));
  }

  if (other) {
    const swap = node("button", "small-btn wide", figure!.half === "top" ? t("Show the bottom half") : t("Show the top half"));
    swap.onclick = () => show(other);
    body.append(swap);
  }
  if (saved.length > 0) {
    const files = node("div", "fig-files");
    for (const one of saved) {
      const row = node("button", "fig-file");
      const far = entry.used.find((each) => each.file === one.file);
      row.append(node("span", "fig-file-name", one.name), node("span", "", [far?.level && t("Level {level}", { level: far.level }), whenText(new Date(one.at * 1000))].filter(Boolean).join(" · ")));
      row.disabled = saved.length === 1;
      if (saved.length > 1) row.setAttribute("aria-pressed", String(one === chosen));
      row.onclick = () => {
        file = one.file;
        told = null;
        fillDrawer(entry);
      };
      files.append(row);
    }
    body.append(node("h3", "", saved.length === 1 ? t("Saved figure") : t("Saved figures")), files);
    if (chosen) {
      const copies = node("button", "small-btn wide", t("Earlier copies"));
      copies.onclick = () => void openCopies(chosen.name, chosen.file, () => putBack(entry, chosen.file));
      body.append(copies);
    }
  }
  const works = node("div", "fig-games");
  for (const each of games) {
    const mine = collection!.games.includes(each);
    const pill = node("span", mine ? "mine" : "", GAMES[each]);
    if (mine) {
      pill.insertAdjacentHTML("afterbegin", icon("check"));
      pill.title = t("In your library");
    }
    works.append(pill);
  }
  body.append(node("h3", "", nintendo ? t("Works in, but not on the PS3") : t("Works in")), works);
  return [top, body];
}

/// Found again by this after the drawer is drawn anew.
const CHANGE = "change-figure";
const toChange = () => drawer.querySelector<HTMLElement>(`.${CHANGE}`)?.focus({ preventScroll: true });

/// A button that can't be used now still says why when it is pressed.
function changeButton(entry: Entry, used: UsedSkylander, blocked: string | null, note: HTMLElement): HTMLElement {
  const made = node("button", `small-btn wide ${CHANGE}`, changeLabel(used));
  if (blocked) {
    made.setAttribute("aria-disabled", "true");
    made.onclick = async () => {
      note.textContent = "";
      // A visit to a friend's game ends with this page still up.
      const is = await figureChange(used.file).catch(() => ({ blocked }));
      if (is?.blocked) note.textContent = is.blocked;
      else void askChange(used.file, entry);
    };
    return made;
  }
  made.onclick = async () => {
    const opened = await changeOver(root, used, {
      closed: toChange,
      async saved(done) {
        if (!done) return;
        told = { file: used.file, text: changedText(used.name), undo: done };
        await readAgain();
      },
      putBack: () => void putBack(entry, used.file),
      openCopies: () => void openCopies(used.name, used.file, () => putBack(entry, used.file)),
    });
    // It went on a portal, or a game started, since the drawer was drawn.
    if (!opened) void askChange(used.file, entry);
  };
  return made;
}

/// A figure is as an earlier copy had it.
async function putBack(entry: Entry, of: string): Promise<void> {
  told = { file: of, text: asItWasText(shownFile(entry)?.name ?? entry.name) };
  await readAgain();
}

async function readAgain(): Promise<void> {
  await arrived();
  toChange();
}

function toldLine(entry: Entry, { file: of, text, undo }: NonNullable<typeof told>): HTMLElement {
  const line = node("div", "notice plain fig-told");
  const words = node("span", "", text);
  words.setAttribute("role", "status");
  line.append(words);
  if (!undo) return line;
  const back = node("button", "small-btn", t("Undo"));
  back.onclick = async () => {
    back.disabled = true;
    try {
      await restoreFigure(of, undo.copy, undo.sum);
      await putBack(entry, of);
    } catch (err) {
      // It may have been played since, so it is shown as it is now.
      told = { file: of, text: typeof err === "string" ? err : t("Couldn't put that copy back."), undo };
      await readAgain();
    }
  };
  line.append(back);
  return line;
}

/// Copies figure files into Omoio and tells how it went: in its drawer for one
/// Skylander, and in a sheet for more, or when one wasn't taken.
export async function bringFigures(paths: string[]): Promise<void> {
  let answers;
  try {
    answers = await addFigures(paths);
  } catch (err) {
    return tellAdded(typeof err === "string" ? err : t("Couldn't add those files."), paths, arrived);
  }
  const [one] = answers;
  store.setShowsSkylanders(await showsSkylanders().catch(() => store.get().showsSkylanders));
  const alone = answers.length === 1 && one.is === "added" && one.path !== null;
  if (alone && store.get().showsSkylanders && !isCovered(root)) {
    store.setView("skylanders");
    await arrived();
    const entry = entries.find(({ figure }) => figure?.saved.some(({ file }) => file === one.path));
    if (entry) {
      show(entry, one.path);
      told = { file: one.path!, text: t("{name} is added. Your own file stays where it was.", { name: one.name }) };
      fillDrawer(entry);
      drawer.querySelector<HTMLElement>(".d-close")!.focus();
      return;
    }
  }
  if (store.get().view === "skylanders") void arrived();
  return tellAdded(answers, paths, arrived);
}

function addButton(className: string): HTMLButtonElement {
  const made = node("button", className, t("Add figures"));
  made.onclick = async () => {
    const paths = await pickFigureFiles();
    if (paths.length > 0) await bringFigures(paths);
  };
  return made;
}

type Shown = Entry | HatRow | FindRow;

function fillDrawer(shown: Shown): void {
  const at = drawer.scrollTop;
  const wearer = (figure: UsedSkylander) => show(ownerOf(figure), figure.file);
  const [top, body] = "key" in shown ? details(shown) : "find" in shown ? findDetails(shown, facts, wearer) : hatDetails(shown, gamesWith(shown, mineNow(), game), facts, wearer);
  const close = node("button", "d-close");
  close.innerHTML = icon("x");
  close.setAttribute("aria-label", t("Close"));
  close.onclick = () => show(null);
  top.append(close);
  drawer.setAttribute("aria-label", "find" in shown ? shown.find.name : shown.name);
  keepFocus(drawer, () => drawer.replaceChildren(top, body));
  drawer.scrollTop = at;
}

function ownerOf(figure: UsedSkylander): Entry {
  return entries.find((entry) => entry.used.includes(figure))!;
}

const hatKey = ({ id }: HatRow) => `hat-${id}`;
const keyOf = (shown: Shown) => ("key" in shown ? shown.key : "find" in shown ? findKey(shown) : hatKey(shown));
/// Whether it is a hat's, a trinket's or a treasure's tile, and no figure's.
const isThing = (key: string | null) => /^(hat|trinket|treasure)-/.test(key ?? "");

/// What is open in the drawer, as it is now. A hat there tells of every game,
/// whichever is chosen.
function opened(): Shown | undefined {
  const things = () => [...rowsOf(""), ...FIND_KINDS.flatMap((kind) => groupsOf(kind, "").flatMap(({ rows }) => rows))];
  return entries.find((entry) => entry.key === open) ?? things().find((row) => keyOf(row) === open);
}

/// The tiles off the screen have a guessed height until they come near
/// (`content-visibility`), so one brought up can end beside its place. Looked
/// at again as they are drawn.
function bringUp(tile: HTMLElement, times = 4): void {
  tile.scrollIntoView({ block: "nearest" });
  if (times > 1) requestAnimationFrame(() => bringUp(tile, times - 1));
}

/// `of` is which of its files, or else the most played.
function show(shown: Shown | null, of: string | null = null): void {
  const key = shown && keyOf(shown);
  if (of !== null || key !== open) {
    file = of;
    told = null;
  }
  const was = open;
  // Out of a hat, a figure keeps the hat's tile as its place in the list.
  const hat = isThing(was) ? was : fromHat;
  fromHat = shown ? hat : null;
  open = key;
  // Its button is about to go with the drawer. Past the drawer's last one the
  // focus is on the page itself.
  const at = document.activeElement;
  const had = drawer.contains(at) || (!shown && was !== null && at === document.body);
  if (shown) {
    fillDrawer(shown);
    drawer.scrollTop = 0;
  }
  drawer.classList.toggle("hidden", !shown);
  root.classList.toggle("with-drawer", shown !== null);
  for (const each of stage.querySelectorAll<HTMLElement>(".fig")) {
    each.setAttribute("aria-pressed", String(each.dataset.key === open));
  }
  // The tiles are laid out anew beside the drawer, which can take the one
  // picked, or the one just closed, off the screen.
  const tileOf = (of: string | null) => (of === null ? null : stage.querySelector<HTMLElement>(`.fig[data-key="${CSS.escape(of)}"]`));
  const tile = tileOf(key ?? was) ?? tileOf(hat);
  if (tile) bringUp(tile);
  if (!had) return;
  // It may have no place here: a figure among the hats, or one a filter took
  // away.
  const near = () => tile ?? stage.querySelector<HTMLElement>('.fig[tabindex="0"]') ?? stage.querySelector("select") ?? list.querySelector<HTMLElement>("[aria-current]");
  (shown ? drawer.querySelector<HTMLElement>(".d-close") : near())?.focus();
}

const usedNow = () => entries.flatMap((entry) => entry.used);
const mineNow = () => collection?.games ?? [];

function rowsOf(of: SkylandersGame | ""): HatRow[] {
  return hatRows(hats, usedNow(), of);
}

function groupsOf(kind: FindKind, of: SkylandersGame | ""): FindGroup[] {
  return findGroups(kind, hats.finds, hats.collected, usedNow(), of);
}

/// What was typed, and what it is looked for in, written alike. The games
/// write a level's name with a curly apostrophe.
const plain = (text: string) => text.toLowerCase().replaceAll("\u2019", "'");
const isIn = (says: string[], words: string) => says.some((text) => plain(text).includes(words));

/// The game a hat is found in at a place of that name.
function placedIn({ id, where }: HatRow, words: string): SkylandersGame | undefined {
  const games = game ? [game] : mineNow();
  return games.find((each) => isHatOf(each, id) && isIn(placeWords("hat", each, id, { where: where[each] }), words));
}

const isWanted = (have: HatRow["have"], only: Kept) => only === "all" || have === (only === "saved" ? "yes" : "no");

/// What is typed is looked for in a hat's own words first. `at` is the game
/// it was found in by the name of a place instead.
function hatMatch(row: HatRow, words: string): { at?: SkylandersGame } | null {
  if (!words || isIn([row.name, ...row.worn.flatMap((figure) => [figure.name, figure.nickname ?? ""])], words)) return {};
  const at = placedIn(row, words);
  return at ? { at } : null;
}

function hatTiles(rows: HatRow[], words: string, pictured: boolean): HTMLElement[] {
  return sortHats(rows, hatSort).flatMap((row) => {
    const match = isWanted(row.have, kept) && hatMatch(row, words);
    if (!match) return [];
    const place = match.at ? placeName("hat", match.at, row.id, {}, (name) => isIn([name], words)) : null;
    // The drawer tells of every game, whichever is chosen.
    return [thingTile(hatThing(row, hatSort, place), hatKey(row) === open, pictured, () => show(hatKey(row) === open ? null : rowsOf("").find(({ id }) => id === row.id)!))];
  });
}

function findTiles(rows: FindRow[], words: string, only: Kept, pictured: boolean): HTMLElement[] {
  return sortFinds(rows, findSort)
    .filter((row) => isWanted(row.have, only) && (!words || isIn(findSays(row), words)))
    .map((row) => thingTile(findThing(row), findKey(row) === open, pictured, () => show(findKey(row) === open ? null : row)));
}

/// The hats, trinkets and treasures a search finds among the Skylanders, so
/// the name of a level shows all that is hidden there.
function alsoFound(words: string): { count: number; parts: HTMLElement[] } {
  const hatRows = rowsOf(game);
  const finds = FIND_KINDS.map((kind) => ({ kind, rows: groupsOf(kind, game).flatMap(({ rows }) => rows) }));
  const hatsPictured = hatRows.some(({ picture }) => picture);
  const lists = [
    { name: t("Hats"), pictured: hatsPictured, tiles: hatTiles(hatRows, words, hatsPictured) },
    ...finds.map(({ kind, rows }) => {
      const pictured = rows.some(({ find }) => find.picture);
      return { name: FIND_WORDS[kind].name, pictured, tiles: findTiles(rows, words, kept, pictured) };
    }),
  ].filter(({ tiles }) => tiles.length > 0);
  const parts = lists.flatMap(({ name, pictured, tiles }) => [node("h2", "finds-h", name), gridOf(tiles, pictured)]);
  return { count: lists.reduce((sum, { tiles }) => sum + tiles.length, 0), parts: parts.length > 0 ? [...parts, whereCredit()] : [] };
}

/// Tiles in a grid the arrows move in, or lines while none has a picture.
function gridOf(tiles: HTMLElement[], pictured: boolean): HTMLElement {
  const grid = node("div", pictured ? "figs hats" : "hats hat-lines");
  grid.append(...tiles);
  roving(grid)(grid.querySelector<HTMLElement>('[aria-pressed="true"]') ?? (grid.firstElementChild as HTMLElement));
  return grid;
}

function drawHats(top: boolean): void {
  const at = stage.scrollTop;
  const { rows: all, counted, never } = hatsIn(hats, usedNow(), mineNow(), game);
  const words = plain(query);
  const pictured = [...all, ...never].some(({ picture }) => picture);
  const [shown, apart] = [hatTiles(all, words, pictured), hatTiles(never, words, pictured)];
  const head = stageHead(t("Hats"), words ? plural(shown.length + apart.length, "1 match", "{n} matches") : hatsCount(counted));
  if (all.length > 0) {
    const numbers = all.some(({ adds }) => adds.length > 0);
    head.append(
      select(t("Sort"), numbers ? HAT_SORTS : HAT_SORTS.slice(0, 3), hatSort, (next) => {
        hatSort = next;
        drawStage(true);
      })
    );
  }
  const parts: HTMLElement[] = [head];
  const { read_from: sources, hats: read, locked } = hats.hats;
  const none = !read.some(({ picture }) => picture);
  if (!words) {
    if (sources.length > 0) parts.push(hatsRead(sources, none));
    else if (none) parts.push(noHatPictures(locked));
  }
  const note = hatsNote(hats, game);
  if (note && all.length > 0) parts.push(node("p", "hats-note", note));
  if (shown.length > 0) parts.push(gridOf(shown, pictured));
  if (apart.length > 0) {
    const [title, note] = neverWords(mineNow(), game);
    parts.push(node("h2", "finds-h", title), node("p", "hats-note", note), gridOf(apart, pictured));
  }
  if (shown.length + apart.length > 0) parts.push(whereCredit());
  else if (words) parts.push(emptyState(t("No hats match \"{query}\"", { query }), t("Try a hat's name, a Skylander's, a level or a shop.")));
  else if (all.length > 0 && all.some(({ have }) => have === "unknown")) {
    const title = kept === "saved" ? t("Omoio can't tell which hats you've collected") : t("Omoio can't tell which hats you're missing");
    parts.push(emptyState(title, t("Omoio reads it from your saves in Trap Team, in Giants on PS3 and in Spyro's Adventure on Wii.")));
  } else if (all.length > 0 && kept === "saved") parts.push(emptyState(t("No hats collected yet"), t("Get one in the game. It shows here once the game has saved.")));
  else if (all.length > 0) parts.push(emptyState(t("No hat is missing"), t("There is nothing here you don't have.")));
  keepFocus(stage, () => stage.replaceChildren(...parts));
  stage.scrollTop = top ? 0 : at;
}

/// The trinkets or Legendary Treasures, by the game each is in.
function drawFinds(kind: FindKind, top: boolean): void {
  const at = stage.scrollTop;
  const groups = groupsOf(kind, game);
  const say = FIND_WORDS[kind];
  const all = groups.flatMap(({ rows }) => rows);
  const words = plain(query);
  // Without a save that tells, there is nothing to choose between.
  const only = canFilter(kind) ? kept : "all";
  const pictured = all.some(({ find }) => find.picture);
  const shown = groups.map((group) => ({ group, tiles: findTiles(group.rows, words, only, pictured) }));
  const count = shown.reduce((sum, { tiles }) => sum + tiles.length, 0);
  const head = stageHead(say.name, words ? plural(count, "1 match", "{n} matches") : findsCount(kind, groups));
  if (canFilter(kind)) {
    const sorts: [FindSort, string][] = [["have", kind === "treasure" ? t("Found first") : t("Collected first")], ["name", t("Name")], ...(kind === "trinket" ? [["worn", t("Worn by yours")] as [FindSort, string]] : [])];
    if (!sorts.some(([each]) => each === findSort)) findSort = "have";
    head.append(
      select(t("Sort"), sorts, findSort, (next) => {
        findSort = next;
        drawStage(true);
      })
    );
  }
  const parts: HTMLElement[] = [head];
  const sources = findSources(kind, hats.finds, game);
  const locked = findLocked(kind, hats.finds, game);
  if (!words) {
    if (sources.length > 0) parts.push(hatsRead(sources, all.length === 0));
    else if (all.length === 0) parts.push(noHatPictures(locked));
  }
  const note = (some: FindGroup[]) => {
    const said = findNote(kind, some);
    return said ? [node("p", "hats-note", said)] : [];
  };
  // A list cut down to some of them says at the top what it leaves unsaid.
  const each = groups.length > 1 && !words && only === "all";
  if (!each && !words) parts.push(...note(groups));
  for (const { group, tiles } of shown) {
    if (tiles.length === 0) continue;
    if (groups.length > 1) {
      const title = node("h2", "finds-h", GAMES[group.game]);
      if (each) title.append(node("small", "", findCount(group)));
      parts.push(title, ...(each ? note([group]) : []));
    }
    parts.push(gridOf(tiles, pictured));
  }
  if (count > 0) parts.push(whereCredit());
  else if (words) parts.push(emptyState(say.noMatch(query), say.search));
  else if (only === "saved") parts.push(emptyState(say.noneYet, t("Get one in the game. It shows here once the game has saved.")));
  else if (only === "not" && groups.some(({ had }) => had !== null)) parts.push(emptyState(say.noneMissing, t("There is nothing here you don't have.")));
  else if (only !== "all") parts.push(emptyState(say.cantTell, say.readFrom));
  keepFocus(stage, () => stage.replaceChildren(...parts));
  stage.scrollTop = top ? 0 : at;
}

const isFind = (of: Section): of is FindKind => of === "trinket" || of === "treasure";

/// Whether any of them is known to be had or missing.
function canFilter(kind: FindKind): boolean {
  return groupsOf(kind, game).some(({ rows }) => rows.some(({ have }) => have !== "unknown"));
}

/// How far the player is in each game, by what its saves tell.
function countsOf(of: SkylandersGame): Far[] {
  const to = (at: Section, had: number, all: number) => () => {
    game = of;
    section = at;
    kept = had < all ? "not" : "all";
    drawGames();
    drawRail();
    drawStage(true);
    (stage.querySelector<HTMLElement>('.fig[tabindex="0"]') ?? list.querySelector<HTMLElement>("[aria-current]"))?.focus();
  };
  const counts: Far[] = [];
  const add = (at: Section, name: string, had: number | null, all: number) => {
    if (had !== null && all > 0) counts.push({ name, had, all, open: to(at, had, all) });
  };
  const { counted } = hatsIn(hats, usedNow(), mineNow(), of);
  // With a save unread there may be more of them.
  if (hats.collected.some((each) => each.game === of && each.collected && each.whole)) add("hats", t("Hats"), hatsHad(counted), counted.length);
  for (const kind of FIND_KINDS) for (const { had, rows } of groupsOf(kind, of)) add(kind, FIND_WORDS[kind].name, had, rows.length);
  if (of === "trapteam") {
    const ids = (some: Entry[]) => new Set(some.map(({ villain }) => villain!.id)).size;
    const villains = entries.filter(({ villain }) => villain);
    add("villain", t("Villains"), ids(villains.filter(({ saved }) => saved)), ids(villains));
  }
  return counts;
}

/// On its own, since the saves are read after the figures are on the screen.
function drawFar(): void {
  const games = NEWEST_FIRST.filter((each) => collection?.games.includes(each) && (!game || each === game));
  const far = howFar(games.map((each) => ({ game: each, counts: countsOf(each) })));
  keepFocus(farSpot, () => farSpot.replaceChildren(...(far ? [far] : [])));
}

function drawRail(): void {
  const here = entries.filter(inGame);
  const { rows: listed, counted, never } = hatsIn(hats, usedNow(), mineNow(), game);
  const had = hatsHad(counted);
  const anyHats = listed.length + never.length > 0 || hats.hats.read_from.length > 0 || hats.hats.locked !== null;
  // A villain in two traps is one villain caught.
  const count = (of: Section): [string, number] => {
    const all = here.filter((entry) => entry.section.includes(of));
    const each = (some: Entry[]) => new Set(some.map((entry) => entry.villain?.id ?? entry.key)).size;
    return [`${each(all.filter((entry) => entry.saved))}/${each(all)}`, all.length];
  };
  const item = (of: Section, mark: HTMLElement | string, label: string) => {
    const [text, any] = count(of);
    if (any === 0 && of !== "every") return [];
    return [
      railItem(mark, label, text, of === section, () => {
        section = of;
        drawKept();
        drawStage(true);
      }),
    ];
  };
  const elements = [...ELEMENTS, ["kaos", "Kaos"] as const].flatMap(([id, label]) => item(id, symbol(id), label));
  const also = ALSO.flatMap(([kind, label]) => item(kind, kindMark(kind), label));
  const finds = FIND_KINDS.map((kind) => ({ kind, groups: groupsOf(kind, game) })).filter(
    ({ kind, groups }) => groups.length > 0 || findSources(kind, hats.finds, game).length > 0 || findLocked(kind, hats.finds, game) !== null
  );
  // Of more than one game only how many there are, as not every save tells.
  const farOf = (groups: FindGroup[]) => {
    const all = groups.reduce((sum, { rows }) => sum + rows.length, 0);
    return all === 0 ? "" : groups.length === 1 && groups[0].had !== null ? `${groups[0].had}/${all}` : String(all);
  };
  const isHere = section === "hats" ? anyHats : isFind(section) ? finds.some(({ kind }) => kind === section) : section === "every" || count(section)[1] > 0;
  if (!isHere) section = "every";
  drawKept();
  keepFocus(list, () =>
    list.replaceChildren(
      ...item("every", icon("layout-grid"), t("Every element")),
      ...(anyHats
        ? [
            railItem(HAT_ICON, t("Hats"), counted.length > 0 ? `${had === null ? "" : `${had}/`}${counted.length}` : "", section === "hats", () => {
              section = "hats";
              drawKept();
              drawStage(true);
            }),
          ]
        : []),
      ...finds.map(({ kind, groups }) =>
        railItem(FIND_ICONS[kind], FIND_WORDS[kind].name, farOf(groups), section === kind, () => {
          section = kind;
          drawKept();
          drawStage(true);
        })
      ),
      ...(elements.length > 0 ? [node("div", "rail-h", t("Elements")), ...elements] : []),
      ...(also.length > 0 ? [node("div", "rail-h", t("Also")), ...also] : [])
    )
  );
  stopInRail(list.querySelector<HTMLElement>("[aria-current]") ?? undefined);
}

/// `top` for another set of tiles, which starts from its first.
function drawStage(top: boolean): void {
  if (section === "hats") return drawHats(top);
  if (isFind(section)) return drawFinds(section, top);
  const at = stage.scrollTop;
  // A search from the first line looks through everything there is.
  const wide = query !== "" && section === "every";
  const here = entries.filter((entry) => inGame(entry) && (wide || entry.section.includes(section)));
  const words = plain(query);
  const shown = here
    .filter((entry) => (kept === "all" || entry.saved === (kept === "saved")) && (!words || [entry.name, ...entry.used.map((each) => each.nickname ?? "")].some((name) => plain(name).includes(words))))
    .sort(inOrder);
  const also = words && wide ? alsoFound(words) : null;

  const saved = here.filter((entry) => entry.saved).length;
  const seconds = here.flatMap((entry) => entry.used).reduce((sum, each) => sum + (each.seconds ?? 0), 0);
  const title = section === "every" ? "Skylanders" : (ELEMENT_NAMES.get(section as FigureElement) ?? ALSO.find(([kind]) => kind === section)![1]);
  // The Skylanders of the chosen game, whatever version of each was used.
  const count = section === "every" ? collection?.used.find((each) => each.game === game) : undefined;
  const said = words
    ? plural(shown.length + (also?.count ?? 0), "1 match", "{n} matches")
    : [here.length > 0 && (section === "villain" ? t("{n} of {all} caught", { n: saved, all: here.length }) : t("{n} of {all} saved", { n: saved, all: here.length })), count && t("{n} of {all} Skylanders used", { n: count.used, all: count.of }), seconds >= 60 && t("{time} played", { time: playTimeText(seconds) })].filter(Boolean).join(" · ");
  const head = stageHead(title, said);
  // A villain and a piece keep no level or time to sort by.
  if (here.length > 0 && (section === "every" || ELEMENT_NAMES.has(section as FigureElement))) {
    head.append(
      select(t("Sort"), SKYLANDER_SORTS, sort, (next) => {
        sort = next;
        drawStage(true);
      })
    );
  }

  head.append(addButton("small-btn"));

  const grid = node("div", "figs");
  grid.append(...shown.map(tile));
  const stopInGrid = roving(grid);
  stopInGrid(grid.querySelector<HTMLElement>('[aria-pressed="true"]') ?? (grid.firstElementChild as HTMLElement | null) ?? undefined);

  const best = here
    .filter((entry) => entry.used[0]?.seconds)
    .reduce<Entry | null>((most, entry) => (!most || entry.used[0].seconds! > most.used[0].seconds! ? entry : most), null);
  const parts: HTMLElement[] = [head];
  if (best && !words && kept !== "not" && best.used[0].seconds! >= 60) parts.push(hero(best));
  if (section === "every" && !words && kept === "all") {
    parts.push(farSpot);
    drawFar();
  }
  if (shown.length > 0) parts.push(grid);
  else if (also?.count) parts.push(...also.parts);
  else if (words) parts.push(emptyState(t("No Skylanders match \"{query}\"", { query }), section === "every" ? t("Try a different name.") : t("This looks only under {title}. Every element looks through them all.", { title })));
  else if (unread) parts.push(emptyState(t("Couldn't read your figures"), t("Go to another page and back to try again.")));
  else if (saved === 0 && kept !== "not") {
    const none = emptyState(t("No figures saved yet"), t("Open the portal menu in a Skylanders game and pick a character. Or add figure files you have."));
    none.append(addButton("btn"));
    parts.push(none);
  }
  else parts.push(emptyState(t("Every one is saved"), t("There is nothing here you don't have.")));
  if (shown.length > 0 && also) parts.push(...also.parts);
  keepFocus(stage, () => stage.replaceChildren(...parts));
  stage.scrollTop = top ? 0 : at;
}

/// The games to choose between, once it is known which are in the library.
function drawGames(): void {
  const mine = collection!.games;
  // With one game there is nothing to choose, and no way back from it.
  if (mine.length < 2 || (game && !mine.includes(game))) game = "";
  gameSpot.replaceChildren();
  if (mine.length < 2) return;
  gameSpot.append(
    select<SkylandersGame | "">(t("Game"), [["", t("Every game")], ...mine.map((each): [SkylandersGame, string] => [each, GAMES[each]])], game, (next) => {
      game = next;
      drawRail();
      drawStage(true);
    })
  );
}

/// Which of them to show. A villain is caught rather than saved, and a hat
/// the player has or not.
function drawKept(): void {
  const villains = section === "villain";
  const hat = section === "hats";
  const find = isFind(section) ? FIND_WORDS[section] : null;
  if (isFind(section) && !canFilter(section)) return keptSpot.replaceChildren();
  const made = segmented<Kept>(
    t("Show"),
    [
      ["all", t("All")],
      ["saved", find ? find.have : hat ? t("Have ## the hats you have") : villains ? t("Caught") : t("Saved ## the figures you have")],
      ["not", find ? find.havent : hat ? t("Missing ## the hats you don't have") : villains ? t("Not caught") : t("Not saved")],
    ],
    kept,
    (next) => {
      kept = next;
      drawStage(true);
    }
  );
  keepFocus(keptSpot, () => keptSpot.replaceChildren(made));
}

/// The figures are as they were, but a game may have started or ended since,
/// so whether the one in the drawer can be changed is asked again. Its button
/// stays until the answer is there.
function askAgain(): void {
  asking = "";
  const still = entries.find(({ key }) => key === open);
  const of = still && shownFile(still)?.file;
  if (still && of && change?.file === of) return void askChange(of, still);
  change = null;
  if (still) fillDrawer(still);
}

let asked = 0;
/// What the figures and the hats on the page were drawn from.
let figuresFrom = "";
let hatsFrom = "";

/// Read again each time the page comes up, since a game may have written to
/// a figure. What is on the screen stays until the answer is there, and also
/// after it when nothing has changed. The day is part of it, as the page says
/// "today".
async function arrived(): Promise<void> {
  const ask = ++asked;
  const reading = usedSkylanders().catch((): UsedSkylander[] => []);
  void readHats(ask, reading);
  const [found, used, villains] = await Promise.all([skylandersCollection().catch(() => null), reading, listVillains().catch((): Villain[] => [])]);
  if (ask !== asked) return;
  const from = JSON.stringify([found, used, villains, new Date().toDateString()]);
  if (from === figuresFrom) return askAgain();
  figuresFrom = from;
  unread = found === null;
  collection = found ?? { games: [], used: [], figures: [], pictures: {} };
  entries = readEntries(collection, used, villains);
  // A game may have started or ended.
  change = null;
  asking = "";
  drawGames();
  drawRail();
  drawStage(false);
  const still = opened();
  if (still) fillDrawer(still);
  else show(null);
}

/// On their own, since they can wait for a disc image on a drive that sleeps.
async function readHats(ask: number, reading: Promise<UsedSkylander[]>): Promise<void> {
  const inSaves = async () => collectedHats(await reading);
  const [read, finds, collected] = await Promise.all([skylanderHats().catch(() => NO_HATS), skylanderFinds().catch(() => NO_FINDS), inSaves().catch((): CollectedHats[] => [])]);
  if (ask !== asked) return;
  hats = { hats: read, collected, finds };
  // One read of a game gives them all.
  void readHatsByItself(() => [...new Map([...hats.hats.read_from, ...hats.finds.read_from].map((from) => [from.title_id, from])).values()]);
  const from = JSON.stringify(hats);
  if (from === hatsFrom) return;
  hatsFrom = from;
  // The figures come with them, once they are read.
  if (!collection) return;
  const things = section === "hats" || isFind(section);
  drawRail();
  // A search looks through them too.
  if (things || query) drawStage(false);
  else drawFar();
  if (isThing(open)) {
    const still = opened();
    if (still) fillDrawer(still);
    else show(null);
  }
}

const { root, head, list, stage, drawer } = place(
  "skylanders",
  "Skylanders",
  () => {
    // The figure may have been played since.
    told = null;
    void arrived();
  },
  () => show(null)
);
const stopInRail = roving(list);
const gameSpot = node("div", "rail-game");
const keptSpot = node("div", "");
const farSpot = node("div", "far-spot");
head.append(
  searchField(t("Search Skylanders"), (text) => {
    query = text;
    drawStage(true);
  }),
  gameSpot,
  keptSpot
);
drawKept();
onceRead(() => {
  // A picture read again keeps its name, and the page would take it for the
  // one it has.
  figuresFrom = hatsFrom = "";
  if (store.get().view === "skylanders") void arrived();
});

export const skylandersPlace = root;
