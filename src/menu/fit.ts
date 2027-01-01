/// Fits whole rows, tabs and lines of text to the window.

import { root } from "../portal";
import { picture } from "./pieces";

/// The least of a picture that is worth showing of the row below.
const PEEK = 0.4;

/// Fits the rows of a wall to its height: whole ones, or whole ones and
/// enough of the next to see what is in it. The pictures give up a little for
/// that, and what is left goes between the rows.
export function fitRows() {
  const wall = root.querySelector<HTMLElement>(".portal-wall");
  const grid = wall?.querySelector<HTMLElement>(".portal-grid");
  const tile = grid?.querySelector<HTMLElement>(".portal-item");
  const art = tile?.querySelector<HTMLElement>(".portal-art")?.offsetHeight;
  if (!wall || !grid || !tile || !art) return;
  const gap = parseFloat(getComputedStyle(grid).rowGap);
  const pitch = tile.offsetHeight + gap;
  const height = wall.clientHeight - parseFloat(getComputedStyle(wall).paddingTop);
  let rows = Math.floor(height / pitch);
  if (rows === 0) return;
  let left = height - rows * pitch;
  let less = 0;
  let more = 0;
  const forPeek = (art * PEEK - left) / (rows + PEEK);
  if (left > art) {
    rows += 1;
    less = pitch - height / rows;
    left = 0;
  } else if (forPeek > 0 && forPeek <= art * 0.1) {
    less = forPeek;
    left += rows * less;
  } else if (forPeek > 0) {
    more = left / rows;
    left = 0;
  }
  if (less > 0) grid.style.setProperty("--art", `${art - less}px`);
  grid.style.rowGap = `${gap + more}px`;
  // Room for the last rows to stand where any others do.
  wall.style.paddingBottom = `${gap + more + left}px`;
}

/// Moves a scrolled wall of figures on to where a whole row, or its heading,
/// is the first thing in view.
export function wholeRows() {
  const wall = root.querySelector<HTMLElement>(".portal-wall");
  const grid = wall?.querySelector<HTMLElement>(".portal-grid");
  if (!wall || !grid) return;
  if (wall.scrollTop > 0) {
    const zoom = grid.currentCSSZoom ?? 1;
    const top = wall.getBoundingClientRect().top + parseFloat(getComputedStyle(wall).paddingTop) * zoom;
    const first = [...grid.children].find((each) => each.getBoundingClientRect().top >= top - 1);
    if (first) wall.scrollTop += (first.getBoundingClientRect().top - top) / zoom;
  }
  endRows(wall, grid);
}

/// Ends a wall at a whole row or under a good part of the next one's
/// pictures, never through a name.
export function endRows(wall: HTMLElement, grid: HTMLElement) {
  const zoom = grid.currentCSSZoom ?? 1;
  const inView = [...grid.children];
  const end = wall.getBoundingClientRect().bottom;
  const last = inView.findIndex((each) => each.getBoundingClientRect().bottom > end + 1);
  if (last < 0) {
    wall.style.setProperty("--cut", "0px");
    wall.style.setProperty("--fade", "0px");
    return;
  }
  const row = inView[last];
  const picture = row.querySelector(".portal-art")?.getBoundingClientRect();
  const seen = picture ? (end - picture.top) / picture.height : 0;
  // A heading goes with the row under it.
  const from = last > 0 && inView[last - 1].matches(".portal-shelf-head") ? inView[last - 1] : row;
  const until = !picture || seen < PEEK - 0.02 ? from.getBoundingClientRect().top : Math.min(end, picture.bottom);
  wall.style.setProperty("--cut", `${Math.max(0, end - until) / zoom}px`);
  wall.style.setProperty("--fade", picture && until > picture.top && seen < 1 ? `${((until - picture.top) / zoom) * 0.6}px` : "0px");
}

/// The pieces of the lists beside a card, and of the card.
const PIECES =
  ".portal-tally, .portal-tray-column > *, .portal-car, .portal-shelf-head, .portal-shelf > *, .portal-forge-element, .portal-blank, .portal-dojo-class-head, .portal-sensei, .portal-dojo-status";
const CARD_PIECES = ":scope > :not(.portal-card-head, .portal-card-foot, .portal-does), .portal-does > li";

/// Leaves out what is only partly in a list or a card, rather than cutting it
/// through its words, as the tab bar does.
export function wholePieces() {
  for (const list of root.querySelectorAll<HTMLElement>(".portal-tray-main, .portal-garage-column, .portal-villain-card")) {
    const card = list.matches(".portal-villain-card");
    const { top, bottom } = list.getBoundingClientRect();
    // A column's name stays over what scrolls under it, and the card's button
    // over what doesn't fit above it.
    const start = card ? -Infinity : (list.querySelector(":scope > .portal-garage-column-head")?.getBoundingClientRect().bottom ?? top);
    const foot = list.querySelector(".portal-card-foot");
    const button = foot?.getBoundingClientRect().top ?? bottom;
    const pieces = [...list.querySelectorAll<HTMLElement>(card ? CARD_PIECES : PIECES)];
    const cut = pieces.map((piece) => {
      const at = piece.getBoundingClientRect();
      const end = foot && foot.compareDocumentPosition(piece) & Node.DOCUMENT_POSITION_PRECEDING ? button : bottom;
      return at.top < start - 1 || at.bottom > end + 1;
    });
    // A heading goes with what it is over, and an element's count with its name.
    const goes = (piece: HTMLElement, index: number) =>
      cut[index] || (piece.matches(".portal-label") && cut[index + 1]) || (piece.matches(".portal-tray-column-n") && cut[index - 1]);
    pieces.forEach((piece, index) => piece.classList.toggle("cut", Boolean(goes(piece, index))));
  }
}

/// Leaves out a tab that is only partly in the bar, rather than cutting it
/// mid-word. The label for the next tab stands right after the last whole
/// one, and an arrow by a label says there are more tabs that way. The search
/// has its field in the bar's place.
export function trimTabs() {
  const bar = root.querySelector<HTMLElement>(".portal-tabs");
  if (!bar) return;
  const start = bar.scrollLeft - 1;
  const end = bar.scrollLeft + bar.clientWidth + 1;
  let before = false;
  let after = false;
  let last = end;
  for (const each of bar.querySelectorAll<HTMLElement>(".portal-tab")) {
    const early = each.offsetLeft < start;
    const late = each.offsetLeft + each.offsetWidth > end;
    each.classList.toggle("cut", early || late);
    before ||= early;
    after ||= late;
    if (!early && !late) last = each.offsetLeft + each.offsetWidth;
  }
  const [previous, next] = bar.parentElement!.querySelectorAll<HTMLElement>(".portal-bumper:not(.portal-search-open)");
  previous.classList.toggle("more", before);
  next.classList.toggle("more", after);
  next.style.transform = `translateX(${Math.min(0, last - end)}px)`;
}

/// Brings the picked tab into the bar, with a whole tab at its start.
export function showPickedTab(scrolled: number) {
  const bar = root.querySelector<HTMLElement>(".portal-tabs");
  const picked = bar?.querySelector<HTMLElement>(".portal-tab.sel");
  if (!bar || !picked) return;
  bar.classList.toggle("full", bar.scrollWidth > bar.clientWidth + 1);
  bar.scrollLeft = scrolled;
  picked.scrollIntoView({ block: "nearest", inline: "nearest" });
  const first = [...bar.querySelectorAll<HTMLElement>(".portal-tab")].find((each) => each.offsetLeft >= bar.scrollLeft - 1);
  if (first) bar.scrollLeft = first.offsetLeft;
  trimTabs();
}
