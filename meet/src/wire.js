// The bytes that go over the wire, both ways. Numbers are little-endian.
//
// A request is "OM", the version, its kind, a ticket of 16 random bytes, and
// what belongs to that kind. An answer is "OM", the version, its kind, and
// the same.

export const VERSION = 1;
export const SHORTEST = 20;
export const LONGEST = 468;

export const OPEN = 1;
export const WAIT = 2;
export const JOIN = 3;
export const ANSWER = 4;
export const PROVE = 5;
export const INVITE = 6;
export const REPLY = 7;
export const END = 8;

const SIZES = {
  [OPEN]: 20,
  [WAIT]: 21,
  [JOIN]: 118,
  [ANSWER]: 340,
  [PROVE]: 164,
  [INVITE]: 468,
  [REPLY]: 468,
  [END]: 21,
};

export const ASKED = 0x83;
export const ANSWERED = 0x84;
export const PROVED = 0x85;
export const INVITED = 0x86;
export const REPLIED = 0x87;

export const NO_SUCH_CODE = 1;
export const WRONG_CODE = 2;
export const NOT_LET_IN = 3;
export const OTHER_LEFT = 4;
export const TIME_RAN_OUT = 5;
export const TOO_MANY_TRIES = 6;
export const FULL = 7;
export const SWITCHED_OFF = 8;
export const TOO_OLD = 9;
export const OTHER_VERSION = 10;
export const NOT_UNDERSTOOD = 11;

export function answer(kind, body = []) {
  return new Uint8Array([0x4f, 0x4d, VERSION, kind, ...body]);
}
export const room = (number) => answer(0x81, [number & 255, number >> 8]);
export const nothingYet = () => answer(0x82);
export const taken = () => answer(0x88);
export const ended = (why) => answer(0x89, [why]);

export const isOurs = (bytes) => bytes.length >= SHORTEST && bytes[0] === 0x4f && bytes[1] === 0x4d;
export const versionOf = (bytes) => bytes[2];

/** What a request says, or undefined when its kind and size don't belong together. */
export function read(bytes) {
  const kind = bytes[3];
  if (!Object.hasOwn(SIZES, kind) || SIZES[kind] !== bytes.length) return undefined;
  const ticket = hex(bytes.subarray(4, 20));
  const rest = bytes.slice(20);
  switch (kind) {
    case OPEN:
      return { kind, ticket };
    case WAIT:
      return { kind, ticket, has: rest[0] };
    case END:
      return { kind, ticket, why: rest[0] };
    case JOIN:
      return { kind, ticket, room: rest[0] | (rest[1] << 8), body: rest.slice(2) };
    default:
      return { kind, ticket, body: rest };
  }
}

export function hex(bytes) {
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

/**
 * The bytes an address is counted by, or undefined when it isn't one: all four
 * of an IPv4, and the first six of an IPv6, since one home can have any
 * address below those.
 */
export function countedAs(address) {
  const four = ipv4(address);
  if (four) return new Uint8Array(four);
  const words = ipv6(address);
  if (!words) return undefined;
  const mapped = words.slice(0, 5).every((word) => word === 0) && words[5] === 0xffff;
  const counted = mapped ? words.slice(6) : words.slice(0, 3);
  return new Uint8Array(counted.flatMap((word) => [word >> 8, word & 255]));
}

function ipv4(text) {
  const parts = text.split(".");
  if (parts.length !== 4 || !parts.every((part) => /^(0|[1-9]\d{0,2})$/.test(part))) return undefined;
  const bytes = parts.map(Number);
  return bytes.every((byte) => byte < 256) ? bytes : undefined;
}

function ipv6(text) {
  const halves = text.split("::");
  if (halves.length > 2) return undefined;
  const [front, back] = halves.map(ipv6Words);
  if (!front) return undefined;
  if (halves.length === 1) return front.length === 8 ? front : undefined;
  if (!back || front.length + back.length > 7) return undefined;
  return [...front, ...Array(8 - front.length - back.length).fill(0), ...back];
}

function ipv6Words(text) {
  if (text === "") return [];
  const words = [];
  const parts = text.split(":");
  for (const [at, part] of parts.entries()) {
    const four = at === parts.length - 1 ? ipv4(part) : undefined;
    if (four) words.push((four[0] << 8) | four[1], (four[2] << 8) | four[3]);
    else if (/^[0-9a-f]{1,4}$/i.test(part)) words.push(parseInt(part, 16));
    else return undefined;
  }
  return words;
}
