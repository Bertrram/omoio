import {
  EMULATOR_OF,
  listSessions,
  readOmoioLog,
  readSessionLog,
  sessionPrompt,
  type PlaySession,
} from "../api";
import { button, row, section } from "../components/settingRow";
import { logSettings } from "./settings";
import { emptyState, type View } from "./view";

function formatDuration(seconds: number): string {
  if (seconds < 60) return `${seconds}s`;
  if (seconds < 3600) return `${Math.floor(seconds / 60)}m ${seconds % 60}s`;
  return `${Math.floor(seconds / 3600)}h ${Math.floor((seconds % 3600) / 60)}m`;
}

function formatWhen(unixSeconds: string): string {
  const at = new Date(Number(unixSeconds) * 1000);
  if (Number.isNaN(at.getTime())) return "";
  return at.toLocaleString(undefined, {
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  });
}

const ENDING: Record<PlaySession["ending"], { label: string; tone: string }> = {
  stopped: { label: "Stopped from Omoio", tone: "" },
  closed: { label: "Closed normally", tone: "go" },
  crashed: { label: "Ended unexpectedly", tone: "warn" },
  refused: { label: "Didn't start", tone: "warn" },
};

async function copy(text: string, button: HTMLButtonElement, done: string): Promise<void> {
  await navigator.clipboard.writeText(text);
  const was = button.textContent;
  button.textContent = done;
  setTimeout(() => (button.textContent = was), 1600);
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
          <span class="id">${session.title_id}</span>
          <span>· ${formatWhen(session.started)}</span>
          <span>· played ${formatDuration(session.seconds)}</span>
        </div>
      </div>
      <span class="session-ending ${ending.tone}">${ending.label}</span>
    </div>
    <div class="session-problems"></div>
    <div class="row-actions">
      <button class="small-btn" data-act="prompt">Copy prompt for an AI</button>
      <button class="small-btn" data-act="log">Copy full log</button>
      <button class="small-btn" data-act="show">Show errors</button>
    </div>
  `;
  card.querySelector<HTMLElement>(".session-title")!.textContent = session.title;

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
  const said = session.summary || null;
  const ourWords = !said && session.console !== undefined && session.console !== "ps3";
  summary.textContent =
    said ??
    (session.problems.length === 0
      ? `${emulator} logged no errors.`
      : ourWords
        ? session.problems.join(" ")
        : `${session.problems.length} error${session.problems.length === 1 ? "" : "s"} logged.`);
  problems.appendChild(summary);

  // The summary is said once, above the list, even when a note says the same.
  const unsaid = (line: string) => line !== said;
  const lines = session.problems.filter(unsaid);
  const notes = (session.notes ?? []).filter(unsaid);

  const list = document.createElement("pre");
  list.className = "session-list";
  list.hidden = true;
  if (lines.length > 0) list.appendChild(span("session-lines", lines.join("\n")));
  if (notes.length > 0) {
    list.append(span("session-list-label", "Omoio's notes"), span("session-lines", notes.join("\n")));
  }
  problems.appendChild(list);

  const show = card.querySelector<HTMLButtonElement>('[data-act="show"]')!;
  // Errors are the emulator's own lines. When there are none, only Omoio's
  // notes, the button names notes, so nobody looks for errors that aren't there.
  const what = lines.length === 0 && notes.length > 0 ? "notes" : "errors";
  show.textContent = `Show ${what}`;
  show.disabled = lines.length === 0 && notes.length === 0;
  // Nothing more to show than the summary says.
  if (ourWords) show.classList.add("gone");
  show.onclick = () => {
    list.hidden = !list.hidden;
    show.textContent = `${list.hidden ? "Show" : "Hide"} ${what}`;
  };

  const promptButton = card.querySelector<HTMLButtonElement>('[data-act="prompt"]')!;
  // The prompt describes how Omoio drives RPCS3, so it is offered for a PS3
  // session only. Another emulator's session would get advice for the wrong one.
  if (session.console && session.console !== "ps3") promptButton.classList.add("gone");
  promptButton.onclick = async () => {
    // Built in the backend from the log itself, so it says only what was recorded.
    await copy(await sessionPrompt(session.log_file), promptButton, "Copied");
  };

  const logButton = card.querySelector<HTMLButtonElement>('[data-act="log"]')!;
  logButton.onclick = async () => {
    await copy(await readSessionLog(session.log_file), logButton, "Copied");
  };

  return card;
}

/// Omoio's own log, omoio.log beside the sessions' logs: what Omoio saw of
/// pads and portals, which no emulator's log holds.
function omoioLogRow(): HTMLElement {
  const { row: line, right } = row("Omoio's own log", "Which controllers it found and what it did on a portal.");
  right.append(
    button("Copy Omoio's log", async (b) => {
      await copy(await readOmoioLog().catch((why: string) => why), b, "Copied");
    })
  );
  return line;
}

export async function renderLogs(): Promise<View> {
  const sessions = await listSessions();

  const content = document.createElement("div");
  content.className = "hw";
  content.append(section(null, ...(await logSettings()), omoioLogRow()));
  if (sessions.length === 0) {
    content.append(
      emptyState(
        "Nothing recorded yet",
        "Play a game and Omoio keeps what the emulator said about it, so you can look into it afterwards."
      )
    );
  } else {
    const list = document.createElement("section");
    list.className = "set";
    list.innerHTML = "<h2>Sessions</h2>";
    list.append(...sessions.map(sessionCard));
    content.append(list);
  }

  const crashes = sessions.filter((s) => s.ending === "crashed").length;
  const subtitle =
    sessions.length === 0
      ? "No sessions yet"
      : `${sessions.length} session${sessions.length === 1 ? "" : "s"}${crashes > 0 ? ` · ${crashes} ended unexpectedly` : ""}`;

  return { title: "Logs", subtitle, content };
}
