import { whereCredit } from "../src/where/credit";
import { whereFound } from "../src/where/where";

/// The words made of the facts in src/where. The facts themselves are tested
/// in src/where/where.test.mjs.

const said = (...of: Parameters<typeof whereFound>) => whereFound(...of).map(({ level, lines }) => `${level ?? "-"}: ${lines.join(" ")}`);

const RIGHT: [string, string[], string[]][] = [
  ["a gate in an area", said("hat", "giants", 87), ["Junkyard Isles · Chapter 2: In Boiling Cavern, behind the Fire gate. Across the lava."]],
  ["a gate of two elements, in a level sold apart", said("hat", "swapforce", 126), ["Tower of Time: Behind the Water and Life gate. The level comes with the Tower of Time Adventure Pack."]],
  ["a zone with a name", said("hat", "swapforce", 115), ["Winter Keep: Finish Wind Whipped!, the Speed SWAP Zone."]],
  ["a zone without", said("treasure", "swapforce", 2030730108), ["Boney Islands: Finish the Dig SWAP Zone."]],
  ["a shop that asks for a rank", said("hat", "swapforce", 131), ["Woodburrow: Sold at Tuk's Emporium for 9,500 gold. From Portal Master rank 80."]],
  ["a shop without a known price", said("hat", "giants", 4), ["The Dread-Yacht: Sold by Hatterson. The shop opens once the treasure from Kaos' Kastle is on the ship."]],
  ["a rank that gives it", said("trinket", "trapteam", 0), ["-: Reach Portal Master rank 26."]],
  ["a quest", said("hat", "trapteam", 195), ["Time Town · Chapter 12: The quest Diorama Drama: bring Dr. Krankcase, in a trap, to Leyland. The hat is in Wayward Cog Storage."]],
  ["an arena", said("hat", "trapteam", 224), ["Skylanders Academy: Win Dreamquake, one of Brock's arenas."]],
  ["a figure", said("hat", "superchargers", 154), ["-: Put Kickoff Countdown on the portal."]],
  ["a Skylander's quests", said("hat", "giants", 95), ["-: Finish 6 of a Skylander's quests."]],
  [
    "two ways",
    said("hat", "trapteam", 215),
    [
      "Soda Springs · Chapter 1: In Secret Ingredients. Behind Traptanium crystals, which only a Trap Master breaks.",
      "Skylanders Academy: Sold by Auric for 500 gold. After chapter 13.",
    ],
  ],
  ["nothing known", said("hat", "spyro", 9), []],
  ["the level as the player's copy has it", said("treasure", "trapteam", 311, { level: "Sumpf" }), ["Sumpf · Chapter 7: In The Misty Marshes. Push the blocks off to the right and jump across them."]],
  ["the game's own sentence, and what it leaves out", said("hat", "swapforce", 131, { where: "Buy it at Tuk's." }), ["-: Buy it at Tuk's. It costs 9,500 gold. From Portal Master rank 80."]],
  ["the game's own sentence in place of ours", said("hat", "superchargers", 279, { where: "Win at Skystones." }), ["-: Win at Skystones."]],
  ["the game's own sentence where we have none", said("hat", "spyro", 9, { where: "In a level." }), ["-: In a level."]],
];

export async function wordsOnWhere(): Promise<void> {
  for (const [what, got, right] of RIGHT) {
    if (got.join("|") !== right.join("|")) throw new Error(`${what}: ${got.join("|")}`);
  }
  const credit = whereCredit();
  const links = [...credit.querySelectorAll("button")].map((link) => link.textContent).join();
  if (links !== "darkSpyro,Skylanders Wiki on Fandom,CC BY-SA 3.0,GamesRadar") throw new Error(links);
}
