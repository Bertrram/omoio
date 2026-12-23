import "../styles/tokens.css";
import "../styles/portal.css";
import "../styles/friend.css";
import { coopCard, coopRemove, coopState, coopTurn, onCoop, onPortalMenu, portalMenuFamily, type Toy } from "../api";
import { ask, asking, attachAsk, closeAsk, pressAsk } from "../menu/ask";
import { node } from "../menu/dom";
import { drive, hintRow, MOVES, openedBy, readButtons, skipHeld } from "../menu/input";
import { act } from "../menu/turns";
import { MENU, openToyMenu, toyMenu } from "./toy";
import type { CoopState } from "./types";
import { lineWords, removeAsk, sessionLine, turnWords } from "./words";

/// The card over the host's game: passing the controller, and what else there
/// is to do about a friend. The controller comes first, so the menu button
/// and then the bottom face button pass it.

const root = document.getElementById("portal")!;

interface Line {
  key: string;
  words: string;
  run(): Promise<unknown>;
}

let shown = false;
let now: CoopState | null = null;
let toy: Toy | null = null;
let chosen = "";
let said = "";
let until: number | undefined;

const left = () => (until === undefined ? undefined : Math.max(0, Math.round((until - Date.now()) / 1000)));
const close = () => coopCard(false);

function lines(state: CoopState): Line[] {
  const turn = turnWords(state);
  const removing = removeAsk(state);
  return [
    ...(turn
      ? [
          {
            key: "turn",
            words: turn.label,
            run: async () => {
              await coopTurn(turn.to);
              await close();
            },
          },
        ]
      : []),
    ...(toy ? [{ key: "toy", words: MENU[toy], run: openToyMenu }] : []),
    { key: "back", words: "Back to the game", run: close },
    {
      key: "remove",
      words: removing.confirm,
      run: async () => {
        const picked = await ask(removing.title, removing.text, ["Cancel", removing.confirm], "Select");
        if (picked !== 1) return;
        await coopRemove();
        await close();
      },
    },
  ];
}

async function press(line: Line): Promise<void> {
  said = "";
  // The question over the card is answered by presses of its own.
  if (line.key === "remove") return line.run().then(() => {}, failed);
  await act(() => line.run().catch(failed));
}

function failed(err: unknown): void {
  said = typeof err === "string" ? err : "That didn't work. Try again.";
  render();
}

function render(): void {
  if (!shown || !now) return;
  const list = lines(now);
  if (!list.some(({ key }) => key === chosen)) chosen = list[0].key;
  const card = node("div", "fr-card");
  card.setAttribute("role", "dialog");
  const title = `Playing with ${now.name || "your friend"}`;
  card.setAttribute("aria-label", title);
  const line = node("p", "fr-card-line");
  line.append(node("span", `friend-dot ${now.step === "waiting" ? "lost" : (now.line ?? "good")}`), lineWords(now));
  card.append(node("h1", "fr-card-title", title), line, node("p", "fr-card-now", sessionLine(now, left())));
  const rows = node("div", "portal-copies");
  for (const each of list) {
    const row = node("button", `portal-copy${each.key === chosen ? " sel" : ""}`, each.words);
    row.onclick = () => {
      chosen = each.key;
      render();
      void press(each);
    };
    rows.append(row);
  }
  card.append(rows);
  if (said) {
    const problem = node("p", "fr-said", said);
    problem.setAttribute("role", "alert");
    card.append(problem);
  }
  card.append(hintRow([["South", "Select"], ["East", "Back to the game"]], true));
  root.replaceChildren(card);
  attachAsk(root);
}

drive({
  shown: () => shown,
  render,
  press(input) {
    if (!now) return;
    if (asking()) return pressAsk(input);
    const list = lines(now);
    const at = list.findIndex(({ key }) => key === chosen);
    const move = MOVES[input];
    if (move === "up" || move === "down") {
      chosen = list[Math.max(0, Math.min(list.length - 1, at + (move === "down" ? 1 : -1)))].key;
      render();
    } else if (input === "South" && at >= 0) void press(list[at]);
    else if (input === "East") void close();
  },
});

function take(next: CoopState): void {
  now = next;
  until = next.secondsLeft === undefined ? undefined : Date.now() + next.secondsLeft * 1000;
  // Nobody left to do anything about.
  if (shown && next.step === "idle") {
    closeAsk();
    void close();
  } else render();
}

async function show(): Promise<void> {
  const [state, family, menu] = await Promise.all([coopState(), portalMenuFamily(), toyMenu(), readButtons()]);
  openedBy(family);
  toy = menu;
  chosen = said = "";
  closeAsk();
  await skipHeld();
  shown = true;
  take(state);
}

void onCoop(take);
void onPortalMenu((state) => {
  if (state.open) void show();
  else {
    shown = false;
    closeAsk();
  }
});
void show();

window.setInterval(() => {
  const line = root.querySelector(".fr-card-now");
  if (shown && now && until !== undefined && line) line.textContent = sessionLine(now, left());
}, 1000);
