import { getPortalReady, getSettings, onPortalSwitching, portalNotNow, putPortalBack, realPortal, type RealPortal } from "../api";
import { store } from "../state";
import { button, row } from "./settingRow";
import { said, t } from "../language";

/// The player's own Portal of Power: a quiet card when one is found that
/// games can't use yet, and the same state and buttons on the Controllers
/// page, under Portal in a game's settings, and in Big Picture. What it says
/// is Omoio's own side's (real_portal.rs).

const LOOK_EVERY_MS = 3_000;

export const PORTAL_NAME = t("Your own Skylanders portal");
const ASKING =
  t("Windows is asking for permission. It says the publisher is unknown, because Omoio isn't code signed yet. Say yes to go on. You need a mouse or keyboard for that.");
const SWITCHING = t("Switching the driver. This can take a few seconds. Leave the portal plugged in.");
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

export async function lookForPortal(): Promise<void> {
  if (working) return;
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
    quiet = can === "put-back";
    answered = true;
    waitsFor = now.state !== "replug" ? null : can === "get-ready" ? "ready" : "needs-getting-ready";
  } catch (err) {
    went = typeof err === "string" ? err : t("Couldn't change the portal's driver. Try again.");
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

/// Not now was pressed, now or another day, or Windows' driver was put back.
let quiet = true;

/// Kept once the player has been told that the portal they have won't work.
const TOLD_WRONG_KIND = "wrong-portal-told";

/// The card in the corner. It comes when a portal is found that needs getting
/// ready or won't work, and when one is ready at last after it was plugged in
/// again. It stays until it is answered or the portal is unplugged. Hidden
/// while a game runs, and by the stylesheet while a sheet is open or another
/// card is there. In Big Picture `say` tells where to find it instead.
function renderCard(say: (words: string) => void): HTMLElement {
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
    </div>
  `;
  const heading = box.querySelector<HTMLElement>(".omoio-update-h")!;
  const words = box.querySelector<HTMLElement>(".omoio-update-p")!;
  const [yes, no] = box.querySelectorAll<HTMLButtonElement>("button");

  let open = false;
  let before = "";
  /// It was unplugged because Omoio asked for that.
  let asked = false;
  const draw = () => {
    const { playing, bigPicture } = store.get();
    // A game leaves the portal as it was, so it isn't found again after one.
    if (now && now.state !== "game-runs" && now.state !== before) {
      const last = before;
      before = now.state;
      if (now.state === "not-plugged-in") {
        asked = last === "replug";
        open &&= answered;
      } else if (now.state === "needs-getting-ready") {
        open = !quiet;
        if (open && bigPicture) say(t("Omoio found your Portal of Power. Get it ready in Settings, under Controllers."));
      } else if (now.state === "ready" && last === "not-plugged-in" && asked) {
        open = true;
        if (bigPicture) say(t("Your portal is ready."));
      } else if (now.state === "wrong-kind") {
        open = !localStorage.getItem(TOLD_WRONG_KIND);
        if (open && bigPicture) {
          say(t("This Portal of Power won't work. Games need one for PlayStation, Wii or Wii U."));
          localStorage.setItem(TOLD_WRONG_KIND, "yes");
        }
      }
    }
    box.hidden = !open || !!playing || bigPicture;
    if (box.hidden || !now) return;
    const asks = now.can === "get-ready";
    heading.textContent = asks ? t("Omoio found your Portal of Power") : now.state === "ready" ? t("Your portal is ready") : said(now.short);
    words.textContent = portalWords();
    if (asks && words.textContent === said(now.text)) {
      words.textContent += ` ${t("You can also do this later in Settings, under Controllers.")}`;
    }
    yes.textContent = DOES["get-ready"];
    yes.hidden = !asks;
    yes.disabled = no.disabled = working !== "";
    no.textContent = asks ? t("Not now") : t("Close");
  };

  yes.onclick = () => void changePortal();
  no.onclick = () => {
    open = false;
    if (now?.state === "wrong-kind") localStorage.setItem(TOLD_WRONG_KIND, "yes");
    if (now?.can === "get-ready") {
      quiet = true;
      void portalNotNow().catch((err) => console.warn("Couldn't keep Not now:", err));
    }
    draw();
  };
  listeners.add(draw);
  store.subscribe(draw);
  return box;
}

/// Looks for a portal every few seconds, and never while a game runs.
export function watchForRealPortal(say: (words: string) => void): void {
  document.body.append(renderCard(say));
  void onPortalSwitching(() => {
    if (!working) return;
    working = SWITCHING;
    changed();
  });
  const look = () => {
    if (!store.get().playing) void lookForPortal();
  };
  // Settings that can't be read mean no card, and the pages still show it.
  void getSettings()
    .then((settings) => (quiet = settings.portal_not_now))
    .catch(() => {})
    .then(look);
  window.setInterval(look, LOOK_EVERY_MS);
}
