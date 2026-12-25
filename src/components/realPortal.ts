import { getPortalReady, getSettings, portalNotNow, putPortalBack, realPortal, type RealPortal } from "../api";
import { store } from "../state";
import { button, row } from "./settingRow";

/// The player's own Portal of Power: a quiet card when one is found that
/// games can't use yet, and the same state and buttons on the Controllers
/// page, under Portal in a game's settings, and in Big Picture. What it says
/// is Omoio's own side's (real_portal.rs).

const LOOK_EVERY_MS = 3_000;

export const PORTAL_NAME = "Your own Skylanders portal";
export const ASKING = "Windows is asking for permission. Say yes to go on. You need a mouse or keyboard for that.";
const DOES = { "get-ready": "Get it ready", "put-back": "Put Windows' driver back" };

let now: RealPortal | null = null;
/// Why the last press changed nothing, until the next one or until the
/// portal's state is another.
let went = "";
let working = false;
const listeners = new Set<() => void>();

export function portalNow(): RealPortal | null {
  return now;
}

/// What to say under its name.
export function portalWords(): string {
  return working ? ASKING : went || (now?.text ?? "");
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
  now = found;
  went = "";
  changed();
}

/// Does what its button says. How it went is in `portalWords` afterwards.
export async function changePortal(): Promise<void> {
  const can = now?.can;
  if (!can || working) return;
  working = true;
  went = "";
  changed();
  try {
    now = await (can === "get-ready" ? getPortalReady() : putPortalBack());
    quiet = can === "put-back";
  } catch (err) {
    went = typeof err === "string" ? err : "Couldn't change the portal's driver. Try again.";
  }
  working = false;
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
    const words = portalWords();
    hint.textContent = now && words === now.text ? `${now.short}. ${words}` : words;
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

/// The card in the corner. It comes when a portal is found that needs getting
/// ready, and stays until it is answered or the portal is unplugged. Hidden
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
  const draw = () => {
    const { playing, bigPicture } = store.get();
    // A game leaves the portal as it was, so it isn't found again after one.
    if (now && now.state !== "game-runs" && now.state !== before) {
      before = now.state;
      if (now.state === "not-plugged-in") open = false;
      if (now.state === "needs-getting-ready") {
        open = !quiet;
        if (open && bigPicture) say("Omoio found your Portal of Power. Get it ready in Settings, under Controllers.");
      }
    }
    box.hidden = !open || !!playing || bigPicture;
    if (box.hidden || !now) return;
    const asks = now.can === "get-ready";
    heading.textContent = asks ? "Omoio found your Portal of Power" : now.state === "ready" ? "Your portal is ready" : now.short;
    words.textContent = portalWords();
    yes.textContent = DOES["get-ready"];
    yes.hidden = !asks;
    yes.disabled = no.disabled = working;
    no.textContent = asks ? "Not now" : "Close";
  };

  yes.onclick = () => void changePortal();
  no.onclick = () => {
    open = false;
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
