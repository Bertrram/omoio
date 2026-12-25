import { runDelete, runKeep, runSavePicture, type Run } from "../api";
import { ask } from "../menu/ask";
import { node } from "../menu/dom";
import { MOVES } from "../menu/input";
import { notice, notify, problem } from "../menu/notices";
import { act } from "../menu/turns";
import { counted, does, duration, frame, here, host, reload, turnTo, type Page } from "./host";
import { dayWords, ENDS, RULES } from "./names";
import { resultPicture } from "./picture";
import { afterUndo, takeAllOff, tileOf } from "./run";

/// How a run went: who stood, who fell and where, how far it got, and what
/// to do with it.

/// `again` for one that ended before the menu was last closed, which going
/// back leaves too, so the menu isn't on it every time it opens.
export function showResult(id: string, again = false) {
  const find = (): Run | undefined => [here.run, ...here.others].find((run): run is Run => run?.id === id);
  const first = find();
  if (!first) return;
  // What a fall said is for the run, and its buttons are gone.
  if (notice?.kind !== "problem") notify(null);
  const parts = frame(first.title, "modes-result");
  let at = 0;

  const buttons = (run: Run): [string, () => Promise<unknown>][] => {
    const all: [string, () => Promise<unknown>][] = [
      ["Save picture", () => savePicture(run)],
      ["Copy picture", () => copyPicture(run)],
    ];
    if (!run.own && !run.kept && run.members.some((one) => one.state !== "hidden")) all.push(["Keep these Skylanders", () => keep(run)]);
    if (run.id === here.run?.id) {
      if (run.undo) all.push(["Undo last", undo]);
      all.push([`Leave ${run.title}`, done]);
    } else all.push(["Delete", () => remove(run)]);
    return all;
  };

  async function savePicture(run: Run) {
    try {
      const picture = await resultPicture(run);
      const name = await runSavePicture(new Uint8Array(await picture.arrayBuffer()));
      notify({ kind: "done", title: "The picture is saved", detail: `${name}, in Pictures, Omoio.` });
    } catch (err) {
      notify(problem(err, "Couldn't save the picture."));
    }
  }

  async function copyPicture(run: Run) {
    try {
      await navigator.clipboard.write([new ClipboardItem({ "image/png": await resultPicture(run) })]);
      notify({ kind: "done", title: "The picture is copied" });
    } catch {
      notify({ kind: "problem", title: "Couldn't copy the picture", detail: "Save it instead. It goes in Pictures, Omoio." });
    }
  }

  async function keep(run: Run) {
    try {
      // A figure on the portal can't always be read.
      if (run.id === here.run?.id && !(await takeAllOff())) return page.refresh();
      const kept = await runKeep(run.id);
      await reload();
      notify(
        kept > 0
          ? { kind: "done", title: `${counted(kept, "figure")} kept`, detail: "They are under Saved, with all they earned." }
          : { kind: "info", title: "Nobody has been on the portal yet" },
      );
    } catch (err) {
      notify(problem(err, "Couldn't keep them."));
    }
    page.refresh();
  }

  async function undo() {
    try {
      const before = await does("undo");
      turnTo(null);
      await afterUndo(before);
    } catch (err) {
      notify(problem(err, "Couldn't undo that."));
    }
  }

  /// The game goes back to ordinary play, and the run is under Game modes.
  async function done() {
    try {
      if (!(await takeAllOff())) return;
      await does("pause");
      turnTo(null);
      host.showOwn();
    } catch (err) {
      notify(problem(err, "Couldn't leave this game mode. Try again."));
    }
  }

  async function remove(run: Run) {
    const what = run.own
      ? "How it went goes to the Recycle Bin, or is gone for good if yours is off. Your game and your saved figures stay as they are."
      : "How it went goes to the Recycle Bin with the figures it was played with, or is gone for good if yours is off. Your game stays as it is.";
    const sure = await ask(`Delete this ${run.title}?`, what, ["No", "Delete it"], "Choose");
    if (sure !== 1) return;
    try {
      await runDelete(run.id);
      await reload();
      turnTo(null);
    } catch (err) {
      notify(problem(err, "Couldn't delete that."));
    }
  }

  const page: Page = {
    element: parts.element,
    refresh() {
      const run = find();
      if (!run) return;
      parts.beside.textContent = [run.day !== null ? dayWords(run.day) : run.games[run.games.length - 1]?.title, run.ended && run.ended !== "nobody_left" ? ENDS[run.ended] : "", run.practice ? "Practice" : ""].filter(Boolean).join(" · ");
      const said = [counted(run.chapters, "chapter"), duration(run.seconds)];
      if (run.guests > 0) said.push(counted(run.guests, "guest"));
      if (run.code) said.push(run.code);
      const line = node("div", "modes-count", run.count);
      line.appendChild(node("small", "", said.join(" · ")));
      const team = node("div", "modes-team");
      team.append(...run.members.filter((one) => one.state !== "hidden").map((one) => tileOf(one, true)));
      const scrolled = parts.middle.querySelector(".modes-team")?.scrollTop ?? 0;
      const all = buttons(run);
      at = Math.min(at, all.length - 1);
      const row = node("div", "modes-acts");
      row.append(
        ...all.map(([words, does], index) => {
          const button = node("button", index === at ? "sel" : "", words);
          button.onclick = () => {
            at = index;
            page.refresh();
            void act(does);
          };
          return button;
        }),
      );
      parts.middle.replaceChildren(line, ...(run.rule ? [node("p", "modes-rule", RULES[run.rule])] : []), team, row);
      team.scrollTop = scrolled;
      parts.hints([["South", all[at][0]], ["East", run.id !== here.run?.id ? "Back" : again ? `Leave ${run.title}` : "Close"]]);
    },
    press(input) {
      const run = find();
      if (!run) return turnTo(null);
      const all = buttons(run);
      const move = MOVES[input];
      const team = parts.middle.querySelector(".modes-team")!;
      if (move === "left") at = Math.max(0, at - 1);
      else if (move === "right") at = Math.min(all.length - 1, at + 1);
      else if (move) return team.scrollBy({ top: move === "down" ? 240 : -240 });
      else if (input === "South") return void act(all[at][1]);
      else if (input === "East") return run.id !== here.run?.id ? turnTo(null) : again ? void act(done) : host.close();
      page.refresh();
    },
  };
  turnTo(page);
}
