import type { ChangedFigure, UsedSkylander } from "../api";
import { openEditor, type Editor } from "../components/figureEditor";
import { upgradeLanded } from "../components/upgrades";
import { t } from "../language";
import { h, type Kit, type Screen } from "./kit";

/// A Skylander's upgrades across the screen, to be changed with the pad.
export function changeScreen(
  kit: Kit,
  figure: UsedSkylander,
  then: { saved(done: ChangedFigure | null): void; putBack(): void; openCopies(): void; refused(): void }
): Screen {
  let editor: Editor | null = null;
  const leave = (run?: () => void) => {
    kit.close(screen);
    run?.();
  };
  const screen: Screen = {
    section: "home",
    first: () => editor?.first(),
    draw() {
      // One of its own each time, since the page in it stays the same.
      const page = h("div", "bp-screen bp-scroll bp-listpage");
      page.append(editor?.page() ?? h("div", "bp-quiet", t("Reading…")));
      return page;
    },
    landed: upgradeLanded,
    asks: (go) => editor?.asks(go) ?? false,
  };
  void openEditor(figure, {
    kit,
    drawn(land) {
      if (land) screen.left = land;
      kit.redraw(screen);
    },
    close: () => leave(),
    saved: (done) => leave(() => then.saved(done)),
    putBack: () => leave(then.putBack),
    openCopies: () => leave(then.openCopies),
  }).then((made) => {
    // A game started, or it went on a portal, since its page was drawn.
    if (!made) return leave(then.refused);
    editor = made;
    screen.left = undefined;
    kit.redraw(screen);
  });
  return screen;
}
