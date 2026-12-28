import { invoke, Channel } from "@tauri-apps/api/core";
import { Delay } from "./delay";
import type { Hand } from "./hand";
import type { Hears, Link } from "./link";
import { Painter } from "./paint";
import type { FromFriend, FromHost } from "./types";

/// The same `Link` as link.ts, for a webview without WebRTC (WebKitGTK on
/// most Linux distributions). Omoio itself holds the connection, decodes the
/// picture and plays the sound (src-tauri/src/coop/receiver_linux.rs); this
/// page sends the pad and the words through it and paints what it is handed.

/// The same as link.ts.
const PAD_EVERY = 8;
const PADS_APART = 5;
const TIMER_EARLY = 2;
const PING_EVERY = 1000;
const WAITING = 32;
/// Bytes in front of a picture's planes.
const HEADER = 16;
/// How long to wait before asking again when Omoio couldn't answer.
const AGAIN = 100;

type Native = { t: "open" } | { t: "word"; text: string } | { t: "stranger" };

export function nativeLink(video: HTMLVideoElement, last: HTMLCanvasElement, hand: Hand, hears: Hears): Link {
  const delay = new Delay();
  // In the video's place, and left as it is while a new connection has no
  // picture yet.
  const painter = new Painter(last);
  video.hidden = true;
  let waiting: string[] = [];
  let open = false;
  let heardAt: number | null = null;
  let number = 0;
  let padAt = -Infinity;
  let padWaits = 0;
  let pings = 0;
  let session = 0;
  let connection = 0;
  let closed = false;

  function sendPad() {
    window.clearTimeout(padWaits);
    const early = padAt + PADS_APART - performance.now();
    if (early > 0) {
      padWaits = window.setTimeout(sendPad, early);
      return;
    }
    if (!open) return;
    padAt = performance.now();
    const bytes = hand.out(padAt);
    new DataView(bytes.buffer).setUint32(2, ++number, true);
    invoke("visit_native_pad", { session, pad: Array.from(bytes) }).catch(() => {});
  }

  function send(text: string) {
    invoke("visit_native_say", { session, text }).catch(() => {});
  }

  function ping() {
    if (!open) return;
    const word: FromFriend = { t: "ping", n: ++pings, at: Math.round(performance.now() * 1000) };
    send(JSON.stringify(word));
  }

  function hear(text: string) {
    let word: FromHost;
    try {
      word = JSON.parse(text);
    } catch {
      return;
    }
    if (!word || typeof word.t !== "string") return;
    const now = performance.now();
    heardAt = now;
    if (word.t === "pong") delay.pong(word.at, word.host_at, now);
    else hears.word(word, text);
  }

  const toPage = new Channel<Native>();
  toPage.onmessage = (said) => {
    if (closed) return;
    if (said.t === "stranger") hears.stranger();
    else if (said.t === "word") hear(said.text);
    else {
      open = true;
      for (const text of waiting.splice(0)) send(text);
      ping();
    }
  };
  const fingerprint = invoke<{ session: number; fingerprint: string }>("visit_native_start", { toPage }).then((started) => {
    session = started.session;
    return started.fingerprint;
  });

  const later = (ms: number) => new Promise((go) => window.setTimeout(go, ms));

  /// The newest picture after number `after`, empty when none came.
  async function picture(after: number): Promise<ArrayBuffer> {
    try {
      return await invoke<ArrayBuffer>("visit_native_picture", { session, after });
    } catch {
      await later(AGAIN);
      return new ArrayBuffer(0);
    }
  }

  /// Asks for one picture after another, and paints the newest. The next is
  /// asked for before this one is painted, so that fetching and painting
  /// don't wait for each other. Never more than that one: what a slow PC
  /// can't paint is passed over, and nothing waits in line to fall behind.
  async function paint() {
    let shown = 0;
    let next = picture(shown);
    while (!closed) {
      const bytes = await next;
      if (closed) break;
      if (bytes.byteLength < HEADER) {
        // None came, or there is nothing to hand out yet.
        await later(5);
        if (closed) break;
        next = picture(shown);
        continue;
      }
      const head = new DataView(bytes, 0, HEADER);
      shown = head.getUint32(0, true);
      next = picture(shown);
      const width = head.getUint16(8, true);
      const height = head.getUint16(10, true);
      painter.paint(new Uint8Array(bytes, HEADER), width, height);
      const now = performance.now();
      heardAt = now;
      delay.picture(head.getUint32(4, true), now);
      hears.picture(height);
    }
  }
  fingerprint.then(paint).catch(() => {});

  const padTimer = window.setInterval(() => {
    if (!closed && performance.now() - padAt > PAD_EVERY - TIMER_EARLY) sendPad();
  }, PAD_EVERY);
  const pingTimer = window.setInterval(() => {
    if (!closed) ping();
  }, PING_EVERY);

  /// Closes the connection. Omoio keeps the session and its port, so the next
  /// `open` comes from the same place (receiver_linux.rs).
  function drop() {
    const closing = ++connection;
    open = false;
    fingerprint.then(() => invoke("visit_native_close", { session, attempt: closing })).catch(() => {});
  }

  return {
    fingerprint,

    async open({ port, ufrag, pass, fingerprint: theirs }) {
      if (closed) return null;
      const mine = ++connection;
      open = false;
      waiting = [];
      delay.clear();
      await fingerprint;
      if (closed || mine !== connection) return null;
      try {
        const own = await invoke<{ ufrag: string; pass: string }>("visit_native_open", {
          session,
          port,
          ufrag,
          pass,
          fingerprint: theirs,
          attempt: mine,
        });
        return !closed && mine === connection ? own : null;
      } catch (error) {
        if (closed || mine !== connection) return null;
        throw error;
      }
    },

    say(text) {
      if (closed) return;
      if (open) send(text);
      else if (waiting.length < WAITING) waiting.push(text);
    },

    pad: sendPad,
    silence: (now) => (heardAt === null ? null : now - heardAt),
    delay: () => delay.now(),
    sound: async () => (await invoke<number>("visit_native_sound", { session })) > 0,

    close() {
      closed = true;
      window.clearInterval(padTimer);
      window.clearInterval(pingTimer);
      window.clearTimeout(padWaits);
      drop();
    },

    rest() {
      drop();
      waiting = [];
      heardAt = null;
      delay.clear();
    },
  };
}
