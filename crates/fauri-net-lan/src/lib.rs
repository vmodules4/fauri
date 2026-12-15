//! LAN transport for peer-to-peer play.
//!
//! Peers exchange opaque byte frames; the application defines their meaning (for a
//! deterministic lockstep game: only the inputs). This crate provides:
//!
//! * [`Beacon`] / [`Scanner`] - UDP broadcast discovery of hosts on the local network, keyed by
//!   a [`Discovery`] value: the application's magic bytes, discovery port and protocol version.
//! * [`Listener`] / [`Link`]  - a reliable, ordered, framed TCP channel between two peers.
//!
//! Everything is non-blocking from the caller's point of view (`poll()`-style), with small
//! background threads doing the socket work, so it can be driven from a game loop on any
//! platform. [`Link`] implements `fauri_net_link::Link`, so a game holding a `BoxLink` plays the
//! same over this LAN transport or any other (EOS P2P, ...).

mod discovery;
mod link;

use std::{
    net::{IpAddr, Ipv4Addr, UdpSocket},
    time::Duration,
};

pub use discovery::{Beacon, FoundHost, Scanner};
pub use link::{Link, LinkEvent, Listener};

/// Who may see whom on the LAN. A beacon packet is `magic`, then `protocol` (u16 LE), then the
/// host's game port (u16 LE), then up to 48 bytes of its name. Scanners only list beacons with
/// the same magic and protocol, so applications (and incompatible builds of one application:
/// bump `protocol` when the wire format or the rules change) are invisible to each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Discovery {
    /// Identifies the application in every beacon packet.
    pub magic: [u8; 4],
    /// UDP port beacons are sent to and scanners listen on.
    pub port: u16,
    /// Version of the application's protocol; peers with another one are not listed.
    pub protocol: u16,
}

const MAX_FRAME: usize = 64 * 1024;
const BEACON_INTERVAL: Duration = Duration::from_millis(500);
const HOST_TIMEOUT: Duration = Duration::from_millis(2500);

/// Best-effort LAN address of this machine, for showing "hosting on 192.168.x.y".
pub fn local_ip() -> Option<IpAddr> {
    // No packet is sent: connecting a UDP socket just selects the outgoing interface.
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    socket.local_addr().ok().map(|addr| addr.ip())
}

#[cfg(test)]
mod tests;
