# The server behind short codes

When you play with a friend, Omoio can show a short code such as `KHQ-4MP-2X1`
instead of a long one. This is the small server the two PCs find each other
through. It is not online yet.

It gives the host a room number, which is the first three characters of the
code. It lets one friend into that room and passes five messages between them.
Then the two PCs connect straight to each other and the server is out of it. The
game, the picture and the sound never come through here. Long codes don't use it.

It is one Cloudflare Worker with one Durable Object. Nothing is installed with
it, and what runs is the three files in `src`.

| File | Holds |
|---|---|
| `src/index.js` | What a request must look like, and the object |
| `src/rooms.js` | Every rule about codes, times and limits |
| `src/wire.js` | The bytes of each message |
| `vectors.json` | Examples the server and Omoio are both tested against |

## What it sees

- The internet address of both players, that they used the same room, and when.
- Five messages it can't read. The names, the game and the addresses the players
  send each other are locked with a key only the two PCs have, made with the
  part of the code that never comes here.

It keeps this in memory only. A code is deleted when it is used or ended, after
8 minutes if nobody joined, and after 10 minutes in any case. That can take 5
seconds more when no request comes in. When time ran out, the random number each
PC drew for that code stays 30 seconds, so that it can be told why. To limit misuse it counts tries from each
address for 10 minutes. The address is scrambled first, with a key the server
makes when it starts and never gives out.

It writes no logs, and Cloudflare's logs for it are switched off in
`wrangler.jsonc`. What Cloudflare keeps for itself isn't ours to say. Whoever
runs the Cloudflare account can always switch on live logs, which show
addresses, so don't run `wrangler tail` on it.

## Limits

| | |
|---|---|
| A code | One friend, 8 minutes to join, 10 minutes in all |
| One address in 10 minutes | 20 new codes and 20 tries to join |
| One address at once | 5 codes |
| Everyone at once | 1,000 codes, 20,000 counted addresses |
| A request | 468 bytes, 10 seconds to send it |

The free plan takes 100,000 requests a day, and a refused one counts too. One
person with one PC can use them up in about a minute, and the limits above don't
stop that. Short codes then stop until midnight UTC, and long codes go on
working. It costs no money and shows nobody's data.

## Run it on this PC

You need [Node.js](https://nodejs.org) 22.19 or newer.

```
npm ci
npm test
npm run local
```

`npm test` takes about a minute and a half. `npm run local` starts the server on
127.0.0.1 with HTTPS and prints where it is, and the file with the certificate a
client has to trust. It stops when its input closes, or with Ctrl+C.

Use that and not `wrangler dev`, which asks Cloudflare where your PC is.

After a change to `test/vectors.mjs`, run `npm run vectors`.

Omoio's side is tested against this server too. In `src-tauri`, this plays both
players through every way a meeting can go, in about two minutes:

```
cargo test --lib real:: -- --ignored --nocapture --test-threads=5
```

## Put it online

1. Turn on two-step sign-in for the Cloudflare account.
2. Set `WRANGLER_SEND_METRICS` and `WRANGLER_SEND_ERROR_REPORTS` to `false`.
3. Run `npm ci`, `npm test`, `npx wrangler login` and `npx wrangler deploy`.
4. In the dashboard, check under the Worker's settings that logs and traces are
   off and that `workers.dev` is its only address.
5. Check by hand that a request of 469 bytes and one over `http:` are both
   refused. This has only been tried on a PC, not at Cloudflare.
6. Put the address in Omoio. Until then Omoio offers long codes only.

Every deploy ends the codes in use at that moment. A host who is showing one gets
a new one without doing anything. Games already running don't notice.

## Switch it off

- **For now:** in the dashboard, set the variable `SHORT_CODES` to `off`.
  Anything but `on` counts as off. Omoio says short codes are switched off and
  offers a long code. The next deploy sets it back to what `wrangler.jsonc` says.
- **For good:** in the dashboard, open the Worker's Settings, then Domains &
  Routes, and disable `workers.dev`. Set `workers_dev` to `false` in
  `wrangler.jsonc` too, or the next deploy turns it on again.
