import { Channel, invoke as ask, type InvokeArgs } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { said, saidAs, type LanguageId } from "./language";
import type { CoopState, Driver, DuelPress, Place, Seat, ToPage, Turn, Way, WithFriend } from "./coop/types";
import type { Stands } from "./coop/still";

/// What Omoio refuses comes as a finished English sentence, for the player.
const invoke = <T>(command: string, given?: InvokeArgs): Promise<T> =>
  ask<T>(command, given).catch((err: unknown) => {
    throw typeof err === "string" ? said(err) : err;
  });

/// The same for what it answers with, null when there is nothing to say.
const inWords = async (command: string): Promise<string | null> => {
  const text = await invoke<string | null>(command);
  return text && said(text);
};

export interface CpuInfo {
  brand: string;
  physical_cores: number | null;
  logical_cores: number;
}

export interface MemoryInfo {
  total_bytes: number;
}

export interface GpuInfo {
  name: string;
  dedicated_memory_bytes: number;
}

export interface DisplayInfo {
  width: number;
  height: number;
  refresh_hz: number;
}

export interface HardwareInfo {
  cpu: CpuInfo;
  memory: MemoryInfo;
  gpu: GpuInfo | null;
  display: DisplayInfo | null;
}

export function getHardwareInfo(): Promise<HardwareInfo> {
  return invoke("get_hardware_info");
}

export interface InstallProgress {
  /// "runtime" while Microsoft's Visual C++ runtime, which the emulators
  /// need, is installed first.
  stage: "checking" | "runtime" | "downloading" | "verifying" | "extracting" | "copying" | "done";
  bytes: number;
  total: number;
}

export function getRpcs3Version(): Promise<string | null> {
  return invoke("get_rpcs3_version");
}

export function installRpcs3(): Promise<string> {
  return invoke("install_rpcs3");
}

export function cancelRpcs3Install(): Promise<void> {
  return invoke("cancel_rpcs3_install");
}

export function onRpcs3InstallProgress(handler: (progress: InstallProgress) => void): Promise<UnlistenFn> {
  return listen<InstallProgress>("rpcs3-install-progress", (event) => handler(event.payload));
}

export interface Game {
  title_id: string;
  title: string;
  /// What the dump itself reports.
  version: string | null;
  /// The official update Omoio installed, if any. Its own record; what runs
  /// is `running_version`.
  update_version: string | null;
  /// The version the emulator runs, read from its own files, so an update
  /// put in outside Omoio counts. The one patches are matched against.
  running_version: string | null;
  /// How long it has been played, and when it was last in Omoio, in Unix
  /// seconds. 0 for never.
  played_seconds: number;
  last_played: number;
  path: string;
  size_bytes: number;
  /// False when the folder isn't reachable right now, e.g. an external drive.
  available: boolean;
  /// Where an unavailable game was looked for: its drive and its folder or
  /// file's name, never the whole path.
  looked_in: string | null;
  /// Whether that drive is out, rather than the game gone from it.
  drive_away: boolean;
  /// Cached copy of the dump's own ICON0.PNG, or null if it had none.
  cover: string | null;
  /// False for a game noted from the catalogue that has no files yet. Not the
  /// same as `available`, which means the files exist but the drive is out.
  set_up: boolean;
  /// Where the cover came from: the dump's own icon, or RAWG.
  cover_source: "dump" | "rawg" | null;
  /// Which console the game is for, and so which emulator runs it.
  console: Console;
  /// How it can be played with a friend, null while its console can't.
  friend: WithFriend | null;
  /// What its emulator can do beyond starting it.
  features: {
    updates: boolean;
    /// Community packs: patches, graphic packs.
    packs: boolean;
    settings: boolean;
    saves: boolean;
    compatibility: boolean;
    /// The toy portal of a Skylanders game, filled from the portal menu.
    portal: boolean;
    /// The Infinity Base of a Disney Infinity game, filled from the base menu.
    infinity: boolean;
    /// The Toy Pad of a LEGO Dimensions game, filled from the Toy Pad menu.
    toypad: boolean;
    /// The game starts in the language picked in Settings.
    language: boolean;
    /// The game stops reading the pad while Omoio is in front of it, so
    /// Big Picture's presses never reach a game waiting behind it.
    quiet_behind: boolean;
    /// Someone on the keyboard and mouse aims with the mouse in this game.
    mouse_aims: boolean;
    /// What the player does in this game is known, so each thing can be given
    /// a button of its own (`gameButtons`).
    actions: boolean;
  };
  /// Whether the portal menu works in this game. Omoio's own rule, so the
  /// interface never guesses it from the title.
  portal_menu: boolean;
  /// For a Skylanders game the menu doesn't work in: "The portal menu
  /// doesn't work in this version yet. It works in the Wii U version." Where
  /// the menu is offered untested, that it is.
  portal_note: string | null;
  /// For Imaginators, what works of the Senseis and Creation Crystals an
  /// emulator makes.
  figures_note: string | null;
  /// The toy the game is played with, which picks the menu over it. Null
  /// for a game played without one.
  toy: Toy | null;
  /// Whether the toy's menu works in this game, the portal menu among them.
  /// The same as `portal_menu` for a Skylanders game, which keeps its own
  /// Skylanders things on that.
  toy_menu: boolean;
  /// For a Disney Infinity or LEGO Dimensions game the menu doesn't work
  /// in: "The base menu doesn't work in this version yet. It works in the
  /// PS3 version." A Skylanders game's line is `portal_note`.
  toy_note: string | null;
  /// Whether the game's page offers to get its figures' pictures: a
  /// Skylanders game's where `portal_menu` is, and a Disney Infinity or LEGO
  /// Dimensions game's where its menu works and the picture reader knows it.
  figure_pictures: boolean;
  /// For a game played in Omoio, what its pages say beside the list's
  /// rating. Null for any other game.
  tested: Played | null;
  /// What this version of a toy game is known to do wrong, and the version to
  /// play instead. Null where there is nothing to tell.
  advice: Advice | null;
}

/// What Omoio says of one console's version of a toy game. The same list is
/// behind set-up, the catalogue, the pages and the import warning.
export interface Advice {
  /// The version to play.
  pick: boolean;
  /// For its tile in the catalogue, or empty.
  badge: string;
  tone: string;
  /// What it is known to do wrong, or empty.
  problem: string;
  /// Why it is the one to play, or which one is. May be empty.
  says: string;
}

/// "Played in Omoio" and what was seen, for a game on Omoio's own short
/// list. Shown beside the emulator list's rating, which stays.
export interface Played {
  label: string;
  reason: string;
}

let newestList: Promise<Game[]>;

/// A list asked for before the newest one can be answered after it, so an
/// older ask gets the newest answer too, and never puts an old list back.
export async function listGames(): Promise<Game[]> {
  let asked = (newestList = invoke<Game[]>("list_games"));
  for (;;) {
    const games = await asked;
    if (asked === newestList) return games;
    asked = newestList;
  }
}

/// The library is on the screen for the first time, for Omoio's log.
export function libraryDrawn(): Promise<void> {
  return invoke("library_drawn");
}

/// Set once when reading the library had to keep a copy of it, otherwise null.
export function libraryNotice(): Promise<string | null> {
  return inWords("library_notice");
}

/// A game Omoio had unpacked before it was closed is in the library now.
export function onLibraryChanged(handler: () => void): Promise<UnlistenFn> {
  return listen("library-changed", () => handler());
}

/// The game that came in, or the one that got the update or add-ons picked,
/// which `added` then says.
export type Imported = Game & { added: { heading: string; said: string[] } | null };

export function importGame(path: string): Promise<Imported> {
  return invoke("import_game", { path });
}

/// Points Omoio at a game that moved. Refused when the folder or file holds
/// another game.
export function findGame(titleId: string, path: string): Promise<Game> {
  return invoke("find_game", { titleId, path });
}

/// What to tell someone before a game that may not run well, or a Skylanders
/// game the portal menu doesn't work in, is imported.
export interface ImportWarning {
  title: string;
  console: Console;
  console_name: string;
  /// "Omoio's portal menu doesn't work in Skylanders SuperChargers on the
  /// PS3, so you can only play it with a portal of your own, which hasn't
  /// been tried yet." Said first. Empty when the menu works or the game has
  /// no portal.
  portal: string;
  /// "RPCS3 rates it Ingame: it starts, but you may hit problems before the
  /// end." Empty when only the portal is warned about.
  rating: string;
  /// A problem the game is known to have on this console: "In RPCS3 the
  /// picture can freeze at random while the sound plays on." Empty for a game with none.
  problem: string;
  /// "The Wii U version is rated Playable in Cemu.", or with a portal
  /// warning "The portal menu works in the Wii U version." For a toy game,
  /// the version Omoio recommends, or that this is it. Empty when there is no
  /// such version.
  better: string;
  /// For Imaginators, what works of the Senseis and Creation Crystals an
  /// emulator makes. Empty for any other game.
  figures: string;
  /// Why this copy most likely won't play: part of it isn't there. Said
  /// before all else. Empty when nothing is known to be missing.
  files: string;
}

export interface ImportCheck {
  /// False when the game can only be told once an archive is unpacked, so
  /// the check is made after the import instead.
  checked: boolean;
  warning: ImportWarning | null;
}

/// Answered from the compatibility lists Omoio already holds, so it never
/// waits on the network.
export function importCheck(path: string): Promise<ImportCheck> {
  return invoke("import_check", { path });
}

/// The console something that couldn't be imported is for. Null when nothing
/// says.
export function importConsole(path: string): Promise<Console | null> {
  return invoke("import_console", { path });
}

/// The same warning for a game already in the library.
export function gameWarning(titleId: string): Promise<ImportWarning | null> {
  return invoke("game_warning", { titleId });
}

/// Why a game most likely won't play from the files it has. Null when nothing
/// is known to be missing, which doesn't make the copy a good one.
export async function filesMissing(titleId: string): Promise<string | null> {
  const why = await invoke<string | null>("files_missing", { titleId });
  return why && said(why);
}

/// Reads every byte of a game once and gives how many there were, or why it
/// stopped: "cancelled", or in words to show.
export async function checkFiles(titleId: string): Promise<number> {
  return invoke<number>("check_files", { titleId }).catch((err) => {
    throw typeof err === "string" ? said(err) : err;
  });
}

export function stopCheckingFiles(): Promise<void> {
  return invoke("stop_checking_files");
}

export function onFilesChecked(handler: (progress: { title_id: string; done: number; of: number }) => void): Promise<UnlistenFn> {
  return listen<{ title_id: string; done: number; of: number }>("files-checked", (event) => handler(event.payload));
}

export function removeGame(titleId: string): Promise<void> {
  return invoke("remove_game", { titleId });
}

export function launchGame(titleId: string): Promise<void> {
  return invoke("launch_game", { titleId });
}

/// Why the game would end another one left open, start with part of it gone,
/// or with nobody answering player 1, asked before Play. The text says it all on its own. Null when
/// all is well.
export function launchWarning(titleId: string): Promise<{ title: string; text: string } | null> {
  return invoke("launch_warning", { titleId });
}

/// The game a desktop shortcut started Omoio for, handed out once. Null when
/// there is none; refused with a message when it isn't in the library.
export function askedGame(): Promise<string | null> {
  return invoke("asked_game");
}

/// Omoio was started again, by a shortcut to a game, while it was open.
export function onStartAsked(handler: () => void): Promise<UnlistenFn> {
  return listen("start-asked", () => handler());
}

export function makeShortcut(titleId: string): Promise<void> {
  return invoke("make_shortcut", { titleId });
}

export interface Playing {
  title_id: string;
  title: string;
  console: Console;
}

/// Stops the game, or calls off one that is starting: its `launchGame` then
/// fails with "cancelled", or the game closes again.
export function stopGame(): Promise<void> {
  return invoke("stop_game");
}

/// What Omoio is in the middle of that a restart would cut off, said for the
/// player. Null when nothing is.
export function restartBlocked(): Promise<string | null> {
  return invoke("restart_blocked");
}

/// Writes a step of Omoio's own update in its log.
export function noteUpdate(what: string): Promise<void> {
  return invoke("note_update", { what });
}

/// The version whose installer is about to start, or null when it didn't.
export function updateStarts(version: string | null): Promise<void> {
  return invoke("update_starts", { version });
}

/// The version an installer was started for that didn't go in, told once.
export function updateMissed(): Promise<string | null> {
  return invoke("update_missed");
}

export function playingGame(): Promise<Playing | null> {
  return invoke("playing_game");
}

/// What to say while the running game is prepared for its first start, and
/// null once it has been.
export function firstStart(): Promise<string | null> {
  return inWords("first_start");
}

export function setGameFullscreen(fullscreen: boolean): Promise<void> {
  return invoke("set_game_fullscreen", { fullscreen });
}

export function onGameStarted(handler: (playing: Playing) => void): Promise<UnlistenFn> {
  return listen<Playing>("game-started", (event) => handler(event.payload));
}

/// The game that ended, which isn't always the last one started: one stopped
/// for the next says so while that starts.
export function onGameStopped(handler: (ended: Playing) => void): Promise<UnlistenFn> {
  return listen<Playing>("game-stopped", (event) => handler(event.payload));
}

/// A session's record is written, a few seconds after "game-stopped" when
/// Omoio waits for Windows' report of how the emulator ended.
export function onSessionKept(handler: () => void): Promise<UnlistenFn> {
  return listen("session-kept", () => handler());
}

export function onGameFullscreen(handler: (on: boolean) => void): Promise<UnlistenFn> {
  return listen<boolean>("game-fullscreen", (event) => handler(event.payload));
}

/// Once a game has started, when its emulator couldn't find a player's
/// controller, a run's figure couldn't be saved, or a toy's menu couldn't be
/// opened. The message is worded for the person playing.
export function onPadNotFound(handler: (message: string) => void): Promise<UnlistenFn> {
  return listen<string>("pad-not-found", (event) => handler(said(event.payload)));
}

/// When the emulator wouldn't start the game and said why, right before
/// "game-stopped", or right after it when only the emulator's log told. The
/// message is worded for the person playing. `opengl` is the game to try
/// again with `useOpenGl`, when Vulkan failed for it.
export interface Refused {
  /// The game it is about. A reason read from the log can come once another
  /// game has been started.
  title_id: string;
  message: string;
  opengl: string | null;
}

export function onGameRefused(handler: (refused: Refused) => void): Promise<UnlistenFn> {
  return listen<Refused>("game-refused", ({ payload }) => handler({ ...payload, message: said(payload.message) }));
}

/// A game whose window is long in coming, with its emulator stuck before it.
/// Nothing is stopped until the player says so, with `stopGame`. Sent again
/// after as long a wait. The message is worded for the person playing.
export interface HeldUp {
  title_id: string;
  title: string;
  emulator: string;
  message: string;
}

export function onGameHeldUp(handler: (heldUp: HeldUp) => void): Promise<UnlistenFn> {
  return listen<HeldUp>("game-held-up", ({ payload }) => handler({ ...payload, message: said(payload.message) }));
}

/// Puts one Wii U game on OpenGL. Its settings can put it back.
export function useOpenGl(titleId: string): Promise<void> {
  return invoke("use_opengl", { titleId });
}

export interface Machine {
  rpcs3: string | null;
  cpu: string | null;
  os: string | null;
  gpu: string | null;
  renderer: string | null;
}

export interface PlaySession {
  /// Which console it ran on. Sessions kept before this was recorded were PS3.
  console?: Console;
  title_id: string;
  title: string;
  started: string;
  seconds: number;
  ending: "stopped" | "closed" | "crashed" | "refused";
  machine: Machine;
  /// The lines worth reading from the emulator's own log.
  problems: string[];
  /// The emulator's exit code, when Omoio read one. Its words are in notes.
  exit_code?: number | null;
  /// Omoio's own notes on how the session ended, a line each: the exit code
  /// in words and what Windows logged. Empty in sessions kept before them.
  notes?: string[];
  /// The one line the Logs page shows for the session, in plain words.
  /// Sessions kept before it was written have none, and the page works one
  /// out from problems as it always did.
  summary?: string | null;
  log_file: string;
}

export function listSessions(titleId?: string): Promise<PlaySession[]> {
  return invoke("list_sessions", { titleId: titleId ?? null });
}

export function readSessionLog(path: string): Promise<string> {
  return invoke("read_session_log", { path });
}

export function sessionPrompt(logFile: string): Promise<string> {
  return invoke("session_prompt", { logFile });
}

export interface Places {
  data: string;
  library: string;
  settings: string;
  logs: string;
  covers: string;
  figures: string;
  rpcs3: string;
  games_folder: string | null;
}

export function getPlaces(): Promise<Places> {
  return invoke("get_places");
}

export interface GameOption {
  /// The setting's full path through the emulator's config, joined with
  /// newlines. A section name can contain a slash, so nothing gentler is safe.
  key: string;
  group: string;
  name: string;
  label: string;
  hint: string;
  kind: "choice" | "number" | "switch" | "text";
  choices: string[];
  default: string;
  min: number;
  max: number;
  common: boolean;
}

/// path -> value. Anything absent is RPCS3's own default.
export type ChosenSettings = Record<string, string>;

/// Everything the settings sheet needs for one game.
export interface GameSettings {
  /// The emulator's name, as in "Cemu default".
  emulator: string;
  options: GameOption[];
  /// What this game is set to.
  chosen: ChosenSettings;
  /// Why Omoio set any of them itself, by key.
  reasons: Record<string, string>;
  /// The ones among them that are Omoio's while nothing is chosen, rather than
  /// the emulator's own default.
  omoio_defaults: string[];
  /// The groups the Common tab shows, in order.
  common_groups: string[];
  /// How large the game is drawn, as one choice above the settings.
  picture: Picture | null;
  /// How many frames a second it runs at, where a community pack offers more.
  smooth: Smooth | null;
}

export interface Smooth {
  /// Null at the game's own rate.
  now: number | null;
  /// That rate. Null where it isn't known for certain.
  own: number | null;
  /// Those to choose from above that, lowest first.
  rates: number[];
  /// The most this screen shows. Null when Windows doesn't say.
  screen: number | null;
  /// What goes wrong in the game with it.
  about: string;
}

export interface Picture {
  /// The setting it is, among `options`. Null where it isn't one, and
  /// `setPicture` sets it.
  key: string | null;
  /// What that setting is worth while nothing is chosen for it.
  standard: string;
  /// One of the choices' values, or another the player set.
  now: string;
  /// How large that is, "1920 x 1080".
  now_size: string;
  choices: { id: "original" | "fits" | "best"; value: string; size: string; hint: string; what: string }[];
}

/// The one setting that is Omoio's own rather than the emulator's.
export const OWN_PORTAL = "Controls\nPortal";

/// The player's own Portal of Power (real_portal.rs).
export interface RealPortal {
  state: "not-plugged-in" | "needs-getting-ready" | "ready" | "not-all-ready" | "replug" | "wrong-kind" | "game-runs";
  /// The state in a few words, and what to know about it.
  short: string;
  text: string;
  /// What else to know, for the pages. The card leaves it out.
  more: string;
  /// What the button beside it does.
  can: "get-ready" | "put-back" | null;
}

const portalSaid = (portal: RealPortal): RealPortal => ({ ...portal, short: said(portal.short), text: said(portal.text), more: said(portal.more) });

export async function realPortal(): Promise<RealPortal> {
  return portalSaid(await invoke("real_portal"));
}

/// Switches it to the driver games need. Windows asks for permission first,
/// and why nothing was changed comes back in words for the player.
export async function getPortalReady(): Promise<RealPortal> {
  return portalSaid(await invoke("get_portal_ready"));
}

/// Gives it Windows' usual driver back, asked for in the same way.
export async function putPortalBack(): Promise<RealPortal> {
  return portalSaid(await invoke("put_portal_back"));
}

/// Windows got its yes, and the driver is being switched.
export function onPortalSwitching(handler: () => void): Promise<UnlistenFn> {
  return listen("portal-switching", () => handler());
}

/// A portal was plugged in (true) or pulled out (false).
export function onPortalPlugged(handler: (pluggedIn: boolean) => void): Promise<UnlistenFn> {
  return listen<boolean>("portal-plugged", ({ payload }) => handler(payload));
}

export function setAskAboutPortal(ask: boolean): Promise<void> {
  return invoke("ask_about_portal", { ask });
}

/// The Skylanders games in the library, and how many of them are set to the
/// player's own portal (own_portal.rs).
export interface OwnPortalGames {
  all: number;
  own: number;
  /// Which of them turn older portals away, or empty.
  takes: string;
}

const gamesSaid = (games: OwnPortalGames): OwnPortalGames => ({ ...games, takes: said(games.takes) });

export async function ownPortalGames(): Promise<OwnPortalGames> {
  return gamesSaid(await invoke("own_portal_games"));
}

export async function setOwnPortalGames(own: boolean): Promise<OwnPortalGames> {
  return gamesSaid(await invoke("set_own_portal_games", { own }));
}

/// Whether the emulator's own settings are still to come. RPCS3 has none to
/// offer until it has run once.
export function settingsToCome(settings: GameSettings): boolean {
  return settings.options.every((option) => option.key === OWN_PORTAL);
}

export function gameSettings(titleId: string): Promise<GameSettings> {
  return invoke("game_settings", { titleId });
}

/// For a `Picture` that isn't one of the game's settings.
export function setPicture(titleId: string, value: string): Promise<void> {
  return invoke("set_picture", { titleId, value });
}

/// Null puts it back to the game's own rate.
export function setSmooth(titleId: string, rate: number | null): Promise<void> {
  return invoke("set_smooth", { titleId, rate });
}

/// The setting for texture files of the player's own, where a game has one.
export const OWN_TEXTURES = "Video_Settings\nHiresTextures";

/// How many of them a game has.
export function ownTextures(titleId: string): Promise<number> {
  return invoke("own_textures", { titleId });
}

export function openOwnTextures(titleId: string): Promise<void> {
  return invoke("open_own_textures", { titleId });
}

/// One row of "Runs slowly?" (src-tauri/src/slow.rs).
export interface SlowRow {
  id: string;
  name: string;
  /// What it is set to now, or empty.
  now: string;
  text: string;
  /// Empty for a row that only tells.
  button: string;
  /// What the button opens in place of changing something: "settings", or
  /// another game by its title id.
  opens: string;
}

export interface Slow {
  about: string;
  rows: SlowRow[];
  /// Said below the rows, or empty.
  note: string;
  /// How the change just made went.
  said: string;
}

const slowSaid = ({ about, rows, note, said: went }: Slow): Slow => ({
  about: said(about),
  rows: rows.map((row) => ({ ...row, name: said(row.name), now: saidAs(row.now, "slow"), text: said(row.text), button: said(row.button) })),
  note: said(note),
  said: said(went),
});

export async function slowSteps(titleId: string): Promise<Slow> {
  return slowSaid(await invoke("slow_steps", { titleId }));
}

/// Does what the button of that row says.
export async function slowChange(titleId: string, id: string): Promise<Slow> {
  return slowSaid(await invoke("slow_change", { titleId, id }));
}

/// "No sound?" (src-tauri/src/no_sound.rs), answered as "Runs slowly?" is.
export async function soundSteps(titleId: string): Promise<Slow> {
  return slowSaid(await invoke("sound_steps", { titleId }));
}

export async function soundChange(titleId: string, id: string): Promise<Slow> {
  return slowSaid(await invoke("sound_change", { titleId, id }));
}

/// How loud Windows plays this game, in percent, or null while nobody chose
/// for it (src-tauri/src/no_sound.rs).
export function gameVolume(titleId: string): Promise<number | null> {
  return invoke("game_volume", { titleId });
}

export function setGameVolume(titleId: string, percent: number): Promise<void> {
  return invoke("set_game_volume", { titleId, percent });
}

/// How many bytes of the graphics made ready for a game can be cleared.
export function preparedGraphics(titleId: string): Promise<number> {
  return invoke("prepared_graphics", { titleId });
}

/// Clears them, and says how much that was.
export function clearPreparedGraphics(titleId: string): Promise<number> {
  return invoke("clear_prepared_graphics", { titleId });
}

export function setGameSettings(titleId: string, chosen: ChosenSettings): Promise<void> {
  return invoke("set_game_settings", { titleId, chosen });
}

export interface Settings {
  games_folder: string | null;
  start_fullscreen: boolean;
  /// Open Omoio in Big Picture, for a PC under a TV.
  start_in_big_picture: boolean;
  /// Copy a game's saves each time it was played.
  copy_saves_after_play: boolean;
  show_fps: boolean;
  big_picture_text: BigPictureText;
  /// Look for and download new versions of Omoio without being asked.
  auto_update: boolean;
  /// Install new versions of the emulators without being asked.
  auto_update_emulators: boolean;
  /// The player went back to an earlier RPCS3, which stays until they ask.
  hold_rpcs3: boolean;
  /// Say which button opens the menu while a game asks for a figure.
  place_line: boolean;
  /// Leave the toy menus out of streams, recordings and screenshots.
  hide_menu_from_capture: boolean;
  /// Keep the portal menu's tabs to the figures of the game being played.
  own_figures_only: boolean;
  /// Leave the special editions out of the portal menu, but for saved ones.
  hide_special_editions: boolean;
  /// What a friend sees this player called, once they have said.
  friends_see?: string;
  /// The toys whose first-time guide has been shown.
  toy_guides_seen: Toy[];
  /// Whether Omoio asks to get a real portal ready when it finds one.
  ask_about_portal: boolean;
  /// Skylanders among the places at the top, once one has been played.
  show_skylanders: boolean;
  keep_sessions: number;
  /// The resolution scale Omoio set for this machine, once it has.
  tuned_scale: number | null;
  /// Real covers from RAWG in place of the generated tiles. Off until asked for.
  covers: boolean;
  /// The user's own RAWG key, kept on this machine only.
  rawg_key: string | null;
  /// The language games start in, by LanguageChoice id. Absent while each
  /// emulator keeps its own.
  game_language?: string;
  /// The language Omoio is in. Absent for someone who had Omoio before it had
  /// languages, whose Omoio is in English.
  omoio_language?: LanguageId | "windows";
  /// The kind of pad every pad's buttons are named as. Absent while they go
  /// by the pad.
  buttons_shown_as?: string;
}

export function getSettings(): Promise<Settings> {
  return invoke("get_settings");
}

/// The language Omoio is in, or "windows" to go by Windows. The page has
/// to load again after.
export function setLanguage(id: string): Promise<void> {
  return invoke("set_language", { id });
}

/// Windows' language, for someone whose Omoio is in English only because it
/// had no other. Given out once, so it is asked for when it can be shown.
export function languageOffer(): Promise<{ id: LanguageId; words: string } | null> {
  return invoke("language_offer");
}

/// Whether to ask the player to support Omoio, after some hours of play.
/// True once, so it is asked for when it can be shown.
export function supportOffer(): Promise<boolean> {
  return invoke("support_offer");
}

/// Whether this version of Omoio has news its player hasn't been shown.
export function whatsNewDue(): Promise<boolean> {
  return invoke("whats_new_due");
}

export function whatsNewSeen(): Promise<void> {
  return invoke("whats_new_seen");
}

export function setStartFullscreen(on: boolean): Promise<void> {
  return invoke("set_start_fullscreen", { on });
}

/// How large Big Picture is drawn. Anything else is "standard".
export type BigPictureText = "standard" | "large" | "larger";

export function setBigPictureText(size: BigPictureText): Promise<void> {
  return invoke("set_big_picture_text", { size });
}

export function setStartInBigPicture(on: boolean): Promise<void> {
  return invoke("set_start_in_big_picture", { on });
}

export function setShowFps(on: boolean): Promise<void> {
  return invoke("set_show_fps", { on });
}

export function setCopySavesAfterPlay(on: boolean): Promise<void> {
  return invoke("set_copy_saves_after_play", { on });
}

export function setToyGuideSeen(toy: Toy): Promise<void> {
  return invoke("set_toy_guide_seen", { toy });
}

export function setPlaceLine(on: boolean): Promise<void> {
  return invoke("set_place_line", { on });
}

export function setHideMenuFromCapture(on: boolean): Promise<void> {
  return invoke("set_hide_menu_from_capture", { on });
}

export function setOwnFiguresOnly(on: boolean): Promise<void> {
  return invoke("set_own_figures_only", { on });
}

export function setHideSpecialEditions(on: boolean): Promise<void> {
  return invoke("set_hide_special_editions", { on });
}

export function setAutoUpdate(on: boolean): Promise<void> {
  return invoke("set_auto_update", { on });
}

/// `kind` is a value of BUTTONS_AS (components/padNames.ts).
export function setButtonsShownAs(kind: string): Promise<void> {
  return invoke("set_buttons_shown_as", { kind });
}

export function setAutoUpdateEmulators(on: boolean): Promise<void> {
  return invoke("set_auto_update_emulators", { on });
}

export function setShowSkylanders(on: boolean): Promise<void> {
  return invoke("set_show_skylanders", { on });
}

/// Whether Skylanders is a place: one has been played, and it isn't switched
/// off.
export function showsSkylanders(): Promise<boolean> {
  return invoke("shows_skylanders");
}

export interface BigPictureState {
  on: boolean;
  /// A game is running with its picture taken off the screen, waiting
  /// behind Big Picture.
  suspended: boolean;
}

export function bigPicture(): Promise<BigPictureState> {
  return invoke("big_picture");
}

export function setBigPicture(on: boolean): Promise<void> {
  return invoke("set_big_picture", { on });
}

/// Puts the game waiting behind Big Picture back on the screen.
export function resumeGame(): Promise<void> {
  return invoke("resume_game");
}

export function onBigPicture(handler: (state: BigPictureState) => void): Promise<UnlistenFn> {
  return listen<BigPictureState>("big-picture", (event) => handler(event.payload));
}

export function setKeepSessions(keep: number): Promise<void> {
  return invoke("set_keep_sessions", { keep });
}

export function revealFolder(path: string): Promise<void> {
  return invoke("reveal_folder", { path });
}

export function forgetAllGames(): Promise<void> {
  return invoke("forget_all_games");
}

/// Writes one text file to send when asking for help, about a session or
/// about Omoio alone.
export function saveReport(logFile: string | null, to: string): Promise<void> {
  return invoke("save_report", { logFile, to });
}

/// Puts a report about this game on the desktop and shows it there. Resolves
/// to the file's name.
export function reportGame(titleId: string): Promise<string> {
  return invoke("report_game", { titleId });
}

/// Omoio's own log, omoio.log in the logs folder.
export function readOmoioLog(): Promise<string> {
  return invoke("read_omoio_log");
}

export function clearSessionLogs(): Promise<void> {
  return invoke("clear_session_logs");
}

export function getGamesFolder(): Promise<string | null> {
  return invoke("get_games_folder");
}

export function setGamesFolder(path: string): Promise<void> {
  return invoke("set_games_folder", { path });
}

export function importArchive(path: string): Promise<Imported> {
  return invoke("import_archive", { path });
}

/// What the archives among several files need unpacked, in bytes. Null with
/// no archive among them. `free` is null when Windows doesn't say.
export interface ImportRoom {
  needed: number;
  free: number | null;
  unknown: number;
}

export function importRoom(paths: string[]): Promise<ImportRoom | null> {
  return invoke("import_room", { paths });
}

/// The same paths with updates and add-ons last, so each comes after its game.
export function extrasLast(paths: string[]): Promise<string[]> {
  return invoke("extras_last", { paths });
}

/// The updates and add-ons in a game's emulator, in bytes. `elsewhere` says
/// why they can't be removed from here, when they can't.
export interface ExtrasThere {
  bytes: number;
  elsewhere: string | null;
}

/// Null with none.
export function extrasThere(titleId: string): Promise<ExtrasThere | null> {
  return invoke("extras_there", { titleId });
}

export function removeExtras(titleId: string): Promise<void> {
  return invoke("remove_extras", { titleId });
}

/// Before the first of a new import's calls: a Cancel from then on counts.
export function beginImport(): Promise<void> {
  return invoke("begin_import");
}

export function cancelImport(): Promise<void> {
  return invoke("cancel_import");
}

export interface ImportProgress {
  /// "checking" reads a copy unpacked before, to see that it is the same.
  stage: "checking" | "unpacking" | "identifying" | "copying";
  bytes: number;
  total: number;
}

export function onImportProgress(handler: (progress: ImportProgress) => void): Promise<UnlistenFn> {
  return listen<ImportProgress>("import-progress", (event) => handler(event.payload));
}

export function getFirmwareVersion(): Promise<string | null> {
  return invoke("get_firmware_version");
}

/// What is in the Downloads folder of the firmware the player gets from Sony.
export type FoundFirmware =
  | { state: "nothing" | "coming" }
  | { state: "ready"; path: string; version: string }
  | { state: "unfit"; says: string };

/// Looks once, after a moment unless it is the first look.
export async function lookForFirmware(begin: boolean): Promise<FoundFirmware> {
  const found = await invoke<FoundFirmware>("look_for_firmware", { begin });
  return found.state === "unfit" ? { ...found, says: said(found.says) } : found;
}

export function installFirmware(path: string): Promise<string> {
  return invoke("install_firmware", { path });
}

export interface Compatibility {
  known: boolean;
  label: string;
  tone: "go" | "warn" | "bad" | "mute";
  explanation: string;
  checked: string;
  stale: boolean;
  have_list: boolean;
}

export function gameCompatibility(titleId: string): Promise<Compatibility> {
  return invoke("game_compatibility", { titleId });
}

/// Every console's list, or only `console`'s.
export function refreshCompatibility(console?: Console): Promise<number> {
  return invoke("refresh_compatibility", { console: console ?? null });
}

export function cancelCompatibility(): Promise<void> {
  return invoke("cancel_compatibility");
}

export interface CompatProgress {
  stage: "names";
  bytes: number;
  total: number;
}

export function onCompatProgress(
  handler: (progress: CompatProgress) => void
): Promise<UnlistenFn> {
  return listen<CompatProgress>("compat-progress", (event) => handler(event.payload));
}

/// One thing an emulator's community publishes for a game: a patch, a
/// graphic pack.
export interface Pack {
  /// The emulator's own key for it, handed back unchanged to switch it.
  id: string;
  name: string;
  /// Graphics, Mods, Fixes and so on, for grouping.
  kind: string;
  about: string;
  /// Who made it, and its version.
  by: string;
  on: boolean;
  applies: boolean;
  /// Why it can't be switched on, when it can't.
  needs: string | null;
  /// Why it is on without being asked, when it is.
  on_because: string | null;
  /// What it can do that switching it off doesn't undo.
  warning: string | null;
  /// The player added it, and can remove it again.
  added: boolean;
  choices: PackChoice[];
}

export interface PackChoice {
  /// Empty when the pack gives the choice no name.
  name: string;
  options: string[];
  chosen: string;
}

export interface Packs {
  /// False until the packs have been downloaded.
  have_list: boolean;
  /// Who makes them: "the Cemu community".
  source: string;
  /// Why none can be shown yet, when there is a reason.
  waiting: string | null;
  /// They come with the emulator, as Dolphin's do, so there is nothing to
  /// download or check for.
  with_emulator: boolean;
  /// Whether the player can add a pack of their own.
  can_add: boolean;
  /// An update kept the player's old packs in a folder of their own, and they
  /// haven't been told yet.
  kept_aside: boolean;
  packs: Pack[];
}

export interface PackChange {
  id: string;
  on: boolean;
  choices: Record<string, string>;
}

/// A game from the catalogue isn't in the library, so it names its console.
export function communityPacks(titleId: string, console?: Console): Promise<Packs> {
  return invoke("community_packs", { titleId, console: console ?? null });
}

export function setCommunityPack(titleId: string, change: PackChange): Promise<void> {
  return invoke("set_community_pack", { titleId, change });
}

/// A pack among what was dropped on the window.
export interface DroppedPack {
  /// Empty when it can't be told before it is unpacked.
  name: string;
  /// The games in the library it is for.
  games: string[];
  /// Which game it is for shows only once it is unpacked.
  game_unknown: boolean;
  /// Why it can't be added, when it can't.
  why: string | null;
}

/// Null for anything that is no pack.
export async function droppedPack(path: string): Promise<DroppedPack | null> {
  const pack = await invoke<DroppedPack | null>("dropped_pack", { path });
  return pack && { ...pack, why: pack.why && said(pack.why) };
}

/// A pack that was added, and one of the games it is for.
export interface AddedPack {
  name: string;
  title_id: string;
  title: string;
  console: Console;
}

/// Adds a pack of the player's own, from a .zip, a .7z or a folder, to a game
/// or, without one, to whichever game in the library it is for. Its progress
/// comes as the download's does, and `cancelCommunity` stops it.
export function addCommunityPack(path: string, titleId: string | null): Promise<AddedPack> {
  return invoke("add_community_pack", { path, titleId });
}

export function openKeptPacks(console: Console): Promise<void> {
  return invoke("open_kept_packs", { console });
}

export function keptPacksTold(console: Console): Promise<void> {
  return invoke("kept_packs_told", { console });
}

/// The heading over packs the community's download didn't bring, as Rust says
/// it in `kind`.
export const ADDED_BY_YOU = "Added by you";

export function removeCommunityPack(titleId: string, id: string): Promise<void> {
  return invoke("remove_community_pack", { titleId, id });
}

/// Downloads the newest packs for a console's emulator. Returns how many
/// there are.
export function refreshCommunity(console: Console): Promise<number> {
  return invoke("refresh_community", { console });
}

export function cancelCommunity(): Promise<void> {
  return invoke("cancel_community");
}

export function onCommunityProgress(handler: (progress: InstallProgress) => void): Promise<UnlistenFn> {
  return listen<InstallProgress>("community-progress", (event) => handler(event.payload));
}

export interface ScanProgress {
  stage: "looking" | "reading";
  done: number;
  total: number;
  title: string;
}

export interface ScanResult {
  added: number;
  /// Games the library had without their files, which play again now.
  found_again: number;
  already_there: number;
  /// What was left out for a reason not counted below.
  not_games: number;
  /// PS3 disc images left out because their key file isn't beside them.
  encrypted: number;
  /// Wii U disc images left out for want of the user's keys.
  without_keys: number;
  /// Wii U disc images left out because another game's file has their name.
  same_name: number;
  /// 3DS games left out because they are encrypted, .cia files, which are
  /// imported one at a time because each has to be unpacked, and compressed
  /// 3DS files.
  encrypted_3ds: number;
  packages: number;
  compressed_3ds: number;
  /// .zip, .7z and .rar files a scan met and didn't open.
  archives: number;
  cancelled: boolean;
  /// The games added that may not run well.
  warnings: ImportWarning[];
}

export function scanFolder(path: string): Promise<ScanResult> {
  return invoke("scan_folder", { path });
}

/// A copy of an emulator the player had before Omoio.
export interface OldEmulator {
  copy: number;
  name: string;
  console: Console;
  folder: string;
}

/// Those Windows knows of, and any picked since Omoio started. Reads nothing
/// in them.
export function oldEmulators(): Promise<OldEmulator[]> {
  return invoke("old_emulators");
}

export function chooseOldEmulator(path: string): Promise<OldEmulator> {
  return invoke("choose_old_emulator", { path });
}

/// One thing that can come over, by the number `bringOver` takes. That number
/// is another after the next look, and `key` stays: the same game's saves in
/// two old copies have the same.
export interface OldRow {
  id: number;
  key: string;
  name: string;
  /// Where in the old copy a save is, such as "slot B", when that has to be
  /// told.
  place: string | null;
  bytes: number;
  /// When a save was last changed, and Omoio's own for the same game.
  changed: number;
  ours: number | null;
  /// How many trophies are unlocked in the old set and in Omoio's, where
  /// both have some.
  unlocked: [number, number] | null;
  /// How much longer a game was played than what came over before.
  seconds: number;
  /// Brought over once already, and Omoio's is another now.
  before: boolean;
  /// A pack for a game Omoio has, where it may have been switched off.
  unsure: boolean;
}

export interface OldCard extends OldEmulator {
  installed: boolean;
  users: [string, string][];
  user: string | null;
  keys: OldRow[];
  games: OldRow[];
  saves: OldRow[];
  trophies: OldRow[];
  both_trophies: OldRow[];
  figures: OldRow[];
  time: OldRow[];
  packs: OldRow[];
  /// Whether figures are played with in this emulator at all.
  portal: boolean;
  /// Whether the emulator remembers where figures are.
  knows_figures: boolean;
  /// The folder picked last for them has none.
  no_figures: boolean;
  /// Games that can't be added, each with why.
  refused: [string, string][];
  /// Saves and games of the player's that stay, and what else does.
  left: string[];
  stays: string[];
  problems: string[];
}

/// `open` is an old emulator that has to be closed first.
export interface OldLook {
  open: string | null;
  cards: OldCard[];
  drive: string;
  free: number | null;
}

/// Whose saves to look at and which folders to look for figures in, where
/// that was chosen.
export interface OldChoice {
  copy: number;
  user: string | null;
  figures: string[];
}

export function lookOver(choices: OldChoice[]): Promise<OldLook> {
  return invoke("look_over", { choices });
}

export interface Brought {
  open: string | null;
  keys: number;
  games: number;
  saves: number;
  kept: number;
  trophies: number;
  figures: number;
  /// Games whose play time came over, and packs that are now on.
  time: number;
  packs: number;
  ps3_saves: boolean;
  failed: [string, string][];
  stopped: boolean;
  why: string | null;
  inside: [string, number][];
}

/// Brings what was picked over, with the old save in use for the games in
/// `useTheirs`. `cancelImport` stops it after the thing it is on.
export function bringOver(picked: number[], useTheirs: number[]): Promise<Brought> {
  return invoke("bring_over", { picked, useTheirs });
}

export interface BringOverProgress {
  stage: "reading" | "games" | "saves" | "trophies" | "figures" | "rest";
  done: number;
  total: number;
}

export function onBringOverProgress(handler: (progress: BringOverProgress) => void): Promise<UnlistenFn> {
  return listen<BringOverProgress>("bring-over-progress", (event) => handler(event.payload));
}

export function onScanProgress(handler: (progress: ScanProgress) => void): Promise<UnlistenFn> {
  return listen<ScanProgress>("scan-progress", (event) => handler(event.payload));
}

export interface GameUpdate {
  version: string;
  size: number;
  sha1: string;
  url: string;
  firmware: string;
}

export function gameUpdates(titleId: string): Promise<GameUpdate[]> {
  return invoke("game_updates", { titleId });
}

export function installUpdate(titleId: string, update: GameUpdate): Promise<void> {
  return invoke("install_update", { titleId, update });
}

export function cancelUpdate(): Promise<void> {
  return invoke("cancel_update");
}

/// How far an update run has got, across every package in it.
export interface UpdateProgress {
  /// The version being downloaded or installed right now.
  version: string;
  /// Which package this is, counted from 1, and how many there are.
  step: number;
  steps: number;
  /// Bytes downloaded across the whole run, and the size of the whole run.
  bytes: number;
  total: number;
  /// True once this package is downloaded and is being installed.
  installing: boolean;
}

export function onUpdateProgress(handler: (progress: UpdateProgress) => void): Promise<UnlistenFn> {
  return listen<UpdateProgress>("update-progress", (event) => handler(event.payload));
}

/// The saves couldn't be copied before an update, which goes ahead anyway.
export function onSavesBackupFailed(handler: () => void): Promise<UnlistenFn> {
  return listen("saves-backup-failed", () => handler());
}

export interface SaveBackup {
  /// Seconds since the epoch, like the session logs use.
  made: number;
  bytes: number;
  /// Not always one: a game can keep several save folders, or several
  /// files on a GameCube memory card.
  saves: number;
  /// Omoio took it after the game was played, and removes it once there are
  /// enough newer ones.
  automatic: boolean;
  /// What the game had before another copy was put back.
  replaced: boolean;
  /// From the emulator the player had before Omoio.
  brought: boolean;
}

/// Whether the game has saved anything, the copies kept, and why Omoio took
/// none after it was last played or couldn't look the game up, if so.
export async function gameSaves(titleId: string): Promise<[boolean, SaveBackup[], string | null]> {
  const [any, copies, why] = await invoke<[boolean, SaveBackup[], string | null]>("game_saves", { titleId });
  return [any, copies, why && said(why)];
}

/// Omoio copied a game's saves after it was played.
export function onSavesCopied(handler: (titleId: string) => void): Promise<UnlistenFn> {
  return listen<string>("saves-copied", (event) => handler(event.payload));
}

/// Makes a copy Omoio took the player's own, so Omoio never removes it.
export function keepBackup(titleId: string, made: number): Promise<void> {
  return invoke("keep_backup", { titleId, made });
}

export interface Trophy {
  id: number;
  name: string;
  detail: string;
  grade: "platinum" | "gold" | "silver" | "bronze" | null;
  /// Kept secret until it is unlocked.
  hidden: boolean;
  unlocked: boolean;
  /// Seconds since the epoch.
  unlocked_at: number | null;
}

export interface Trophies {
  /// Nearly always one; empty for a game without trophies.
  sets: { id: string; title: string; trophies: Trophy[] }[];
  /// The game has trophies Omoio can't list until it has run once.
  waiting: boolean;
  /// Its files can't be found, so Omoio can't tell which trophies it has.
  missing: boolean;
}

export function gameTrophies(titleId: string): Promise<Trophies> {
  return invoke("game_trophies", { titleId });
}

export function backUpSaves(titleId: string): Promise<SaveBackup | null> {
  return invoke("back_up_saves", { titleId });
}

export function restoreSaves(titleId: string, made: number): Promise<void> {
  return invoke("restore_saves", { titleId, made });
}

/// Clears the game's saves once they are copied, so it begins as new. Resolves
/// to the copy, or null when nothing was saved.
export function startSavesOver(titleId: string): Promise<SaveBackup | null> {
  return invoke("start_saves_over", { titleId });
}

/// Copies a backup into a folder made in `folder`, and says what it is called.
export function takeOutBackup(titleId: string, made: number, folder: string): Promise<string> {
  return invoke("take_out_backup", { titleId, made, folder });
}

/// Brings in a folder takeOutBackup made, as one more backup.
export function bringInBackup(titleId: string, folder: string): Promise<SaveBackup> {
  return invoke("bring_in_backup", { titleId, folder });
}

export function forgetBackup(titleId: string, made: number): Promise<void> {
  return invoke("forget_backup", { titleId, made });
}

export interface Account {
  username: string;
  /// Empty when RPCS3 is set to a combination no region of ours describes.
  region: string;
}

export interface RegionChoice {
  id: string;
  name: string;
  language: string;
}

export function getAccount(): Promise<Account> {
  return invoke("get_account");
}

export function listRegions(): Promise<RegionChoice[]> {
  return invoke("list_regions");
}

export function setUsername(name: string): Promise<string> {
  return invoke("set_username", { name });
}

export function setRegion(id: string): Promise<void> {
  return invoke("set_region", { id });
}

export interface LanguageChoice {
  id: string;
  name: string;
  /// Which consoles have no such language, so their games start in English.
  /// Null when every console has it.
  note: string | null;
}

export function listLanguages(): Promise<LanguageChoice[]> {
  return invoke("list_languages");
}

/// Null goes back to each emulator's own language.
export function setGameLanguage(id: string | null): Promise<void> {
  return invoke("set_game_language", { id });
}

export function needsSetup(): Promise<boolean> {
  return invoke("needs_setup");
}

export function finishSetup(): Promise<void> {
  return invoke("finish_setup");
}

/// A toy game set-up can be answered with, and the version to play.
export interface ToyVersion {
  name: string;
  console: Console;
  console_name: string;
  why: string;
}

export function toyVersions(): Promise<ToyVersion[]> {
  return invoke("toy_versions");
}

export interface PendingUpdate {
  title_id: string;
  title: string;
  installed: string;
  newest: string;
}

export function pendingUpdates(): Promise<[boolean, PendingUpdate[]]> {
  return invoke("pending_updates");
}

export type Console = "ps3" | "wiiu" | "wii" | "gamecube" | "n3ds";

/// Each console as it is usually shortened, where room is short.
export const CONSOLE_SHORT: Record<Console, string> = { ps3: "PS3", wiiu: "Wii U", wii: "Wii", gamecube: "GameCube", n3ds: "3DS" };

/// The emulator that runs each console. Dolphin runs two.
export const EMULATOR_OF: Record<Console, string> = { ps3: "RPCS3", wiiu: "Cemu", wii: "Dolphin", gamecube: "Dolphin", n3ds: "Azahar" };

export interface Release {
  title_id: string;
  region: string;
}

/// One game in the catalogue, however many times it was released.
export interface Listing {
  console: Console;
  console_name: string;
  /// Unique across the catalogue. Covers are cached under it.
  key: string;
  /// The game's name, or its title id when the list has none.
  name: string;
  named: boolean;
  /// The best any release of it is reported to do. Empty when nobody has.
  status: { label: string; tone: string; explanation: string };
  /// "Virtual Console" for an older console's game sold again, else empty.
  kind: string;
  regions: string[];
  /// Every release with a title id, the chosen region's first.
  releases: Release[];
  demo: boolean;
  owned: boolean;
  features: Game["features"];
  /// For a Skylanders game, whether Omoio's portal menu works in it. Null
  /// for any other game.
  portal_menu: boolean | null;
  /// For a Skylanders game the menu doesn't work in, where it does. Where
  /// the menu is offered untested, that it is.
  portal_note: string | null;
  /// For Imaginators, what works of the figures an emulator makes.
  figures_note: string | null;
  /// The toy the game is played with. Null for a game with no toy.
  toy: Toy | null;
  /// For a game played with a toy, whether its menu works in it, the
  /// portal menu among them. Null for any other game.
  toy_menu: boolean | null;
  /// For a Disney Infinity or LEGO Dimensions game the menu doesn't work
  /// in, where it does. A Skylanders game's is `portal_note`.
  toy_note: string | null;
  /// For a game played in Omoio, what its card and page say beside `status`,
  /// which stays the list's own. Null for any other game.
  tested: Played | null;
  /// Whether this is the version of a toy game to play. Null for any other
  /// game.
  advice: Advice | null;
}

export interface CatalogueFilter {
  query: string;
  console: Console | null;
  region: string;
  runs: string;
  hide_demos: boolean;
  sort: string;
  limit: number;
}

export interface CatalogueView {
  have_list: boolean;
  consoles: { console: Console; name: string }[];
  missing: Console[];
  total: number;
  shown: Listing[];
  sources: { label: string; url: string }[];
}

export function catalogue(filter: CatalogueFilter): Promise<CatalogueView> {
  return invoke("catalogue", { filter });
}

export function addToLibrary(console: Console, titleId: string, title: string): Promise<void> {
  return invoke("add_to_library", { console, titleId, title });
}

export interface InstalledPackage {
  /// The folder it is installed in, which removing it takes.
  folder: string;
  title_id: string;
  title: string;
  version: string;
  size_bytes: number;
}

export function installedPackages(): Promise<InstalledPackage[]> {
  return invoke("installed_packages");
}

export function installPackage(path: string): Promise<void> {
  return invoke("install_package", { path });
}

export function removePackage(folder: string): Promise<void> {
  return invoke("remove_package", { folder });
}

export type DroppedKind = "folder" | "archive" | "unknown";

export function droppedKind(path: string): Promise<DroppedKind> {
  return invoke("dropped_kind", { path });
}

/// Which kind of pad, for its drawing and the names on its buttons.
export type PadFamily = "xbox" | "playstation" | "nintendo" | "generic" | "keyboard";

export interface Pad {
  /// How the emulators address it, e.g. "XInput Pad #1".
  device: string;
  name: string;
  handler: string;
  family: PadFamily;
}

export interface PlayerSetup {
  pad: Pad;
  /// Whether that pad is plugged in right now.
  connected: boolean;
  /// Every place on a pad, by SDL name such as "South", and the input on this
  /// player's pad standing for it. On the keyboard, its keys and mouse inputs
  /// separated by spaces, keys by their KeyboardEvent.code, such as "KeyW".
  buttons: Record<string, string>;
  /// How fast the mouse turns a stick, in percent.
  mouse: number;
}

/// What a keyboard-and-mouse player can be given (core/keys.rs).
export interface KeyboardChoices {
  /// The pad a player is given to play on the keyboard and mouse.
  pad: Pad;
  /// Every key, by its KeyboardEvent.code.
  keys: string[];
  /// "MouseLeft", "WheelUp" and the rest.
  mouse_buttons: string[];
  /// "MouseMoveLeft" and the rest, which turn a stick.
  mouse_moves: string[];
  /// Keys that can't be given, with why.
  refused: [string, string][];
  /// The slowest and fastest the mouse can go, in percent.
  mouse_range: [number, number];
  /// What each place starts with on the keyboard, "" for nothing.
  defaults: Record<string, string>;
}

/// What one console calls each place on a pad.
export interface ConsoleButtons {
  console: Console;
  name: string;
  buttons: Record<string, string>;
}

export interface ControllerView {
  connected: Pad[];
  /// Players one to four, in order.
  players: PlayerSetup[];
  /// Every pad a player can be given, plugged in or not.
  pads: Pad[];
  /// False until the layout is kept. The players shown are then the ones
  /// pressing Play will set up.
  saved: boolean;
  own: boolean;
  /// Every game with a layout of its own, by title id.
  own_layouts: string[];
  /// The emulator this game plays on a layout made in, in place of these
  /// players.
  made_in: string | null;
  /// Every place a layout covers.
  inputs: string[];
  consoles: ConsoleButtons[];
  keyboard: KeyboardChoices;
  /// Game controllers Windows lists while Omoio shows none.
  unread: number;
  /// A Switch 2 controller is plugged in, which Omoio can't read.
  switch_2: boolean;
  /// The one Joy-Con that is connected, when its other half isn't.
  lone_joy_con: "left" | "right" | null;
  /// The pads plugged in whose buttons Omoio may read as others.
  in_doubt: { name: string; eight_bit_do: boolean }[];
  /// A controller keeps leaving Windows and coming back.
  dropping: boolean;
  /// Which players use their own Wii Remote in Wii games. Null without
  /// Dolphin.
  own_remotes: boolean[] | null;
  /// Windows has a Bluetooth radio for those remotes.
  bluetooth: boolean;
}

export function controllerView(titleId: string): Promise<ControllerView> {
  return invoke("controller_view", { titleId });
}

/// Whether Steam is open, which can keep a pad to itself.
export function steamRunning(): Promise<boolean> {
  return invoke("steam_running");
}

/// `number` is the player, counted from 1.
export function setOwnRemote(number: number, own: boolean): Promise<void> {
  return invoke("set_own_remote", { number, own });
}

export function setUpController(titleId: string): Promise<void> {
  return invoke("set_up_controller", { titleId });
}

/// `number` is the player, counted from 1. `mouse` is the mouse's speed in
/// percent, for a keyboard-and-mouse player.
export function saveController(
  titleId: string,
  number: number,
  pad: Pad,
  buttons: Record<string, string>,
  mouse?: number
): Promise<void> {
  return invoke("save_controller", { titleId, number, pad, buttons, mouse: mouse ?? null });
}

/// Gives every game's players back what `controllerView` had for them.
export function undoControllers(players: PlayerSetup[]): Promise<void> {
  return invoke("undo_controllers", { players });
}

export function forgetController(titleId: string): Promise<void> {
  return invoke("forget_controller", { titleId });
}

/// The drawing of a button, the same as the game shows, as a whole SVG file
/// 64 high.
export interface ButtonSign {
  name: string;
  svg: string;
}

/// One thing a player does in a game, and what they press for it.
export interface GameAction {
  id: string;
  /// English, for `said`.
  name: string;
  /// One for a button, or the four ways of a stick. `inputs` are what the
  /// player presses, the first being the one the game shows, with a sign for
  /// each. `changed` is whether this game has another button for it than the
  /// controller settings.
  at: { place: string; inputs: string[]; signs: ButtonSign[]; changed: boolean }[];
  /// The one sign the game shows for it, null while nothing is on it.
  sign: ButtonSign | null;
  /// It can't be changed, as moving on a controller.
  fixed: boolean;
}

/// Whether a game shows the player's buttons, and why not.
export interface GamePictures {
  on: boolean;
  why: "first_start" | "off" | "emulator" | "edition" | "no_controller" | "portal" | "set_there" | null;
}

/// What a player presses in one game (src-tauri/src/game_buttons.rs).
export interface GameButtons {
  player: number;
  /// Everyone who would play now, by number.
  players: number[];
  /// The controller these are for, one of `devices`, which has one of each
  /// kind.
  pad: Pad;
  devices: Pad[];
  /// The controller this player would start with.
  plays_with: Pad;
  actions: GameAction[];
  /// Whether anything was picked for this game.
  changed: boolean;
  /// Everything a button can be changed to.
  choices: { input: string; sign: ButtonSign }[];
  /// Keys that can't be picked, each with why.
  refused: [string, string][];
  pictures: GamePictures;
  running: boolean;
}

/// What takes a change back, given to `undoGameButtons` as it came.
export type UndoButtons = { player: number };

export interface ButtonsChanged {
  buttons: GameButtons;
  /// What gave up a button, and has these inputs now. `action` is null for a
  /// button of the console's that is none of the game's actions.
  moved: { action: string | null; button: string; inputs: string[] }[];
  undo: UndoButtons;
}

/// `number` is the player, from 1, and `device` one of their `devices`, or
/// null for the one they would start with. Null for a game whose actions
/// Omoio doesn't know.
export function gameButtons(titleId: string, number: number, device: string | null): Promise<GameButtons | null> {
  return invoke("game_buttons", { titleId, number, device });
}

/// A button that is in use swaps.
export function setGameButton(titleId: string, number: number, device: string | null, place: string, input: string): Promise<ButtonsChanged> {
  return invoke("set_game_button", { titleId, number, device, place, input });
}

/// Puts the action at `place` back on the controller settings.
export function resetGameButton(titleId: string, number: number, device: string | null, place: string): Promise<ButtonsChanged> {
  return invoke("reset_game_button", { titleId, number, device, place });
}

export function resetGameButtons(titleId: string, number: number, device: string | null): Promise<ButtonsChanged> {
  return invoke("reset_game_buttons", { titleId, number, device });
}

export function undoGameButtons(titleId: string, device: string | null, undo: UndoButtons): Promise<GameButtons> {
  return invoke("undo_game_buttons", { titleId, device, undo });
}

/// Whether the game shows the player's buttons in place of its own.
export function showGameButtons(titleId: string, number: number, device: string | null, on: boolean): Promise<GameButtons> {
  return invoke("show_game_buttons", { titleId, number, device, on });
}

/// What is held on a pad right now, by SDL name, or null when it does not
/// answer: switched off, or not a pad Omoio reads directly, which today is
/// anything but an Xbox pad.
export function padInput(device: string): Promise<string[] | null> {
  return invoke("pad_input", { device });
}

/// Everything held on any pad plugged in.
export function padsHeld(): Promise<string[]> {
  return invoke("pads_held");
}

/// The pads low on battery by name, and those of them not told of before.
/// Only Xbox-style ones say.
export function padBatteries(): Promise<{ low: string[]; news: string[] }> {
  return invoke("pad_batteries");
}

/// The pads plugged in right now.
export function padsConnected(): Promise<Pad[]> {
  return invoke("pads_connected");
}

/// Those of them the player can be asked to press a button on. Big Picture
/// doesn't open by its two buttons for a moment after each asking.
export function padsToPress(): Promise<Pad[]> {
  return invoke("pads_to_press");
}

/// One of the user's figure files, kept in Omoio's figures folder.
/// Kaos is an element of his own in Imaginators, held by the Kaos Sensei only.
export type FigureElement = "air" | "earth" | "fire" | "water" | "life" | "undead" | "magic" | "tech" | "light" | "dark" | "kaos";

export type FigureKind = "character" | "item" | "trap" | "adventure" | "vehicle" | "trophy" | "crystal";

/// How a Swap Force swapper gets about, which its bottom half decides.
export type Movement = "bounce" | "climb" | "dig" | "rocket" | "sneak" | "speed" | "spin" | "teleport";

/// Where a SuperChargers vehicle goes, which is also what a trophy is for.
export type Terrain = "land" | "sea" | "sky";

/// An Imaginators Sensei's battle class, which it teaches the Imaginators of
/// its class. Kaos is a class of his own.
export type BattleClass =
  | "knight"
  | "bowslinger"
  | "quickshot"
  | "ninja"
  | "brawler"
  | "smasher"
  | "sorcerer"
  | "swashbuckler"
  | "sentinel"
  | "bazooker"
  | "kaos";

/// The design of an Imaginators Creation Crystal's casing, by the names
/// collectors give them; Activision named none.
export type Casing = "angel" | "pyramid" | "lantern" | "rune" | "reactor" | "acorn" | "armor" | "fanged" | "claw" | "rocket";

export interface Figure {
  name: string;
  path: string;
  /// Null for a file that isn't a figure Omoio knows.
  id: number | null;
  variant: number | null;
  /// The Skylanders game it was made for.
  game: SkylandersGame | null;
  /// A file the user brought, rather than one the emulator made.
  brought: boolean;
  /// The character's plain figure, whichever number its emulator gave it.
  plain: boolean;
  element: FigureElement | null;
  kind: FigureKind | null;
  /// Set where the figure's name doesn't say its series, as with SWAP
  /// Force's new poses of older Skylanders (series 3).
  series: number | null;
  movement: Movement | null;
  class: FigureClass | null;
  /// A vehicle's terrain, or the races a trophy is for.
  terrain: Terrain | null;
  /// A vehicle's own SuperCharger, or a SuperCharger's own vehicle, by id.
  partner: number | null;
  /// An Imaginators Sensei's battle class.
  battle_class: BattleClass | null;
  /// A Creation Crystal's casing.
  casing: Casing | null;
  /// The villain a Trap Team trap holds, read from the trap's own data.
  holds: Trapped | null;
  /// A trap known to hold no villain. One that can't be read now isn't.
  empty: boolean;
  favourite: boolean;
  /// On the running game's portal at some time since the game started.
  been_on: boolean;
}

export interface Trapped {
  /// The villain's number in the game's own files, 1001 to 1046.
  villain: number;
  /// Its variant form, such as Outlaw Brawl and Chain.
  variant: boolean;
  evolved: boolean;
}

/// The user's figure files. With `playable`, only those the running game reads.
export function figures(playable = false): Promise<Figure[]> {
  return invoke("figures", { playable });
}

/// A Trap Team villain: caught or not, and the saved trap that holds it now.
/// One in several traps is listed once for each, a variant by its own name.
export interface Villain {
  id: number;
  name: string;
  /// null for Kaos, who only fits his own trap.
  element: FigureElement | null;
  /// Where the quest that evolves it is. `chapter` is null for the Academy and
  /// the levels sold apart from the story, `giver` where it isn't sure.
  quest: { chapter: number | null; place: string; giver: string | null };
  caught: boolean;
  trap: {
    name: string;
    path: string;
    id: number;
    variant: number;
    /// The trap's own element, null for the Kaos trap.
    element: FigureElement | null;
    variant_form: boolean;
    /// Its quest is done. The game keeps that in the trap, so the same villain
    /// caught in another is not evolved there.
    evolved: boolean;
    /// A trap of the game mode that is on, not one of the saved ones.
    of_run: boolean;
    /// The game has since put the villain in another saved trap, and this one
    /// says it still holds it until it is on the portal again.
    older: boolean;
  } | null;
}

export function villains(): Promise<Villain[]> {
  return invoke("villains");
}

/// The traps of the game mode that is on, each with its emulator's name.
export function runTraps(): Promise<Figure[]> {
  return invoke("run_traps");
}

/// What came of one file the player added. `file` is its own name.
export type AddedFigure = { file: string } & (
  | { is: "added"; name: string; path: string | null; toy: "skylanders" | "infinity" | "toypad" }
  /// The player has this figure, as `name`. With `other_save` the file holds
  /// another save of it, and adding it with `beside` makes it a second figure.
  | { is: "there"; name: string; path: string | null; other_save: boolean; level: number | null; level_in_file: number | null }
  | { is: "left"; said: string }
);

/// Copies figure files into Omoio's figures folder, each looked at first.
/// Resolves to an answer for each, in the order given.
export async function addFigures(paths: string[], beside = false): Promise<AddedFigure[]> {
  const answers = await invoke<AddedFigure[]>("add_figures", { paths, beside });
  return answers.map((one) => (one.is === "left" ? { ...one, said: said(one.said) } : one));
}

/// The figure files among what was dropped on the window. `meant` is for a drop
/// where the figures are: any small file counts there, and a folder is looked
/// through.
export function droppedFigures(paths: string[], meant: boolean): Promise<string[]> {
  return invoke("dropped_figures", { paths, meant });
}

/// What can be changed on a saved figure.
export interface FigureChange {
  /// Goes back with the change, so a figure played since isn't written over.
  sum: string;
  /// Null for a swapper's bottom half, whose top keeps level and gold.
  most_level: number | null;
  most_gold: number | null;
  can_change_path: boolean;
  /// False for a Sensei.
  can_change_soul_gem: boolean;
  /// What the figure has now.
  now: Pick<UsedSkylander, "level" | "experience" | "gold" | "path" | "upgrades">;
  /// Why it can't be changed at the moment, in words.
  blocked: string | null;
}

/// How the two below fail. `said` is for the player.
export interface FigureRefused {
  why: "blocked" | "played" | "gone" | "unreadable" | "not_allowed" | "no_copy" | "as_it_was" | "broken";
  said: string;
}

/// Null for a figure that can't be changed: another kind, or one no game has
/// saved to. Rejects with a `FigureRefused`.
export async function figureChange(path: string): Promise<FigureChange | null> {
  const change = await invoke<FigureChange | null>("figure_change", { path }).catch(refused);
  return change && { ...change, blocked: change.blocked && said(change.blocked) };
}

function refused(err: FigureRefused): never {
  throw { ...err, said: said(err.said) };
}

/// A change that was made: the copy of the figure as it was, and the sum of
/// what it is now, both for `restoreFigure`.
export interface ChangedFigure {
  copy: string;
  sum: string;
}

/// Changes a saved figure. What is left out of `wanted` stays as it is, and
/// `upgrades` holds all of them. Resolves to null when nothing
/// changed. Rejects with a `FigureRefused`.
export function changeFigure(
  path: string,
  sum: string,
  wanted: {
    level?: number;
    gold?: number;
    path?: "left" | "right";
    upgrades?: { basic: boolean[]; path: boolean[]; soul_gem: boolean };
  }
): Promise<ChangedFigure | null> {
  return invoke<ChangedFigure | null>("change_figure", { path, sum, wanted }).catch(refused);
}

/// Moves one of the user's saved figures to the Recycle Bin.
export function deleteFigure(path: string): Promise<void> {
  return invoke("delete_figure", { path });
}

/// A kept copy of a figure's file, and when it was taken, in seconds.
export interface FigureCopy {
  path: string;
  taken: number;
  /// Taken as the player changed the figure. These are never let go.
  before_change: boolean;
  /// How far a Skylander had come, null where that isn't known.
  level: number | null;
  gold: number | null;
  /// How many upgrades it had.
  upgrades: number | null;
}

/// The earlier copies of a saved figure that differ from it, newest first.
export function figureCopies(path: string): Promise<FigureCopy[]> {
  return invoke("figure_copies", { path });
}

/// Puts an earlier copy of a saved figure back in its place. The figure as it
/// is now is kept as a copy. With `left`, a change's sum, it is refused when
/// the figure is no longer what that change left.
export function restoreFigure(path: string, copy: string, left?: string): Promise<void> {
  return invoke("restore_figure", { path, copy, left });
}

/// Stars a saved figure, or takes the star away.
export function favouriteFigure(path: string, on: boolean): Promise<void> {
  return invoke("favourite_figure", { path, on });
}

/// Gives a saved figure's file another name. Resolves to its new path.
export function renameFigure(path: string, name: string): Promise<string> {
  return invoke("rename_figure", { path, name });
}

/// Has a new figure of `character` made in the place of a saved one, which
/// goes to the Recycle Bin, and puts it on the portal in `slot`. `names` is
/// null when it was made but isn't on. `old` is what the old one is called
/// now, among its copies in the figures folder's Backups too, and whether the
/// Recycle Bin took it. If not, it is still among the saved figures.
export function startFigureOver(
  path: string,
  slot: number,
  character: Character
): Promise<{ path: string; names: string[] | null; old: { name: string; binned: boolean } }> {
  return invoke("start_figure_over", { path, slot, character });
}

/// A Skylander to offer to bring back: its file or a swapper's two, and the
/// files of those that were on when it came off.
export interface LastFigure {
  files: string[];
  beside: string[];
}

/// The Skylanders to offer to bring back, the best first.
export function lastFigure(): Promise<LastFigure[]> {
  return invoke("last_figure");
}

/// A swapper put together of two Skylanders' halves, each an id and variant.
export interface SwapperPair {
  top: [number, number];
  bottom: [number, number];
}

/// The mixed swappers, the one put on last first.
export function swapperPairs(): Promise<SwapperPair[]> {
  return invoke("swapper_pairs");
}

export function notePair(pair: SwapperPair): Promise<void> {
  return invoke("note_pair", { pair });
}

export function forgetPair(pair: SwapperPair): Promise<void> {
  return invoke("forget_pair", { pair });
}

/// The figures on the running game's portal, by slot, empty where none is.
export function portalFigures(): Promise<string[]> {
  return invoke("portal_figures");
}

/// `slot` counts from 0. Resolves to what the portal holds afterwards.
export function portalLoad(slot: number, figure: string): Promise<string[]> {
  return invoke("portal_load", { slot, figure });
}

/// Both halves of a swapper at once, each with its slot. After an error the
/// first may be on.
export function portalLoadHalves(halves: [slot: number, figure: string][]): Promise<string[]> {
  return invoke("portal_load_halves", { halves });
}

/// A friend's figures on the running game's portal, for their pictures. By
/// name they are in what the other portal calls give: "Mia's Spyro".
export function portalGuests(): Promise<{ slot: number; id: number; variant: number }[]> {
  return invoke("portal_guests");
}

/// One of a friend's figures has gone on or come off.
export function onPortalGuests(handler: () => void): Promise<UnlistenFn> {
  return listen("portal-guests", () => handler());
}

export function portalClear(slot: number): Promise<string[]> {
  return invoke("portal_clear", { slot });
}

export function closePortalMenu(): Promise<void> {
  return invoke("close_portal_menu");
}

/// Opens the portal menu over the running game, as the pad's button does.
export function openPortalMenu(): Promise<void> {
  return invoke("open_portal_menu");
}

/// The kind of pad that opened the portal menu, or "keyboard" when Insert,
/// Tab or the Portal button did.
export function portalMenuFamily(): Promise<string> {
  return invoke("portal_menu_family");
}

/// The signs of the buttons that open the menu, each a whole SVG file of
/// Omoio's own, while the game asks for a figure. Empty while it doesn't.
export function placeLine(): Promise<string[]> {
  return invoke("place_line");
}

export function onPlaceLine(handler: (signs: string[]) => void): Promise<UnlistenFn> {
  return listen<string[]>("place-line", (event) => handler(event.payload));
}

/// A character the running game's emulator can make a figure of.
export interface Character {
  name: string;
  id: number;
  variant: number;
}

/// A character as the portal menu lists it: what the game reads, with the
/// element and kind that decide its tab.
export interface Offer extends Character {
  /// The Skylanders game it was made for.
  game: SkylandersGame;
  /// The character's plain figure, whichever number its emulator gives it.
  plain: boolean;
  element: FigureElement | null;
  kind: FigureKind;
  /// A Swap Force swapper is two figures, a top and a bottom.
  half: "top" | "bottom" | null;
  series: number | null;
  /// Set on a bottom half.
  movement: Movement | null;
  class: FigureClass | null;
  /// A vehicle's terrain, or the races a trophy is for.
  terrain: Terrain | null;
  /// A vehicle's own SuperCharger, or a SuperCharger's own vehicle, by id,
  /// whatever the variant.
  partner: number | null;
  /// What a SuperChargers trophy unlocks: the villains to race as and the
  /// tracks it opens. Left out for any other figure.
  unlocks?: { villains: string[]; tracks: string[] };
  /// An Imaginators Sensei's battle class.
  battle_class: BattleClass | null;
  /// A Creation Crystal's casing.
  casing: Casing | null;
  /// Why the figure is a special edition, null for an ordinary one.
  edition: Edition | null;
  /// A special edition that looks like the ordinary figure in the game.
  same_look: boolean;
}

/// The special editions: made for a day of the year, Legendary, with a look
/// of their own, or a chase variant, which is an ordinary Skylander in gold,
/// glitter or glow in the dark plastic.
export type Edition = "christmas" | "halloween" | "easter" | "valentines" | "birthday" | "legendary" | "alternate" | "chase";

/// The kinds of Skylander the games' checklists mark apart: the Giants,
/// Trap Team's Trap Masters, the Minis, SuperChargers' own Skylanders, and
/// Imaginators' Senseis, the villains among them marked apart.
export type FigureClass = "giant" | "trap_master" | "mini" | "supercharger" | "sensei" | "villain_sensei";

export function figureCharacters(): Promise<Offer[]> {
  return invoke("figure_characters");
}

export type SkylandersGame = "spyro" | "giants" | "swapforce" | "trapteam" | "superchargers" | "imaginators";

/// The Skylanders game running now, which decides how the portal menu is
/// laid out. `null` for one Omoio can't tell.
export function portalGame(): Promise<SkylandersGame | null> {
  return invoke("portal_game");
}

/// What the menu shows instead of itself over a Skylanders game it isn't
/// offered in: "The portal menu doesn't work in this version yet. It works
/// in the PS3 version." `null` where it works.
/// Said when a pad was plugged in after the running game started.
export function latePadNote(): Promise<string | null> {
  return inWords("late_pad_note");
}

export function portalMenuNote(): Promise<string | null> {
  return inWords("portal_menu_note");
}

/// Whether the running game takes the figures its emulator makes. Imaginators
/// checks a factory signature on its own figures, which a made one can't
/// carry, and a community pack, named in `pack`, takes that check away.
export interface MadeFigures {
  check: "none" | "passed" | "next_start" | "off" | "not_downloaded" | "missing" | "never";
  pack: string;
}

export function portalMadeFigures(): Promise<MadeFigures> {
  return invoke("portal_made_figures");
}

/// Makes a new figure of `character` and puts it on the portal in `slot`,
/// counted from 0. Resolves to what the portal holds afterwards and the new
/// figure's file.
export function portalCreate(slot: number, character: Character): Promise<{ names: string[]; path: string }> {
  return invoke("portal_create", { slot, character });
}

/// `portalCreate`, with the figure off the portal afterwards. The slot has to
/// be free. `null` when the emulator would need its windows for all of it.
export function portalMake(slot: number, character: Character): Promise<{ names: string[]; path: string } | null> {
  return invoke("portal_make", { slot, character });
}

/// The pad button that opens the portal menu while a Skylanders game runs,
/// as a place such as "Guide".
export function portalButton(): Promise<string> {
  return invoke("portal_button");
}

export function setPortalButton(button: string): Promise<void> {
  return invoke("set_portal_button", { button });
}

export function onPortalMenu(handler: (state: { open: boolean; family: string }) => void): Promise<UnlistenFn> {
  return listen<{ open: boolean; family: string }>("portal-menu", (event) => handler(event.payload));
}

/// Which toy a game is played with, which picks the menu over it: the
/// Skylanders portal, Disney Infinity's base or LEGO Dimensions' Toy Pad.
export type Toy = "skylanders" | "infinity" | "toypad";

/// The running game as its toy's menu needs it.
export interface ToyGame {
  toy: Toy;
  console: Console;
  /// Disney Infinity 1.0, 2.0 or 3.0, where the game's id or title says which.
  game: "one" | "two" | "three" | null;
  /// That game's series, 1, 2 or 3, which decides the figures it takes.
  series: number | null;
}

/// A figure an emulator's figure maker can make for a toy.
export interface ToyFigure {
  name: string;
  number: number;
  /// Disney Infinity's 1, 2 or 3, for 1.0, 2.0 and 3.0. Null for the Toy Pad.
  series: number | null;
}

/// What a Disney Infinity piece is: a character, a play set (Toy Box games
/// among them), or a round or hexagonal power disc. A LEGO Dimensions tag is
/// a minifigure, a Blank Tag, or a vehicle or gadget the game wrote to a
/// Blank Tag.
export type ToyKind = "character" | "play_set" | "round_disc" | "hex_disc" | "minifigure" | "blank_tag" | "vehicle";

/// A figure the emulator can make that the running game takes. For the Toy
/// Pad, the minifigures and the Blank Tag: a vehicle or gadget is built in
/// the game, onto a Blank Tag.
export interface ToyOffer extends ToyFigure {
  /// Empty for a toy Omoio doesn't sort into kinds.
  kind: ToyKind | "";
  /// The places it may go in, counted from 0.
  places: number[];
}

/// A figure put on its toy: its file, what each place holds now, and whether
/// the figure that came off for it, if any, was saved.
export interface ToyMade {
  path: string;
  places: string[];
  saved: boolean;
}

/// One of the player's figure files for the running game's toy.
export interface ToyFile {
  path: string;
  /// The file's name without its extension.
  name: string;
  /// Which figure it is, for a file Omoio had made or the emulator named.
  figure: ToyFigure | null;
  kind: ToyKind | null;
  /// Where it may go: every place when Omoio doesn't know what it is.
  places: number[];
  /// Used lately, so listed first.
  recent: boolean;
  /// Named by the player in the menu, so its name is the one to show.
  named: boolean;
  /// A Blank Tag the game has built on, with what not known yet.
  built: boolean;
}

/// The running game's toy, and for Disney Infinity which game it is. Null
/// while nothing runs and for a game played without a toy.
export function toyGame(): Promise<ToyGame | null> {
  return invoke("toy_game");
}

/// What each place of the running game's toy holds, by place, empty where
/// nothing is.
export function toyPlaces(): Promise<string[]> {
  return invoke("toy_places");
}

/// `place` counts from 0.
export function toyLoad(place: number, path: string): Promise<ToyMade> {
  return invoke("toy_load", { place, path });
}

export function toyRemove(place: number): Promise<string[]> {
  return invoke("toy_remove", { place });
}

export function toyOffers(): Promise<ToyOffer[]> {
  return invoke("toy_offers");
}

/// Makes a new figure of one of `toyOffers`'s and puts it in `place`.
export function toyCreate(place: number, number: number, series: number | null): Promise<ToyMade> {
  return invoke("toy_create", { place, number, series });
}

export function toyFiles(): Promise<ToyFile[]> {
  return invoke("toy_files");
}

/// Moves one of the player's toy figures to the Recycle Bin.
export function deleteToyFigure(path: string): Promise<void> {
  return invoke("delete_toy_figure", { path });
}

/// Gives one of the player's toy figures the name they typed. Resolves to
/// its new path, or rejects with why in the player's words.
export function renameToyFigure(path: string, name: string): Promise<string> {
  return invoke("rename_toy_figure", { path, name });
}

/// The light the game last asked of one of the Toy Pad's three pads.
export interface PadLight {
  /// "none" until the game lights the pad; "solid"; "fade" from `from` to
  /// `color`, `count` steps one way or back (0 never stops); "flash" of
  /// `color`, `count` times (255 never stops); "random", a fade through
  /// colours the pad picks itself, so `color` says nothing.
  mode: "none" | "solid" | "fade" | "flash" | "random";
  color: [number, number, number];
  /// What the pad showed before.
  from: [number, number, number];
  /// A fade's step, or how long a flash is on, in the pad's own ticks.
  time: number;
  /// How long a flash is off, in ticks.
  off: number;
  count: number;
  /// Goes up each time the game changes the pad, so a light is started
  /// again only when the game sent a new one.
  changes: number;
}

/// Moves the figure in `from` of the Toy Pad to `to`, both counted from 0,
/// as a player lifts it and puts it down. `to` is empty, or is `from` itself
/// to lift it and put it back. Resolves to what the places hold afterwards.
export function toypadMove(from: number, to: number): Promise<string[]> {
  return invoke("toypad_move", { from, to });
}

/// The light the game last asked of each of the Toy Pad's pads, centre,
/// left and right. Null where the emulator can't say, as on the PS3.
export function toypadLights(): Promise<PadLight[] | null> {
  return invoke("toypad_lights");
}

/// The figures' pictures a game has so far: where they are, and each one's
/// name without `.png`, `<id>-<variant>` with the variant as four hex digits.
/// The game's element symbols are `element-<element>`, its Swap Zone badges
/// `movement-<movement>` and a kind of figure's badge `class-<kind>`. A
/// Disney Infinity piece's and a LEGO Dimensions tag's is its number alone,
/// as the emulators' lists number them.
export interface FigurePictures {
  folder: string;
  names: string[];
  /// What this game has no picture of and another of the user's games had,
  /// by name, with the file.
  elsewhere: Record<string, string>;
  /// None yet, and they can be read from this game.
  to_get: boolean;
  /// Worth reading without being asked: no large copy is needed first, or a
  /// readable one may lie beside the game, and the last try didn't fail.
  by_itself: boolean;
  /// The large temporary copy they need, which the player has to agree to,
  /// and the room free, in bytes.
  copy: { need: number; free: number } | null;
  /// Omoio can't read this game's own pictures.
  unreadable: boolean;
  /// Only because its disc image is encrypted.
  encrypted: boolean;
  title_id: string;
}

/// Without a title id, the running game's, which is how the toys' menus ask.
export function figurePictures(titleId?: string): Promise<FigurePictures> {
  return invoke("figure_pictures", { titleId: titleId ?? null });
}

/// What a hat adds to each stat, 0 where it adds nothing.
export interface HatBonuses {
  critical: number;
  armor: number;
  speed: number;
  elemental: number;
  health: number;
  /// How much harder a critical hit is.
  critical_damage: number;
}

/// A game in the library to read names and pictures from.
export interface PictureSource {
  title_id: string;
  title: string;
  /// Its pictures were read before, without what is looked for.
  again: boolean;
  /// Some of it is there, and an older reader left out the rest.
  missing: boolean;
}

/// Every hat read from the player's games, by number.
export interface SkylanderHats {
  hats: {
    id: number;
    name: string;
    /// The file with its picture, from the newest game that has one.
    picture: string | null;
    /// The games read that have it, the newest first.
    games: SkylandersGame[];
    /// What it does in each of those, where that was read.
    read: { game: SkylandersGame; bonuses: HatBonuses }[];
    /// Where it is found, in the words of the games that say so.
    where: { game: SkylandersGame; text: string }[];
  }[];
  /// The names of all the hats Omoio knows, by number, read or not.
  names: Record<number, string>;
  /// The games in the library with hats to read, newer than those read, the
  /// newest first. The next is for when that one can't be read.
  read_from: PictureSource[];
  /// The newest left out of those because its disc image is encrypted.
  locked: string | null;
}

export function skylanderHats(): Promise<SkylanderHats> {
  return invoke("skylander_hats");
}

/// What one game's saves say of its hats, trinkets or treasures.
export interface InSaves {
  /// By number. Null when it hasn't been saved in, or its saves can't tell.
  /// One in neither list is one they say nothing sure about.
  collected: { has: number[]; lacks: number[] } | null;
  /// Every save of it could be read.
  whole: boolean;
}

/// The hats collected in one of the player's games, from its own saves, and
/// its trinkets and Legendary Treasures.
export interface CollectedHats extends InSaves {
  game: SkylandersGame;
  /// Null for a game that has none, and so for the treasures.
  trinkets: InSaves | null;
  treasures: InSaves | null;
}

/// The newest game first. `figures` are the player's, as what they wear is
/// had too.
export function collectedHats(figures: UsedSkylander[]): Promise<CollectedHats[]> {
  return invoke("collected_hats", {
    worn: {
      hats: figures.flatMap(({ hat_id: hat }) => hat ?? []),
      trinkets: figures.flatMap(({ trinket_id: trinket }) => trinket ?? []),
    },
  });
}

/// A trinket or Legendary Treasure as read from the player's own copy.
export interface Find {
  /// Its number in its own game, as `CollectedHats` has it.
  id: number;
  name: string;
  /// The file with its picture.
  picture: string | null;
  level: string | null;
  /// The game's own sentence on where it is found.
  where: string | null;
  /// By the reader's word for the stat, `luck` or `ranged_resistance`. There
  /// may be one the page has no words for.
  adds: { stat: string; amount: number }[];
  /// In gold, and the Portal Master rank it takes, for one that is sold.
  price: number | null;
  rank: number | null;
}

/// The trinkets and Legendary Treasures of the player's games.
export interface SkylanderFinds {
  /// The games in the library that have any, the newest first. Null for a
  /// kind the game doesn't have, and empty until it has been read.
  games: { game: SkylandersGame; trinkets: Find[] | null; treasures: Find[] | null }[];
  /// The games with some to read, the newest first.
  read_from: PictureSource[];
  /// Those left out of those because their disc image is encrypted, the
  /// newest first.
  locked: string[];
}

export function skylanderFinds(): Promise<SkylanderFinds> {
  return invoke("skylander_finds");
}

/// A Skylander the player has used, and how far it has come, read from its
/// own file. Whatever isn't known for certain is null.
export interface UsedSkylander {
  name: string;
  /// Its file, which the calls that change it take.
  file: string;
  id: number;
  variant: number;
  element: FigureElement | null;
  kind: FigureKind;
  class: FigureClass | null;
  half: "top" | "bottom" | null;
  /// Files with its picture and its element's symbol, from the player's games.
  picture: string | null;
  symbol: string | null;
  /// Seconds, as the games count them.
  seconds: number | null;
  level: number | null;
  experience: number | null;
  gold: number | null;
  path: "left" | "right" | null;
  upgrades: {
    basic: boolean[];
    path: boolean[];
    soul_gem: boolean;
    other_path: boolean[];
    wow_pow: boolean;
  } | null;
  nickname: string | null;
  hat: string | null;
  hat_id: number | null;
  /// The trinket it wears, by Trap Team's number.
  trinket_id: number | null;
  /// What its hat adds, once a game's hats have been read. `from` is the game
  /// that says so, when it isn't the one the figure was last used in.
  hat_does: { bonuses: HatBonuses; from: SkylandersGame | null } | null;
  /// The file with its hat's picture, from the newest game that has one.
  hat_picture: string | null;
  hero_points: number | null;
  /// Year, month and day.
  last_used: [number, number, number] | null;
}

export function usedSkylanders(): Promise<UsedSkylander[]> {
  return invoke("used_skylanders");
}

/// A name and what it is about, in the game's own words. A button in it is
/// `{attack1}`, `{attack2}`, `{attack3}` or `{jump}`.
export interface UpgradeWords {
  name: string;
  description: string;
}

export interface SkylanderUpgrade extends UpgradeWords {
  kind: "basic" | "path" | "soul_gem" | "wow_pow";
  path: "left" | "right" | null;
  /// Its place among its kind, on its own path, from 1.
  order: number;
  /// In gold, and the file its icon is in. Null where the game has none.
  price: number | null;
  icon: string | null;
  bought: boolean;
}

export interface SkylanderUpgrades {
  /// The left path and the right.
  paths: UpgradeWords[];
  /// Empty when none of the games Omoio has read knows them.
  upgrades: SkylanderUpgrade[];
  /// While there are none, or some lack an icon the game has: a game in the
  /// library to get them from. `again` is one whose pictures were got before.
  read_from: PictureSource | null;
}

/// What a saved Skylander's upgrades are, by its file. Null for one
/// that has none to show.
export function skylanderUpgrades(path: string): Promise<SkylanderUpgrades | null> {
  return invoke("skylander_upgrades", { path });
}

/// A Skylanders figure on the Skylanders page, saved or not.
export interface CollectedFigure extends Offer {
  /// The games that read it, the oldest first.
  games: SkylandersGame[];
  /// Only the Wii U versions of those read it.
  nintendo_only: boolean;
  picture: string | null;
  /// Its saved files, the last written first, each with when that
  /// was, in seconds since the epoch.
  saved: { name: string; file: string; at: number }[];
}

export interface SkylandersCollection {
  /// The Skylanders games in the library, the oldest first.
  games: SkylandersGame[];
  /// How many different Skylanders each of those takes, and how many of
  /// them the player has used, in whichever game and version.
  used: { game: SkylandersGame; used: number; of: number }[];
  figures: CollectedFigure[];
  /// The pictures that are of no figure, by name: "element-air",
  /// "class-giant", "villain-1001".
  pictures: Record<string, string>;
}

export function skylandersCollection(): Promise<SkylandersCollection> {
  return invoke("skylanders_collection");
}

/// What asking for the pictures came to: how many were kept, or, for a game
/// whose own files can't be read, the room in bytes that a large temporary
/// copy of it needs, and the room free, to ask the user about first.
export type GotPictures = { pictures: number } | { copy: { need: number; free: number } };

/// Reads the figures' pictures out of the user's own copy of the game. With
/// `copy`, the user has agreed to a temporary copy being made first.
export function getFigurePictures(titleId: string, copy = false): Promise<GotPictures> {
  return invoke("get_figure_pictures", { titleId, copy });
}

/// Whether Omoio may do that without being asked: not beside a game, an open
/// emulator, a friend or an install.
export function mayReadByItself(): Promise<boolean> {
  return invoke("may_read_by_itself");
}

export function stopFigurePictures(): Promise<void> {
  return invoke("stop_figure_pictures");
}

/// How far getting the pictures is: making the copy, then reading.
export interface PicturesProgress {
  title_id: string;
  step: "copy" | "read";
  done: number;
  of: number;
}

export function onFigurePictures(handler: (progress: PicturesProgress) => void): Promise<UnlistenFn> {
  return listen<PicturesProgress>("figure-pictures", (event) => handler(event.payload));
}

export function setCovers(on: boolean): Promise<void> {
  return invoke("set_covers", { on });
}

export function setRawgKey(key: string): Promise<void> {
  return invoke("set_rawg_key", { key });
}

/// Looks up covers for the library. Resolves to how many games have one.
export function fetchCovers(): Promise<number> {
  return invoke("fetch_covers");
}

/// The RAWG cover for a catalogue game, or null when there is none or covers
/// are off.
export function catalogueCover(key: string, name: string, console: Console): Promise<string | null> {
  return invoke("catalogue_cover", { key, name, console });
}

export interface EmulatorVersion {
  console: Console;
  /// Null when it is not installed.
  version: string | null;
  /// The player chose this release, and updates leave it alone.
  chosen: boolean;
  /// It is the emulator's own release, where Omoio has its own build too.
  official: boolean;
  /// It is a faster build of Omoio's own that is still being tested. Null
  /// when it isn't and there is none to switch to.
  faster: boolean | null;
  /// The player went back to Omoio's earlier build. Null when there is none
  /// to go back to.
  earlier: boolean | null;
}

export function emulatorVersions(): Promise<EmulatorVersion[]> {
  return invoke("emulator_versions");
}

/// Omoio's usual build of Cemu, the official one, Omoio's faster one that is
/// still being tested, and the usual one before this.
export type CemuBuild = "omoio" | "official" | "faster" | "earlier";

/// `build` switches to another Cemu. Left out, it installs whichever was
/// chosen last.
export function installCemu(build?: CemuBuild): Promise<string> {
  return invoke("install_cemu", { build });
}

export function cancelCemuInstall(): Promise<void> {
  return invoke("cancel_cemu_install");
}

/// How many of the user's own keys Cemu has for Wii U disc images.
export function cemuKeys(): Promise<number> {
  return invoke("cemu_keys");
}

/// Resolves to how many of the file's keys were new.
export function addCemuKeys(path: string): Promise<number> {
  return invoke("add_cemu_keys", { path });
}

export function onCemuInstallProgress(handler: (progress: InstallProgress) => void): Promise<UnlistenFn> {
  return listen<InstallProgress>("cemu-install-progress", (event) => handler(event.payload));
}

/// Dolphin runs Wii and GameCube games from the same install.
export function installDolphin(): Promise<string> {
  return invoke("install_dolphin");
}

export function cancelDolphinInstall(): Promise<void> {
  return invoke("cancel_dolphin_install");
}

/// Whether Dolphin's RetroAchievements are on, and whether the player has
/// logged in to them in Dolphin.
export function retroAchievements(): Promise<{ on: boolean; logged_in: boolean }> {
  return invoke("retro_achievements");
}

export function setRetroAchievements(on: boolean): Promise<void> {
  return invoke("set_retro_achievements", { on });
}

/// Opens Dolphin's own Achievements window, where the player logs in.
export function openRetroAchievements(): Promise<void> {
  return invoke("open_retro_achievements");
}

export function onDolphinInstallProgress(handler: (progress: InstallProgress) => void): Promise<UnlistenFn> {
  return listen<InstallProgress>("dolphin-install-progress", (event) => handler(event.payload));
}

export function installAzahar(): Promise<string> {
  return invoke("install_azahar");
}

export function cancelAzaharInstall(): Promise<void> {
  return invoke("cancel_azahar_install");
}

export function onAzaharInstallProgress(handler: (progress: InstallProgress) => void): Promise<UnlistenFn> {
  return listen<InstallProgress>("azahar-install-progress", (event) => handler(event.payload));
}

/// An installed emulator with a newer official release.
export interface EmulatorUpdate {
  console: Console;
  name: string;
  installed: string;
  newest: string;
}

/// An RPCS3 the player went back to is left out unless they `asked`.
export function emulatorUpdates(asked: boolean): Promise<EmulatorUpdate[]> {
  return invoke("emulator_updates", { asked });
}

/// The RPCS3 builds Omoio can go back to, the newest first.
export function previousRpcs3(): Promise<string[]> {
  return invoke("previous_rpcs3");
}

/// Resolves to the version RPCS3 is at afterwards.
export function goBackRpcs3(version: string): Promise<string> {
  return invoke("go_back_rpcs3", { version });
}

// ---- the Skylanders game modes (src-tauri/src/runs.rs) ----

export type Mode = "unboxing" | "last_standing" | "surprise" | "one_element" | "daily";
/// What happens to a Skylander that falls.
export type Falls = "out" | "rests" | "nothing";
/// Who picks from a pack.
export type Picks = "you" | "friend" | "luck";
export type Players = "one" | "one_team" | "team_each";
export type DailyRule = "in_order" | "no_going_back" | "blind" | "take_turns" | "second_chance" | "half_hour";

/// The Skylanders a run can be drawn from alone.
export type Group = "giants" | "swappers" | "trap_masters" | "superchargers" | "senseis";

/// What a run is drawn from, which is what its code holds.
export interface Setup {
  mode: Mode;
  game: SkylandersGame;
  /// `null` for one the ring draws.
  element: FigureElement | null;
  /// `null` for everyone.
  group: Group | null;
  team: number;
  falls: Falls;
  /// How often a Surprise brings someone new by itself.
  minutes: number | null;
  players: Players;
  seed: number;
}

/// A Skylander in a run. A swapper goes by its top's id.
export interface Member {
  id: number;
  bottom: number | null;
  /// Whose team, 0 or 1, where each player has one.
  seat: number | null;
}

export type MemberState = "ready" | "out" | "rests" | "waits" | "later" | "hidden" | "met";

export interface RunMember extends Member {
  name: string;
  /// Every id the same Skylander goes by, such as its Legendary's.
  versions: number[];
  element: FigureElement | null;
  class: FigureClass | null;
  state: MemberState;
  /// The state in words, such as "Fell in chapter 4".
  words: string | null;
  on: boolean;
}

export type RunEnd = "nobody_left" | "finished" | "stopped" | "time_up";

export interface Run {
  id: string;
  title: string;
  /// "4 of 6 left".
  count: string;
  setup: Setup;
  code: string | null;
  day: number | null;
  rule: DailyRule | null;
  picks: Picks;
  own: boolean;
  guests_allowed: boolean;
  on_in: string | null;
  games: { title_id: string; title: string; game: SkylandersGame }[];
  kept: boolean;
  members: RunMember[];
  chapters: number;
  seconds: number;
  guests: number;
  /// The pack waiting to be picked from.
  pack: { cards: RunMember[]; picked: number[]; seat: number } | null;
  /// The one put on last.
  last: number | null;
  undo: "fall" | "chapter" | "pick" | "end" | null;
  can_fall: boolean;
  can_redraw: boolean;
  ended: RunEnd | null;
  practice: boolean;
}

/// The run on in the running game, the slots its figures are in with whose
/// each is and the name it showed then, and every other run.
export interface Here {
  run: Run | null;
  slots: [slot: number, id: number, name: string][];
  others: Run[];
  /// How many runs there are whose file can't be read.
  unread: number;
  /// Whether two play now, as far as Omoio can tell: a friend is player 2, or
  /// a second controller is.
  two: boolean;
}

export type RunAction =
  | "chapter"
  | "undo"
  | "pause"
  | "for_two"
  | { again: { id: number } }
  | { pick: { id: number } }
  | { fell: { id: number } }
  | { off: { id: number } }
  | { guest: { id: number } }
  | { end: "finished" | "stopped" };

/// One to pick for a team, a swapper with its own bottom half.
export interface Pickable extends RunMember {
  saved: boolean;
}

/// What can be set up in the running game.
export interface ModesSetup {
  game: SkylandersGame;
  without_senseis: boolean;
  /// Because this version of Imaginators turns away every made one.
  never_senseis: boolean;
  elements: FigureElement[];
  /// How many Skylanders can be drawn from the player's saved figures.
  saved: number;
  /// The groups the game has: how many are in each, and how many of those can
  /// be drawn from the saved figures.
  groups: { group: Group; all: number; saved: number }[];
  /// Everyone who can be picked for a team of the player's own.
  pickable: Pickable[];
  timed: boolean;
  /// `Here.two`.
  two: boolean;
  daily: { day: number; rule: DailyRule; next_at: number; tried: boolean };
}

/// What a game's page shows of its game modes: the one the game starts in,
/// or with none on, the one left last in it.
export interface GameModes {
  offered: boolean;
  on: Run | null;
  paused: Run | null;
}

export function gameModes(titleId: string): Promise<GameModes> {
  return invoke("game_modes", { titleId });
}

/// Leaves the mode a game would start in, which then waits, or goes back to
/// the one left last. Only while the game isn't running.
export function setModeOn(titleId: string, on: boolean): Promise<void> {
  return invoke("set_mode_on", { titleId, on });
}

/// Opens the menu at `mode`, or at the run that is on. Resolves to false
/// when the game isn't running: it opens by itself once the game is up. With
/// `leave` it opens on the question about leaving that run.
export function startModes(titleId: string, mode: Mode | null, leave = false): Promise<boolean> {
  return invoke("start_modes", { titleId, mode, leave });
}

/// What the menu was opened for from a game's page, told once.
export function modesOpening(): Promise<{ mode: Mode | null; leave: boolean } | null> {
  return invoke("modes_opening");
}

export function modesSetup(): Promise<ModesSetup> {
  return invoke("modes_setup");
}

export function runHere(): Promise<Here> {
  return invoke("run_here");
}

export function runReadCode(text: string): Promise<Setup> {
  return invoke("run_read_code", { text });
}

/// With nobody in `team` Omoio draws it.
export function runStart(setup: Setup, team: Member[], picks: Picks, own: boolean, guests: boolean): Promise<Here> {
  return invoke("run_start", { setup, team, picks, own, guests });
}

export function runDo(run: string, action: RunAction): Promise<Here> {
  return invoke("run_do", { run, action });
}

/// Puts a run's Skylander on in `slots`, a swapper's halves in two, in the
/// version `picked`, or the one it was last on in.
export function runPutOn(run: string, id: number, seat: number, slots: number[], picked: Character[]): Promise<{ names: string[]; here: Here; note: string | null }> {
  return invoke("run_put_on", { run, id, seat, slots, picked });
}

/// Puts anything but a Skylander on for a run with new figures, such as a
/// trap: one of the run's own, so the player's stays as it is.
export function runPutOther(run: string, character: Character, slot: number): Promise<{ names: string[]; here: Here }> {
  return invoke("run_put_other", { run, character, slot });
}

/// Notes that one of the player's own saved figures went on for a run.
export function runWentOn(run: string, id: number, seat: number, slots: number[], names: string[]): Promise<Here> {
  return invoke("run_went_on", { run, id, seat, slots, names });
}

/// Makes the figures a timed Surprise takes turns with, where it has to.
export function runMakeAhead(run: string, slot: number): Promise<void> {
  return invoke("run_make_ahead", { run, slot });
}

/// Goes on with a run in the running game. Resolves to `null`, with nothing
/// changed, when nobody in it could play here and `sure` is false.
export function runMoveHere(run: string, sure: boolean): Promise<Here | null> {
  return invoke("run_move_here", { run, sure });
}

/// Copies a run's figures into the saved ones. Resolves to how many.
export function runKeep(run: string): Promise<number> {
  return invoke("run_keep", { run });
}

export function runDelete(run: string): Promise<void> {
  return invoke("run_delete", { run });
}

/// Saves a PNG in Pictures, and resolves to what it is called there.
export function runSavePicture(png: Uint8Array): Promise<string> {
  return invoke("run_save_picture", png);
}

/// The largest picture of each Skylander among the player's games, a
/// swapper's top and bottom from the same one. Empty for one without.
export function runPictures(members: Member[]): Promise<{ file: string; width: number }[][]> {
  return invoke("run_pictures", { members });
}

/// Someone new came in by the timer while the menu was away.
export function onRunChanged(handler: () => void): Promise<UnlistenFn> {
  return listen("run-changed", () => handler());
}

// ---- playing with a friend ----

/// What the host pressed in a duel, or the offer of one. What came of it is
/// in `CoopState.duel`.
export function coopDuel(press: DuelPress): Promise<void> {
  return invoke("coop_duel", { press });
}

/// Has the Skylanders Omoio lends for the next match put on the portal.
export function coopDuelPutOn(): Promise<void> {
  return invoke("coop_duel_put_on");
}

/// The session now, or none. Every change after it comes to `onCoop`.
export function coopState(): Promise<CoopState> {
  return invoke("coop_state");
}

export function onCoop(handler: (state: CoopState) => void): Promise<UnlistenFn> {
  return listen<CoopState>("coop", (event) => handler(event.payload));
}

/// What of a friend's figures, or of this player's own, hasn't come home from
/// an earlier session, in words. Null while a session is on.
export function coopWaits(): Promise<string | null> {
  return inWords("coop_waits");
}

/// `coopWaits` may say something else now.
export function onCoopWaits(handler: () => void): Promise<UnlistenFn> {
  return listen("coop-waits", () => handler());
}

/// What a friend would play this game with. Rejects with why they can't.
export function coopCheck(titleId: string, way: Way): Promise<Seat> {
  return invoke("coop_check", { titleId, way });
}

/// The running game a friend can be invited back into, or null.
export function coopSeated(): Promise<string | null> {
  return invoke("coop_seated");
}

/// The kind of pad this player plays a friend's game with, or null when none
/// is there.
export function coopHands(): Promise<PadFamily | null> {
  return invoke("coop_hands");
}

/// What friends see this player called, null before they have said.
export function coopName(): Promise<string | null> {
  return invoke("coop_name");
}

/// Keeps the name, and resolves to it as it was kept.
export function coopSetName(name: string): Promise<string> {
  return invoke("coop_set_name", { name });
}

/// Invites a friend with a short code, which comes in the state.
export function coopCode(titleId: string, way: Way, place: Place): Promise<void> {
  return invoke("coop_code", { titleId, way, place });
}

/// Invites a friend with a long code, which comes the same way.
export function coopInvite(titleId: string, way: Way, place: Place): Promise<void> {
  return invoke("coop_invite", { titleId, way, place });
}

/// Takes the friend's long code from the clipboard.
export function coopPasteReply(): Promise<void> {
  return invoke("coop_paste_reply");
}

export function coopLetIn(): Promise<void> {
  return invoke("coop_let_in");
}

/// Doesn't let the one who asks in.
export function coopDont(): Promise<void> {
  return invoke("coop_dont");
}

/// Gives up an invite or a code being joined.
export function coopCancel(): Promise<void> {
  return invoke("coop_cancel");
}

/// Starts the game with the friend in it.
export function coopStartGame(): Promise<void> {
  return invoke("coop_start_game");
}

/// Whether joining a friend is offered (src-tauri/src/core/coop/shown.rs).
export function coopJoining(): Promise<boolean> {
  return invoke("coop_joining");
}

/// Joins a friend with either kind of code. After a long one, the code to
/// send back comes in the state.
export function coopJoin(code: string): Promise<void> {
  return invoke("coop_join", { code });
}

/// Asks to come back into the game this player left, without a code.
export function coopAgain(): Promise<void> {
  return invoke("coop_again");
}

/// Whether the running game has to start again before a friend can join it.
export function coopRestarts(titleId: string, way: Way): Promise<boolean> {
  return invoke("coop_restarts", { titleId, way });
}

/// Keeps a place for a friend in the next start of this game.
export function coopMakeRoom(titleId: string, way: Way): Promise<void> {
  return invoke("coop_make_room", { titleId, way });
}

/// Whether a friend can play in the running game.
export function coopForFriends(): Promise<boolean> {
  return invoke("coop_for_friends");
}

/// From a menu over the game: Omoio's window opens what invites a friend.
export function coopOpenInvite(): Promise<void> {
  return invoke("coop_open_invite");
}

export function onCoopOpenInvite(handler: () => void): Promise<UnlistenFn> {
  return listen("coop-open-invite", () => handler());
}

/// Stops asking to come back into a game.
export function coopNotNow(): Promise<void> {
  return invoke("coop_not_now");
}

export function coopLeave(): Promise<void> {
  return invoke("coop_leave");
}

/// Gives the controller to the host or the friend. For the host only.
export function coopTurn(to: Turn): Promise<void> {
  return invoke("coop_turn", { to });
}

/// Opens or closes the host's card over the game.
export function coopCard(open: boolean): Promise<void> {
  return invoke("coop_card", { open });
}

/// Sends the friend away.
export function coopRemove(): Promise<void> {
  return invoke("coop_remove");
}

export function driverState(): Promise<Driver> {
  return invoke("driver_state");
}

/// Downloads the driver's installer and starts it. Resolves once that has
/// begun, and the rest comes to `onDriver`.
export function driverInstall(): Promise<void> {
  return invoke("driver_install");
}

export function driverCancel(): Promise<void> {
  return invoke("driver_cancel");
}

export function onDriver(handler: (driver: Driver) => void): Promise<UnlistenFn> {
  return listen<Driver>("driver", (event) => handler(event.payload));
}

// The window with the host's picture in it calls these, and nothing else.

/// Hears from Omoio through `handler` from now on.
export function visitOpen(handler: (message: ToPage) => void): Promise<void> {
  return invoke("visit_open", { toPage: new Channel<ToPage>(handler) });
}

/// The fingerprint of the page's own certificate.
export function visitKey(fingerprint: string): Promise<void> {
  return invoke("visit_key", { fingerprint });
}

/// The page's answer to `open`.
export function visitAnswer(epoch: number, ufrag: string, pass: string): Promise<void> {
  return invoke("visit_answer", { epoch, ufrag, pass });
}

/// Something the host said on the ordered channel.
export function visitHeard(text: string): Promise<void> {
  return invoke("visit_heard", { text });
}

/// How long a press takes to show in the picture, in whole milliseconds.
export function visitLine(delayMs: number): Promise<void> {
  return invoke("visit_line", { delayMs });
}

/// The host's picture stands still though the line is there, or moves again.
export function visitStands(stands: Stands): Promise<void> {
  return invoke("visit_stands", { stands });
}

export function visitAskTurn(): Promise<void> {
  return invoke("visit_ask_turn");
}

export function visitGiveBack(): Promise<void> {
  return invoke("visit_give_back");
}

/// One of this player's saved figures that the host's game reads.
export interface OwnFigure {
  path: string;
  name: string;
  id: number;
  variant: number;
  element: FigureElement | null;
  kind: FigureKind;
  picture: string | null;
}

export function visitFigures(): Promise<OwnFigure[]> {
  return invoke("visit_figures");
}

/// A character the host's emulator makes a new figure of.
export interface OfferedFigure {
  id: number;
  variant: number;
  name: string;
  element: FigureElement | null;
  kind: FigureKind;
  half: "top" | "bottom" | null;
  same_look: boolean;
  picture: string | null;
}

/// Those in `list`, as the host named them, that this player can pick in that game.
export function visitOffers(console: Console, title: string, list: { name: string; id: number; variant: number }[]): Promise<OfferedFigure[]> {
  return invoke("visit_offers", { console, title, list });
}

/// Gets a new one, saves it among this player's own and puts it on.
export function visitMake(character: { name: string; id: number; variant: number }): Promise<void> {
  return invoke("visit_make", { character });
}

/// Every change of the duel is told over the page's channel (`duel`).
export function visitDuel(press: DuelPress): Promise<void> {
  return invoke("visit_duel", { press });
}

/// This player's own pictures of these Skylanders, or null for one without.
export function visitPictures(ids: number[]): Promise<(string | null)[]> {
  return invoke("visit_pictures", { ids });
}

/// What comes of these two is told over the page's channel (`figures`).
export function visitPut(path: string): Promise<void> {
  return invoke("visit_put", { path });
}

export function visitOff(path: string): Promise<void> {
  return invoke("visit_off", { path });
}

export function visitLeave(): Promise<void> {
  return invoke("visit_leave");
}
