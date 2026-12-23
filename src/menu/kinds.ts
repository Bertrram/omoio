import { lines } from "../components/icons";

/// The icons for the figures that have no element, and for the villains, as
/// the portal menu and the Skylanders page both show them.
export const KIND_MARKS: Record<"trap" | "villain" | "vehicle" | "trophy" | "item" | "adventure", string> = {
  trap: lines("gem"),
  villain: lines("hexagon"),
  vehicle: lines("car"),
  trophy: lines("trophy"),
  item: lines("backpack"),
  adventure: lines("map"),
};
