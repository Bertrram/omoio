import { controllerView, padInput, saveController, type ControllerView } from "../api";
import { capFace, partOf } from "../components/padArt";
import { keyNames, keyboardLayout, nameOf, type KeyLayout } from "../components/padNames";
import {
  DIRECTION,
  FACE,
  GROUPS,
  KEY_GROUPS,
  MIDDLE,
  SHOULDERS,
  assignInput,
  consoleWords,
  stickPress,
  padStage,
  type Callout,
} from "../components/padStage";
import { h, listPage, navButton, row, type Choice, type Kit, type Screen } from "./kit";
import { orList, said, t } from "../language";

function problem(err: unknown, fallback: string): string {
  return typeof err === "string" ? err : fallback;
}

/// A player's pad across the whole screen: the drawing and labels of the
/// desktop's Controller screen, moved through with the pad. It changes the
/// layout for every game; a game's own layout stays the desktop's.
export function padScreen(kit: Kit, cap: (input: string) => string, start: number): Screen {
  let shown = start;
  let view: ControllerView | null = null;
  let layout: KeyLayout = null;
  let asked = false;

  /// A keyboard-and-mouse player's keys are changed on the desktop, where
  /// the keys can be pressed.
  const onKeyboard = () => view?.players[shown].pad.handler === "Keyboard";
  /// A player set to No controller has no buttons to show or change.
  const without = () => view?.players[shown].pad.handler === "None";

  /// What a place does, for a question about it: "Cross on PS3, B on Wii U".
  const meaning = (known: ControllerView, place: string) =>
    known.consoles
      .filter((console) => console.buttons[place])
      .map((console) => t("{button} on {console}", { button: said(console.buttons[place]), console: console.name }))
      .join(", ");

  /// Asks for the button that does `place`: pressed on the player's own pad
  /// when it is in, chosen from a list when it isn't.
  async function change(place: string): Promise<void> {
    if (!view) return;
    const known = view;
    const at = shown;
    const player = known.players[at];
    const family = player.pad.family;
    const buttons = { ...player.buttons };
    const input = player.connected
      ? await kit.record(t("Press a button"), t("On {name}, for {meaning}.", { name: said(player.pad.name), meaning: meaning(known, place) }), player.pad.device)
      : await kit.pick(
          meaning(known, place),
          known.inputs.map((each): Choice => ({ value: each, label: nameOf(family, each) })),
          buttons[place]
        );
    if (!input || input === buttons[place]) return;
    assignInput(buttons, place, input);
    try {
      await saveController("", at + 1, player.pad, buttons);
      // The players may have been read again meanwhile (`padsChanged`).
      view.players[at].buttons = buttons;
    } catch (err) {
      kit.say(problem(err, t("Couldn't save the controller settings.")));
    }
  }

  const screen: Screen = {
    section: "settings",
    first: () => (onKeyboard() || without() ? "pad:which" : "place:South"),
    tab(step) {
      if (!view) return;
      shown = (shown + step + view.players.length) % view.players.length;
      screen.left = undefined;
      kit.redraw(screen);
    },
    tabName: () => t("Player"),
    /// Read again under what is on show, which stays until it has been.
    padsChanged() {
      if (!view) return;
      void controllerView("").then(
        (found) => {
          view = found;
          kit.redraw(screen);
        },
        () => {}
      );
    },
    draw() {
      const page = h("div", "bp-screen bp-scroll bp-padpage");
      const head = h("div", "bp-padpage-head");
      const titles = h("div");
      titles.append(h("div", "bp-listpage-over", t("Controllers")), h("h1", "bp-page-title", t("Player {shown}", { shown: shown + 1 })));
      head.append(titles);
      page.append(head);
      if (!view) {
        if (!asked) {
          asked = true;
          Promise.all([controllerView(""), keyboardLayout()])
            .then(([found, keys]) => {
              view = found;
              layout = keys;
            })
            .catch((err) => kit.say(problem(err, t("Couldn't read the controller settings."))))
            .finally(() => kit.redraw(screen));
        }
        page.append(h("div", "bp-quiet", t("Reading…")));
        return page;
      }
      const known = view;
      const player = known.players[shown];
      const family = player.pad.family;
      const buttons = player.buttons;

      // Changed with the bumpers, and clicked with a mouse; the highlight
      // stays on the pad.
      const tabs = h("div", "bp-tabs");
      tabs.innerHTML = cap("LB");
      known.players.forEach((each, at) => {
        const tab = h("button", `bp-tab${at === shown ? " on" : ""}`);
        tab.tabIndex = -1;
        tab.append(h("span", `bp-pad-dot${each.connected ? " on" : ""}`), t("Player {n}", { n: at + 1 }));
        tab.onclick = () => {
          shown = at;
          screen.left = undefined;
          kit.redraw(screen);
        };
        tabs.append(tab);
      });
      tabs.insertAdjacentHTML("beforeend", cap("RB"));
      head.append(tabs);

      const bar = h("div", "bp-padpage-bar");
      const which = navButton("bp-btn", "pad:which", async () => {
        const choices = known.pads.map((pad): Choice => {
          const isIn = known.connected.some((c) => c.device === pad.device);
          return { value: pad.device, label: isIn ? t("{name} (plugged in)", { name: said(pad.name) }) : said(pad.name) };
        });
        const picked = await kit.pick(t("Pad for player {shown}", { shown: shown + 1 }), choices, player.pad.device);
        const pad = known.pads.find((each) => each.device === picked);
        if (!pad || pad.device === player.pad.device) return;
        try {
          await saveController("", shown + 1, pad, buttons);
          view = await controllerView("");
        } catch (err) {
          kit.say(problem(err, t("Couldn't save the controller settings.")));
        }
        kit.redraw(screen);
      });
      which.dataset.hint = t("Change");
      const plugged = without() ? "" : ` · ${player.connected ? t("Plugged in") : t("Not plugged in")}`;
      which.append(h("span", `bp-pad-dot${player.connected ? " on" : ""}`), said(player.pad.name) + plugged);
      bar.append(which);
      if (without()) {
        bar.append(
          h(
            "p",
            "bp-list-note bp-padpage-note",
            t("Player {shown} has no controller, so games see no one there. Pick a pad here to give them one.", { shown: shown + 1 })
          )
        );
        page.append(bar);
        return page;
      }
      if (onKeyboard()) {
        page.append(bar, keyList(known, shown, layout));
        return page;
      }
      if (Object.entries(buttons).some(([place, input]) => place !== input)) {
        const reset = navButton("bp-btn", "pad:reset", () =>
          kit.ask({
            title: t("Reset this player's buttons?"),
            text: t("Every button on {name} goes back to doing what is printed on it.", { name: said(player.pad.name) }),
            confirm: t("Reset"),
            run: async () => {
              const at = shown;
              const plain = Object.fromEntries(Object.keys(buttons).map((place) => [place, place]));
              try {
                await saveController("", at + 1, player.pad, plain);
                (view ?? known).players[at].buttons = plain;
              } catch (err) {
                kit.say(problem(err, t("Couldn't save the controller settings.")));
              }
              kit.redraw(screen);
            },
          })
        );
        reset.textContent = t("Reset buttons");
        bar.append(reset);
      }
      // Up here rather than under the drawing: on a small screen that is out
      // of sight, and a pad can only scroll to what it can point at.
      bar.append(
        h(
          "p",
          "bp-list-note bp-padpage-note",
          player.connected
            ? t("Press anything on {name} and it lights up. Pick a label to give it another button.", { name: said(player.pad.name) })
            : t("{name} isn't plugged in. Labels choose from a list until it is.", { name: said(player.pad.name) })
        )
      );
      page.append(bar);

      const rows: HTMLElement[] = [];
      const place = (key: string): HTMLElement => {
        const line = navButton("pad-place", `place:${key}`, async () => {
          await change(key);
          kit.redraw(screen);
        });
        line.dataset.hint = t("Change");
        line.dataset.part = partOf(buttons[key]);
        line.dataset.place = key;
        line.innerHTML = `<span class="cap">${capFace(family, buttons[key])}</span>`;
        line.append(consoleWords(known.consoles, key));
        rows.push(line);
        return line;
      };
      const callouts: Callout[] = SHOULDERS.map(([key, side]) => ({ key, at: partOf(buttons[key]), side, rows: [place(key)] }));
      callouts.push(
        { key: "face", at: "Face", side: "right", rows: FACE.map(place) },
        { key: "middle", at: "Middle", side: "below", rows: MIDDLE.map(place) }
      );
      for (const group of GROUPS) {
        const line = navButton("pad-group", `group:${group.key}`, () =>
          kit.open(directionsScreen(kit, () => view ?? known, shown, group, change))
        );
        line.dataset.hint = t("Open");
        line.dataset.part = group.key;
        line.innerHTML = `<span class="cap">${capFace(family, group.key === "Dpad" ? "Dpad" : buttons[group.key])}</span>`;
        const words = h("span", "pad-words");
        words.append(h("span", "pad-word", group.title), h("span", "pad-console", t("Directions")));
        if (known.consoles.some((console) => console.buttons[group.key])) {
          words.append(stickPress(known.consoles, group.key));
        }
        line.append(words);
        callouts.push({ key: group.key, at: group.key, side: group.side, rows: [line] });
      }
      const { stage, press } = padStage(family, callouts);
      page.append(stage);

      // What is held on this player's pad lights on the drawing and on its
      // label, a few times a second, until the screen is drawn again.
      let busy = false;
      const timer = window.setInterval(async () => {
        if (!stage.isConnected) {
          window.clearInterval(timer);
          return;
        }
        if (busy || !player.connected) return;
        busy = true;
        try {
          const held = new Set((await padInput(player.pad.device).catch(() => null)) ?? []);
          press(held);
          for (const line of rows) line.classList.toggle("flash", held.has(buttons[line.dataset.place!]));
        } finally {
          busy = false;
        }
      }, 80);
      return page;
    },
  };
  return screen;
}

/// A keyboard-and-mouse player's keys, to read. They are changed on the
/// desktop's Controller screen, where a key can be pressed for each.
function keyList(known: ControllerView, index: number, layout: KeyLayout): HTMLElement {
  const player = known.players[index];
  const list = h("div", "bp-list");
  list.append(
    h(
      "p",
      "bp-list-note bp-padpage-note",
      t("Player {index} plays on the keyboard and mouse. Their keys are changed outside Big Picture, in Settings, under Controllers.", { index: index + 1 })
    )
  );
  for (const group of KEY_GROUPS) {
    list.append(h("div", "bp-list-h", group.title));
    for (const place of group.places) {
      const on = known.consoles
        .filter((console) => console.buttons[place])
        .map((console) => t("{button} on {console}", { button: said(console.buttons[place]), console: console.name }))
        .join(", ");
      const label = DIRECTION[place] ? nameOf("keyboard", place) : on;
      const keys = keyNames(player.buttons[place] ?? "", layout);
      list.append(row(`key:${place}`, label, keys.length > 0 ? orList(keys) : t("Nothing")));
    }
  }
  return list;
}

/// The d-pad's or a stick's directions as a list, since they are rarely
/// changed and sit too close together on the drawing to point at.
function directionsScreen(
  kit: Kit,
  /// The players as last read, which a pad plugged in changes.
  latest: () => ControllerView,
  index: number,
  group: { title: string; places: string[] },
  change: (place: string) => Promise<void>
): Screen {
  const screen: Screen = {
    section: "settings",
    first: () => `dir:${group.places[0]}`,
    draw() {
      const { page, list } = listPage(t("Player {index}", { index: index + 1 }), group.title);
      const known = latest();
      const player = known.players[index];
      for (const place of group.places) {
        const value = h("span", "bp-row-value bp-caps");
        value.innerHTML = `<span class="cap">${capFace(player.pad.family, player.buttons[place])}</span>`;
        // A stick's press is a button of its own on some consoles, the
        // Wii's 2 among them, so it says what it is on each.
        const pressed = place === "LS" || place === "RS";
        const on = known.consoles
          .filter((console) => console.buttons[place])
          .map((console) => t("{button} on {console}", { button: said(console.buttons[place]), console: console.name }))
          .join(", ");
        const label = pressed && on ? `${DIRECTION[place]}, ${on}` : DIRECTION[place];
        const line = row(`dir:${place}`, label, value, async () => {
          await change(place);
          kit.redraw(screen);
        });
        line.dataset.hint = t("Change");
        list.append(line);
      }
      return page;
    },
  };
  return screen;
}
