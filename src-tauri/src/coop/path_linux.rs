//! The socket and the networks on Linux.

use super::{Net, Wire};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::time::Duration;

pub struct Outside {
    socket: UdpSocket,
    /// Takes IPv6 as well, and wants IPv4 addresses written as IPv6 ones.
    six: bool,
    port: u16,
}

impl Outside {
    /// One socket for both kinds of address, or for IPv4 alone where Linux has
    /// IPv6 switched off.
    pub fn open() -> Result<Outside, String> {
        let failed = |_| "Couldn't open a connection to the network.".to_string();
        let (socket, six) = match both_kinds() {
            Some(socket) => (socket, true),
            None => (UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(failed)?, false),
        };
        socket.set_read_timeout(Some(Duration::from_millis(250))).map_err(failed)?;
        let port = socket.local_addr().map_err(failed)?.port();
        Ok(Outside { socket, six, port })
    }
}

impl Wire for Outside {
    fn send(&self, packet: &[u8], to: SocketAddr) {
        let to = match to {
            SocketAddr::V4(at) if self.six => SocketAddr::new(at.ip().to_ipv6_mapped().into(), at.port()),
            _ => to,
        };
        // Without a network it fails, and the path sees that nothing comes
        // back.
        let _ = self.socket.send_to(packet, to);
    }

    fn receive(&self, into: &mut [u8]) -> Option<(usize, SocketAddr)> {
        match self.socket.recv_from(into) {
            Ok(came) => Some(came),
            Err(why) => {
                use std::io::ErrorKind::{Interrupted, TimedOut, WouldBlock};
                // Anything else might come back at once, again and again.
                if !matches!(why.kind(), Interrupted | TimedOut | WouldBlock) {
                    std::thread::sleep(Duration::from_millis(1));
                }
                None
            }
        }
    }

    fn wake(&self) {
        if let Ok(own) = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)) {
            let _ = own.send_to(&[0], (Ipv4Addr::LOCALHOST, self.port));
        }
    }

    fn port(&self) -> u16 {
        self.port
    }

    fn networks(&self) -> Vec<Net> {
        networks()
    }
}

/// Made by hand, since Rust's own is bound before it can be told to take IPv4
/// too, and Linux doesn't allow that after.
fn both_kinds() -> Option<UdpSocket> {
    // SAFETY: every pointer is to a value on this stack that outlives the
    // call, with its own size beside it. The socket is owned from the start.
    unsafe {
        let socket = libc::socket(libc::AF_INET6, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, libc::IPPROTO_UDP);
        if socket < 0 {
            return None;
        }
        let socket = OwnedFd::from_raw_fd(socket);
        let set = |level: i32, what: i32, value: i32| {
            let size = size_of::<i32>() as libc::socklen_t;
            libc::setsockopt(socket.as_raw_fd(), level, what, std::ptr::from_ref(&value).cast(), size) == 0
        };
        // A whole picture can be 200 kB. Linux gives as much of this as it
        // lets a program have.
        set(libc::SOL_SOCKET, libc::SO_RCVBUF, 2 << 20);
        set(libc::SOL_SOCKET, libc::SO_SNDBUF, 1 << 20);
        let mut any: libc::sockaddr_in6 = std::mem::zeroed();
        any.sin6_family = libc::AF_INET6 as libc::sa_family_t;
        let size = size_of::<libc::sockaddr_in6>() as libc::socklen_t;
        if !set(libc::IPPROTO_IPV6, libc::IPV6_V6ONLY, 0)
            || libc::bind(socket.as_raw_fd(), std::ptr::from_ref(&any).cast(), size) != 0
        {
            return None;
        }
        Some(UdpSocket::from(socket))
    }
}

/// The routers in `/proc/net/route`, by adapter.
fn gateways_four(table: &str) -> Vec<(String, IpAddr)> {
    const GATEWAY: u32 = 2;
    table
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let (name, to, via, flags) = (fields.next()?, fields.next()?, fields.next()?, fields.next()?);
            let through = u32::from_str_radix(flags, 16).ok()? & GATEWAY != 0;
            // The kernel writes the address as this PC keeps a number.
            let via = u32::from_str_radix(via, 16).ok()?.to_ne_bytes();
            (through && to == "00000000").then(|| (name.to_string(), IpAddr::from(via)))
        })
        .collect()
}

/// The routers in `/proc/net/ipv6_route`, by adapter.
fn gateways_six(table: &str) -> Vec<(String, IpAddr)> {
    table
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let &[to, length, _, _, via, _, _, _, _, name] = fields.as_slice() else { return None };
            let via = u128::from_str_radix(via, 16).ok()?;
            let all = length == "00" && u128::from_str_radix(to, 16).ok()? == 0;
            (all && via != 0).then(|| (name.to_string(), IpAddr::from(Ipv6Addr::from(via))))
        })
        .collect()
}

/// The IPv6 addresses in `/proc/net/if_inet6` that aren't to be used: still
/// being checked, on their way out or another's already.
fn unsettled(table: &str) -> Vec<IpAddr> {
    const TENTATIVE: u32 = 0x40;
    const DEPRECATED: u32 = 0x20;
    const TAKEN: u32 = 0x08;
    table
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let &[address, _, _, _, flags, _] = fields.as_slice() else { return None };
            let flags = u32::from_str_radix(flags, 16).ok()?;
            let address = Ipv6Addr::from(u128::from_str_radix(address, 16).ok()?);
            (flags & (TENTATIVE | DEPRECATED | TAKEN) != 0).then_some(IpAddr::from(address))
        })
        .collect()
}

/// The address at `at`, if it is one of the internet's kinds.
///
/// SAFETY: `at` is null or points to an address the kernel filled in.
unsafe fn ip(at: *const libc::sockaddr) -> Option<IpAddr> {
    // SAFETY: the family says which of the two structs is there.
    unsafe {
        match i32::from(at.as_ref()?.sa_family) {
            libc::AF_INET => {
                let own = at.cast::<libc::sockaddr_in>().read_unaligned();
                Some(own.sin_addr.s_addr.to_ne_bytes().into())
            }
            libc::AF_INET6 => Some(at.cast::<libc::sockaddr_in6>().read_unaligned().sin6_addr.s6_addr.into()),
            _ => None,
        }
    }
}

/// Every address of this PC's adapters that are on, with its network.
pub fn networks() -> Vec<Net> {
    let read = |file| std::fs::read_to_string(file).unwrap_or_default();
    let mut gateways = gateways_four(&read("/proc/net/route"));
    gateways.extend(gateways_six(&read("/proc/net/ipv6_route")));
    let unsettled = unsettled(&read("/proc/net/if_inet6"));

    let mut nets = Vec::new();
    let mut first = std::ptr::null_mut();
    // SAFETY: on success `first` is a list that holds until it is freed, and
    // each of its parts ends it with a null pointer.
    unsafe {
        if libc::getifaddrs(&mut first) != 0 {
            return nets;
        }
        let mut next = first.cast_const();
        while let Some(one) = next.as_ref() {
            next = one.ifa_next.cast_const();
            // Up, and with a cable or a network at the other end.
            let on = (libc::IFF_UP | libc::IFF_RUNNING) as u32;
            if one.ifa_flags & on != on {
                continue;
            }
            let Some(address) = ip(one.ifa_addr).filter(|address| !unsettled.contains(address)) else { continue };
            let prefix = match ip(one.ifa_netmask) {
                Some(IpAddr::V4(mask)) => u32::from(mask).count_ones() as u8,
                Some(IpAddr::V6(mask)) => u128::from(mask).count_ones() as u8,
                None => continue,
            };
            let name = std::ffi::CStr::from_ptr(one.ifa_name).to_string_lossy();
            let mut own = gateways
                .iter()
                .filter(|(of, gateway)| *of == name && gateway.is_ipv4() == address.is_ipv4())
                .peekable();
            if own.peek().is_none() {
                nets.push(Net::of(address, prefix, None));
            }
            nets.extend(own.map(|(_, gateway)| Net::of(address, prefix, Some(*gateway))));
        }
        libc::freeifaddrs(first);
    }
    nets
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn the_routers_are_read_out_of_the_kernels_tables() {
        let four = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
                    eth0\t00000000\t0101A8C0\t0003\t0\t0\t0\t00000000\t0\t0\t0\n\
                    eth0\t0001A8C0\t00000000\t0001\t0\t0\t0\t00FFFFFF\t0\t0\t0\n";
        assert_eq!(gateways_four(four), [("eth0".to_string(), "192.168.1.1".parse().unwrap())]);
        let zero = "0".repeat(32);
        let six = format!(
            "{zero} 00 {zero} 00 fe800000000000000000000000000001 00000400 00000001 00000000 00000003 wlan0\n\
             {zero} 00 {zero} 00 {zero} ffffffff 00000001 00000000 00200200 lo\n"
        );
        assert_eq!(gateways_six(&six), [("wlan0".to_string(), "fe80::1".parse().unwrap())]);
        let addresses = "20010db8000000000000000000000001 02 40 00 40 eth0\n\
                         20010db8000000000000000000000002 02 40 00 80 eth0\n";
        assert_eq!(unsettled(addresses), ["2001:db8::1".parse::<IpAddr>().unwrap()]);
    }

    #[test]
    fn one_socket_hears_both_kinds_of_address() {
        let outside = Outside::open().unwrap();
        let mut heard = [0; 16];
        let mut ends: Vec<(&str, &str)> = vec![("127.0.0.1:0", "127.0.0.1")];
        if outside.six {
            ends.push(("[::1]:0", "::1"));
        }
        for (bind, to) in ends {
            let other = UdpSocket::bind(bind).unwrap();
            other.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            outside.send(b"hello", other.local_addr().unwrap());
            let (length, from) = other.recv_from(&mut heard).unwrap();
            assert_eq!((&heard[..length], from.port()), (b"hello".as_slice(), outside.port()));
            other.send_to(b"back", (to, outside.port())).unwrap();
            let (length, _) = outside.receive(&mut heard).unwrap();
            assert_eq!(&heard[..length], b"back");
        }
        let began = std::time::Instant::now();
        std::thread::scope(|scope| {
            scope.spawn(|| outside.wake());
            assert!(outside.receive(&mut heard).is_some());
        });
        assert!(began.elapsed() < Duration::from_millis(200), "woken at once");
    }
}
