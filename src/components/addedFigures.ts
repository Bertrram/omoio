import { open } from "@tauri-apps/plugin-dialog";
import { addFigures, type AddedFigure } from "../api";
import { plural, t } from "../language";
import { node } from "../menu/dom";
import { row } from "./settingRow";
import { openSheet } from "./sheet";
import { endings } from "../fileEndings";

/// Adding figure files the player has: what they pick, and what came of each.

export async function pickFigureFiles(): Promise<string[]> {
  const picked = await open({
    multiple: true,
    directory: false,
    title: t("Choose your figure files"),
    filters: [{ name: t("Figure files"), extensions: endings("sky", "bin", "dump", "dmp") }],
  });
  return Array.isArray(picked) ? picked : typeof picked === "string" ? [picked] : [];
}

/// What there is to say of one, or null for a Skylander that is in.
function answer(one: AddedFigure): string | null {
  if (one.is === "left") return one.said;
  const { name } = one;
  if (one.is === "added") {
    if (one.toy === "infinity") return t("{name} is a Disney Infinity figure. It is in the base menu.", { name });
    return one.toy === "toypad" ? t("{name} is a LEGO Dimensions tag. It is in the Toy Pad menu.", { name }) : null;
  }
  if (!one.other_save) return t("You have this one already, as {name}.", { name });
  return one.level !== null && one.level_in_file !== null && one.level !== one.level_in_file
    ? t("You have this one already, as {name} at level {level}. This file is at level {other}.", { name, level: one.level, other: one.level_in_file })
    : t("You have this one already, as {name}. This file holds another save of it.", { name });
}

/// Tells what came of the files at `paths`, in the same order, or why none
/// of them did. `added` is run after another goes in from here. Resolves once
/// the sheet is closed.
export function tellAdded(answers: AddedFigure[] | string, paths: string[], added: () => Promise<void>): Promise<void> {
  return new Promise((resolve) => {
    const { sheet, close: takeAway } = openSheet(t("Add figures"), close, "wide");
    function close(): void {
      takeAway();
      resolve();
    }
    const all = typeof answers === "string" ? [] : answers;
    let count = all.filter(({ is }) => is === "added").length;
    const sum = node("div", "sheet-p");
    sum.setAttribute("role", "status");
    const said = () => (sum.textContent = typeof answers === "string" ? answers : count === 0 ? t("No figures were added.") : plural(count, "1 figure added.", "{n} figures added."));
    said();

    const list = node("div", "settings-scroll");
    all.forEach((one, at) => {
      const text = answer(one);
      if (!text) return;
      const line = row(one.file, text);
      if (one.is === "there" && one.other_save) {
        const add = node("button", "small-btn", t("Add it too"));
        add.onclick = async () => {
          add.disabled = true;
          const [now] = await addFigures([paths[at]], true).catch((): AddedFigure[] => []);
          if (now?.is !== "added") {
            add.disabled = false;
            return line.say(now?.is === "left" ? now.said : t("Couldn't add those files."));
          }
          add.remove();
          line.say(t("Added as {name}.", { name: now.name }));
          count += 1;
          said();
          await added();
        };
        line.right.append(add);
      }
      list.append(line.row);
    });
    const actions = node("div", "sheet-actions");
    const done = node("button", "btn solid", t("Done"));
    done.onclick = close;
    actions.append(done);
    sheet.append(node("div", "sheet-h", t("Add figures")), sum, ...(list.childElementCount > 0 ? [list] : []), actions);
    done.focus();
  });
}
