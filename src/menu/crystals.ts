/// The Creation Crystals tab, and why the game may turn one away.

import { plural, t } from "../language";
import { asking, at, made, pressed, tab, tabs } from "../portal";
import { image, node, svg } from "./dom";
import { ELEMENT_NAMES } from "./elements";
import { BADGES, type Entry } from "./figureWords";
import { named } from "./input";
import { NOTICE_SHAPES } from "./notices";
import { casingOf, isOn } from "./onPortal";
import { artless, casingWords, elementPart, emblem, lock, nameUnder, picture, pictureOf, tintOf } from "./pieces";
import { crystalRows, onTiles, variantOf } from "./rows";
import { cardHead } from "./villainTray";

// ---- Imaginators: Creation Crystals and Senseis ----

/// What the game does when a Sensei or a crystal made now goes on, when the
/// Signature Patch isn't on in it, and what to do: a box over the crystals
/// and the Senseis, and the same words as the notice when one is tried.
export function patchWords(): { title: string; detail: string } | null {
  const pack = made?.pack || t("Signature Patch");
  switch (made?.check) {
    case "not_downloaded":
      return {
        title: t("Cemu's packs aren't here yet"),
        detail: t("Imaginators checks a factory signature that the Senseis and crystals Omoio makes can't carry. Cemu's {pack}, one of its community packs, takes that check away. {button} on a new Sensei or crystal gets them.", { pack, button: named("South") }),
      };
    case "missing":
      return {
        title: t("Cemu's packs have no {pack}", { pack }),
        detail: t("Imaginators won't take a Sensei or crystal Omoio makes without it. Download the packs again in this game's Community packs in Omoio, then start the game again."),
      };
    case "off":
      return {
        title: t("The {pack} is off", { pack }),
        detail: t("Imaginators won't take a Sensei or crystal Omoio makes without it. Turn it on in this game's Community packs in Omoio, then start the game again."),
      };
    case "next_start":
      return {
        title: t("The {pack} counts from the next start", { pack }),
        detail: t("Close the game and start it again, then make Senseis and crystals here."),
      };
    case "never":
      return {
        title: t("Imaginators might turn this one away"),
        detail: t("Senseis and Creation Crystals made in an emulator don't work in the PS3 version. The game checks for a factory signature only real figures have."),
      };
    default:
      return null;
  }
}

export function patchBox(): HTMLElement | null {
  const words = patchWords();
  if (!words) return null;
  const box = node("div", "portal-patch");
  box.innerHTML = svg(NOTICE_SHAPES.problem);
  const text = node("div", "portal-patch-words");
  text.append(node("b", "", words.title), node("span", "", words.detail));
  box.appendChild(text);
  return box;
}

/// Imaginators' Creation Crystals: the user's own first, each holding the
/// Imaginator made in it, the one used last first; then a row of blank
/// crystals to each element, a tile to each casing; and the crystal picked
/// beside. A blank one always makes a new crystal in a new file, since a
/// crystal keeps its Imaginator for good: "There are no options to reset a
/// Creation Crystal or change a Battle Class" (Activision's "Skylanders
/// Imaginators Toy FAQ", read 7 October 2026).
export function renderCrystals(): HTMLElement {
  const body = node("div", "portal-body portal-tray portal-crystals");
  const entries = tabs[tab]?.entries ?? [];
  const main = node("div", "portal-tray-main portal-shelf-main");
  main.dataset.scroll = "crystals";
  const saved = entries.filter((each) => !each.fresh);
  const yours = node("div", "portal-shelf-head");
  yours.append(
    node("b", "", t("Your Imaginators")),
    node("span", "", saved.length === 0 ? t("None yet. Pick a blank crystal below to make one.") : plural(saved.length, "1 crystal", "{n} crystals"))
  );
  main.appendChild(yours);
  if (saved.length > 0) {
    const shelf = node("div", "portal-shelf portal-figures");
    saved.forEach((entry, index) => shelf.appendChild(crystalTile(entry, index)));
    main.appendChild(shelf);
  }
  const blank = node("div", "portal-shelf-head");
  blank.append(node("b", "", t("Blank crystals")), node("span", "", t("Each one makes a new crystal in a new file.")));
  main.appendChild(blank);
  const box = patchBox();
  if (box) main.appendChild(box);
  const forge = node("div", "portal-forge");
  if (entries.length === saved.length) forge.appendChild(node("div", "portal-quiet", asking ? t("Getting the characters…") : t("None to make here.")));
  let index = saved.length;
  for (const row of crystalRows(entries)) {
    if (!row.element) continue;
    const line = node("div", `portal-forge-row tint-${row.element}`);
    const label = node("div", "portal-forge-element");
    emblem(label, row.element, null);
    label.append(ELEMENT_NAMES.get(row.element) ?? "");
    line.appendChild(label);
    for (const entry of row.entries) line.appendChild(blankTile(entry, index++));
    forge.appendChild(line);
  }
  main.appendChild(forge);
  body.append(main, renderCrystal(entries[at]));
  return body;
}

/// One of the user's crystals: its picture, its file's name, and the
/// element of the Imaginator in it. Omoio doesn't read the Imaginator's own
/// name out of the crystal.
function crystalTile(entry: Entry, index: number): HTMLElement {
  const on = isOn(entry);
  const tile = node("button", `portal-item${onTiles() && index === at ? " sel" : ""}${on ? " on" : ""}`);
  const element = entry.element ? ELEMENT_NAMES.get(entry.element) : null;
  tile.setAttribute("aria-label", [entry.name, element && t("{element} Imaginator", { element }), on ? t("On the portal") : t("Saved ## a vehicle, crystal or Sensei you have")].filter(Boolean).join(", "));
  tile.append(picture(entry, on ? "on" : null), nameUnder(entry));
  pressed(tile, index);
  return tile;
}

/// A blank crystal of one casing, in its element's row.
function blankTile(entry: Entry, index: number): HTMLElement {
  const tile = node("button", `portal-blank${onTiles() && index === at ? " sel" : ""}`);
  const element = (entry.element && ELEMENT_NAMES.get(entry.element)) ?? "";
  tile.setAttribute("aria-label", t("New {element} crystal, {casing}", { element, casing: casingWords(entry) }));
  const art = node("span", `portal-blank-art ${tintOf(entry.element, entry.kind)}`);
  const source = pictureOf(entry.offer?.id, entry.offer?.variant);
  if (source) art.appendChild(image(source));
  else artless(art, entry);
  const words = node("span", "portal-car-words");
  const state = node("span", "portal-car-state new");
  state.innerHTML = svg(BADGES.new[1]);
  state.append(t("New"));
  words.append(node("span", "portal-car-name", casingWords(entry)), state);
  tile.append(art, words);
  lock(tile, entry);
  pressed(tile, index);
  return tile;
}

/// The crystal picked: a blank one says what happens when it goes on, one
/// of the user's that it keeps its Imaginator.
function renderCrystal(entry: Entry | undefined): HTMLElement {
  const card = node("div", `portal-villain-card portal-car-card ${tintOf(entry?.element ?? null, "crystal")}`);
  if (!entry) return card;
  const element = entry.element ? (ELEMENT_NAMES.get(entry.element) ?? "") : "";
  const art = node("div", "portal-villain-card-art");
  const source = pictureOf(entry.offer?.id ?? entry.figure?.id, variantOf(entry));
  if (source) art.appendChild(image(source));
  else artless(art, entry);
  const line = node("div", "portal-kind");
  if (entry.element) line.appendChild(elementPart(entry.element, entry.fresh ? element : t("{element} Imaginator", { element })));
  if (casingOf(entry)) line.appendChild(node("span", "portal-casing", casingWords(entry)));
  card.append(cardHead(art, entry.fresh ? t("New {element} crystal", { element }) : entry.name, line));
  if (entry.fresh) {
    card.appendChild(node("div", "portal-label", t("When it goes on")));
    card.appendChild(node("p", "portal-card-note", t("The game asks you to make an Imaginator in it. Its battle class is picked then, and stays for good.")));
    card.appendChild(node("div", "portal-label", t("This figure")));
    const kept = node("div", "portal-car-kept new");
    kept.innerHTML = svg(BADGES.new[1]);
    kept.append(t("A new crystal in a new file"));
    card.append(kept, node("p", "portal-villain-note", t("Your other crystals stay as they are.")));
    return card;
  }
  card.appendChild(node("div", "portal-label", t("This figure")));
  const kept = node("div", "portal-car-kept saved");
  kept.innerHTML = svg(BADGES.saved[1]);
  kept.append(t("Saved, keeps its Imaginator"));
  card.appendChild(kept);
  if (isOn(entry)) {
    const state = node("div", "portal-car-kept on");
    state.innerHTML = svg(BADGES.on[1]);
    state.append(BADGES.on[0]);
    card.appendChild(state);
  }
  return card;
}
