import { usedSkylanders, type UsedSkylander } from "../api";
import { playTimeText } from "../playTime";
import {
  NO_SKYLANDERS,
  SKYLANDER_SORTS,
  skylanderElement,
  skylanderPicture,
  sortSkylanders,
  type SkylanderSort,
} from "../skylanders";
import { store } from "../state";
import { chips, emptyState, type View } from "./view";

let sort: SkylanderSort = "time";

function cell(className: string, text: string): HTMLElement {
  const made = document.createElement("span");
  made.className = className;
  made.textContent = text;
  return made;
}

function line(figure: UsedSkylander, selected: boolean): HTMLElement {
  const row = document.createElement("button");
  row.className = `sky-row${selected ? " on" : ""}`;
  row.append(
    skylanderPicture(figure),
    cell("sky-name", figure.name),
    skylanderElement(figure),
    cell("sky-fact", figure.level === null ? "" : `Level ${figure.level}`),
    cell("sky-fact", figure.seconds === null ? "" : playTimeText(figure.seconds))
  );
  row.onclick = () => store.setSkylander(figure);
  return row;
}

export async function renderSkylanders(): Promise<View> {
  const all = await usedSkylanders().catch((): UsedSkylander[] => []);
  // The one open in the panel follows its file, which a game may have
  // written to since, or the user deleted.
  const selected = store.get().skylander;
  const now = all.find((figure) => figure.name === selected?.name) ?? null;
  if (JSON.stringify(now) !== JSON.stringify(selected)) store.setSkylander(now);

  const content = document.createElement("div");
  if (all.length === 0) {
    content.appendChild(emptyState(...NO_SKYLANDERS));
    return { title: "Skylanders", subtitle: "", content };
  }

  const bar = document.createElement("div");
  bar.className = "filter-bar";
  bar.appendChild(
    chips("Sort", SKYLANDER_SORTS, sort, (picked) => {
      sort = picked;
      store.redraw();
    })
  );
  const list = document.createElement("div");
  list.className = "sky-list";
  list.append(...sortSkylanders(all, sort).map((figure) => line(figure, figure === now)));
  content.append(bar, list);
  return { title: "Skylanders", subtitle: `${all.length} used`, content };
}
