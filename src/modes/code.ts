import { runReadCode, type ModesSetup } from "../api";
import { node } from "../menu/dom";
import { MOVES, named } from "../menu/input";
import { notify, problem } from "../menu/notices";
import { act } from "../menu/turns";
import { frame, turnTo, type Page } from "./host";
import { setUp } from "./setup";

/// Entering a friend's code: typed or pasted, or picked letter by letter
/// with the pad.

/// The letters a code is made of (LETTERS in src-tauri/src/core/draws.rs).
const LETTERS = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const ACROSS = 8;
const LONGEST = 9;

/// `back` is the page to go back to without a code.
export function enterCode(facts: ModesSetup, back: Page | null) {
  const parts = frame("Enter a code", "modes-code");
  const field = node("input", "modes-code-field");
  field.type = "text";
  field.spellcheck = false;
  field.autocomplete = "off";
  field.placeholder = "562-001-6JP";
  field.setAttribute("aria-label", "The code");
  let at = 0;
  const grid = node("div", "modes-letters");
  const keys = [...LETTERS].map((letter, index) => {
    const key = node("button", "modes-letter", letter);
    key.tabIndex = -1;
    key.onpointerdown = (event) => {
      event.preventDefault();
      at = index;
      page.press("South");
    };
    grid.appendChild(key);
    return key;
  });

  const letters = () => field.value.replace(/[^0-9a-z]/gi, "").toUpperCase();
  const write = (text: string) => {
    field.value = text.slice(0, LONGEST).replace(/(...)(?=.)/g, "$1-");
  };
  const read = () =>
    act(async () => {
      try {
        const setup = await runReadCode(letters());
        notify(null);
        setUp(setup.mode, facts, setup);
      } catch (err) {
        notify(problem(err, "That code isn't right. Check it once more."));
      }
    });

  field.oninput = () => write(letters());
  field.onkeydown = (event) => {
    if (event.key === "Enter") void read();
    else if (event.key === "Escape") turnTo(back);
    else return;
    event.preventDefault();
    event.stopPropagation();
  };
  parts.middle.append(field, grid);

  const page: Page = {
    element: parts.element,
    refresh() {
      // At the keyboard the code is typed, so only a pad moves among the letters.
      const typing = named("South") === "Enter";
      keys.forEach((key, index) => key.classList.toggle("sel", !typing && index === at));
      parts.hints(
        typing
          ? [["South", "Read the code"], ["East", "Back"]]
          : [["South", "Add"], ["West", "Remove"], ["Start", "Read the code"], ["East", "Back"]]
      );
      requestAnimationFrame(() => field.focus());
    },
    press(input) {
      const move = MOVES[input];
      if (move === "left" && at % ACROSS > 0) at -= 1;
      else if (move === "right" && at % ACROSS < ACROSS - 1) at += 1;
      else if (move === "up" && at >= ACROSS) at -= ACROSS;
      else if (move === "down" && at + ACROSS < LETTERS.length) at += ACROSS;
      else if (input === "South") {
        write(letters() + LETTERS[at]);
        // The last letter of a code is the end of it.
        if (letters().length === LONGEST) void read();
      } else if (input === "West") write(letters().slice(0, -1));
      else if (input === "Start") void read();
      else if (input === "East") return turnTo(back);
      page.refresh();
    },
  };
  turnTo(page);
}
