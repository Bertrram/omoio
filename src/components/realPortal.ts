import {
  getPortalReady,
  getSettings,
  listGames,
  onCoop,
  onPortalPlugged,
  onPortalSwitching,
  ownPortalGames,
  putPortalBack,
  realPortal,
  setAskAboutPortal,
  setOwnPortalGames,
  type OwnPortalGames,
  type RealPortal,
} from "../api";
import type { Question } from "../bigpicture/kit";
import { store } from "../state";
import { button, row, toggle } from "./settingRow";
import { t } from "../language";
import { linux } from "../system";

/// The player's own Portal of Power: a question when one is found that games
/// can't use yet, and the same state and buttons on the Controllers page,
/// under Portal in a game's settings, and in Big Picture. What the pages say
/// is Omoio's own side's (real_portal.rs). It is looked for as Omoio starts,
/// when Windows says one came or went, after a game, and as a page shows it.

/// What the system does before the portal is changed. With only a pad in
/// hand, `needsHands` says what else it takes.
export function permissionFirst(needsHands: boolean): string {
  if (linux) return needsHands ? t("Your password is asked first. You need a mouse or keyboard for that.") : t("Your password is asked first.");
  return needsHands
    ? t("Windows asks for permission first, and says the publisher is unknown. You need a mouse or keyboard for that.")
    : t("Windows asks for permission first, and says the publisher is unknown.");
}

export const PORTAL_NAME = t("Your own Skylanders portal");
// On Linux only a rule is added, and a password window asks first.
const ASKING = linux
  ? t("Linux asks for your password. Type it in the window that opens. You need a mouse or keyboard for that.")
  : t("Windows is asking for permission. It says the publisher is unknown, because Omoio isn't code signed yet. Say yes to go on. You need a mouse or keyboard for that.");
const SWITCHING = linux
  ? t("Setting up access to the portal. This can take a few seconds. Leave the portal plugged in.")
  : t("Switching the driver. This can take a few seconds. Leave the portal plugged in.");
const DOES = { "get-ready": t("Get it ready"), "put-back": t("Put Windows' driver back") };

let now: RealPortal | null = null;
/// Why the last press changed nothing, until the next one or until the
/// portal's state is another.
let went = "";
/// What to say while its driver is being changed, and empty otherwise.
let working = "";
/// The last press ended in "Unplug it and plug it in again". Until the portal
/// has been unplugged, or is this after all, what Windows says it is now
/// would only offer the same press again.
let waitsFor: RealPortal["state"] | null = null;
/// Whether `now` is how a press went, and not what a look found.
let answered = false;
/// The Skylanders games, once they have been counted.
let games: OwnPortalGames | null = null;
/// Whether to ask at all. Settings that can't be read mean no question, and
/// the pages still show the portal.
let asks = false;
const listeners = new Set<() => void>();

export function portalNow(): RealPortal | null {
  return now;
}

/// What to say under its name.
export function portalWords(): string {
  return working || went || (now?.text ?? "");
}

/// The same for a page, which has room for what else to know.
export function portalWordsInFull(): string {
  const words = portalWords();
  return now?.more && words === now.text ? `${words} ${now.more}` : words;
}

/// What its button does now, or nothing where there is none.
export function portalButtonLabel(): string {
  return now?.can && !working ? DOES[now.can] : "";
}

/// Through a copy: a screen that draws itself again adds a listener.
function changed(): void {
  for (const listener of [...listeners]) listener();
}

/// Runs `then` when anything about the portal changes, until `el` is taken
/// off the page. It has a second to get there.
export function onPortalChange(el: HTMLElement, then: () => void): void {
  const since = Date.now();
  const heard = () => {
    if (el.isConnected || Date.now() - since < 1000) then();
    else listeners.delete(heard);
  };
  listeners.add(heard);
}

export function asksAboutPortal(): boolean {
  return asks;
}

export async function askAboutPortal(ask: boolean): Promise<void> {
  await setAskAboutPortal(ask);
  asks = ask;
  changed();
}

/// Null without a Skylanders game, which leaves nothing to set.
export function gamesForPortal(): OwnPortalGames | null {
  return games?.all ? games : null;
}

/// Sets every Skylanders game to the player's own portal, or back to Omoio's.
export async function playOnOwnPortal(own: boolean): Promise<void> {
  games = await setOwnPortalGames(own);
  changed();
  // A game's page says which portal it is on.
  store.setGames(await listGames());
}

async function countGames(): Promise<void> {
  const counted = await ownPortalGames().catch(() => null);
  if (!counted || (counted.all === games?.all && counted.own === games.own)) return;
  games = counted;
  changed();
}

export async function lookForPortal(): Promise<void> {
  if (working) return;
  // First, so a portal that is ready comes with what is left to offer.
  await countGames();
  const found = await realPortal().catch(() => null);
  if (!found || working || (found.state === now?.state && found.can === now.can)) return;
  if (waitsFor && found.state !== waitsFor && found.state !== "not-plugged-in") return;
  waitsFor = null;
  answered = false;
  now = found;
  went = "";
  changed();
}

/// Does what its button says. How it went is in `portalWords` afterwards.
export async function changePortal(): Promise<void> {
  const can = now?.can;
  if (!can || working) return;
  working = ASKING;
  went = "";
  changed();
  try {
    now = await (can === "get-ready" ? getPortalReady() : putPortalBack());
    // Another program needs it so, and Omoio's own side has kept that.
    if (can === "put-back") asks = false;
    answered = true;
    waitsFor = now.state !== "replug" ? null : can === "get-ready" ? "ready" : "needs-getting-ready";
  } catch (err) {
    went = typeof err === "string" ? err : linux ? t("Couldn't set up the portal. Try again.") : t("Couldn't change the portal's driver. Try again.");
  }
  working = "";
  changed();
}

/// The portal as a row with its button.
export function realPortalRow(): HTMLElement {
  const made = row(PORTAL_NAME);
  const hint = made.row.querySelector<HTMLElement>(".setting-hint")!;
  const press = button("", () => void changePortal());
  made.right.append(press);
  const draw = () => {
    // The state first, unless something went wrong or is under way.
    const words = portalWordsInFull();
    hint.textContent = now && portalWords() === now.text ? `${now.short}. ${words}` : words;
    const label = portalButtonLabel();
    press.hidden = !label;
    press.textContent = label;
  };
  onPortalChange(made.row, draw);
  draw();
  void lookForPortal();
  return made.row;
}

/// Every Skylanders game on the player's own portal, or none of them.
export const GAMES_LABEL = t("Use it in all your Skylanders games");
export const GAMES_HINT = t("Off, they use Omoio's portal, which the portal menu fills. Portal in a game's own settings changes just that one.");
export const ASK_LABEL = t("Ask when a portal is plugged in");
export const ASK_HINT = t("When it isn't ready for your games yet, Omoio asks whether to get it ready.");

/// The portal with its two settings, for the Controllers page.
export function realPortalRows(): HTMLElement[] {
  const own = row(GAMES_LABEL, GAMES_HINT);
  const ask = row(ASK_LABEL, ASK_HINT);
  let drawn = "";
  const draw = () => {
    const counted = gamesForPortal();
    own.row.hidden = !counted;
    const on = [counted !== null && counted.own === counted.all, asks];
    if (drawn === String(on)) return;
    drawn = String(on);
    const switches = [toggle(on[0], playOnOwnPortal), toggle(on[1], askAboutPortal)];
    [own, ask].forEach(({ row, right }, at) => {
      switches[at].setAttribute("aria-label", row.querySelector(".setting-k")!.textContent!);
      const focused = right.contains(document.activeElement);
      right.replaceChildren(switches[at]);
      if (focused) switches[at].focus();
    });
  };
  onPortalChange(own.row, draw);
  draw();
  return [realPortalRow(), own.row, ask.row];
}

// ---- the question ----

/// Big Picture around it: a line said over it, and a question asked once
/// nothing else is up, or taken back with null.
interface BigPicture {
  say(words: string): void;
  ask(question: Question | null): void;
}

/// Not now holds until the portal is plugged in again or Omoio starts again.
/// The page loading itself anew, for another language, is neither.
const NOT_NOW = "portal-not-now";

/// Whether there is something to say about the portal found. It stays until
/// it is answered or the portal is unplugged.
let open = false;
/// The state `open` was last decided on.
let before: RealPortal["state"] | "" = "";
/// It was unplugged because Omoio asked for that.
let replugging = false;
/// A game ran since the portal was last looked at.
let afterGame = false;

function follow(): void {
  // A game leaves the portal as it was, so it isn't found again after one.
  if (!now || now.state === "game-runs" || now.state === before) return;
  const last = before;
  before = now.state;
  if (now.state === "not-plugged-in") {
    replugging = last === "replug";
    open &&= answered;
  } else if (now.state === "needs-getting-ready") {
    open = asks && !sessionStorage.getItem(NOT_NOW);
  } else {
    open = (open && answered) || (now.state === "ready" && last === "not-plugged-in" && replugging);
  }
}

interface Choice {
  label: string;
  run: () => void;
}

interface Card {
  title: string;
  lines: string[];
  /// Left out where there is only something to read.
  yes?: Choice;
  no: Choice;
  never?: Choice;
}

function close(): void {
  open = false;
  changed();
}

function card(): Card | null {
  if (!open || !now || now.state === "game-runs" || afterGame || store.get().playing) return null;
  const closes = { label: t("Close"), run: close };
  if (now.can === "get-ready") {
    const asking = linux
      ? [
          t("Do you want to use it in your Skylanders games on this PC?"),
          t("Only a rule on this PC is added, so the portal goes on working on your console."),
          permissionFirst(store.get().bigPicture),
        ]
      : [
          t("Do you want to use it in your Skylanders games on this PC?"),
          t("Only this PC's driver for it changes, so it goes on working on your console."),
          t("Other programs on this PC may not find it until you switch back in Settings, under Controllers."),
          permissionFirst(store.get().bigPicture),
        ];
    const notNow = () => {
      sessionStorage.setItem(NOT_NOW, "yes");
      close();
    };
    return {
      title: t("Omoio found your Portal of Power"),
      lines: working || went ? [portalWords()] : asking,
      yes: { label: DOES["get-ready"], run: () => void changePortal() },
      no: { label: t("Not now"), run: notNow },
      never: {
        label: t("Don't ask again"),
        run: () => {
          notNow();
          askAboutPortal(false).catch((err) => console.warn("Couldn't keep Don't ask again:", err));
        },
      },
    };
  }
  if (now.state !== "ready") return { title: now.short, lines: [portalWords()], no: closes };
  const title = t("Your portal is ready");
  const counted = gamesForPortal();
  if (!counted) return { title, lines: [now.text], no: closes };
  if (counted.own === counted.all) {
    return { title, lines: [t("Your Skylanders games use it now. Leave it plugged in and start one.")], no: closes };
  }
  return {
    title,
    lines: [
      t("Do you want to play all your Skylanders games on it? They then use your real figures, and Omoio's portal menu is off in them."),
      ...(counted.takes ? [counted.takes] : []),
      t("You can change this in Settings, under Controllers."),
      ...(went ? [went] : []),
    ],
    yes: {
      label: t("Play them on it"),
      run: () =>
        void playOnOwnPortal(true).catch((err) => {
          went = typeof err === "string" ? err : t("Couldn't save that setting.");
          changed();
        }),
    },
    no: { label: t("Not now"), run: close },
  };
}

/// The card in the corner. Hidden by the stylesheet while a sheet is open,
/// such as the first set-up, or another card is there.
function renderCard(): { box: HTMLElement; draw: (card: Card | null) => void } {
  const box = document.createElement("div");
  box.className = "omoio-update real-portal";
  box.setAttribute("role", "status");
  box.hidden = true;
  box.innerHTML = `
    <div class="omoio-update-h"></div>
    <div class="omoio-update-p"></div>
    <div class="sheet-actions">
      <button class="btn solid"></button>
      <button class="btn ghost"></button>
      <button class="btn ghost"></button>
    </div>
  `;
  const buttons = [...box.querySelectorAll("button")];
  const draw = (card: Card | null) => {
    box.hidden = !card;
    if (!card) return;
    box.querySelector(".omoio-update-h")!.textContent = card.title;
    box.querySelector(".omoio-update-p")!.replaceChildren(
      ...card.lines.map((line) => {
        const p = document.createElement("p");
        p.textContent = line;
        return p;
      })
    );
    [card.yes, card.no, card.never].forEach((choice, at) => {
      buttons[at].hidden = !choice;
      buttons[at].disabled = working !== "";
      if (!choice) return;
      buttons[at].textContent = choice.label;
      buttons[at].onclick = choice.run;
    });
  };
  return { box, draw };
}

function question({ title, lines, yes, no, never }: Card): Question {
  const text = lines.join("\n");
  if (!yes) return { title, text, confirm: no.label, back: no.run };
  return { title, text, confirm: yes.label, run: yes.run, other: no, third: never, back: no.run };
}

/// Asks about a portal that needs getting ready, wherever the player is.
export function watchForRealPortal(big: BigPicture): void {
  const { box, draw } = renderCard();
  document.body.append(box);
  /// What Big Picture was last given, as text to compare.
  let given = "";
  const show = () => {
    follow();
    const { bigPicture } = store.get();
    const now = card();
    draw(bigPicture ? null : now);
    if (bigPicture && now && working) big.say(working);
    const asked = bigPicture && now && !working ? now : null;
    const words = asked ? [asked.title, ...asked.lines].join("\n") : "";
    if (words === given) return;
    given = words;
    big.ask(asked && question(asked));
  };
  listeners.add(show);
  store.subscribe(({ playing }) => {
    if (playing) afterGame = true;
    else if (afterGame) return void afterwards();
    show();
  });
  let looking = false;
  const afterwards = async () => {
    if (looking) return;
    looking = true;
    await lookForPortal();
    looking = afterGame = false;
    show();
  };

  void onPortalSwitching(() => {
    if (!working) return;
    working = SWITCHING;
    changed();
  });
  void onPortalPlugged(async (pluggedIn) => {
    if (pluggedIn) {
      sessionStorage.removeItem(NOT_NOW);
      // Pulled out and back in before it was looked for, it is asked about
      // as any other.
      if (before === "needs-getting-ready") before = "";
    }
    if (!store.get().playing) await lookForPortal();
    changed();
  });
  // A friend's game on this screen holds the question too.
  void onCoop(({ step }) => {
    if (step === "idle" && now?.state === "game-runs" && !store.get().playing) void lookForPortal();
  });
  void getSettings()
    .then((settings) => (asks = settings.ask_about_portal))
    .catch(() => {})
    .then(lookForPortal);
}
