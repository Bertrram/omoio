/// Watches from the friend's side whether the host's picture stands still, by
/// what WebRTC has counted. Counted and not seen, since a window that is
/// covered may be shown no picture at all.

/// What has come of the picture on this connection so far. The same as in
/// src-tauri/src/core/coop/state.rs.
export interface Pictures {
  packets: number;
  /// Pictures that are there whole, and those that were decoded.
  received: number;
  decoded: number;
  /// Of those decoded, the ones that need no other, and how often this side
  /// has asked for one.
  whole: number;
  asked: number;
}

/// `none`: no picture comes, which only the host's side can mend.
/// `undecoded`: they come and this PC decodes none. `back`: they are shown
/// again after either.
export interface Stands {
  how: "none" | "undecoded" | "back";
  seconds: number;
  pictures: Pictures;
}

/// How long it goes on before it counts. A lost picture is made good well
/// within it. Also the least time between two times that none is said to come,
/// and between two that a new connection is for.
const LONG = 4_000;
const SAID_AGAIN = 30_000;
const ANEW = 60_000;

export class Still {
  private last: Pictures | null = null;
  /// Since when no picture has come, and since when those that come aren't
  /// decoded.
  private none: number | null = null;
  private undecoded: number | null = null;
  private said: number | null = null;
  private saidNone = -Infinity;
  private saidUndecoded = -Infinity;

  /// Looks once a second. `pictures` is null while none is meant to come, or
  /// there is no connection. A connection counts from nothing again.
  look(pictures: Pictures | null, now: number): Stands | null {
    const last = this.last;
    this.last = pictures;
    if (!pictures || !last || pictures.received < last.received || pictures.packets < last.packets) {
      this.none = this.undecoded = this.said = null;
      return null;
    }
    const comes = pictures.received > last.received;
    const shows = pictures.decoded > last.decoded;
    if (shows) {
      const since = this.said;
      this.none = this.undecoded = this.said = null;
      return since === null ? null : { how: "back", seconds: seconds(now - since), pictures };
    }
    // The host sends ten a second even of a game that stands still, so one
    // look without any ends it.
    this.none = comes ? null : (this.none ?? now);
    this.undecoded = comes ? (this.undecoded ?? now) : null;
    if (this.undecoded !== null && now - this.undecoded >= LONG && now - this.saidUndecoded >= ANEW) {
      this.saidUndecoded = now;
      this.said ??= this.undecoded;
      return { how: "undecoded", seconds: seconds(now - this.undecoded), pictures };
    }
    if (this.none !== null && this.said === null && now - this.none >= LONG && now - this.saidNone >= SAID_AGAIN) {
      this.saidNone = now;
      this.said = this.none;
      return { how: "none", seconds: seconds(now - this.none), pictures };
    }
    return null;
  }
}

const seconds = (ms: number) => Math.round(ms / 1000);
