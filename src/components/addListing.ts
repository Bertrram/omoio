import { addToLibrary, listGames, type Listing } from "../api";
import { store } from "../state";

/// Adds a game from the catalogue, by the release a region filter picked or
/// else the first one listed. Fails only when it isn't added: a library that
/// can't be read again right after shows the game the next time it is.
export async function addListing(listing: Listing): Promise<void> {
  await addToLibrary(listing.console, listing.releases[0].title_id, listing.name);
  try {
    store.setGames(await listGames());
  } catch (err) {
    console.warn("Couldn't read the library again:", err);
  }
}
