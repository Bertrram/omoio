import type { RunMember } from "../api";
import { node } from "../menu/dom";
import { MOVES } from "../menu/input";
import { notify, problem } from "../menu/notices";
import { act } from "../menu/turns";
import { does, elementLine, face, frame, getFaces, here, host, still, turnTo, type Page } from "./host";
import { afterUndo, selectMember } from "./run";
import { saidAs, t } from "../language";

/// A pack of three: the cards come up face down with large numbers on them,
/// so a friend across the room can say which, and turn over one by one.

const TURNS = 320;
const APART = 200;
const EASE_OUT = "cubic-bezier(0.23, 1, 0.32, 1)";

/// `fresh` for a pack just opened. One the menu closed on lies face up.
export function openPack(fresh: boolean) {
  const run = here.run!;
  const { cards } = run.pack!;
  const parts = frame(t("Chapter {chapters} done", { chapters: run.chapters }), "modes-pack");
  const row = node("div", "modes-cards");
  let at = 0;
  let turned = !fresh;

  const tiles = cards.map((_, index) => {
    const tile = node("button", "modes-card down");
    tile.append(node("b", "modes-card-number", String(index + 1)));
    tile.onclick = () => {
      at = index;
      page.press("South");
    };
    row.appendChild(tile);
    return tile;
  });
  parts.middle.append(row);

  function faceUp(index: number) {
    const card = cards[index];
    const art = face(card, "modes-card-face");
    const corner = card.class && host.classCorner(card.class);
    if (corner) art.appendChild(corner);
    tiles[index].classList.remove("down");
    tiles[index].replaceChildren(art, node("b", "modes-card-number", String(index + 1)), node("span", "portal-name", card.name), elementLine(card.element));
  }

  async function turnOver() {
    await getFaces(cards);
    for (const [index, tile] of tiles.entries()) {
      if (page.element.isConnected && fresh && !still()) {
        if (index === 0) {
          tiles.forEach((each, late) =>
            each.animate([{ opacity: 0, transform: "translateY(40px)" }, { opacity: 1, transform: "none" }], {
              duration: 280,
              delay: late * 60,
              easing: EASE_OUT,
              fill: "backwards",
            }),
          );
          await rest(600);
        }
        const away = tile.animate([{ transform: "none" }, { transform: "perspective(900px) rotateY(90deg)" }], { duration: TURNS / 2, easing: "ease-in" });
        await away.finished;
        faceUp(index);
        tile.animate([{ transform: "perspective(900px) rotateY(-90deg)" }, { transform: "none" }], { duration: TURNS / 2, easing: EASE_OUT });
        await rest(APART);
      } else faceUp(index);
    }
    turned = true;
    page.refresh();
  }

  async function undo() {
    try {
      const before = await does("undo");
      turnTo(null);
      await afterUndo(before);
    } catch (err) {
      notify(problem(err, t("That didn't work. Try again.")));
    }
  }

  async function pick(card: RunMember) {
    if (here.run?.pack?.picked.includes(card.id)) return;
    try {
      await does({ pick: { id: card.id } });
    } catch (err) {
      return notify(problem(err, t("That didn't work. Try again.")));
    }
    if (here.run?.pack) {
      at = cards.findIndex((each) => !here.run!.pack!.picked.includes(each.id));
      return page.refresh();
    }
    notify({ kind: "done", title: t("{name} is in", { name: card.name }), detail: saidAs(here.run?.count ?? "", "run") });
    selectMember(card.id);
    turnTo(null);
  }

  const page: Page = {
    element: parts.element,
    refresh() {
      const pack = here.run?.pack;
      const who = run.setup.players !== "one" ? t("Player {n} picks one", { n: (pack?.seat ?? 0) + 1 }) : run.picks === "friend" ? t("A friend picks one") : t("Pick one");
      parts.beside.textContent = turned ? who : "";
      tiles.forEach((tile, index) => {
        tile.classList.toggle("sel", turned && index === at);
        tile.classList.toggle("gone", Boolean(pack?.picked.includes(cards[index].id)));
      });
      const undoes = here.run?.undo === "pick" ? t("Undo pick") : t("Undo chapter");
      parts.hints(turned ? [["South", cards[at] ? t("Pick {name}", { name: cards[at].name }) : t("Pick one")], ["North", undoes], ["East", t("See the team")]] : []);
    },
    press(input) {
      if (input === "East") return turnTo(null);
      if (!turned) return;
      if (input === "North") return void act(undo);
      const move = MOVES[input];
      if (move === "left") at = Math.max(0, at - 1);
      else if (move === "right") at = Math.min(cards.length - 1, at + 1);
      else if (input === "South") return void act(() => pick(cards[at]));
      page.refresh();
    },
  };
  turnTo(page);
  void turnOver();
}

const rest = (ms: number) => new Promise((done) => window.setTimeout(done, ms));
