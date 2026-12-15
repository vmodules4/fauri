//! The host's side: accepts links, admits or refuses them, and routes messages.

use std::time::{Duration, Instant};

use fauri_net_link::{BoxLink, LinkEvent};

use crate::{
    HOST, Protocol, Refusal, RoomEvent, Slot,
    wire::{self, Frame},
};

/// A link that has not said hello yet is dropped after this long.
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// A refused link is kept this long (or until the guest hangs up) so the refusal reaches it.
const LINGER: Duration = Duration::from_secs(2);

/// The host of a room: slot 0. It sends to itself through the same calls as to the others,
/// and receives its own messages from [`Host::poll`] like any other.
pub struct Host {
    protocol: Protocol,
    /// Indexed by slot; slot 0 (the host) is always `None`.
    peers: Vec<Option<BoxLink>>,
    pending: Vec<(BoxLink, Instant)>,
    closing: Vec<(BoxLink, Instant)>,
    local: Vec<RoomEvent>,
}

impl Host {
    /// A room for up to `max_players` players, the host included (at least 1).
    pub fn new(protocol: Protocol, max_players: u8) -> Self {
        let mut peers = Vec::new();
        peers.resize_with(max_players.max(1) as usize, || None);
        Self {
            protocol,
            peers,
            pending: Vec::new(),
            closing: Vec::new(),
            local: vec![RoomEvent::Welcome { me: HOST, present: vec![HOST] }],
        }
    }

    /// Hands over a new connection (from any transport). It joins once it says hello.
    pub fn accept(&mut self, link: BoxLink) {
        self.pending.push((link, Instant::now()));
    }

    pub fn max_players(&self) -> u8 {
        self.peers.len() as u8
    }

    /// The slots in the room, the host's included, ascending.
    pub fn present(&self) -> Vec<Slot> {
        let guests = (1..self.peers.len()).filter(|slot| self.peers[*slot].is_some());
        std::iter::once(HOST).chain(guests.map(|slot| slot as Slot)).collect()
    }

    /// Sends `bytes` to one player. To slot 0 (the host itself) it comes back from `poll`.
    /// Ignored when nobody is in that slot.
    pub fn send(&mut self, to: Slot, bytes: &[u8]) {
        if to == HOST {
            self.local.push(RoomEvent::Message { from: HOST, bytes: bytes.to_vec() });
        } else if let Some(Some(link)) = self.peers.get(to as usize) {
            link.send(wire::data(bytes));
        }
    }

    /// Sends `bytes` to everyone, the host included.
    pub fn broadcast(&mut self, bytes: &[u8]) {
        for slot in self.present() {
            self.send(slot, bytes);
        }
    }

    /// Sends `bytes` to everyone but `except` (for relaying what `except` sent).
    pub fn broadcast_except(&mut self, except: Slot, bytes: &[u8]) {
        for slot in self.present().into_iter().filter(|slot| *slot != except) {
            self.send(slot, bytes);
        }
    }

    /// Everything that happened since the last call: joins, leaves, refusals, and messages
    /// (from guests and from the host itself) in arrival order per sender.
    pub fn poll(&mut self) -> Vec<RoomEvent> {
        let mut events = std::mem::take(&mut self.local);
        let now = Instant::now();
        for (mut link, since) in std::mem::take(&mut self.pending) {
            let mut incoming = link.poll().into_iter();
            match incoming.next() {
                None if now.duration_since(since) < HELLO_TIMEOUT => self.pending.push((link, since)),
                None | Some(LinkEvent::Closed) => {}
                Some(LinkEvent::Frame(frame)) => {
                    if let Some(slot) = self.admit(link, &frame, &mut events) {
                        self.receive(slot, incoming.collect(), &mut events);
                    }
                }
            }
        }
        for slot in 1..self.peers.len() {
            if let Some(link) = self.peers[slot].as_mut() {
                let incoming = link.poll();
                self.receive(slot as Slot, incoming, &mut events);
            }
        }
        self.closing.retain_mut(|(link, since)| {
            !link.poll().contains(&LinkEvent::Closed) && now.duration_since(*since) < LINGER
        });
        // What the host sent itself while handling these events.
        events.append(&mut self.local);
        events
    }

    /// Checks the hello; gives the link a slot or refuses it.
    fn admit(&mut self, link: BoxLink, hello: &[u8], events: &mut Vec<RoomEvent>) -> Option<Slot> {
        let free = (1..self.peers.len()).find(|slot| self.peers[*slot].is_none());
        let refusal = match Frame::decode(hello) {
            Ok(Frame::Hello { tag, .. }) if tag != self.protocol.tag => Refusal::WrongGame,
            Ok(Frame::Hello { version, .. }) if version != self.protocol.version => {
                Refusal::WrongVersion { host: self.protocol.version, guest: version }
            }
            Ok(Frame::Hello { .. }) => match free {
                Some(slot) => {
                    let slot = slot as Slot;
                    self.peers[slot as usize] = Some(link);
                    let present = self.present();
                    self.send_control(slot, &Frame::Welcome { slot, present });
                    for other in self.present().into_iter().filter(|other| *other != HOST && *other != slot) {
                        self.send_control(other, &Frame::Joined(slot));
                    }
                    events.push(RoomEvent::Joined(slot));
                    return Some(slot);
                }
                None => Refusal::Full { max: self.max_players() },
            },
            _ => Refusal::Malformed,
        };
        link.send(Frame::Refused(refusal).encode());
        events.push(RoomEvent::Refused { peer: link.describe(), reason: refusal });
        self.closing.push((link, Instant::now()));
        None
    }

    fn receive(&mut self, slot: Slot, incoming: Vec<LinkEvent>, events: &mut Vec<RoomEvent>) {
        for event in incoming {
            match event {
                LinkEvent::Frame(frame) => {
                    // Guests only send data after their hello; anything else is ignored.
                    if let Ok(Frame::Data(bytes)) = Frame::decode(&frame) {
                        events.push(RoomEvent::Message { from: slot, bytes });
                    }
                }
                LinkEvent::Closed => {
                    self.peers[slot as usize] = None;
                    for other in self.present().into_iter().filter(|other| *other != HOST) {
                        self.send_control(other, &Frame::Left(slot));
                    }
                    events.push(RoomEvent::Left(slot));
                    return;
                }
            }
        }
    }

    fn send_control(&self, to: Slot, frame: &Frame) {
        if let Some(Some(link)) = self.peers.get(to as usize) {
            link.send(frame.encode());
        }
    }
}
