import { save } from "@tauri-apps/plugin-dialog";
import {
  EMULATOR_OF,
  listSessions,
  readOmoioLog,
  readSessionLog,
  saveReport,
  sessionPrompt,
  type PlaySession,
} from "../api";
import { button, row, section } from "../components/settingRow";
import { momentText, playTimeText } from "../playTime";
import { dialogExtensions, linux } from "../system";
import { logSettings } from "./settings";
import { emptyState, type View } from "./view";
import { plural, said, t } from "../language";

const ENDING: Record<PlaySession["ending"], { label: string; tone: string }> = {
  stopped: { label: t("Stopped from Omoio"), tone: "" },
  closed: { label: t("Closed normally"), tone: "go" },
  crashed: { label: t("Ended unexpectedly"), tone: "warn" },
  refused: { label: t("Didn't start"), tone: "warn" },
};

/// Copies what `read` gives and says on the button how it went. Windows can
/// refuse the clipboard too, as when Omoio's window lost the focus meanwhile.
async function copy(read: Promise<string>, button: HTMLButtonElement): Promise<void> {
  // Pressed again while it says "Copied", its own words are still these.
  const label = (button.dataset.label ??= button.textContent ?? "");
  let words = t("Copied");
  try {
    await navigator.clipboard.writeText(await read);
  } catch (err) {
    words = typeof err === "string" ? err : t("Couldn't copy it. Try again.");
  }
  button.textContent = words;
  setTimeout(() => (button.textContent = label), words === t("Copied") ? 1600 : 4000);
}

/// Asks where the report goes and writes it, saying on the button how it went.
async function report(session: PlaySession | undefined, button: HTMLButtonElement): Promise<void> {
  const to = await save({
    title: t("Save a report"),
    defaultPath: t("Omoio report.txt"),
    filters: [{ name: t("Text file"), extensions: dialogExtensions(["txt"]) }],
  });
  if (!to) return;
  button.disabled = true;
  button.textContent = t("Saving…");
  try {
    await saveReport(session?.log_file ?? null, to);
    button.textContent = t("Saved ## a setting was kept");
  } catch (err) {
    button.textContent = typeof err === "string" ? err : t("Couldn't save the report.");
  }
  button.disabled = false;
}

function span(className: string, text: string): HTMLSpanElement {
  const element = document.createElement("span");
  element.className = className;
  element.textContent = text;
  return element;
}

function sessionCard(session: PlaySession): HTMLElement {
  const ending = ENDING[session.ending];
  const card = document.createElement("div");
  card.className = "session";
  card.innerHTML = `
    <div class="session-head">
      <div>
        <div class="session-title"></div>
        <div class="session-meta">
          <span class="id"></span> · ${t("{when} · played {time}", { when: momentText(Number(session.started)), time: playTimeText(session.seconds) })}
        </div>
      </div>
      <span class="session-ending ${ending.tone}">${ending.label}</span>
    </div>
    <div class="session-problems"></div>
    <div class="row-actions">
      <button class="small-btn" data-act="prompt">${t("Copy prompt for an AI")}</button>
      <button class="small-btn" data-act="log">${t("Copy full log")}</button>
      <button class="small-btn" data-act="report">${t("Save a report")}</button>
      <button class="small-btn" data-act="show">${t("Show errors")}</button>
    </div>
  `;
  card.querySelector<HTMLElement>(".session-title")!.textContent = session.title;
  card.querySelector<HTMLElement>(".id")!.textContent = session.title_id;

  // Sessions kept before the console was recorded were all PS3 (api.ts).
  const emulator = EMULATOR_OF[session.console ?? "ps3"];
  const problems = card.querySelector<HTMLElement>(".session-problems")!;
  const summary = document.createElement("div");
  summary.className = "session-summary";
  // Omoio keeps the line to show with each session (summary, Session in
  // core/playlog.rs). Sessions kept before it did have none, and back then
  // only RPCS3's log was read for errors (read_problems in core/playlog.rs
  // looked for its own marks), so for another emulator a problem is Omoio's
  // own words for why the game didn't start (keep_session_log in
  // session.rs), and is said in full.
  // A game that was stopped or closed ran fine as far as Omoio knows, and
  // its emulator logs errors all along, so on Linux a count kept by an earlier
  // Omoio isn't shown for one (summary in core/ending.rs).
  const fine = linux && (session.ending === "stopped" || session.ending === "closed");
  const counted = /^\d+ (error|problem)s? logged\.$/;
  const told = (fine && counted.test(session.summary ?? "") ? t("{emulator} didn't crash.", { emulator }) : session.summary) || null;
  const ourWords = !told && session.console !== undefined && session.console !== "ps3";
  summary.textContent =
    (told && said(told)) ??
    (session.problems.length === 0
      ? t("{emulator} logged no errors.", { emulator })
      : ourWords
        ? session.problems.map(said).join(" ")
        : fine
          ? t("{emulator} didn't crash.", { emulator })
          : session.problems.length === 1 ? t("1 error logged.") : t("{n} errors logged.", { n: session.problems.length }));
  problems.appendChild(summary);

  // The summary is said once, above the list, even when a note says the same.
  const unsaid = (line: string) => line !== told;
  const lines = session.problems.filter(unsaid);
  const notes = (session.notes ?? []).filter(unsaid);

  const list = document.createElement("pre");
  list.className = "session-list";
  list.hidden = true;
  if (lines.length > 0) list.appendChild(span("session-lines", lines.join("\n")));
  if (notes.length > 0) {
    list.append(span("session-list-label", t("Omoio's notes")), span("session-lines", notes.map(said).join("\n")));
  }
  problems.appendChild(list);

  const show = card.querySelector<HTMLButtonElement>('[data-act="show"]')!;
  // Errors are the emulator's own lines, not called errors for a game that
  // ran fine. When there are none, only Omoio's notes, the button names
  // notes, so nobody looks for errors that aren't there.
  const onlyNotes = lines.length === 0 && notes.length > 0;
  const showing = onlyNotes ? t("Show notes") : fine ? t("Show log lines") : t("Show errors");
  show.textContent = showing;
  show.disabled = lines.length === 0 && notes.length === 0;
  // Nothing more to show than the summary says.
  if (ourWords) show.classList.add("gone");
  show.onclick = () => {
    list.hidden = !list.hidden;
    show.textContent = list.hidden ? showing : onlyNotes ? t("Hide notes") : fine ? t("Hide log lines") : t("Hide errors");
  };

  const promptButton = card.querySelector<HTMLButtonElement>('[data-act="prompt"]')!;
  // The prompt describes how Omoio drives RPCS3, so it is offered for a PS3
  // session only. Another emulator's session would get advice for the wrong one.
  if (session.console && session.console !== "ps3") promptButton.classList.add("gone");
  // Built in the backend from the log itself, so it says only what was recorded.
  promptButton.onclick = () => copy(sessionPrompt(session.log_file), promptButton);

  const logButton = card.querySelector<HTMLButtonElement>('[data-act="log"]')!;
  logButton.onclick = () => copy(readSessionLog(session.log_file), logButton);

  const reportButton = card.querySelector<HTMLButtonElement>('[data-act="report"]')!;
  reportButton.onclick = () => report(session, reportButton);

  return card;
}

/// Omoio's own log, omoio.log beside the sessions' logs: what Omoio saw of
/// pads and portals, which no emulator's log holds.
function omoioLogRow(): HTMLElement {
  const { row: line, right } = row(t("Omoio's own log"), t("Which controllers it found and what it did on a portal."));
  right.append(
    button(t("Copy Omoio's log"), (b) => copy(readOmoioLog(), b))
  );
  return line;
}

/// For someone asking for help, who shouldn't have to know which log matters.
function reportRow(latest: PlaySession | undefined): HTMLElement {
  const { row: line, right } = row(
    t("Asking for help?"),
    `${
      latest
        ? t("A report is one text file with your last session's log, Omoio's log, your versions and your hardware.")
        : t("A report is one text file with Omoio's log, your versions and your hardware.")
    } ${t("Your name, your folders, internet addresses and anything that looks like a key are taken out of it.")}`
  );
  right.append(button(t("Save a report"), (b) => report(latest, b)));
  return line;
}

export async function renderLogs(): Promise<View> {
  const sessions = await listSessions();

  const content = document.createElement("div");
  content.className = "hw";
  content.append(section(null, reportRow(sessions[0]), ...(await logSettings()), omoioLogRow()));
  if (sessions.length === 0) {
    content.append(
      emptyState(
        t("Nothing recorded yet"),
        t("Play a game and Omoio keeps what the emulator said about it, so you can look into it afterwards.")
      )
    );
  } else {
    const list = document.createElement("section");
    list.className = "set";
    list.innerHTML = `<h2>${t("Sessions")}</h2>`;
    list.append(...sessions.map(sessionCard));
    content.append(list);
  }

  const crashes = sessions.filter((s) => s.ending === "crashed").length;
  const subtitle =
    sessions.length === 0
      ? t("No sessions yet")
      : [
          plural(sessions.length, "1 session", "{n} sessions"),
          crashes > 0 && plural(crashes, "1 ended unexpectedly", "{n} ended unexpectedly"),
        ].filter(Boolean).join(" · ");

  return { title: t("Logs"), subtitle, content };
}
