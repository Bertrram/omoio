import type { Movement, SkylandersGame } from "../api";
import { list, locale, said, t } from "../language";
import { ELEMENT_NAMES } from "../menu/elements";
import { ADVENTURE_PACKS, chapterOf, placesOf, type Kind, type Place } from "./places.ts";
import { TUK } from "./hats.ts";

/// Where a hat, trinket or Legendary Treasure is found, in words.

/// One way to get it: the level it is in, and a sentence for each thing to
/// know, the one to go by first.
export interface Found {
  /// "Monster Marsh · Chapter 7". Null for what isn't in a level.
  level: string | null;
  lines: string[];
}

/// What the player's own copy says of it, in the game's language.
export interface GameSays {
  level?: string | null;
  /// Its own sentence, which names the level or the shop.
  where?: string | null;
}

const ZONES: Record<Movement, string> = {
  bounce: t("Bounce"),
  climb: t("Climb"),
  dig: t("Dig"),
  rocket: t("Rocket"),
  sneak: t("Sneak"),
  speed: t("Speed"),
  spin: t("Spin"),
  teleport: t("Teleport"),
};

function shopLine(shop: string | undefined, gold: string | null): string | null {
  if (!shop) return gold && t("It costs {gold}.", { gold });
  if (!gold) return t("Sold by {name}.", { name: shop });
  return shop === TUK ? t("Sold at {shop} for {gold}.", { shop, gold }) : t("Sold by {name} for {gold}.", { name: shop, gold });
}

function areaLine({ area, gate }: Place): string | null {
  const element = gate && list(gate.map((each) => ELEMENT_NAMES.get(each)!));
  if (area && element) return t("In {area}, behind the {element} gate.", { area, element });
  if (area) return t("In {area}.", { area });
  return element ? t("Behind the {element} gate.", { element }) : null;
}

function zoneLine({ zone, zoneName }: Place): string | null {
  if (!zone) return null;
  const move = ZONES[zone];
  return zoneName ? t("Finish {zone}, the {move} SWAP Zone.", { zone: zoneName, move }) : t("Finish the {move} SWAP Zone.", { move });
}

function questLines({ quest }: Place): (string | undefined)[] {
  if (!quest) return [];
  const { name, villain, giver, hatIn } = quest;
  return [t("The quest {name}: bring {villain}, in a trap, to {giver}.", { name, villain, giver }), hatIn && t("The hat is in {area}.", { area: hatIn })];
}

/// Every way to get it in that game. Where the game has its own sentence,
/// that one stands first and ours only add what it leaves out. Empty when
/// nothing is known for certain.
export function whereFound(kind: Kind, game: SkylandersGame, id: number, says: GameSays = {}): Found[] {
  const own = says.where?.trim();
  const found = placesOf(kind, game, id).map((place, at): Found => {
    const told = at === 0 ? own : undefined;
    const { level, price, rank, shop, after } = place;
    const gold = price === undefined ? null : t("{gold} gold", { gold: price.toLocaleString(locale) });
    const chapter = level && chapterOf(game, level);
    const lines = [
      told,
      !told && place.task && said(place.task),
      !told && place.figure && t("Put {figure} on the portal.", { figure: place.figure }),
      place.quests && t("Finish {n} of a Skylander's quests.", { n: place.quests }),
      place.arena && t("Win {arena}, one of Brock's arenas.", { arena: place.arena }),
      shopLine(told ? undefined : shop, gold),
      rank && (shop ? t("From Portal Master rank {n}.", { n: rank }) : t("Reach Portal Master rank {n}.", { n: rank })),
      areaLine(place),
      zoneLine(place),
      ...questLines(place),
      place.spot && said(place.spot),
      after && t("After chapter {n}.", { n: after }),
      level && ADVENTURE_PACKS.includes(level) && t("The level comes with the {level} Adventure Pack.", { level }),
    ].filter((line): line is string => !!line);
    return {
      level: !level || told ? null : [says.level || level, chapter && t("Chapter {n}", { n: chapter })].filter(Boolean).join(" · "),
      lines,
    };
  });
  return found.length === 0 && own ? [{ level: null, lines: [own] }] : found;
}

const namesIn = ({ level, area, shop, arena, zoneName, figure }: Place) => [level, area, shop, arena, zoneName, figure].filter((name): name is string => !!name);

/// The place in a word or two, for a tile: the shop, the level or the rank.
/// Of more than one, the first with a name that `fits` what is looked for.
export function placeName(kind: Kind, game: SkylandersGame, id: number, says: GameSays = {}, fits: (name: string) => boolean = () => true): string | null {
  const places = placesOf(kind, game, id);
  const place = places.find((each) => namesIn(each).some(fits)) ?? places[0];
  return place?.shop ?? says.level ?? place?.level ?? (place?.rank ? t("Rank {n} ## the Portal Master rank that gives it", { n: place.rank }) : (place?.figure ?? null));
}

/// The names of the places a player may search by. The player's copy can have
/// a level by another name than ours, so both are there.
export function placeWords(kind: Kind, game: SkylandersGame, id: number, says: GameSays = {}): string[] {
  return [...placesOf(kind, game, id).flatMap(namesIn), ...[says.level, says.where].filter((name): name is string => !!name)];
}
