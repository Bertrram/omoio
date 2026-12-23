// Writes vectors.json, which the server and Omoio are both tested against.
// It imports nothing from src/, so a mistake there can't repeat itself here.
import { createCipheriv, createHash, hkdfSync } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

const FILE = new URL("../vectors.json", import.meta.url);
const ALPHABET = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const filler = (name, length) => createHash("shake256", { outputLength: length }).update(name).digest();
const u16 = (n) => Buffer.from([n & 255, n >> 8]);
const hex = (bytes) => bytes.toString("hex");

const ticket = filler("ticket", 16);
const room = 20023;

// The wire

const request = (kind, ...rest) => Buffer.concat([Buffer.from([0x4f, 0x4d, 1, kind]), ticket, ...rest]);
const answer = (kind, ...rest) => Buffer.concat([Buffer.from([0x4f, 0x4d, 1, kind]), ...rest]);
const ke1 = filler("KE1", 96);
const ke2 = filler("KE2", 320);
const proved = Buffer.concat([filler("KE3", 64), filler("hello", 80)]);
const invite = filler("invite", 448);
const reply = filler("reply", 448);

const requests = [
  ["Open", 20, request(1)],
  ["Wait, has none", 21, request(2, Buffer.from([0]))],
  ["Wait, has one", 21, request(2, Buffer.from([1]))],
  ["Wait, has two", 21, request(2, Buffer.from([2]))],
  ["Join", 118, request(3, u16(room), ke1)],
  ["Answer", 340, request(4, ke2)],
  ["Prove", 164, request(5, proved)],
  ["Invite", 468, request(6, invite)],
  ["Reply", 468, request(7, reply)],
  ["End, finished", 21, request(8, Buffer.from([0]))],
  ["End, wrong code", 21, request(8, Buffer.from([2]))],
  ["End, not let in", 21, request(8, Buffer.from([3]))],
  ["End, left", 21, request(8, Buffer.from([4]))],
];

const ENDED = {
  1: "no such code",
  2: "wrong code",
  3: "not let in",
  4: "the other left",
  5: "time ran out",
  6: "too many tries",
  7: "full",
  8: "switched off",
  9: "this Omoio is too old",
  10: "different versions",
  11: "not understood",
};
const answers = [
  ["Room", 6, answer(0x81, u16(room))],
  ["Nothing yet", 4, answer(0x82)],
  ["Asked", 100, answer(0x83, ke1)],
  ["Answered", 324, answer(0x84, ke2)],
  ["Proved", 148, answer(0x85, proved)],
  ["Invited", 452, answer(0x86, invite)],
  ["Replied", 452, answer(0x87, reply)],
  ["Taken", 4, answer(0x88)],
  ...Object.entries(ENDED).map(([why, words]) => [`Ended, ${words}`, 5, answer(0x89, Buffer.from([Number(why)]))]),
];

function listed([name, size, bytes]) {
  if (bytes.length !== size) throw new Error(`${name} is ${bytes.length} bytes, not ${size}`);
  return { name, size, hex: hex(bytes) };
}
const resized = ([name, , bytes]) => [
  { name: `${name}, one byte short`, bytes: bytes.subarray(0, -1) },
  { name: `${name}, one byte long`, bytes: Buffer.concat([bytes, Buffer.from([0])]) },
];
// Under 20 bytes or over 468 is an empty 404. Between them the server can
// tell it is one of ours, and says it didn't understand it.
const serverSays = (bytes) =>
  bytes.length < 20 || bytes.length > 468 ? "404" : hex(answer(0x89, Buffer.from([11])));
const refusedRequests = requests
  .flatMap(resized)
  .map(({ name, bytes }) => ({ name, hex: hex(bytes), refused: true, server_says: serverSays(bytes) }));
const refusedAnswers = answers.flatMap(resized).map(({ name, bytes }) => ({ name, hex: hex(bytes), refused: true }));

// Ended reads the same whatever the version byte says.
const endedInOtherVersions = [0, 2, 255].flatMap((version) =>
  [9, 10].map((why) => ({ version, why, hex: hex(Buffer.from([0x4f, 0x4d, version, 0x89, why])) })),
);

// The codes

const times2 = (v) => ((v << 1) & 32 ? (v << 1) ^ 41 : v << 1);
function checkOf(eight) {
  let sum = 0;
  [...eight].forEach((character, at) => {
    let value = ALPHABET.indexOf(character);
    for (let i = 0; i <= at; i++) value = times2(value);
    sum ^= value;
  });
  return ALPHABET[sum];
}
const shown = (nine) => `${nine.slice(0, 3)}-${nine.slice(3, 6)}-${nine.slice(6)}`;
function code(number, secret) {
  const eight = ALPHABET[number >> 10] + ALPHABET[(number >> 5) & 31] + ALPHABET[number & 31] + secret;
  return { room: number, secret, code: shown(eight + checkOf(eight)) };
}

const codes = [
  [20023, "4MP2X"],
  [0, "00000"],
  [1, "00001"],
  [9216, "ABCDE"],
  [32767, "ZZZZZ"],
].map(([number, secret]) => code(number, secret));
for (let i = 0; i < 20; i++) {
  const drawn = filler(`code ${i}`, 7);
  codes.push(code(drawn.readUInt16LE(0) & 32767, [...drawn.subarray(2)].map((b) => ALPHABET[b & 31]).join("")));
}

// Other ways to type a code that must all be read as the one beside it.
const typed = [
  ["KHQ4MP2X1", "KHQ-4MP-2X1"],
  ["khq-4mp-2x1", "KHQ-4MP-2X1"],
  ["  khq 4mp 2xi ", "KHQ-4MP-2X1"],
  ["K-H-Q-4-M-P-2-X-l", "KHQ-4MP-2X1"],
  ["ooo OOO ooo", "000-000-000"],
  ["OOI-OOO-OLJ", "001-000-01J"],
  // What comes along when it is copied out of a message.
  ["KHQ-4MP-2X1.", "KHQ-4MP-2X1"],
  ['"KHQ-4MP-2X1"', "KHQ-4MP-2X1"],
  ["`KHQ-4MP-2X1`", "KHQ-4MP-2X1"],
  ["**KHQ_4MP_2X1**", "KHQ-4MP-2X1"],
  ["\u200b\ufeff\u200eKHQ-4MP-2X1\u200b", "KHQ-4MP-2X1"],
  ["uuu-uuu-uu" + checkOf("VVVVVVVV").toLowerCase(), shown("VVVVVVVV" + checkOf("VVVVVVVV"))],
].map(([text, means]) => ({ typed: text, code: means }));

// Each has one thing wrong with it, so the reason can't be argued about.
const refusedCodes = [
  ["", "length"],
  ["- -", "length"],
  ["K", "length"],
  ["KHQ-4MP-2X", "length"],
  ["KHQ-4MP-2X11", "length"],
  ["KHQ-4MP-2X1-KHQ-4MP-2X1", "length"],
  ["KHQ-4MP-2X!", "length"],
  ["KHQ-4MP-2X.", "length"],
  ["KHQ-4_P-2X1", "length"],
  ["Code: KHQ-4MP-2X1", "length"],
  ["KHQ-4MP-2X\u00c5", "character"],
  ["KHQ-4MP-2X\uff11", "character"],
  ["\u041aHQ-4MP-2X1", "character"],
  ["KHQ-4MP-2X\u0000", "length"],
  ["KHQ-4MP-2X2", "check"],
  ["HKQ-4MP-2X1", "check"],
  ["KHQ-4PM-2X1", "check"],
  ["KHQ-4MP-X21", "check"],
  ["KHQ-4MP-21X", "check"],
  ["1HQ-4MP-2XK", "check"],
  ["000-000-001", "check"],
].map(([text, why]) => ({ typed: text, refused: true, why }));

// The locked messages

const session = Buffer.from(Array.from({ length: 64 }, (_, i) => i));
const ANCHORS = {
  hello: [5, 64, "634cf9b76a2823d0a468000b5d7b51424b9ad4bd78d5c149"],
  invite: [6, 432, "45f5d4111b0324afcdc321fb2d8cdcfce6643fccd44423b9"],
  reply: [7, 432, "7d459868845cb07230491043c284663f8ca2869521429b75"],
};
const locked = Object.entries(ANCHORS).map(([message, [kind, size, last24]]) => {
  const info = `omoio-meet-1 ${message}`;
  const key = Buffer.from(hkdfSync("sha512", session, Buffer.alloc(0), info, 32));
  const extra = Buffer.concat([Buffer.from([0x4f, 0x4d, 1, kind]), u16(room)]);
  const inside = Buffer.from(Array.from({ length: size }, (_, i) => i & 255));
  const cipher = createCipheriv("chacha20-poly1305", key, Buffer.alloc(12), { authTagLength: 16 });
  cipher.setAAD(extra, { plaintextLength: size });
  const all = Buffer.concat([cipher.update(inside), cipher.final(), cipher.getAuthTag()]);
  if (hex(all.subarray(-24)) !== last24) throw new Error(`${message} doesn't end as the specification says`);
  return { message, session: hex(session), room, info, key: hex(key), extra: hex(extra), inside: hex(inside), locked: hex(all) };
});

// The addresses, and the bytes one is counted by

const addresses = [
  ["203.0.113.7", "cb007107"],
  ["203.0.113.8", "cb007108"],
  ["0.0.0.1", "00000001"],
  ["::ffff:203.0.113.7", "cb007107"],
  ["::ffff:cb00:7107", "cb007107"],
  ["2001:db8:1:2:3:4:5:6", "20010db80001"],
  ["2001:0DB8:0001:ffff::", "20010db80001"],
  ["2001:db8:2::1", "20010db80002"],
  ["2001:db8::1", "20010db80000"],
  ["::1", "000000000000"],
].map(([address, counts_as]) => ({ address, counts_as }));
const refusedAddresses = [
  "",
  "203.0.113",
  "203.0.113.256",
  "203.0.113.07",
  "203.0.113.7, 198.51.100.1",
  "2001:db8::1::2",
  "2001:db8:1:2:3:4:5",
  "2001:db8:1:2:3:4:5:6:7",
  "2001:db8::12345",
  "::ffff:203.0.113.256",
  "fe80::1%eth0",
  "[2001:db8::1]",
  "example.com",
].map((address) => ({ address, refused: true }));

export const text =
  JSON.stringify(
    {
      about: "Made by test/vectors.mjs. Both the server and Omoio are tested against it. Bytes are in hexadecimal.",
      ticket: hex(ticket),
      room,
      requests: requests.map(listed),
      refused_requests: refusedRequests,
      answers: answers.map(listed),
      refused_answers: refusedAnswers,
      ended_in_other_versions: endedInOtherVersions,
      codes,
      typed,
      refused_codes: refusedCodes,
      locked,
      addresses,
      refused_addresses: refusedAddresses,
    },
    null,
    2,
  ) + "\n";

if (import.meta.url === pathToFileURL(process.argv[1]).href) writeFileSync(FILE, text);
export const onDisk = () => readFileSync(FILE, "utf8").replaceAll("\r\n", "\n");
