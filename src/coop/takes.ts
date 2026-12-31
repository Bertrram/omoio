/// Sees from the friend's side whether this PC keeps up with the host's
/// pictures. One that shows them slower than they come is further behind for
/// each of them, so it asks for fewer, and later for all of them again.

import type { Pictures } from "./still";

export type Fps = 30 | 60;

/// Behind is a second in which fewer than this share of the pictures that came
/// were shown. A game that stands still, or one that gets 30 already, has too
/// few coming for it to be this PC that is slow.
const KEPT_UP = 0.9;
const MANY = 45;
/// So many running. A lost picture holds up those after it for a second or two.
const BEHIND = 3;
/// How long until all of them are asked for again: twice as long each time that
/// didn't go well, since a try has the picture lag for some seconds. One that
/// went well for as long as `GOOD` starts over.
const AGAIN = 30_000;
const AGAIN_AT_MOST = 480_000;
const GOOD = 120_000;
/// Two looks further apart than this are no second to count by.
const A_SECOND = 1_500;

export class Takes {
  private last: { pictures: Pictures; at: number } | null = null;
  private fps: Fps = 60;
  private since = 0;
  private behind = 0;
  private again = AGAIN / 2;

  /// Looks once a second, as `Still` does. Gives how many pictures a second to
  /// ask for when that is another number than before. The host begins each
  /// connection with 60, and so does this.
  look(pictures: Pictures | null, now: number): Fps | null {
    if (!pictures) return null;
    const last = this.last;
    this.last = { pictures, at: now };
    if (!last || pictures.received < last.pictures.received) {
      [this.fps, this.since, this.behind] = [60, now, 0];
      return null;
    }
    if (now - last.at > A_SECOND) {
      this.behind = 0;
      return null;
    }
    if (this.fps === 30) return now - this.since >= this.again ? this.ask(60, now) : null;
    const came = pictures.received - last.pictures.received;
    const slow = came >= MANY && pictures.decoded - last.pictures.decoded < came * KEPT_UP;
    this.behind = slow ? this.behind + 1 : 0;
    if (this.behind < BEHIND) return null;
    // `since` is when all of them began to come, which the first time is with
    // the connection.
    this.again = now - this.since >= GOOD ? AGAIN : Math.min(this.again * 2, AGAIN_AT_MOST);
    return this.ask(30, now);
  }

  private ask(fps: Fps, now: number): Fps {
    [this.fps, this.since, this.behind] = [fps, now, 0];
    return fps;
  }
}
