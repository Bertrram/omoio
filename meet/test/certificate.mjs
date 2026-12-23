// A certificate for 127.0.0.1 and localhost, and the authority that signed
// it, made new for each run and good for a day. For local tests only.
import { generateKeyPairSync, randomBytes, sign } from "node:crypto";

const tlv = (tag, ...parts) => {
  const body = Buffer.concat(parts);
  if (body.length < 128) return Buffer.concat([Buffer.from([tag, body.length]), body]);
  const length = Buffer.from(body.length.toString(16).padStart(4, "0"), "hex");
  return Buffer.concat([Buffer.from([tag, 0x82]), length, body]);
};
const sequence = (...parts) => tlv(0x30, ...parts);
const oid = (hex) => tlv(0x06, Buffer.from(hex, "hex"));
const COMMON_NAME = oid("550403");
const ECDSA_SHA256 = sequence(oid("2a8648ce3d040302"));
const YES = tlv(0x01, Buffer.from([0xff]));

const named = (name) => sequence(tlv(0x31, sequence(COMMON_NAME, tlv(0x0c, Buffer.from(name)))));
const time = (at) => tlv(0x18, Buffer.from(new Date(at).toISOString().replace(/[-:T]|\.\d+/g, "")));
const extension = (id, critical, value) => sequence(oid(id), ...(critical ? [YES] : []), tlv(0x04, value));
const pem = (kind, der) =>
  `-----BEGIN ${kind}-----\n${der.toString("base64").match(/.{1,64}/g).join("\n")}\n-----END ${kind}-----\n`;

function certificate({ name, issuer, publicKey, signedWith, extensions }) {
  const serial = randomBytes(16);
  serial[0] = (serial[0] & 0x7f) | 1;
  const HOUR = 3_600_000;
  const body = sequence(
    tlv(0xa0, tlv(0x02, Buffer.from([2]))),
    tlv(0x02, serial),
    ECDSA_SHA256,
    named(issuer),
    sequence(time(Date.now() - HOUR), time(Date.now() + 24 * HOUR)),
    named(name),
    publicKey.export({ type: "spki", format: "der" }),
    tlv(0xa3, sequence(...extensions)),
  );
  const signature = tlv(0x03, Buffer.from([0]), sign("sha256", body, signedWith));
  return pem("CERTIFICATE", sequence(body, ECDSA_SHA256, signature));
}

/** `authority` is what a client has to trust. The rest is the server's. */
export function makeCertificate() {
  const authority = generateKeyPairSync("ec", { namedCurve: "P-256" });
  const server = generateKeyPairSync("ec", { namedCurve: "P-256" });
  const issuer = "Omoio local test";
  return {
    authority: certificate({
      name: issuer,
      issuer,
      publicKey: authority.publicKey,
      signedWith: authority.privateKey,
      extensions: [
        extension("551d13", true, sequence(YES)),
        extension("551d0f", true, tlv(0x03, Buffer.from([1, 0x06]))),
      ],
    }),
    certificate: certificate({
      name: "localhost",
      issuer,
      publicKey: server.publicKey,
      signedWith: authority.privateKey,
      extensions: [
        extension("551d0f", true, tlv(0x03, Buffer.from([7, 0x80]))),
        extension("551d25", false, sequence(oid("2b06010505070301"))),
        extension(
          "551d11",
          false,
          sequence(tlv(0x87, Buffer.from([127, 0, 0, 1])), tlv(0x82, Buffer.from("localhost"))),
        ),
      ],
    }),
    key: server.privateKey.export({ type: "pkcs8", format: "pem" }),
  };
}
