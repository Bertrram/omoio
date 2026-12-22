import type { FigureElement } from "../api";
import { lines } from "../components/icons";

/// The Skylanders elements as the portal menu and the Skylanders page both
/// show them: in one order, with one name and one icon each. Their
/// colours are the `tint-` classes in elements.css.

export const ELEMENTS: [FigureElement, string][] = [
  ["air", "Air"],
  ["earth", "Earth"],
  ["fire", "Fire"],
  ["water", "Water"],
  ["life", "Life"],
  ["undead", "Undead"],
  ["magic", "Magic"],
  ["tech", "Tech"],
  ["light", "Light"],
  ["dark", "Dark"],
];

/// Kaos is an element of his own in Imaginators, held by the Kaos Sensei
/// alone, so he has no tab of it: he is under Senseis.
export const ELEMENT_NAMES = new Map<FigureElement, string>([...ELEMENTS, ["kaos", "Kaos"]]);

/// The icon for each element, and for a figure without one and a
/// Creation Crystal. Used until Omoio has read the game's own symbols out of
/// the game, and for an element that game doesn't have. A child who can't
/// read yet goes by the shape and colour, which the games use too.
export const ELEMENT_MARKS: Record<string, string> = {
  air: lines("wind"),
  earth: lines("mountain"),
  fire: lines("flame"),
  water: lines("droplet"),
  life: lines("leaf"),
  undead: lines("skull"),
  magic: lines("sparkles"),
  tech: lines("cog"),
  light: lines("sun"),
  dark: lines("moon"),
  kaos: lines("crown"),
  figure: lines("user-round"),
  crystal: lines("wand-sparkles"),
};
