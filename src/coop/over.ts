import "../styles/tokens.css";
import "../styles/portal.css";
import "../styles/friend.css";
import { coopCancel, coopCard, coopDont, coopLetIn, coopRemove, coopState, coopTurn, onCoop, onPortalMenu, portalMenuFamily, type Toy } from "../api";
import { ask, asking, attachAsk, closeAsk, pressAsk } from "../menu/ask";
import { node } from "../menu/dom";
import { drive, hintRow, MOVES, openedBy, readButtons, skipHeld } from "../menu/input";
import { act } from "../menu/turns";
import { MENU, openToyMenu, toyMenu } from "./toy";
import type { CoopState } from "./types";
import { asksLines, CANCEL_INVITE, lineWords, PLAY_WITH, removeAsk, sessionLine, SHORT_NOTE, STEP, turnWords } from "./words";
import { t } from "../language";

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
let copied = false;
let until: number | undefined;

const left = () => (until === undefined ? undefined : Math.max(0, Math.round((until - Date.now()) / 1000)));
const close = () => coopCard(false);

/// Does it and closes the card, or says why it couldn't.
const then = (key: string, words: string, what: () => Promise<unknown>): Line => ({
  key,
  words,
  run: async () => {
    await what();
    await close();
  },
});

const copy = (code: string): Line => ({
  key: "copy",
  words: copied ? t("Copied") : t("Copy code"),
  run: async () => {
    await navigator.clipboard.writeText(code);
    copied = true;
    render();
  },
});

function lines(state: CoopState): Line[] {
  const back: Line = { key: "back", words: t("Back to the game"), run: close };
  // Nobody is in the game yet. Letting someone in is never what is chosen
  // to begin with.
  if (state.step === "asked") return [then("let-in", STEP.letIn(state), coopLetIn), then("dont", t("Don't let in"), coopDont), back];
  const menu: Line[] = toy ? [{ key: "toy", words: MENU[toy], run: openToyMenu }] : [];
  if (state.step === "inviting" || state.step === "connecting") return [...(state.step === "inviting" && state.code ? [copy(state.code)] : []), back, ...menu, then("cancel", CANCEL_INVITE, coopCancel)];
  const turn = turnWords(state);
  const removing = removeAsk(state);
  return [
    ...(turn ? [then("turn", turn.label, () => coopTurn(turn.to))] : []),
    ...menu,
    back,
    {
      key: "remove",
      words: removing.confirm,
      run: async () => {
        const picked = await ask(removing.title, removing.text, [t("Cancel"), removing.confirm], t("Select"));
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
  said = typeof err === "string" ? err : t("That didn't work. Try again.");
  render();
}

function render(): void {
  if (!shown || !now) return;
  const list = lines(now);
  if (!list.some(({ key }) => key === chosen)) chosen = now.step === "asked" ? "back" : list[0].key;
  const card = node("div", "fr-card");
  card.setAttribute("role", "dialog");
  const title = now.step === "playing" || now.step === "waiting" ? (now.name ? t("Playing with {name}", { name: now.name }) : t("Playing with your friend")) : PLAY_WITH;
  card.setAttribute("aria-label", title);
  card.append(node("h1", "fr-card-title", title));
  if (now.step === "asked") card.append(...asksLines(now).map((each) => node("p", "fr-card-now", each)));
  else {
    if (now.step === "playing" || now.step === "waiting") {
      const line = node("p", "fr-card-line");
      line.append(node("span", `friend-dot ${now.step === "waiting" ? "lost" : (now.line ?? "good")}`), lineWords(now));
      card.append(line);
    }
    card.append(node("p", "fr-card-now", sessionLine(now, left())));
    if (now.step === "inviting" && now.code) {
      const code = node("div", now.code.includes("omoio1-") ? "fr-code long" : "fr-code", now.code);
      code.setAttribute("aria-label", t("The code"));
      card.append(code, node("p", "fr-card-line", SHORT_NOTE));
    }
  }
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
  card.append(hintRow([["South", t("Select")], ["East", t("Back to the game")]], true));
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
  if (shown && (next.step === "idle" || next.step === "away")) {
    closeAsk();
    void close();
  } else render();
}

async function show(): Promise<void> {
  const [state, family, menu] = await Promise.all([coopState(), portalMenuFamily(), toyMenu(), readButtons()]);
  openedBy(family);
  toy = menu;
  chosen = said = "";
  copied = false;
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
