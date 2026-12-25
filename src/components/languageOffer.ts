import { languageOffer, playingGame, setLanguage } from "../api";
import { LANGUAGES, t } from "../language";
import { store } from "../state";

/// A quiet card in the corner, once, for somebody who used Omoio before it
/// had languages: theirs, said in it. Not answering it keeps English.
export async function offerLanguageOnce(): Promise<void> {
  // Asking uses it up, so a start with no room for it leaves it for the next.
  const away = () => !!store.get().playing || store.get().bigPicture;
  if (away() || (await playingGame())) return;
  const offer = await languageOffer();
  if (!offer) return;

  const box = document.createElement("div");
  box.className = "omoio-update language-offer";
  box.setAttribute("role", "status");
  box.innerHTML = `
    <div class="omoio-update-h"></div>
    <div class="omoio-update-p"></div>
    <div class="sheet-actions">
      <button class="btn solid">${LANGUAGES[offer.id]}</button>
      <button class="btn ghost">${t("Keep English")}</button>
    </div>
  `;
  const heading = box.querySelector<HTMLElement>(".omoio-update-h")!;
  heading.textContent = offer.words;
  heading.lang = offer.id;
  const [change, keep] = box.querySelectorAll<HTMLButtonElement>("button");
  const refresh = () => (box.hidden = away());
  const stop = store.subscribe(refresh);

  change.onclick = async () => {
    try {
      await setLanguage(offer.id);
      location.reload();
    } catch (err) {
      box.querySelector(".omoio-update-p")!.textContent = typeof err === "string" ? err : t("Couldn't change the language.");
    }
  };
  keep.onclick = () => {
    stop();
    box.remove();
  };
  document.body.appendChild(box);
}
