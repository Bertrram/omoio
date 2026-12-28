// Every rule about codes: who may say what and when, how long a code lives,
// and how often one address may try. The clock and the random numbers are
// handed in, so all of it can be tested without waiting.
//
// Everything is in memory and is gone when it is over. Nothing here is
// written down, and no message is looked into.

import * as wire from "./wire.js";

const SECOND = 1000;
const MINUTE = 60 * SECOND;

export const HELD = 25 * SECOND;
export const TIDIED = 5 * SECOND;
export const SILENT = 30 * SECOND;
export const TO_JOIN = 8 * MINUTE;
export const LIFETIME = 10 * MINUTE;
export const COUNTED = 10 * MINUTE;

export const TRIES = 20;
export const CODES_EACH = 5;
export const CODES = 1000;
export const ADDRESSES = 20000;

const OPENED = 0;
const JOINED = 1;
const LAST = 5;

// How many messages a side may say it has when it waits, for each step.
const MAY_WAIT = {
  host: [[0], [0], [1], [1, 2], [2], [2]],
  friend: [[], [0], [0], [1], [1], []],
};

// The messages after Join: who sends each and at which step, what the other
// side gets and as which number, and what the sender then waits for.
const MESSAGES = {
  [wire.ANSWER]: { from: "host", to: "friend", at: 1, gives: wire.ANSWERED, number: 1, has: 1 },
  [wire.PROVE]: { from: "friend", to: "host", at: 2, gives: wire.PROVED, number: 2, has: 1 },
  [wire.INVITE]: { from: "host", to: "friend", at: 3, gives: wire.INVITED, number: 2, has: 2 },
  [wire.REPLY]: { from: "friend", to: "host", at: 4, gives: wire.REPLIED, number: 3 },
};

const FINISHED = 0;
const WHYS = [FINISHED, wire.WRONG_CODE, wire.NOT_LET_IN, wire.OTHER_LEFT];

export class Rooms {
  rooms = new Map();
  seats = new Map();
  expired = new Map();
  counts = new Map();
  tidying = false;

  /**
   * `clock` has now(), after(ms, run) and stop(what after gave back). `draw`
   * gives a random room number.
   */
  constructor(clock, draw) {
    this.clock = clock;
    this.draw = draw;
  }

  /**
   * The answer to one request, or a promise of it when it has to wait. `from`
   * is the caller's scrambled address, needed for Open and Join only.
   *
   * There is no await in here, so two friends can't both get in.
   */
  ask(request, from) {
    this.tidy();
    // The timer may have ended the meeting between this player's requests.
    if (this.expired.has(request.ticket))
      return request.kind === wire.END ? wire.taken() : wire.ended(wire.TIME_RAN_OUT);
    const seat = this.seats.get(request.ticket);
    const answer = seat ? this.fromPlayer(seat, request) : this.fromStranger(request, from);
    this.tidyLater();
    return answer;
  }

  fromStranger(request, from) {
    switch (request.kind) {
      case wire.OPEN:
        return this.open(request.ticket, from);
      case wire.JOIN:
        return this.join(request, from);
      case wire.END:
        return wire.taken();
      default:
        return wire.ended(wire.NO_SUCH_CODE);
    }
  }

  open(ticket, from) {
    const refused = this.countTry(from, "opens");
    if (refused) return wire.ended(refused);
    let own = 0;
    for (const room of this.rooms.values()) if (room.from === from) own++;
    if (own >= CODES_EACH) return wire.ended(wire.TOO_MANY_TRIES);
    if (this.rooms.size >= CODES) return wire.ended(wire.FULL);

    let number;
    do number = this.draw();
    while (this.rooms.has(number));
    const room = { number, from, made: this.clock.now(), step: OPENED };
    this.rooms.set(number, room);
    this.sit(room, "host", ticket);
    return wire.room(number);
  }

  join({ ticket, room: number, body }, from) {
    const refused = this.countTry(from, "joins");
    if (refused) return wire.ended(refused);
    const room = this.rooms.get(number);
    // The same answer for a code that never was, is in use, or is over.
    if (room?.step !== OPENED) return wire.ended(wire.NO_SUCH_CODE);
    this.sit(room, "friend", ticket);
    room.step = JOINED;
    this.give(room.host, 1, wire.answer(wire.ASKED, body));
    return wire.nothingYet();
  }

  sit(room, side, ticket) {
    room[side] = { ticket, heard: this.clock.now(), given: 0 };
    this.seats.set(ticket, { room, side });
  }

  fromPlayer({ room, side }, request) {
    const player = room[side];
    const { kind } = request;
    const message = MESSAGES[kind];
    // The first of a kind counts. Another is a request sent again because its
    // answer was lost, and is answered as the wait it turned into.
    const again =
      kind === (side === "host" ? wire.OPEN : wire.JOIN) || (message?.from === side && room.step > message.at);
    const fits =
      again ||
      (kind === wire.WAIT && MAY_WAIT[side][room.step].includes(request.has)) ||
      (kind === wire.END && WHYS.includes(request.why)) ||
      (message?.from === side && room.step === message.at);
    if (!fits) return wire.ended(wire.NOT_UNDERSTOOD);

    this.release(player, wire.nothingYet());
    player.heard = this.clock.now();

    switch (kind) {
      case wire.OPEN:
        return wire.room(room.number);
      case wire.JOIN:
        return wire.nothingYet();
      case wire.WAIT:
        return this.wait(player, request.has);
      case wire.END:
        // "Finished" is no reason the other side knows, and means as much.
        this.end(room, request.why === FINISHED ? wire.OTHER_LEFT : request.why);
        return wire.taken();
    }
    if (!again) {
      player.message = undefined;
      room.step++;
      this.give(room[message.to], message.number, wire.answer(message.gives, request.body));
    }
    return kind === wire.REPLY ? wire.taken() : this.wait(player, message.has);
  }

  give(player, number, bytes) {
    player.given = number;
    player.message = bytes;
    this.release(player, bytes);
  }

  wait(player, has) {
    if (player.given > has) {
      // A message this player has already answered is no longer kept.
      return player.given === has + 1 && player.message ? player.message : wire.nothingYet();
    }
    return new Promise((answer) => {
      const timer = this.clock.after(HELD, () => this.release(player, wire.nothingYet()));
      player.held = { answer, timer };
    });
  }

  release(player, bytes) {
    if (!player.held) return;
    const { answer, timer } = player.held;
    this.clock.stop(timer);
    player.held = undefined;
    player.heard = this.clock.now();
    answer(bytes);
  }

  end(room, why) {
    this.rooms.delete(room.number);
    for (const player of [room.host, room.friend]) {
      if (!player) continue;
      this.seats.delete(player.ticket);
      if (why === wire.TIME_RAN_OUT) {
        this.expired.set(player.ticket, this.clock.now() + SILENT);
        if (this.expired.size > 2 * CODES) this.expired.delete(this.expired.keys().next().value);
      }
      this.release(player, wire.ended(why));
    }
  }

  /** Counts one more try, or gives the reason there can't be one. */
  countTry(from, what) {
    let count = this.counts.get(from);
    if (!count) {
      if (this.counts.size >= ADDRESSES) return wire.FULL;
      count = { since: this.clock.now(), opens: 0, joins: 0 };
      this.counts.set(from, count);
    }
    if (count[what] >= TRIES) return wire.TOO_MANY_TRIES;
    count[what]++;
    return undefined;
  }

  tidy() {
    const now = this.clock.now();
    const silent = (player) => !player.held && now - player.heard >= SILENT;
    for (const room of this.rooms.values()) {
      const age = now - room.made;
      if (age >= LIFETIME || (room.step === OPENED && age >= TO_JOIN)) this.end(room, wire.TIME_RAN_OUT);
      // Once she has replied, the friend has nothing more to ask.
      else if (silent(room.host) || (room.friend && room.step < LAST && silent(room.friend)))
        this.end(room, wire.OTHER_LEFT);
    }
    // Keep only the ticket long enough for the next poll or a retry.
    for (const [ticket, until] of this.expired) {
      if (now < until) break;
      this.expired.delete(ticket);
    }
    // The oldest are first.
    for (const [from, count] of this.counts) {
      if (now - count.since < COUNTED) break;
      this.counts.delete(from);
    }
  }

  tidyLater() {
    if (this.tidying || (this.rooms.size === 0 && this.counts.size === 0 && this.expired.size === 0)) return;
    this.tidying = true;
    this.clock.after(TIDIED, () => {
      this.tidying = false;
      this.tidy();
      this.tidyLater();
    });
  }
}
