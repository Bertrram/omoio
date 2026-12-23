import type { BigPictureState, Console, EmulatorVersion, Game, Listing, Playing } from "./api";
import { LIBRARY_SORTS, type LibrarySort } from "./playTime";

/// A catalogue title opened in the side panel.
export interface CatalogueSelection {
  listing: Listing;
}

/// How many catalogue games a page shows, and how many more each "Show more"
/// adds.
export const CATALOGUE_PAGE = 60;

/// What the catalogue is narrowed to and sorted by, apart from the search.
export interface CatalogueChoice {
  console: Console | null;
  region: string;
  runs: string;
  hideDemos: boolean;
  sort: string;
  limit: number;
}

/// Every game, from A to Z.
export const NO_FILTER = { console: null, region: "", runs: "", hideDemos: false, sort: "" };

export type ViewId =
  | "library"
  | "skylanders"
  | "trophies"
  | "catalogue"
  | "homebrew"
  | "controller"
  | "emulators"
  | "updates"
  | "system"
  | "logs"
  | "settings"
  | "friend";

/// The pages under Settings that views/settings.ts draws. The others there,
/// such as Controllers, are views of their own.
export type SettingsPage = "general" | "toys" | "covers" | "files" | "about";

export interface AppState {
  view: ViewId;
  /// The page shown while `view` is "settings".
  settingsPage: SettingsPage;
  /// The search over every page under Settings.
  settingsSearch: string;
  /// Whether Skylanders is among the places, asked of the backend.
  showsSkylanders: boolean;
  /// Joining a friend is offered.
  joining: boolean;
  /// Which emulators are installed. `undefined` until they have been looked
  /// for.
  emulators: EmulatorVersion[] | undefined;
  /// `undefined` until the first check comes back. `null` means it came back
  /// and there is nothing installed, which reads very differently.
  rpcs3Version: string | null | undefined;
  firmwareVersion: string | null | undefined;
  /// `undefined` until the library has been read. An empty array means it was
  /// read and there is nothing in it, which is what "No games yet" is for.
  games: Game[] | undefined;
  /// The library search box.
  search: string;
  /// The one console the library shows, or every console.
  libraryConsole: Console | null;
  librarySort: LibrarySort;
  /// The catalogue has its own, over every PS3 game rather than yours.
  catalogueQuery: string;
  /// What the catalogue is narrowed to and sorted by.
  catalogueFilter: CatalogueChoice;
  /// Whose controller layout is on screen: empty for every game, or a title id.
  controllerScope: string;
  /// The catalogue title open in the side panel, if any.
  catalogueSelected: CatalogueSelection | null;
  notice: string | null;
  /// The game the notice offers to try again on OpenGL.
  noticeOpenGl: string | null;
  /// The name of the game the notice offers to stop, while it is starting
  /// and the bar with Stop isn't there yet.
  noticeStop: string | null;
  playing: Playing | null;
  gameFullscreen: boolean;
  selected: string | null;
  /// Omoio across the whole screen, drawn for a controller.
  bigPicture: boolean;
  /// The running game is off the screen, waiting behind Big Picture.
  suspended: boolean;
}

type Listener = (state: AppState) => void;

// One small observable store for the whole app. No external state library:
// views subscribe and re-render themselves when the view changes. This is
// enough for the ~15 components in the app; revisit only if that stops
// being true.
class Store {
  private state: AppState = {
    view: "library",
    settingsPage: "general",
    settingsSearch: "",
    showsSkylanders: false,
    joining: false,
    emulators: undefined,
    rpcs3Version: undefined,
    firmwareVersion: undefined,
    games: undefined,
    search: "",
    libraryConsole: null,
    librarySort: LIBRARY_SORTS.find(({ value }) => value === localStorage.getItem("library-sort"))?.value ?? "last",
    catalogueQuery: "",
    catalogueFilter: { ...NO_FILTER, limit: CATALOGUE_PAGE },
    controllerScope: "",
    catalogueSelected: null,
    notice: null,
    noticeOpenGl: null,
    noticeStop: null,
    playing: null,
    gameFullscreen: false,
    selected: null,
    bigPicture: false,
    suspended: false,
  };
  private listeners = new Set<Listener>();

  get(): AppState {
    return this.state;
  }

  /// Controllers opens on the layout for every game. A game's own page asks
  /// for that game's after.
  setView(view: ViewId): void {
    if (view === this.state.view && !this.state.settingsSearch && !this.state.controllerScope) return;
    this.state = { ...this.state, view, settingsSearch: "", controllerScope: "" };
    this.notify();
  }

  openSettings(settingsPage: SettingsPage): void {
    const { view, settingsPage: shown, settingsSearch } = this.state;
    if (view === "settings" && settingsPage === shown && !settingsSearch) return;
    this.state = { ...this.state, view: "settings", settingsPage, settingsSearch: "" };
    this.notify();
  }

  setSettingsSearch(settingsSearch: string): void {
    this.state = { ...this.state, settingsSearch };
    this.notify();
  }

  /// A place that is gone can't be the one on screen.
  setShowsSkylanders(showsSkylanders: boolean): void {
    const view = !showsSkylanders && this.state.view === "skylanders" ? "library" : this.state.view;
    this.state = { ...this.state, showsSkylanders, view };
    this.notify();
  }

  setJoining(joining: boolean): void {
    this.state = { ...this.state, joining };
    this.notify();
  }

  setEmulators(emulators: EmulatorVersion[]): void {
    this.state = { ...this.state, emulators };
    this.notify();
  }

  setRpcs3Version(version: string | null): void {
    this.state = { ...this.state, rpcs3Version: version };
    this.notify();
  }

  setFirmwareVersion(version: string | null): void {
    this.state = { ...this.state, firmwareVersion: version };
    this.notify();
  }

  setGames(games: Game[]): void {
    this.state = { ...this.state, games };
    this.notify();
  }

  setSearch(search: string): void {
    if (search === this.state.search) return;
    this.state = { ...this.state, search };
    this.notify();
  }

  setLibraryConsole(libraryConsole: Console | null): void {
    if (libraryConsole === this.state.libraryConsole) return;
    this.state = { ...this.state, libraryConsole };
    this.notify();
  }

  setLibrarySort(librarySort: LibrarySort): void {
    localStorage.setItem("library-sort", librarySort);
    this.state = { ...this.state, librarySort };
    this.notify();
  }

  /// How many times that has been asked for, for a page kept as it is while
  /// nothing it was drawn from changes.
  redraws = 0;

  /// Redraw without anything having changed. The catalogue needs it after
  /// fetching the list, where the state is the same but the answer is not.
  redraw(): void {
    this.redraws++;
    this.notify();
  }

  setCatalogueSelected(catalogueSelected: CatalogueSelection | null): void {
    this.state = { ...this.state, catalogueSelected };
    this.notify();
  }

  setControllerScope(controllerScope: string): void {
    if (controllerScope === this.state.controllerScope) return;
    this.state = { ...this.state, controllerScope };
    this.notify();
  }

  /// A change to anything but the page length starts again from one page, so
  /// a new filter never opens sixty rows down.
  setCatalogueFilter(patch: Partial<CatalogueChoice>): void {
    const catalogueFilter = { ...this.state.catalogueFilter, limit: CATALOGUE_PAGE, ...patch };
    this.state = { ...this.state, catalogueFilter };
    this.notify();
  }

  setCatalogueQuery(catalogueQuery: string): void {
    if (catalogueQuery === this.state.catalogueQuery) return;
    this.state = {
      ...this.state,
      catalogueQuery,
      catalogueFilter: { ...this.state.catalogueFilter, limit: CATALOGUE_PAGE },
    };
    this.notify();
  }

  setNotice(notice: string | null, noticeOpenGl: string | null = null): void {
    this.state = { ...this.state, notice, noticeOpenGl, noticeStop: null };
    this.notify();
  }

  /// Says something of a game that is starting, and offers to stop it.
  setStartingNotice(notice: string, noticeStop: string): void {
    this.state = { ...this.state, notice, noticeOpenGl: null, noticeStop };
    this.notify();
  }

  setPlaying(playing: Playing | null): void {
    this.state = { ...this.state, playing };
    this.notify();
  }

  setGameFullscreen(gameFullscreen: boolean): void {
    this.state = { ...this.state, gameFullscreen };
    this.notify();
  }

  setSelected(selected: string | null): void {
    this.state = { ...this.state, selected };
    this.notify();
  }

  setBigPicture({ on, suspended }: BigPictureState): void {
    if (on === this.state.bigPicture && suspended === this.state.suspended) return;
    this.state = { ...this.state, bigPicture: on, suspended };
    this.notify();
  }

  subscribe(listener: Listener): () => void {
    this.listeners.add(listener);
    listener(this.state);
    return () => this.listeners.delete(listener);
  }

  private notify(): void {
    for (const listener of this.listeners) listener(this.state);
  }
}

export const store = new Store();
