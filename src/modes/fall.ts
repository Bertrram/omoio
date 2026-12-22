import type { Run, RunMember } from "../api";
import { node } from "../menu/dom";
import { face, frame, page, turnTo } from "./host";

/// A fall, for a moment in the middle of the screen: the Skylander turns
/// grey, and then how many are left. A press goes past it.

const LASTS = 1500;

export function showFall(run: Run, who: RunMember): Promise<void> {
  return new Promise((done) => {
    const parts = frame(run.title, "modes-fall");
    const words = node("div", "modes-fall-words");
    words.setAttribute("role", "status");
    words.append(node("b", "", who.name), node("span", "", run.count));
    parts.middle.append(face(who, "modes-falling"), words);
    const past = () => {
      if (page === shown) turnTo(null);
    };
    const timer = window.setTimeout(past, LASTS);
    const shown = {
      element: parts.element,
      refresh() {},
      press: past,
      left() {
        window.clearTimeout(timer);
        done();
      },
    };
    parts.element.onclick = past;
    turnTo(shown);
  });
}
