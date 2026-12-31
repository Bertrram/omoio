import { openUrl } from "@tauri-apps/plugin-opener";
import { parts, t } from "../language";

function link(text: string, url: string): HTMLElement {
  const made = document.createElement("button");
  made.className = "link-btn";
  made.textContent = text;
  made.onclick = () => void openUrl(url);
  return made;
}

/// Whose the facts on where things are found are, with their links. The
/// wiki's licence asks for its name, the licence and that they were changed
/// wherever they are shown (NOTICE.md).
export function whereCredit(): HTMLElement {
  // In one piece, or a line can end between the link and its bracket.
  const licence = document.createElement("span");
  licence.className = "where-licence";
  licence.append("(", link("CC BY-SA 3.0", "https://creativecommons.org/licenses/by-sa/3.0/"), ")");
  const credit = document.createElement("p");
  credit.className = "where-credit";
  credit.append(
    ...parts("Where things are found is based on {darkspyro} and the {wiki}, by its contributors {licence}, shortened and reworded.", {
      darkspyro: link("darkSpyro", "https://www.darkspyro.net/"),
      wiki: link(t("Skylanders Wiki on Fandom"), "https://skylanders.fandom.com/"),
      licence,
    }),
    " ",
    ...parts("Some spots in SWAP Force are from {gamesradar}.", {
      gamesradar: link("GamesRadar", "https://www.gamesradar.com/skylanders-swap-force-hats-location-guide/"),
    })
  );
  return credit;
}
