/// The Senseis tab.

import { t } from "../language";
import { at, offers, pressed, tab, tabs } from "../portal";
import { patchBox } from "./crystals";
import { image, node, svg } from "./dom";
import { ELEMENT_NAMES } from "./elements";
import { BADGES, BATTLE_CLASSES, CLASSES, type Entry } from "./figureWords";
import { battleOf, calledIn, classMark, classOf, filled, isOn } from "./onPortal";
import { battlePart, elementPart, emblem, lock, mark, pictureOf, starMark, tintOf } from "./pieces";
import { onTiles, senseiColumns, variantOf } from "./rows";
import { textSize } from "./text";
import { cardHead } from "./villainTray";

/// How many classes sit side by side in the Senseis tab. Eleven columns in
/// one row would each be too narrow to read from a sofa, so they go in rows
/// of six, or five with larger text, and the last place shows the Senseis on
/// the portal.
export const band = () => (textSize === "standard" ? 6 : 5);

/// Imaginators' Senseis, a column to each battle class, so "I need a
/// Knight" takes one look, and the Sensei picked beside.
export function renderSenseis(): HTMLElement {
  const body = node("div", "portal-body portal-tray portal-dojo");
  const entries = tabs[tab]?.entries ?? [];
  const main = node("div", "portal-tray-main portal-dojo-main");
  main.dataset.scroll = "senseis";
  const box = patchBox();
  if (box) main.appendChild(box);
  const classes = node("div", "portal-dojo-classes");
  classes.style.setProperty("--band", String(band()));
  let index = 0;
  for (const column of senseiColumns(entries)) {
    const shown = node("div", `portal-dojo-class${column.battle === "kaos" ? " tint-kaos" : ""}`);
    const head = node("div", "portal-dojo-class-head");
    if (column.battle) head.appendChild(battlePart(column.battle));
    else head.append(t("Other"));
    shown.appendChild(head);
    for (const entry of column.entries) shown.appendChild(senseiTile(entry, index++));
    classes.appendChild(shown);
  }
  classes.appendChild(renderDojoStatus());
  main.appendChild(classes);
  body.append(main, renderSensei(entries[at]));
  return body;
}

/// One Sensei in its class's column: its picture, a mark when it is a
/// villain, its name and its element.
function senseiTile(entry: Entry, index: number): HTMLElement {
  const on = isOn(entry);
  const tile = node("button", `portal-sensei${onTiles() && index === at ? " sel" : ""}${on ? " on" : ""}`);
  const element = entry.element ? (ELEMENT_NAMES.get(entry.element) ?? "") : "";
  const battle = battleOf(entry);
  const villain = classOf(entry) === "villain_sensei";
  const state = on ? t("On the portal") : entry.figure ? t("Saved ## a vehicle, crystal or Sensei you have") : t("New");
  // Kaos's class and element are both his own, said once.
  const kind = [element, battle && battle !== entry.element ? BATTLE_CLASSES[battle].words : "", villain ? t("Villain Sensei") : t("Sensei")];
  tile.setAttribute("aria-label", [entry.name, kind.filter(Boolean).join(", "), state].join(", "));
  const art = node("span", `portal-car-art ${tintOf(entry.element, entry.kind)}`);
  const source = pictureOf(entry.offer?.id ?? entry.figure?.id, variantOf(entry));
  if (source) art.appendChild(image(source));
  else emblem(art, entry.element, entry.kind);
  if (villain) {
    const horns = node("span", "portal-sensei-villain");
    horns.innerHTML = svg(CLASSES.villain_sensei.shape!);
    art.appendChild(horns);
  }
  if (entry.figure) {
    const kept = node("span", "portal-sensei-saved");
    kept.innerHTML = svg(BADGES.saved[1]);
    art.appendChild(kept);
  }
  if (entry.figure?.favourite) art.appendChild(starMark());
  const words = node("span", "portal-car-words");
  const line = node("span", `portal-sensei-element ${tintOf(entry.element, entry.kind)}`);
  emblem(line, entry.element, null);
  line.append(element);
  words.append(node("span", "portal-car-name", entry.name), line);
  tile.append(art, words);
  lock(tile, entry);
  pressed(tile, index);
  return tile;
}

/// The Senseis on the portal now, in the place after the last class.
function renderDojoStatus(): HTMLElement {
  const status = node("div", "portal-dojo-status");
  const on = filled().filter((figure) =>
    offers.some((offer) => offer.name === figure.name && (offer.class === "sensei" || offer.class === "villain_sensei"))
  );
  status.appendChild(node("div", "portal-label", t("On the portal")));
  if (on.length === 0) {
    status.append(node("b", "", t("No Sensei")), node("span", "", t("A Sensei opens its element's realms on the map.")));
    return status;
  }
  for (const figure of on) {
    const known = offers.find((offer) => offer.name === figure.name);
    const row = node("span", "portal-dojo-on");
    row.append(mark(known?.element ?? null, known?.kind ?? null, pictureOf(known?.id, known?.variant)), calledIn(figure.slot));
    status.appendChild(row);
  }
  return status;
}

/// What a Sensei does besides being played, a line to each thing. Its
/// element's Sensei Realms on the map open to a Sensei of that element
/// only (Activision's "Skylanders Imaginators Gameplay FAQ", question 1).
/// Adding one teaches the Imaginators of its class one of their four Secret
/// Techniques, its class's Sensei Shrine gives it Sky-Chi, its super move,
/// and each new Sensei raises the level the Imaginators can reach by one
/// (the Skylanders wiki's "Battle Classes", "Sky-Chi" and "Imaginators").
/// Kaos has a class of his own and no Shrine. Crash and Cortex open
/// Thumpin' Wumpa Islands (the wiki's "Senseis"). All read 7 October 2026.
function senseiDoes(entry: Entry): string[] {
  const battle = battleOf(entry);
  const element = entry.element && entry.element !== "kaos" ? ELEMENT_NAMES.get(entry.element) : null;
  const lines: string[] = [];
  if (element) lines.push(t("Opens the {element} Sensei Realms on the map", { element }));
  if (battle && battle !== "kaos") {
    const words = BATTLE_CLASSES[battle].words;
    lines.push(t("Teaches {class} Imaginators a Secret Technique", { class: words }));
    lines.push(t("Learns Sky-Chi at the {class} Sensei Shrine", { class: words }));
  }
  lines.push(t("The first time on, your Imaginators can go up one more level"));
  const id = entry.offer?.id ?? entry.figure?.id;
  if (id === 630 || id === 631) lines.push(t("Opens Thumpin' Wumpa Islands"));
  return lines;
}

/// The Sensei picked: its element and class, what it does in the game, and
/// whether its figure is saved and on the portal.
function renderSensei(entry: Entry | undefined): HTMLElement {
  const card = node("div", `portal-villain-card portal-car-card ${tintOf(entry?.element ?? null, entry?.kind ?? null)}`);
  if (!entry) return card;
  const art = node("div", "portal-villain-card-art");
  const source = pictureOf(entry.offer?.id ?? entry.figure?.id, variantOf(entry));
  if (source) art.appendChild(image(source));
  else emblem(art, entry.element, entry.kind);
  const line = node("div", "portal-kind");
  if (entry.element) line.appendChild(elementPart(entry.element));
  // Kaos's element and class are both his own, and saying so twice says
  // nothing more.
  const battle = battleOf(entry);
  if (battle && battle !== entry.element) line.appendChild(battlePart(battle));
  const kind = classOf(entry);
  if (kind) {
    const named = node("span", `portal-class ${kind}`);
    const shape = classMark(kind);
    if (shape) named.appendChild(shape);
    named.append(CLASSES[kind].words);
    line.appendChild(named);
  }
  card.append(cardHead(art, entry.name, line));
  card.appendChild(node("div", "portal-label", t("What it does")));
  const does = node("ul", "portal-does");
  for (const words of senseiDoes(entry)) does.appendChild(node("li", "", words));
  card.appendChild(does);
  card.appendChild(node("div", "portal-label", t("This figure")));
  const kept = node("div", `portal-car-kept ${entry.figure ? "saved" : "new"}`);
  kept.innerHTML = svg(entry.figure ? BADGES.saved[1] : BADGES.new[1]);
  kept.append(entry.figure ? t("Saved, keeps its levels") : t("New, made the first time it goes on"));
  card.appendChild(kept);
  if (isOn(entry)) {
    const state = node("div", "portal-car-kept on");
    state.innerHTML = svg(BADGES.on[1]);
    state.append(BADGES.on[0]);
    card.appendChild(state);
  }
  return card;
}
