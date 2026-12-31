/// The vehicles, by what they drive on.

import { t } from "../language";
import { at, pictureNamed, pressed, renderVehicle, tab, tabs } from "../portal";
import { image, node, svg } from "./dom";
import { BADGES, MARKS, TERRAIN_VEHICLES, type Entry } from "./figureWords";
import { calledIn, characterIn, driverOn, isOn, nameOfId, partnerOf, slotOf, superCharged, terrainOf, vehiclesOn } from "./onPortal";
import { cornerFace, emblem, lock, pictureOf, starMark, terrainShape, tintOf } from "./pieces";
import { garageColumns, onTiles, variantOf } from "./rows";

// ---- the garage ----

/// SuperChargers' vehicles as a garage: a column to each terrain, so Land,
/// Sea and Sky tell apart at a glance as the tray's elements do, what drives
/// now above them, and the vehicle picked beside. Each column scrolls on its
/// own, so the other two stay in view.
export function renderGarage(): HTMLElement {
  const body = node("div", "portal-body portal-tray portal-garage");
  const entries = tabs[tab]?.entries ?? [];
  const main = node("div", "portal-garage-main");
  const columns = node("div", "portal-garage-columns");
  let index = 0;
  for (const column of garageColumns(entries)) {
    const shown = node("div", `portal-garage-column tint-${column.terrain ?? "none"}`);
    shown.dataset.scroll = column.label;
    const head = node("div", "portal-garage-column-head");
    const name = node("div", "portal-tray-column-name");
    if (column.terrain) terrainShape(name, column.terrain);
    name.append(column.label);
    const saved = column.entries.filter((entry) => entry.figure).length;
    const all = column.entries.length;
    head.append(name, node("div", saved === all ? "portal-tray-column-n full" : "portal-tray-column-n", t("{saved} of {all} saved", { saved, all })));
    shown.appendChild(head);
    // A vehicle's variants follow it in one group, set in under it.
    let group: HTMLElement | null = null;
    let groupOf: number | null = null;
    for (const entry of column.entries) {
      const id = entry.offer?.id ?? null;
      if (!group || id !== groupOf) {
        group = node("div", "portal-car-group");
        shown.appendChild(group);
        groupOf = id;
      }
      group.appendChild(vehicleTile(entry, index, group.childElementCount > 0));
      index += 1;
    }
    columns.appendChild(shown);
  }
  main.append(renderGarageStatus(), columns);
  body.append(main, renderVehicle(entries[at]));
  return body;
}

/// One vehicle in its column: its picture with its driver's face in the
/// corner, its name, and whether it is on the portal, saved or new.
function vehicleTile(entry: Entry, index: number, variant: boolean): HTMLElement {
  const on = isOn(entry);
  const charged = on && superCharged().some((pair) => pair.vehicle === slotOf(entry));
  const tile = node(
    "button",
    `portal-car${onTiles() && index === at ? " sel" : ""}${on ? " on" : ""}${variant ? " variant" : ""}`
  );
  const driver = partnerOf(entry);
  const driverName = driver == null ? null : nameOfId(driver);
  const terrain = terrainOf(entry);
  const state = charged ? t("SuperCharged") : on ? t("On the portal") : entry.figure ? t("Saved ## a vehicle, crystal or Sensei you have") : t("New ## a vehicle");
  tile.setAttribute(
    "aria-label",
    [entry.name, terrain && TERRAIN_VEHICLES[terrain], driverName && t("{name} SuperCharges it", { name: driverName }), state]
      .filter(Boolean)
      .join(", ")
  );
  const art = node("span", `portal-car-art ${tintOf(entry.element, entry.kind)}`);
  const source = pictureOf(entry.offer?.id ?? entry.figure?.id, variantOf(entry));
  if (source) art.appendChild(image(source));
  else emblem(art, entry.element, entry.kind);
  if (driver != null) art.appendChild(cornerFace(driver, "portal-car-face"));
  if (entry.figure?.favourite) art.appendChild(starMark());
  const line = node("span", `portal-car-state ${charged ? "charged" : on ? "on" : entry.figure ? "saved" : "new"}`);
  if (charged) line.innerHTML = svg(MARKS.supercharged);
  else if (on) line.innerHTML = svg(BADGES.on[1]);
  else if (entry.figure) line.innerHTML = svg(BADGES.saved[1]);
  else line.innerHTML = svg(BADGES.new[1]);
  line.append(charged ? t("SuperCharged") : on ? t("On the portal") : entry.figure ? t("Saved ## a vehicle, crystal or Sensei you have") : t("New ## a vehicle"));
  const words = node("span", "portal-car-words");
  words.append(node("span", "portal-car-name", entry.name), line);
  tile.append(art, words);
  lock(tile, entry);
  pressed(tile, index);
  return tile;
}

/// What drives now, above the garage: the vehicle on the portal and who is
/// at its wheel, or that none is on.
function renderGarageStatus(): HTMLElement {
  const status = node("div", "portal-garage-status");
  const art = node("span", "portal-garage-status-art");
  const words = node("div", "portal-garage-status-words");
  const vehicle = vehiclesOn()[0];
  if (!vehicle) {
    art.innerHTML = svg(MARKS.vehicle);
    words.append(node("b", "", t("No vehicle on the portal")), node("span", "", t("The game uses one vehicle at a time.")));
  } else {
    const face = pictureNamed(vehicle.name)[0];
    if (face) art.appendChild(image(face));
    else art.innerHTML = svg(MARKS.vehicle);
    const pair = superCharged().find((each) => each.vehicle === vehicle.slot);
    const partner = characterIn(vehicle.slot)?.partner;
    const partnerName = partner == null ? null : nameOfId(partner);
    if (pair) {
      status.classList.add("charged");
      words.append(node("b", "", t("{name} is SuperCharged", { name: calledIn(vehicle.slot) })), node("span", "", t("{name} is driving it.", { name: calledIn(pair.driver) })));
    } else if (!driverOn()) {
      status.classList.add("alone");
      words.append(
        node("b", "", t("{name} needs a driver", { name: calledIn(vehicle.slot) })),
        node("span", "", partnerName ? t("Put a Skylander on. {name} would SuperCharge it.", { name: partnerName }) : t("Put a Skylander on to drive it."))
      );
    } else {
      words.append(
        node("b", "", t("{name} is on the portal", { name: calledIn(vehicle.slot) })),
        node("span", "", partnerName ? t("{name} would SuperCharge it.", { name: partnerName }) : t("A Skylander on the portal drives it."))
      );
    }
  }
  status.append(art, words);
  return status;
}
