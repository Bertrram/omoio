/// How long it takes from a press on this PC until the picture shows it: the
/// press's way to the host, and the age of the pictures when they are shown.
/// How long the game itself takes to answer isn't in it.

/// A picture carries the time it was captured, by the host's clock, as a
/// count of 1/90,000 seconds that starts over at 2^32 (`Task::Video` in
/// src-tauri/src/coop/peer.rs). In microseconds:
const TICK = 100 / 9;
const ROUND = 2 ** 32 * TICK;

const PINGS = 10;
const PICTURES = 60;

export class Delay {
  /// The last pings: how long the trip there and back took, and the host's
  /// clock less this one's by it. In milliseconds.
  private pings: { trip: number; ahead: number }[] = [];
  private ages: number[] = [];

  /// The answer to a ping sent at `sent`, both microseconds, heard at `now`.
  pong(sent: number, hostAt: number, now: number) {
    const trip = now - sent / 1000;
    if (!(trip >= 0) || !Number.isFinite(hostAt)) return;
    this.pings.push({ trip, ahead: hostAt / 1000 - (now - trip / 2) });
    if (this.pings.length > PINGS) this.pings.shift();
  }

  /// A picture captured at `captured` on the host's count, shown at `now`.
  picture(captured: number, now: number) {
    const quickest = this.quickest();
    if (!quickest) return;
    const age = (now + quickest.ahead) * 1000 - captured * TICK;
    // Near nothing, the two clocks' error can take it below.
    const past = (((age + ROUND / 2) % ROUND) + ROUND) % ROUND - ROUND / 2;
    this.ages.push(Math.max(0, past / 1000));
    if (this.ages.length > PICTURES) this.ages.shift();
  }

  /// In milliseconds, or null before it is known.
  now(): number | null {
    if (!this.pings.length || !this.ages.length) return null;
    const ages = [...this.ages].sort((one, other) => one - other);
    const trips = this.pings.map((ping) => ping.trip).sort((one, other) => one - other);
    return Math.round(trips[trips.length >> 1] / 2 + ages[ages.length >> 1]);
  }

  /// Forgets what was measured, when the line it was measured on is gone.
  clear() {
    this.pings = [];
    this.ages = [];
  }

  private quickest() {
    return this.pings.reduce<{ trip: number; ahead: number } | null>((best, one) => (best && best.trip <= one.trip ? best : one), null);
  }
}
