import type { FigureElement } from "../api";

/// The Skylanders elements as the portal menu and the Skylanders page both
/// show them: in one order, with one name and one drawing each. Their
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

/// Omoio's own drawing for each element, and for a figure without one and a
/// Creation Crystal. Used until Omoio has read the game's own symbols out of
/// the game, and for an element that game doesn't have. A child who can't
/// read yet goes by the shape and colour, which the games use too.
export const ELEMENT_MARKS: Record<string, string> = {
  air: `<path d="M3 8h11a3 3 0 1 0-3-3M3 12h15a3 3 0 1 1-3 3M3 16h8" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>`,
  earth: `<path d="M2 20 9 8l4 6 3-4 6 10z" fill="currentColor"/>`,
  fire: `<path d="M12 2c1 4 6 6.5 6 12a6 6 0 0 1-12 0c0-2.6 1.3-4 2.5-5 0 2 .8 3.3 2 3.8C10 9 10.8 5 12 2z" fill="currentColor"/>`,
  water: `<path d="M12 2.5c3.5 5 6.5 8.4 6.5 12a6.5 6.5 0 0 1-13 0c0-3.6 3-7 6.5-12z" fill="currentColor"/>`,
  life: `<path d="M4 20C4 11 9 4 20 4c0 11-7 16-16 16zM4 20l9-9" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"/>`,
  undead: `<path fill-rule="evenodd" d="M12 2.5a8 8 0 0 0-8 8c0 2.8 1.3 4.6 3.2 5.7V20a1 1 0 0 0 1 1h7.6a1 1 0 0 0 1-1v-3.8c1.9-1.1 3.2-2.9 3.2-5.7a8 8 0 0 0-8-8zM9 9.5a1.8 1.8 0 1 0 0 3.6 1.8 1.8 0 0 0 0-3.6zm6 0a1.8 1.8 0 1 0 0 3.6 1.8 1.8 0 0 0 0-3.6z" fill="currentColor"/>`,
  magic: `<path d="m12 2 2.6 6.6 7.1.5-5.5 4.6 1.8 6.9L12 16.8l-6 3.8 1.8-6.9-5.5-4.6 7.1-.5z" fill="currentColor"/>`,
  tech: `<circle cx="12" cy="12" r="4.5" fill="none" stroke="currentColor" stroke-width="2.5"/><path d="M12 2v4M12 18v4M2 12h4M18 12h4M4.9 4.9l2.8 2.8M16.3 16.3l2.8 2.8M4.9 19.1l2.8-2.8M16.3 7.7l2.8-2.8" stroke="currentColor" stroke-width="2.5" stroke-linecap="round"/>`,
  light: `<path d="M12 6.2a5.8 5.8 0 1 1 0 11.6a5.8 5.8 0 1 1 0-11.6ZM10.05 5.69L12.00 0.70L13.95 5.69ZM15.08 6.16L19.99 4.01L17.84 8.92ZM18.31 10.05L23.30 12.00L18.31 13.95ZM17.84 15.08L19.99 19.99L15.08 17.84ZM13.95 18.31L12.00 23.30L10.05 18.31ZM8.92 17.84L4.01 19.99L6.16 15.08ZM5.69 13.95L0.70 12.00L5.69 10.05ZM6.16 8.92L4.01 4.01L8.92 6.16Z" fill="currentColor"/>`,
  dark: `<path d="M14.6 2.4A10 10 0 1 0 21.8 16.6A8.3 8.3 0 0 1 14.6 2.4Z" fill="currentColor"/>`,
  // Kaos's own element in Imaginators, as a spiral.
  kaos: `<path d="M10.5 12a1.5 1.5 0 0 1 3 0 3 3 0 0 1-6 0 4.5 4.5 0 0 1 9 0 6 6 0 0 1-12 0 7.5 7.5 0 0 1 15 0" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>`,
  figure: `<circle cx="12" cy="8" r="4" fill="currentColor"/><path d="M4 21a8 8 0 0 1 16 0z" fill="currentColor"/>`,
  // A cut gem.
  crystal: `<path d="M7 3h10l4.5 6L12 21.5 2.5 9z" fill="currentColor" opacity=".35"/><path d="M7 3h10l4.5 6L12 21.5 2.5 9zM2.5 9h19M9.2 3 7.8 9 12 21.5 16.2 9 14.8 3" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"/>`,
};
