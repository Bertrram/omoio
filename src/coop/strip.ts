import "../styles/tokens.css";
import "../styles/friend.css";
import { coopState, onCoop, onPadNotFound, portalButton, portalMenuFamily, type PadFamily } from "../api";
import { capFace } from "../components/padArt";
import { withButton } from "./button";
import type { CoopState } from "./types";
import { duelSays } from "./toyDuel";
import { friendName, stripSays, type Strip } from "./words";
import { t } from "../language";

/// The line over the host's game: whose turn it is after a change, a friend
/// who is lost or back, a slow line. It goes again after a moment, or once
/// what it says is over.

const SHOWN_MS = 4000;
/// For what the player has to do something about.
const READ_MS = 10_000;

const box = document.getElementById("strip")!;
let now: CoopState | null = null;
let until: number | undefined;
let hide: number | undefined;
let face = "Tab";
let shows: Strip | null = null;

const left = () => (until === undefined ? undefined : Math.max(0, Math.round((until - Date.now()) / 1000)));

function says(was: CoopState, state: CoopState): Strip | null {
  const duel = state.step === "playing" ? duelSays(was.duel ?? null, state.duel ?? null, friendName(state), t("Press [button].")) : null;
  return stripSays(was, state, left()) ?? duel;
}

function show(strip: Strip | null, ms = SHOWN_MS): void {
  shows = strip;
  window.clearTimeout(hide);
  box.classList.toggle("on", strip !== null);
  if (!strip) return;
  withButton(box, strip.text, face);
  // Something still waiting comes back once what just happened was said.
  if (!strip.stays) hide = window.setTimeout(() => show(now && says(now, now)), ms);
}

/// What opened the menu last is what the player holds. Before anything has,
/// the button is drawn as on no pad in particular.
async function readFace(): Promise<void> {
  const [place, family] = await Promise.all([portalButton(), portalMenuFamily()]).catch(() => [null, ""] as const);
  face = place && family !== "keyboard" ? capFace((family || "generic") as PadFamily, place) : "Tab";
}

async function take(next: CoopState): Promise<void> {
  const was = now ?? next;
  now = next;
  until = next.secondsLeft === undefined ? undefined : Date.now() + next.secondsLeft * 1000;
  const words = says(was, next);
  if (words) {
    await readFace();
    // Something newer came meanwhile.
    const problem = next.problem && next.problem.text !== was.problem?.text;
    if (now === next) show(words, problem ? READ_MS : SHOWN_MS);
  } else if (shows?.stays) show(null);
}

void coopState().then(take).catch(() => {});
void onCoop((next) => void take(next));
// About the host's own controller. Empty once it is back.
void onPadNotFound((text) => show(text ? { text, stays: false } : null, READ_MS));

window.setInterval(() => {
  if (shows?.stays && now) show(says(now, now));
}, 1000);
