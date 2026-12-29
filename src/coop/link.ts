import { Delay } from "./delay";
import type { Hand } from "./hand";
import { hostSide, ownSide, type Open } from "./template";
import type { Pictures } from "./still";
import type { FromFriend, FromHost } from "./types";

/// The friend's end of the connection: the picture and sound come in, the pad
/// and the words go out. The host's end is src-tauri/src/coop/peer.rs, and
/// between the two is the way both PCs' Omoio keeps open.

/// How often the pad goes out while nothing on it changes, so a lost packet
/// is made good at once, and the least time between two when it does: the host
/// takes 250 a second. A timer comes up to 2 ms early at times, and one left
/// out for that is a pad 16 ms after the last.
const PAD_EVERY = 8;
const PADS_APART = 5;
const TIMER_EARLY = 2;
/// The page sends no pad while more than two wait. They pile up while the line
/// is gone, and the host would get every old press at once when it is back.
const PADS_WAITING = 32;
const PING_EVERY = 1000;
const EMPTY = 16;
/// The longest thing the host says (`FROM_HOST` in core/coop/words.rs), and
/// how many things of Omoio's wait for the channel to open.
const LONGEST = 16 * 1024;
const WAITING = 32;

export interface Hears {
  /// The host said something. A ping's answer stays in here.
  word(word: FromHost, text: string): void;
  /// The PC at the other end isn't the one the code is from.
  stranger(): void;
  /// A picture is shown, this many lines high.
  picture(height: number): void;
}

export interface Link {
  /// The fingerprint of this page's certificate, which goes in its code.
  fingerprint: Promise<string>;
  /// Makes the connection Omoio says the way is open for, in place of the one
  /// before. Resolves to this side's name and password, or to null when
  /// another took its place meanwhile.
  open(open: Open): Promise<{ ufrag: string; pass: string } | null>;
  /// Says something of Omoio's, once the channel is open.
  say(text: string): void;
  /// The pad changed, so it goes out now.
  pad(): void;
  /// For how long nothing has come from the host, or null before anything has.
  /// A host who turns this PC away has said nothing either.
  silence(now: number): number | null;
  delay(): number | null;
  /// Whether the host sends sound at all.
  sound(): Promise<boolean>;
  /// What has come of the picture on this connection, or null without one.
  pictures(): Promise<Pictures | null>;
  close(): void;
  /// Closes it, and knows nothing of the host again until one comes back.
  rest(): void;
}

export function link(video: HTMLVideoElement, last: HTMLCanvasElement, audio: HTMLAudioElement, hand: Hand, hears: Hears): Link {
  // One for as long as the window is open: a connection made anew is still
  // the one the codes are about.
  const certificate = RTCPeerConnection.generateCertificate({ name: "ECDSA", namedCurve: "P-256" } as EcKeyGenParams);
  const delay = new Delay();
  let connection: RTCPeerConnection | null = null;
  let pads: RTCDataChannel | null = null;
  let words: RTCDataChannel | null = null;
  let waiting: string[] = [];
  let heardAt: number | null = null;
  let ever = false;
  let number = 0;
  let padAt = -Infinity;
  let padWaits = 0;
  let pings = 0;

  function sendPad() {
    window.clearTimeout(padWaits);
    const early = padAt + PADS_APART - performance.now();
    if (early > 0) {
      padWaits = window.setTimeout(sendPad, early);
      return;
    }
    if (pads?.readyState !== "open" || pads.bufferedAmount > PADS_WAITING) return;
    padAt = performance.now();
    const bytes = hand.out(padAt);
    // Counts up across connections, since the host takes no older pad than
    // the last it had.
    new DataView(bytes.buffer).setUint32(2, ++number, true);
    pads.send(bytes as Uint8Array<ArrayBuffer>);
  }

  function ping() {
    if (words?.readyState !== "open") return;
    const word: FromFriend = { t: "ping", n: ++pings, at: Math.round(performance.now() * 1000) };
    words.send(JSON.stringify(word));
  }

  function hear(text: unknown) {
    if (typeof text !== "string" || text.length > LONGEST) return;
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

  function shown(_now: number, picture: VideoFrameCallbackMetadata) {
    video.requestVideoFrameCallback(shown);
    // Every connection starts with an empty one of 2 by 2, whether or not
    // the host ever sends any.
    if (picture.height < EMPTY) return;
    heardAt = performance.now();
    if (picture.rtpTimestamp !== undefined) delay.picture(picture.rtpTimestamp, picture.expectedDisplayTime);
    hears.picture(picture.height);
  }
  video.requestVideoFrameCallback(shown);

  /// Leaves the picture where it is while the next connection is made.
  function keepLast() {
    if (!video.videoWidth) return;
    last.width = video.videoWidth;
    last.height = video.videoHeight;
    last.getContext("2d")?.drawImage(video, 0, 0);
  }

  function close() {
    const old = connection;
    connection = pads = words = null;
    old?.close();
  }

  window.setInterval(() => {
    if (performance.now() - padAt > PAD_EVERY - TIMER_EARLY) sendPad();
  }, PAD_EVERY);
  window.setInterval(ping, PING_EVERY);

  return {
    fingerprint: certificate.then((made) => made.getFingerprints()[0].value ?? ""),

    async open(open) {
      const theirs = hostSide(open);
      keepLast();
      close();
      waiting = [];
      delay.clear();
      const certificates = [await certificate];
      close();
      const mine = new RTCPeerConnection({ bundlePolicy: "max-bundle", certificates });
      connection = mine;
      mine.onconnectionstatechange = () => {
        if (mine !== connection) return;
        if (mine.connectionState === "connected") {
          ever = true;
        } else if (mine.connectionState === "failed" && !ever && mine.sctp?.transport.state === "failed") hears.stranger();
      };
      mine.ontrack = ({ receiver, track }) => {
        receiver.jitterBufferTarget = 0;
        // Each in a stream of its own, or the page holds the picture back for
        // the sound.
        const player = track.kind === "video" ? video : audio;
        player.srcObject = new MediaStream([track]);
        player.play().catch(() => {});
      };
      pads = mine.createDataChannel("pad", { negotiated: true, id: 0, ordered: false, maxRetransmits: 0 });
      const channel = mine.createDataChannel("ctl", { negotiated: true, id: 1 });
      words = channel;
      channel.onopen = () => {
        if (channel !== words) return;
        for (const text of waiting.splice(0)) channel.send(text);
        ping();
      };
      channel.onmessage = ({ data }) => {
        if (channel === words) hear(data);
      };
      try {
        await mine.setRemoteDescription({ type: "offer", sdp: theirs });
        await mine.setLocalDescription();
      } catch (why) {
        if (mine === connection) throw why;
      }
      return mine === connection ? ownSide(mine.localDescription?.sdp ?? "") : null;
    },

    say(text) {
      if (words?.readyState === "open") words.send(text);
      else if (waiting.length < WAITING) waiting.push(text);
    },

    pad: sendPad,
    silence: (now) => (heardAt === null ? null : now - heardAt),
    delay: () => delay.now(),

    async sound() {
      const all = await connection?.getStats();
      let packets = 0;
      all?.forEach((one) => {
        if (one.type === "inbound-rtp" && one.kind === "audio") packets += one.packetsReceived ?? 0;
      });
      return packets > 0;
    },

    async pictures() {
      const asked = connection;
      const all = await asked?.getStats();
      let found: Pictures | null = null;
      all?.forEach((one) => {
        if (one.type !== "inbound-rtp" || one.kind !== "video") return;
        const { packetsReceived = 0, framesReceived = 0, framesDecoded = 0, keyFramesDecoded = 0, pliCount = 0 } = one;
        found = { packets: packetsReceived, received: framesReceived, decoded: framesDecoded, whole: keyFramesDecoded, asked: pliCount };
      });
      // Another took its place meanwhile, or none did.
      return asked === connection ? found : null;
    },

    close,

    rest() {
      close();
      waiting = [];
      heardAt = null;
      ever = false;
      delay.clear();
    },
  };
}
