//! Which addresses Omoio may send to when a code names them, and what an
//! address server says this PC's own is.
//!
//! A code comes from someone else, so it must never turn Omoio on the router,
//! on a service of this PC, or on anything that isn't a friend's Omoio.

use super::code::{Place, Router};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

/// One network this PC is on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Net {
    pub ip: IpAddr,
    /// How many bits of `ip` are the network's.
    pub prefix: u8,
    pub gateway: Option<IpAddr>,
}

impl Net {
    /// The network an adapter with `ip` is on. Tailscale gives each PC an
    /// address with no network around it, so its whole range is meant: it
    /// is one of the ways round two routers that won't connect
    /// (tailscale.com/kb/1015/100.x-addresses and /1033, read 22 December
    /// 2026).
    pub fn of(ip: IpAddr, prefix: u8, gateway: Option<IpAddr>) -> Net {
        let whole = match ip {
            IpAddr::V4(v4) if prefix == 32 && shared(v4) => 10,
            IpAddr::V6(v6) if prefix == 128 && v6.octets().starts_with(&[0xfd, 0x7a, 0x11, 0x5c, 0xa1, 0xe0]) => 48,
            _ => prefix,
        };
        Net { ip, prefix: whole, gateway }
    }

    /// Whether `ip` is, or is likely to be, the router of this network. Windows
    /// names an IPv6 router by its link-local address alone. On the network
    /// itself it is as a rule the first address, and else one that ends as
    /// that link-local one does. The very first, all zeros, reaches whichever
    /// router there is (RFC 4291, section 2.6.1).
    fn router(&self, ip: IpAddr) -> bool {
        if self.gateway == Some(ip) {
            return true;
        }
        let IpAddr::V6(v6) = ip else { return false };
        let end = |ip: Ipv6Addr| ip.to_bits() as u64;
        self.has(ip) && self.ip != ip && (end(v6) <= 1 || matches!(self.gateway, Some(IpAddr::V6(gateway)) if end(gateway) == end(v6)))
    }

    fn has(&self, ip: IpAddr) -> bool {
        let (mine, theirs, bits) = match (self.ip, ip) {
            (IpAddr::V4(mine), IpAddr::V4(theirs)) => (u128::from(mine.to_bits()), u128::from(theirs.to_bits()), 32),
            (IpAddr::V6(mine), IpAddr::V6(theirs)) => (mine.to_bits(), theirs.to_bits(), 128),
            _ => return false,
        };
        let host = bits - u32::from(self.prefix).min(bits);
        if mine.checked_shr(host).unwrap_or(0) != theirs.checked_shr(host).unwrap_or(0) {
            return false;
        }
        // The first address of an IPv4 network is its name and the last one
        // reaches everything on it at once.
        let last = (1u128 << host.min(32)) - 1;
        bits != 32 || host < 2 || !matches!(theirs & last, 0) && theirs & last != last
    }
}

/// Whether Omoio may send to `at`. Never loopback, multicast, link-local or
/// a port under 1024. Elsewhere only a public address that is on none of the
/// networks in `mine`: with IPv6 the other devices of a home have public
/// addresses too, which its router keeps the internet away from. At home only
/// one on such a network, and never its router. This PC's own address is
/// allowed there, for two Omoios on one PC.
pub fn allowed(at: SocketAddr, place: Place, mine: &[Net]) -> bool {
    // An IPv4 address can be written as an IPv6 one, and is still what it is.
    let ip = at.ip().to_canonical();
    if at.port() < 1024 || ip.is_loopback() || ip.is_multicast() || ip.is_unspecified() || link_local(ip) {
        return false;
    }
    match place {
        Place::Elsewhere => public(ip) && !mine.iter().any(|net| net.has(ip)),
        Place::Home => mine.iter().any(|net| net.has(ip)) && !mine.iter().any(|net| net.router(ip)),
    }
}

fn link_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_unicast_link_local(),
    }
}

/// 100.64.0.0/10, which a provider shares among many homes (RFC 6598).
fn shared(ip: Ipv4Addr) -> bool {
    matches!(ip.octets(), [100, 64..=127, ..])
}

/// Whether `ip` belongs to one place on the whole internet, by IANA's two
/// special-purpose registries (RFC 6890, read 22 December 2026).
pub fn public(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => {
            let set_aside = matches!(ip.octets(),
                [0, ..] | [192, 0, 0, _] | [192, 88, 99, _] | [198, 18..=19, ..] | [240..=255, ..]);
            !(set_aside || shared(ip) || ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_multicast() || ip.is_documentation())
        }
        // Only 2000::/3 is given out. Within it, 2001::/23 is for protocols
        // such as Teredo, 2002::/16 holds an IPv4 address of anyone's
        // choosing, and two ranges are for examples.
        IpAddr::V6(ip) => match ip.segments() {
            [0x2001, 0..=0x1ff, ..] | [0x2001, 0xdb8, ..] | [0x2002, ..] | [0x3fff, 0..=0xfff, ..] => false,
            [first, ..] => (0x2000..=0x3fff).contains(&first),
        },
    }
}

/// The question an address server answers with the address it came from: a
/// STUN binding request with nothing in it (RFC 8489, section 5). `id` comes
/// from Windows' generator, so an answer to it can't be guessed.
pub fn question(id: &[u8; 12]) -> [u8; 20] {
    let mut packet = [0; 20];
    let written = [0, 1, 0, 0].into_iter().chain(COOKIE).chain(id.iter().copied());
    packet.iter_mut().zip(written).for_each(|(to, from)| *to = from);
    packet
}

const COOKIE: [u8; 4] = [0x21, 0x12, 0xA4, 0x42];
const XOR_MAPPED_ADDRESS: u16 = 0x0020;

/// The address in `packet`, when it is the answer to the question with `id`
/// (RFC 8489, sections 5 and 14.2).
pub fn answer(packet: &[u8], id: &[u8; 12]) -> Option<SocketAddr> {
    let (head, rest) = packet.split_first_chunk::<4>()?;
    let (cookie, rest) = rest.split_first_chunk::<4>()?;
    let (answered, mut rest) = rest.split_first_chunk::<12>()?;
    let [1, 1, length @ ..] = *head else { return None };
    if *cookie != COOKIE || answered != id || usize::from(u16::from_be_bytes(length)) != rest.len() {
        return None;
    }
    while let Some(([k0, k1, l0, l1], after)) = rest.split_first_chunk::<4>() {
        let length = usize::from(u16::from_be_bytes([*l0, *l1]));
        let (value, _) = after.split_at_checked(length)?;
        if u16::from_be_bytes([*k0, *k1]) == XOR_MAPPED_ADDRESS {
            return mapped(value, id);
        }
        rest = after.get(length.next_multiple_of(4)..)?;
    }
    None
}

fn mapped(value: &[u8], id: &[u8; 12]) -> Option<SocketAddr> {
    let ([_, family, p0, p1], ip) = value.split_first_chunk::<4>()?;
    let port = u16::from_be_bytes([*p0, *p1]) ^ 0x2112;
    let cookie = u32::from_be_bytes(COOKIE);
    let ip: IpAddr = match family {
        1 => Ipv4Addr::from(u32::from_be_bytes(ip.try_into().ok()?) ^ cookie).into(),
        2 => {
            let mut low = [0; 16];
            low.iter_mut().zip(COOKIE.iter().chain(id)).for_each(|(to, from)| *to = *from);
            Ipv6Addr::from(u128::from_be_bytes(ip.try_into().ok()?) ^ u128::from_be_bytes(low)).into()
        }
        _ => return None,
    };
    Some(SocketAddr::new(ip.to_canonical(), port))
}

/// How long the two PCs try to reach each other before the host reads that they
/// can't. The friend's side waits five seconds more, and both have to know
/// within 30. Over the internet a way that opens has done so within a second.
pub const GIVE_UP: std::time::Duration = std::time::Duration::from_secs(24);

/// How long they try when both have the same outside address, which only a
/// router that turns a packet round lets through. One that does has done so
/// within a second.
pub const GIVE_UP_AT_HOME: std::time::Duration = std::time::Duration::from_secs(8);

/// Whether one of `theirs` is an outside IPv4 address of `mine`: both are
/// behind the same router. Addresses in the home say nothing of that, since
/// every home uses the same ones.
pub fn same_outside(mine: &[SocketAddr], theirs: &[SocketAddr]) -> bool {
    let outside = |at: &SocketAddr| matches!(at.ip(), IpAddr::V4(ip) if !ip.is_private());
    mine.iter().any(|a| outside(a) && theirs.iter().any(|b| b.ip() == a.ip()))
}

/// Why the two PCs can't reach each other, as far as Omoio can tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoWay {
    BothChange,
    /// One does, and the other's router is strict, which no change of host
    /// gets round.
    OneChanges,
    NoServer,
    SameNetwork,
    Unknown,
}

impl NoWay {
    /// From this PC's addresses and router and the other's, which are in the
    /// codes.
    pub fn why(place: Place, mine: (Router, &[SocketAddr]), theirs: (Router, &[SocketAddr])) -> NoWay {
        if place == Place::Home {
            NoWay::Unknown
        } else if same_outside(mine.1, theirs.1) {
            NoWay::SameNetwork
        } else if mine.0 == Router::Changes && theirs.0 == Router::Changes {
            NoWay::BothChange
        } else if mine.0 == Router::Changes || theirs.0 == Router::Changes {
            NoWay::OneChanges
        } else if mine.0 == Router::Unknown {
            NoWay::NoServer
        } else {
            NoWay::Unknown
        }
    }

    /// What the host is told.
    pub fn words(self, friend: &str) -> String {
        match self {
            NoWay::BothChange => "Your two networks can't reach each other directly.".to_string(),
            NoWay::OneChanges => "Couldn't connect. One of your networks often blocks direct play. Try another network.".to_string(),
            NoWay::NoServer => "This network blocks direct play. Try another network.".to_string(),
            NoWay::SameNetwork => "You are on the same network. Choose Play over your own network.".to_string(),
            NoWay::Unknown => format!("Couldn't connect. Try with {friend} as the host."),
        }
    }

    /// The same for the one who joined, who can't change what the host chose.
    pub fn words_to_friend(self, host: &str) -> String {
        match self {
            NoWay::Unknown => format!("Couldn't connect. Try with {host} joining you instead."),
            NoWay::SameNetwork if cfg!(target_os = "linux") => {
                format!("You are on the same network. Ask {host} to choose Play over your own network, then type the new code.")
            }
            NoWay::SameNetwork => format!("You are on the same network. Ask {host} to choose Play over your own network."),
            why => why.words(host),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::super::Chance;
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn only_outside_addresses_say_two_are_behind_one_router() {
        let at = |list: &[&str]| list.iter().map(|at| at.parse().unwrap()).collect::<Vec<SocketAddr>>();
        let mine = at(&["81.10.20.30:5000", "192.168.1.20:6000"]);
        assert!(same_outside(&mine, &at(&["81.10.20.30:5001", "192.168.1.30:6001"])));
        // Every home has a 192.168.1.20.
        assert!(!same_outside(&mine, &at(&["90.40.50.60:5000", "192.168.1.20:6000"])));
    }

    fn home() -> Vec<Net> {
        vec![
            Net::of(ip("192.168.1.20"), 24, Some(ip("192.168.1.1"))),
            Net::of(ip("100.101.102.103"), 32, None),
            Net::of(ip("fd12:3456::20"), 64, Some(ip("fe80::1"))),
            Net::of(ip("fd7a:115c:a1e0::5"), 128, None),
            Net::of(ip("2606:4700:1:2::20"), 64, Some(ip("fe80::a2b:cff:fed0:1122"))),
        ]
    }

    #[test]
    fn only_a_friends_omoio_could_be_at_an_allowed_address() {
        let table = [
            // address, elsewhere, at home
            ("1.2.3.4:50000", true, false),
            ("1.2.3.4:1024", true, false),
            ("1.2.3.4:1023", false, false),
            ("1.2.3.4:0", false, false),
            ("192.168.1.30:50000", false, true),
            ("192.168.1.30:445", false, false),
            ("192.168.1.20:50000", false, true),
            ("192.168.1.1:50000", false, false),
            ("192.168.1.0:50000", false, false),
            ("192.168.1.255:50000", false, false),
            ("192.168.2.30:50000", false, false),
            ("10.0.0.5:50000", false, false),
            ("172.16.0.5:50000", false, false),
            ("100.64.0.9:50000", false, true),
            ("100.128.0.9:50000", true, false),
            ("127.0.0.1:26762", false, false),
            ("127.9.9.9:50000", false, false),
            ("0.0.0.0:50000", false, false),
            ("0.1.2.3:50000", false, false),
            ("169.254.1.1:50000", false, false),
            ("224.0.0.251:5353", false, false),
            ("239.255.255.250:1900", false, false),
            ("255.255.255.255:50000", false, false),
            ("240.0.0.1:50000", false, false),
            ("198.18.0.1:50000", false, false),
            ("192.0.0.1:50000", false, false),
            ("203.0.113.7:50000", false, false),
            ("[2606:4700:1:2::30]:50000", false, true),
            ("[2606:4700:1:2::20]:50000", false, true),
            ("[2606:4700:1:2::1]:50000", false, false),
            ("[2606:4700:1:2::]:50000", false, false),
            ("[2606:4700:1:2:a2b:cff:fed0:1122]:50000", false, false),
            ("[2606:4700:1:3:a2b:cff:fed0:1122]:50000", true, false),
            ("[2606:4700:1:3::30]:50000", true, false),
            ("[fd12:3456::30]:50000", false, true),
            ("[fd12:3456::1]:50000", false, false),
            ("[fd12:3457::30]:50000", false, false),
            ("[fd7a:115c:a1e0:1::9]:50000", false, true),
            ("[::1]:50000", false, false),
            ("[::]:50000", false, false),
            ("[fe80::1]:50000", false, false),
            ("[ff02::1]:50000", false, false),
            ("[2001:db8::1]:50000", false, false),
            ("[2001:0:1::1]:50000", false, false),
            ("[2002:7f00:1::1]:50000", false, false),
            ("[64:ff9b::7f00:1]:50000", false, false),
            ("[::ffff:127.0.0.1]:50000", false, false),
            ("[::ffff:192.168.1.1]:50000", false, false),
            ("[::ffff:192.168.1.30]:50000", false, true),
            ("[::ffff:1.2.3.4]:50000", true, false),
            ("[::7f00:1]:50000", false, false),
        ];
        for (at, elsewhere, near) in table {
            let parsed = at.parse().unwrap();
            assert_eq!(allowed(parsed, Place::Elsewhere, &home()), elsewhere, "{at} elsewhere");
            assert_eq!(allowed(parsed, Place::Home, &home()), near, "{at} at home");
        }
        assert!(!allowed("192.168.1.30:50000".parse().unwrap(), Place::Home, &[]), "on no network");
    }

    #[test]
    fn a_network_of_every_size_is_measured() {
        for prefix in 0..=255 {
            for other in ["0.0.0.0", "255.255.255.255", "10.0.0.1", "::1", "ffff::"] {
                let _ = Net { ip: ip("10.0.0.2"), prefix, gateway: None }.has(ip(other));
                let _ = Net { ip: ip("fd00::2"), prefix, gateway: None }.has(ip(other));
            }
        }
    }

    /// The two answers in RFC 5769, sections 2.2 and 2.3, with the attributes
    /// after the address left as they are.
    #[test]
    fn an_answer_is_read_as_the_standard_writes_it() {
        let id = [0xb7, 0xe7, 0xa7, 0x01, 0xbc, 0x34, 0xd6, 0x86, 0xfa, 0x87, 0xdf, 0xae];
        let bytes = |hex: &str| -> Vec<u8> {
            let hex: String = hex.split_whitespace().collect();
            (0..hex.len()).step_by(2).map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap()).collect()
        };
        let four = bytes("0101003c 2112a442 b7e7a701 bc34d686 fa87dfae 8022000b 74657374 20766563 746f7220 00200008 0001a147 e112a643
            00080014 2b91f599 fd9e90c3 8c7489f9 2af9ba53 f06be7d7 80280004 c07d4c96");
        let six = bytes("01010048 2112a442 b7e7a701 bc34d686 fa87dfae 8022000b 74657374 20766563 746f7220 00200014 0002a147 0113a9fa
            a5d3f179 bc25f4b5 bed2b9d9 00080014 a382954e 4be67bf1 1784c97c 8292c275 bfe3ed41 80280004 c8fb0b4c");
        assert_eq!(answer(&four, &id), Some("192.0.2.1:32853".parse().unwrap()));
        assert_eq!(answer(&six, &id), Some("[2001:db8:1234:5678:11:2233:4455:6677]:32853".parse().unwrap()));
        assert_eq!(answer(&four, &[0; 12]), None, "an answer to another question");
        assert_eq!(answer(&question(&id), &id), None, "a question");
        for length in 0..four.len() {
            assert_eq!(answer(&four[..length], &id), None, "cut to {length}");
        }
    }

    #[test]
    fn no_answer_however_made_stops_the_reader() {
        let mut random = Chance(5);
        let id = [6; 12];
        for _ in 0..300_000 {
            let mut packet = question(&id).to_vec();
            packet[0] = 1;
            packet.extend((0..random.next() % 40).map(|_| (random.next() % 40) as u8));
            let length = (packet.len() - 20) as u16;
            packet[2..4].copy_from_slice(&length.to_be_bytes());
            let _ = answer(&packet, &id);
        }
    }

    #[test]
    fn what_cant_connect_is_told_in_the_right_words() {
        let (here, there) = (["1.2.3.4:50000".parse().unwrap()], ["5.6.7.8:50000".parse().unwrap()]);
        let why = |place, mine, theirs, at: &[SocketAddr]| NoWay::why(place, (mine, &here), (theirs, at));
        assert_eq!(why(Place::Elsewhere, Router::Changes, Router::Changes, &there), NoWay::BothChange);
        assert_eq!(why(Place::Elsewhere, Router::Changes, Router::Keeps, &there), NoWay::OneChanges);
        assert_eq!(why(Place::Elsewhere, Router::Keeps, Router::Changes, &there), NoWay::OneChanges);
        assert_eq!(why(Place::Elsewhere, Router::Keeps, Router::Keeps, &there), NoWay::Unknown);
        assert_eq!(why(Place::Elsewhere, Router::Unknown, Router::Keeps, &there), NoWay::NoServer);
        assert_eq!(why(Place::Elsewhere, Router::Changes, Router::Changes, &here), NoWay::SameNetwork);
        assert_eq!(why(Place::Home, Router::Unknown, Router::Unknown, &here), NoWay::Unknown);
        assert_eq!(NoWay::Unknown.words("Mia"), "Couldn't connect. Try with Mia as the host.");
    }
}
