import type { FigureElement, Run, RunMember } from "../api";
import { node } from "../menu/dom";
import { elementLine, elementName, face, frame, getFaces, host, still, turnTo, type Page } from "./host";
import { said, t } from "../language";

/// The draw: a portal seen from above with an arc for each element. A light
/// runs round and stops on the element first, and then the Skylander rises
/// in the middle and goes to its place in the list. Who was drawn is saved
/// before any of it shows, so leaving halfway loses nothing.

const ELEMENTS: FigureElement[] = ["air", "earth", "fire", "water", "life", "undead", "magic", "tech", "light", "dark"];

const RUNS = 1100;
const NAMED = 250;
const RISES = 280;
const STAYS = 450;
const GOES = 260;

const EASE_OUT = "cubic-bezier(0.23, 1, 0.32, 1)";
const EASE_IN_OUT = "cubic-bezier(0.77, 0, 0.175, 1)";

/// An arc of the ring, seen from its middle, around the top.
function arc(half: number, inner: number, outer: number): string {
  const at = (radius: number, angle: number) => `${(radius * Math.sin(angle)).toFixed(1)} ${(-radius * Math.cos(angle)).toFixed(1)}`;
  const turn = (half * Math.PI) / 180;
  return `M${at(outer, -turn)}A${outer} ${outer} 0 0 1 ${at(outer, turn)}L${at(inner, turn)}A${inner} ${inner} 0 0 0 ${at(inner, -turn)}Z`;
}

/// Draws `who` one after another, or with nobody given, the run's element
/// alone. `then` is done when the player goes on. With `plays` it is told
/// whether they want to play at once or see the team first.
export function startDraw(run: Run, who: RunMember[], plays: boolean, then: (play: boolean) => void) {
  const parts = frame(said(run.title), "modes-draw");
  // Those of a blind day aren't told ahead.
  const drawn = who.filter((one) => one.state !== "hidden");
  const elements = ELEMENTS.slice(0, ["trapteam", "superchargers", "imaginators"].includes(run.setup.game) ? 10 : 8);
  const slice = 360 / elements.length;
  const ring = node("div", "modes-ring");
  const half = slice / 2 - 2;
  ring.innerHTML = `<svg viewBox="-340 -340 680 680" aria-hidden="true"><circle r="272" class="modes-well"/>${elements
    .map((each, index) => `<path class="modes-arc tint-${each}" data-element="${each}" transform="rotate(${index * slice})" d="${arc(half, 286, 330)}"/>`)
    .join("")}<path class="modes-light" d="${arc(half, 286, 330)}"/></svg>`;
  elements.forEach((each, index) => {
    const spot = node("span", `modes-arc-mark tint-${each}`);
    const angle = (index * slice * Math.PI) / 180;
    spot.style.left = `${50 + (308 / 6.8) * Math.sin(angle)}%`;
    spot.style.top = `${50 - (308 / 6.8) * Math.cos(angle)}%`;
    host.emblem(spot, each, null);
    ring.appendChild(spot);
  });
  const glow = node("span", "modes-glow");
  const middle = node("div", "modes-rises");
  const name = node("div", "modes-drawn-name");
  name.setAttribute("role", "status");
  ring.append(glow, middle, name);

  const teams = who.length > 2 && run.setup.players === "team_each";
  const list = node("div", `modes-list${teams ? " two" : ""}`);
  // A team each stands in a column each.
  const columns = teams ? [node("div", "modes-list"), node("div", "modes-list")] : [list];
  if (teams) {
    columns.forEach((column, seat) => column.append(node("b", "", t("Player {seat}", { seat: seat + 1 }))));
    list.append(...columns);
  }
  const rows = who.map((one, index) => {
    const row = node("div", "modes-row", one.state === "hidden" ? "?" : String(index + 1));
    columns[teams ? (one.seat ?? 0) : 0].appendChild(row);
    return row;
  });
  parts.middle.append(ring);
  if (who.length > 1) parts.middle.append(list);

  let angle = 0;
  let gone = false;
  let all = false;
  let rush = false;
  let over = false;
  let hurry: (() => void) | null = null;
  let motion: Animation | null = null;

  /// Waits, or stops waiting when the player is in a hurry. Once hurried,
  /// the rest of the same draw goes at once too, but for how long its name
  /// stays up (`anyway`).
  const wait = (ms: number, anyway = false) =>
    new Promise<void>((done) => {
      if (all || gone || (rush && !anyway)) return done();
      const timer = window.setTimeout(done, ms);
      hurry = () => {
        window.clearTimeout(timer);
        done();
      };
    });
  const play = async (animation: Animation, ms: number) => {
    motion = animation;
    await wait(ms);
    animation.finish();
    motion = null;
  };

  /// The light goes round to `element` and stops there.
  async function light(element: FigureElement | null) {
    const index = element ? elements.indexOf(element) : -1;
    ring.querySelectorAll(".modes-arc, .modes-arc-mark").forEach((each) => each.classList.remove("hot"));
    glow.className = "modes-glow";
    middle.replaceChildren();
    name.textContent = "";
    if (index < 0 || !element) return;
    if (!still()) {
      const to = index * slice;
      const from = angle % 360;
      angle = to + 720 + (to < from ? 360 : 0);
      const turning = ring.querySelector(".modes-light")!.animate(
        [{ transform: `rotate(${from}deg)`, opacity: 1 }, { transform: `rotate(${angle}deg)`, opacity: 1 }],
        { duration: RUNS, easing: "cubic-bezier(.12,.8,.2,1)" },
      );
      await play(turning, RUNS);
    }
    ring.querySelector(`[data-element="${element}"]`)!.classList.add("hot");
    ring.querySelectorAll(".modes-arc-mark")[index].classList.add("hot");
    glow.classList.add(`tint-${element}`, "lit");
    name.textContent = elementName(element);
    if (!still()) await wait(NAMED);
  }

  function fill(index: number) {
    const one = who[index];
    const words = node("span", "modes-row-words");
    words.append(node("b", "", one.name), elementLine(one.element));
    rows[index].classList.add("filled");
    rows[index].replaceChildren(face(one, "modes-row-face"), words);
  }

  async function rise(one: RunMember) {
    // A swapper is drawn half by half, its top last, whose element it goes by.
    const under = one.bottom === null ? null : host.elementOf(one.bottom);
    if (under) await light(under);
    await light(one.element);
    if (gone) return;
    const picture = face(one, "modes-rising");
    middle.replaceChildren(picture);
    name.textContent = one.name;
    if (still()) return play(picture.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 150 }), 400);
    await play(
      picture.animate([{ opacity: 0, transform: "scale(.92)" }, { opacity: 1, transform: "none" }], { duration: RISES, easing: EASE_OUT }),
      RISES,
    );
    await wait(STAYS, true);
  }

  /// From the middle to its place in the list. The last one drawn is in the
  /// list too, and stays in the middle while the player looks.
  async function settle(index: number) {
    const picture = middle.firstElementChild;
    if (picture && !still() && !all && !gone && index < who.length - 1) {
      const from = picture.getBoundingClientRect();
      const to = rows[index].getBoundingClientRect();
      const small = Math.min(to.height, to.width) / from.height;
      // Measured on the screen, but moved in the menu's own zoomed pixels.
      const zoom = from.width / picture.clientWidth || 1;
      const x = (to.left + (from.width * small) / 2 - (from.left + from.width / 2)) / zoom;
      const y = (to.top + to.height / 2 - (from.top + from.height / 2)) / zoom;
      await play(
        picture.animate([{ transform: "none" }, { transform: `translate(${x}px, ${y}px) scale(${small})` }], { duration: GOES, easing: EASE_IN_OUT }),
        GOES,
      );
      middle.replaceChildren();
      name.textContent = "";
    }
    if (who.length > 1) fill(index);
  }

  async function draw() {
    await getFaces(who);
    if (who.length === 0) {
      await light(run.setup.element);
      const alone = node("span", `modes-face modes-rising tint-${run.setup.element}`);
      host.emblem(alone, run.setup.element, null);
      middle.replaceChildren(alone);
    }
    for (const one of drawn) {
      if (gone) return;
      const index = who.indexOf(one);
      if (who.length > 1) parts.beside.textContent = t("{index} of {n}", { index: index + 1, n: who.length });
      rush = false;
      await rise(one);
      await settle(index);
    }
    if (gone) return;
    over = true;
    hurry = null;
    page.refresh();
  }

  const page: Page = {
    element: parts.element,
    refresh() {
      const on: [string, string][] = plays ? [["South", t("Play")], ["East", t("See the team")]] : [["South", t("Done")]];
      parts.hints(over ? on : [["South", t("Faster")], ...(who.length > 1 ? [["Start", t("Show all")] as [string, string]] : []), ["East", plays ? t("See the team") : t("Done")]]);
    },
    press(input) {
      // Back goes on without watching the rest.
      if (over || input === "East") {
        if (input !== "South" && input !== "East" && input !== "Start") return;
        turnTo(null);
        return then(plays && input === "South");
      }
      if (input !== "South" && input !== "Start") return;
      all ||= input === "Start";
      rush = true;
      motion?.finish();
      hurry?.();
    },
    left() {
      gone = true;
      hurry?.();
    },
  };
  parts.element.onclick = () => page.press("South");
  turnTo(page);
  void draw();
}
