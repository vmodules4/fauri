//! Discovery: UDP broadcast announcements of hosted games on the local network.

use std::{
    io,
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Instant,
};

use socket2::{Domain, Protocol, Socket, Type};

use crate::{BEACON_INTERVAL, Discovery, HOST_TIMEOUT};

/// Periodically announces a hosted game on the LAN until dropped.
pub struct Beacon {
    stop: Arc<AtomicBool>,
}

impl Beacon {
    /// Announces `name` hosting on `game_port` to scanners of the same `discovery`.
    pub fn start(discovery: Discovery, name: &str, game_port: u16) -> io::Result<Self> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        socket.set_broadcast(true)?;
        let mut packet = Vec::with_capacity(8 + name.len());
        packet.extend_from_slice(&discovery.magic);
        packet.extend_from_slice(&discovery.protocol.to_le_bytes());
        packet.extend_from_slice(&game_port.to_le_bytes());
        packet.extend_from_slice(&name.as_bytes()[..name.len().min(48)]);

        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = stop.clone();
        thread::Builder::new().name("lan-beacon".into()).spawn(move || {
            let targets = [
                SocketAddr::from((Ipv4Addr::BROADCAST, discovery.port)),
                // Lets two instances on the same machine find each other even with no network.
                SocketAddr::from((Ipv4Addr::LOCALHOST, discovery.port)),
            ];
            while !stop_flag.load(Ordering::Relaxed) {
                for target in targets {
                    let _ = socket.send_to(&packet, target);
                }
                thread::sleep(BEACON_INTERVAL);
            }
        })?;
        Ok(Self { stop })
    }
}

impl Drop for Beacon {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundHost {
    pub name: String,
    pub addr: SocketAddr,
}

/// Listens for [`Beacon`]s. Call [`Scanner::hosts`] every so often for the live host list.
pub struct Scanner {
    discovery: Discovery,
    socket: UdpSocket,
    seen: Vec<(FoundHost, Instant)>,
}

impl Scanner {
    /// Listens on `discovery.port` for beacons with the same magic and protocol.
    pub fn start(discovery: Discovery) -> io::Result<Self> {
        let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
        // Several game instances on one machine may scan at the same time.
        socket.set_reuse_address(true)?;
        socket.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, discovery.port)).into())?;
        socket.set_nonblocking(true)?;
        Ok(Self {
            discovery,
            socket: socket.into(),
            seen: Vec::new(),
        })
    }

    /// Hosts heard from recently, in a stable order (sorted by address).
    pub fn hosts(&mut self) -> Vec<FoundHost> {
        let mut buffer = [0u8; 128];
        while let Ok((len, from)) = self.socket.recv_from(&mut buffer) {
            let packet = &buffer[..len];
            if len < 8 || packet[..4] != self.discovery.magic {
                continue;
            }
            if u16::from_le_bytes([packet[4], packet[5]]) != self.discovery.protocol {
                continue;
            }
            let port = u16::from_le_bytes([packet[6], packet[7]]);
            let host = FoundHost {
                name: String::from_utf8_lossy(&packet[8..]).into_owned(),
                addr: SocketAddr::new(from.ip(), port),
            };
            match self.seen.iter_mut().find(|(known, _)| known.addr == host.addr) {
                Some(entry) => *entry = (host, Instant::now()),
                None => self.seen.push((host, Instant::now())),
            }
        }
        self.seen.retain(|(_, at)| at.elapsed() < HOST_TIMEOUT);
        // The same host is heard on both its LAN address and (locally) on loopback.
        let has_lan_twin = |host: &FoundHost, all: &[(FoundHost, Instant)]| {
            host.addr.ip().is_loopback()
                && all.iter().any(|(other, _)| {
                    !other.addr.ip().is_loopback()
                        && other.addr.port() == host.addr.port()
                        && other.name == host.name
                })
        };
        let mut hosts: Vec<FoundHost> = self
            .seen
            .iter()
            .filter(|(host, _)| !has_lan_twin(host, &self.seen))
            .map(|(host, _)| host.clone())
            .collect();
        hosts.sort_by_key(|host| host.addr);
        hosts
    }
}
