//! A room of N players over [`fauri_net_link::Link`]s.
//!
//! The room is a star: the [`Host`] is slot 0 and holds a link to every guest; a [`Guest`]
//! holds one link, to the host. The host application hands the host any `BoxLink`s it accepts
//! (LAN `fauri_net_lan::Listener`, a relay, an in-memory queue); each says hello with the game's
//! [`Protocol`] tag and version and gets a slot, or is refused with a [`Refusal`].
//!
//! Messages are opaque bytes: the game encodes them, the room only adds one kind byte and its
//! own control frames (hello, welcome, refused, joined, left). Guests send to the host only;
//! the host sends to one slot, to all, or to all but one (to relay what a guest said). The host
//! talks to itself through the same calls - its messages to slot 0 come back from its own
//! `poll` - so game code reads the same on the host and on a guest ([`Room`]).
//!
//! Non-blocking, poll-style, no Bevy: drive it from the game loop.

#![forbid(unsafe_code)]

mod guest;
mod host;
mod wire;

pub use guest::Guest;
pub use host::Host;

/// A player's place in the room. The host is [`HOST`]; guests get 1, 2, ... (the lowest free
/// one), up to the room's size.
pub type Slot = u8;

/// The host's slot.
pub const HOST: Slot = 0;

/// What a guest must speak to be let in: the game's tag (separates games) and the version of
/// its protocol (separates incompatible builds of one game).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Protocol {
    pub tag: &'static str,
    pub version: u16,
}

/// Why the host turned a guest away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Another game's tag.
    WrongGame,
    WrongVersion { host: u16, guest: u16 },
    /// Every slot is taken.
    Full { max: u8 },
    /// The first frame was not a hello.
    Malformed,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::WrongGame => f.write_str("the host plays another game"),
            Refusal::WrongVersion { host, guest } => write!(f, "version mismatch: host {host}, guest {guest}"),
            Refusal::Full { max } => write!(f, "the room is full ({max} players)"),
            Refusal::Malformed => f.write_str("the guest did not say hello"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoomEvent {
    /// This player is in the room as `me`; `present` lists everyone (`me` included). The host
    /// gets it on its first poll.
    Welcome { me: Slot, present: Vec<Slot> },
    /// Another player came in.
    Joined(Slot),
    /// A player left (hung up, crashed, network lost).
    Left(Slot),
    /// Bytes from `from` (on a guest: always the host).
    Message { from: Slot, bytes: Vec<u8> },
    /// On the host: a guest was turned away. On a guest: the host turned it away; the room is
    /// over for it.
    Refused { peer: String, reason: Refusal },
    /// On a guest: the host went away. No more events follow.
    Closed,
}

/// Either side of a room, for code that runs the same on both.
pub enum Room {
    Host(Host),
    Guest(Guest),
}

impl Room {
    /// This player's slot (a guest has none until welcomed).
    pub fn me(&self) -> Option<Slot> {
        match self {
            Room::Host(_) => Some(HOST),
            Room::Guest(guest) => guest.me(),
        }
    }

    pub fn is_host(&self) -> bool {
        matches!(self, Room::Host(_))
    }

    pub fn host_mut(&mut self) -> Option<&mut Host> {
        match self {
            Room::Host(host) => Some(host),
            Room::Guest(_) => None,
        }
    }

    /// Sends `bytes` to the host (on the host: to itself).
    pub fn to_host(&mut self, bytes: &[u8]) {
        match self {
            Room::Host(host) => host.send(HOST, bytes),
            Room::Guest(guest) => guest.send(bytes),
        }
    }

    pub fn present(&self) -> Vec<Slot> {
        match self {
            Room::Host(host) => host.present(),
            Room::Guest(guest) => guest.present().to_vec(),
        }
    }

    pub fn poll(&mut self) -> Vec<RoomEvent> {
        match self {
            Room::Host(host) => host.poll(),
            Room::Guest(guest) => guest.poll(),
        }
    }
}

#[cfg(test)]
mod tests;
