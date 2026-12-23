import type { ToPage } from "./types";

/// The two descriptions WebRTC sets a connection up by. None passes between
/// the PCs: the host's is always the same but for what `open` brings, so it is
/// written here, and only the page's own name and password go back.

export type Open = Extract<ToPage, { t: "open" }>;

/// The host's side, as the table in src-tauri/src/coop/peer.rs has it.
/// Changing one means changing the other. Throws when `open` holds anything
/// that could write lines of its own into it, since most of it came from the
/// host's PC.
export function hostSide({ port, ufrag, pass, fingerprint }: Open): string {
  const plain = /^[A-Za-z0-9+/]+$/;
  const print = /^[0-9A-F]{2}(:[0-9A-F]{2}){31}$/i;
  if (!Number.isInteger(port) || !plain.test(ufrag) || !plain.test(pass) || !print.test(fingerprint)) {
    throw new Error("not a connection");
  }
  const each = (mid: string) => [
    "c=IN IP4 0.0.0.0",
    `a=mid:${mid}`,
    `a=ice-ufrag:${ufrag}`,
    `a=ice-pwd:${pass}`,
    `a=fingerprint:sha-256 ${fingerprint}`,
    "a=setup:actpass",
  ];
  const media = (mid: string) => [
    ...each(mid),
    "a=rtcp-mux",
    "a=sendonly",
    "a=extmap:2 http://www.webrtc.org/experiments/rtp-hdrext/abs-send-time",
    "a=extmap:3 http://www.ietf.org/id/draft-holmer-rmcat-transport-wide-cc-extensions-01",
    "a=extmap:4 urn:ietf:params:rtp-hdrext:sdes:mid",
    `a=msid:${mid} ${mid}`,
  ];
  return [
    "v=0",
    "o=- 1 1 IN IP4 0.0.0.0",
    "s=-",
    "t=0 0",
    "a=group:BUNDLE v a d",
    "m=video 9 UDP/TLS/RTP/SAVPF 114 115",
    ...media("v"),
    "a=extmap:6 http://www.webrtc.org/experiments/rtp-hdrext/playout-delay",
    "a=rtcp-rsize",
    "a=rtcp-xr:rcvr-rtt=all",
    "a=rtpmap:114 H264/90000",
    "a=fmtp:114 level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=4d0020",
    "a=rtcp-fb:114 nack",
    "a=rtcp-fb:114 nack pli",
    "a=rtpmap:115 rtx/90000",
    "a=fmtp:115 apt=114",
    "a=ssrc-group:FID 1001 1002",
    "a=ssrc:1001 cname:o",
    "a=ssrc:1002 cname:o",
    `a=candidate:1 1 udp 2130706431 127.0.0.1 ${port} typ host`,
    "m=audio 9 UDP/TLS/RTP/SAVPF 111",
    ...media("a"),
    "a=rtpmap:111 opus/48000/2",
    "a=fmtp:111 minptime=10;useinbandfec=1;stereo=1",
    "a=ssrc:1003 cname:o",
    "m=application 9 UDP/DTLS/SCTP webrtc-datachannel",
    ...each("d"),
    "a=sctp-port:5000",
    "a=max-message-size:16384",
    "",
  ].join("\r\n");
}

/// The page's own name and password, out of what the browser wrote for it.
export function ownSide(sdp: string): { ufrag: string; pass: string } {
  const of = (name: string) => new RegExp(`^a=${name}:(\\S+)`, "m").exec(sdp)?.[1] ?? "";
  return { ufrag: of("ice-ufrag"), pass: of("ice-pwd") };
}
