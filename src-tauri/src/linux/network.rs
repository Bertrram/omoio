//! The way out to the network (coop/path.rs).

use super::{Net, Wire};
use std::io::ErrorKind::{ConnectionRefused, TimedOut, WouldBlock};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::time::Duration;

pub struct Outside {
    socket: UdpSocket,
    six: bool,
    port: u16,
}

impl Outside {
    pub fn open() -> Result<Outside, String> {
        let failed = |_| "Linux couldn't open a connection to the network.".to_string();
        // A socket for IPv6 takes IPv4 as well, unless the system is set not
        // to (ipv6(7), IPV6_V6ONLY).
        let (socket, six) = match UdpSocket::bind((Ipv6Addr::UNSPECIFIED, 0)).ok().filter(takes_both) {
            Some(socket) => (socket, true),
            None => (UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(failed)?, false),
        };
        socket.set_read_timeout(Some(Duration::from_millis(250))).map_err(failed)?;
        let port = socket.local_addr().map_err(failed)?.port();
        Ok(Outside { socket, six, port })
    }
}

fn takes_both(socket: &UdpSocket) -> bool {
    let port = socket.local_addr().map_or(0, |at| at.port());
    let itself = SocketAddr::new(Ipv4Addr::LOCALHOST.to_ipv6_mapped().into(), port);
    // Nothing is sent: only an address of a kind the socket doesn't take is refused.
    socket.send_to(&[], itself).is_ok() && {
        let _ = socket.set_read_timeout(Some(Duration::from_millis(250)));
        let _ = socket.recv_from(&mut [0]);
        true
    }
}

impl Wire for Outside {
    fn send(&self, packet: &[u8], to: SocketAddr) {
        let to = match to {
            SocketAddr::V4(at) if self.six => SocketAddr::new(at.ip().to_ipv6_mapped().into(), at.port()),
            _ => to,
        };
        let _ = self.socket.send_to(packet, to);
    }

    fn receive(&self, into: &mut [u8]) -> Option<(usize, SocketAddr)> {
        match self.socket.recv_from(into) {
            Ok(came) => Some(came),
            Err(why) => {
                // Anything else would come back at once, again and again.
                if !matches!(why.kind(), ConnectionRefused | TimedOut | WouldBlock) {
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

pub fn networks() -> Vec<Net> {
    let read = |file: &str| std::fs::read_to_string(file).unwrap_or_default();
    let mut gateways = gateways_4(&read("/proc/net/route"));
    gateways.extend(gateways_6(&read("/proc/net/ipv6_route")));
    let mut nets = Vec::new();
    for (name, network) in &sysinfo::Networks::new_with_refreshed_list() {
        for own in network.ip_networks() {
            let mut out = gateways.iter().filter(|(on, gateway)| on == name && gateway.is_ipv4() == own.addr.is_ipv4()).peekable();
            if out.peek().is_none() {
                nets.push(Net::of(own.addr, own.prefix, None));
            }
            nets.extend(out.map(|(_, gateway)| Net::of(own.addr, own.prefix, Some(*gateway))));
        }
    }
    nets
}

/// The network and the router of each way out to everywhere. Numbers are
/// written as the processor keeps them, so the first part comes last
/// (`fib_route_seq_show`, net/ipv4/fib_trie.c in Linux).
fn gateways_4(routes: &str) -> Vec<(String, IpAddr)> {
    let gateway = |line: &str| {
        let parts: Vec<&str> = line.split_whitespace().collect();
        let [name, "00000000", gateway, ..] = parts[..] else { return None };
        let gateway = Ipv4Addr::from(u32::from_str_radix(gateway, 16).ok()?.to_ne_bytes());
        (!gateway.is_unspecified()).then(|| (name.to_string(), gateway.into()))
    };
    routes.lines().skip(1).filter_map(gateway).collect()
}

/// The same for IPv6, written as it is read: where to, how much of that
/// counts, where from and how much, the router, and the name at the end
/// (`rt6_info_route`, net/ipv6/route.c in Linux).
fn gateways_6(routes: &str) -> Vec<(String, IpAddr)> {
    let gateway = |line: &str| {
        let parts: Vec<&str> = line.split_whitespace().collect();
        let [_, "00", _, _, gateway, .., name] = parts[..] else { return None };
        let gateway = Ipv6Addr::from(u128::from_str_radix(gateway, 16).ok()?);
        (!gateway.is_unspecified()).then(|| (name.to_string(), gateway.into()))
    };
    routes.lines().filter_map(gateway).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_routers() {
        let four = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
                    wlan0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0\n\
                    wlan0\t0001A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0\n\
                    tun0\t00000000\t00000000\t0001\t0\t0\t50\t00000000\t0\t0\t0\n";
        assert_eq!(gateways_4(four), [("wlan0".to_string(), "192.168.1.1".parse().unwrap())]);
        let six = "00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000001 00000258 00000001 00000000 00000003    wlan0\n\
                   fe800000000000000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000400 00000001 00000000 00000001    wlan0\n\
                   00000000000000000000000000000000 00 00000000000000000000000000000000 00 00000000000000000000000000000000 ffffffff 00000001 00000000 00200200       lo\n";
        assert_eq!(gateways_6(six), [("wlan0".to_string(), "fe80::1".parse().unwrap())]);
        assert!(gateways_4("").is_empty() && gateways_6("nonsense").is_empty());
    }

    #[test]
    fn hears_from_both_kinds_of_address() {
        let out = Outside::open().unwrap();
        let mut heard = [0; 8];
        for from in ["127.0.0.1:0", "[::1]:0"] {
            let (Ok(from), true) = (UdpSocket::bind(from), out.six || from.starts_with('1')) else { continue };
            let to = SocketAddr::new(from.local_addr().unwrap().ip(), out.port);
            from.send_to(b"hello", to).unwrap();
            assert_eq!(out.receive(&mut heard).map(|(length, _)| length), Some(5));
        }
    }
}
