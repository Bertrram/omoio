import { t } from "../language";

/// The rows every page under Settings is made of: a name and what it is for
/// on the left, the control on the right, and how a change went under the
/// name.
export interface SettingRow {
  row: HTMLElement;
  right: HTMLElement;
  /// `field` is outlined while what was said is about something wrong with it.
  say(text: string, field?: HTMLElement): void;
}

/// A row whose second line is a machine's facts, such as an id or a path.
export function factRow(label: string, facts: string): SettingRow {
  const made = row(label, facts);
  made.row.classList.add("facts");
  return made;
}

/// `words` are others people search Settings for it by.
export function row(label: string, hint = "", words = ""): SettingRow {
  const row = document.createElement("div");
  row.className = "setting";
  if (words) row.dataset.words = words;
  row.innerHTML = `
    <div>
      <div class="setting-k"></div>
      <div class="setting-hint"></div>
      <div class="setting-said" role="status"></div>
    </div>
    <div class="row-actions"></div>
  `;
  row.querySelector(".setting-k")!.textContent = label;
  row.querySelector(".setting-hint")!.textContent = hint;
  const said = row.querySelector<HTMLElement>(".setting-said")!;
  return {
    row,
    right: row.querySelector<HTMLElement>(".row-actions")!,
    say(text, field) {
      said.textContent = text;
      said.classList.toggle("bad", field !== undefined);
      if (field) field.setAttribute("aria-invalid", "true");
      else row.querySelector("[aria-invalid]")?.removeAttribute("aria-invalid");
    },
  };
}

/// Puts a field in its row, saves it as it changes and says how that went.
export function savesTo(
  { right, say }: SettingRow,
  field: HTMLInputElement | HTMLSelectElement,
  save: () => Promise<unknown>,
  failed: string
): void {
  field.onchange = async () => {
    try {
      await save();
      say(t("Saved ## a setting was kept"));
    } catch (err) {
      say(typeof err === "string" ? err : failed, field);
    }
  };
  right.append(field);
}

export function select(options: { value: string; label: string }[], chosen: string): HTMLSelectElement {
  const field = document.createElement("select");
  field.className = "select";
  field.append(...options.map(({ value, label }) => new Option(label, value, false, value === chosen)));
  return field;
}

/// Goes back to where it was when the change can't be made.
export function toggle(on: boolean, onChange: (next: boolean) => Promise<void>): HTMLButtonElement {
  const button = document.createElement("button");
  button.setAttribute("role", "switch");
  button.innerHTML = `<span class="switch-dot"></span>`;
  let state = on;
  const show = (next: boolean) => {
    state = next;
    button.className = state ? "switch on" : "switch";
    button.setAttribute("aria-checked", String(state));
  };
  show(on);
  button.onclick = async () => {
    show(!state);
    try {
      await onChange(state);
    } catch (err) {
      console.warn("Couldn't save a setting:", err);
      show(!state);
    }
  };
  return button;
}

export function value(text: string): HTMLElement {
  const el = document.createElement("span");
  el.className = "cfg-v";
  el.textContent = text;
  return el;
}

export function button(label: string, run: (b: HTMLButtonElement) => Promise<void> | void): HTMLButtonElement {
  const b = document.createElement("button");
  b.className = "small-btn";
  b.textContent = label;
  b.onclick = () => run(b);
  return b;
}

/// Leaves out the second click of a double-click and a key held down, so
/// neither can answer a question that came up under the first.
export function onePressAtATime(b: HTMLButtonElement): void {
  b.addEventListener("click", (event) => event.detail > 1 && event.stopImmediatePropagation(), { capture: true });
  b.addEventListener("keydown", (event) => event.repeat && event.preventDefault());
}

/// Anything that undoes something asks once more in the same button, so a
/// misplaced click never costs anything. The button is off while it works.
export function asksFirst(b: HTMLButtonElement, confirm: string, doing: string, run: () => Promise<void>): void {
  const label = b.textContent;
  let armed = 0;
  onePressAtATime(b);
  const calm = () => {
    clearTimeout(armed);
    armed = 0;
    b.classList.remove("armed");
    b.textContent = label;
  };
  b.onclick = async () => {
    if (!armed) {
      b.textContent = confirm;
      b.classList.add("armed");
      armed = window.setTimeout(calm, 4000);
      return;
    }
    calm();
    b.disabled = true;
    b.textContent = doing;
    try {
      await run();
      b.textContent = t("Done");
    } catch (err) {
      console.warn(`Couldn't finish "${label}":`, err);
      b.textContent = t("That didn't work. Try again");
      b.disabled = false;
    }
  };
}

export function confirming(label: string, confirm: string, doing: string, run: () => Promise<void>): HTMLButtonElement {
  const b = button(label, () => {});
  asksFirst(b, confirm, doing, run);
  b.classList.add("danger");
  return b;
}

/// Rows in a card. A page with one card has said its name already, so that
/// card has no heading of its own.
export function section(title: string | null, ...children: HTMLElement[]): HTMLElement {
  const sec = document.createElement("section");
  sec.className = "set";
  if (title) {
    const heading = document.createElement("h2");
    heading.textContent = title;
    sec.appendChild(heading);
  }
  const card = document.createElement("div");
  card.className = "set-card";
  card.append(...children);
  // A switch, a list or a box is announced by the name of its row.
  for (const each of card.querySelectorAll<HTMLElement>(".setting")) {
    const name = each.querySelector(".setting-k")!.textContent!;
    each.querySelector(".switch, select, input")?.setAttribute("aria-label", name);
  }
  sec.appendChild(card);
  return sec;
}
