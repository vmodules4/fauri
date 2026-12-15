//! A guest's side: one link to the host.

use fauri_net_link::{BoxLink, LinkEvent};

use crate::{
    HOST, Protocol, RoomEvent, Slot,
    wire::{self, Frame},
};

pub struct Guest {
    link: BoxLink,
    me: Option<Slot>,
    present: Vec<Slot>,
    closed: bool,
}

impl Guest {
    /// Says hello to the host over `link` (from any transport). The answer comes from `poll`:
    /// [`RoomEvent::Welcome`] or [`RoomEvent::Refused`].
    pub fn join(protocol: Protocol, link: BoxLink) -> Self {
        link.send(Frame::Hello { tag: protocol.tag.to_string(), version: protocol.version }.encode());
        Self { link, me: None, present: Vec::new(), closed: false }
    }

    /// This player's slot, once welcomed.
    pub fn me(&self) -> Option<Slot> {
        self.me
    }

    /// The slots in the room as last heard from the host, ascending.
    pub fn present(&self) -> &[Slot] {
        &self.present
    }

    /// The room is over for this guest: refused, or the host went away.
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// Sends `bytes` to the host. Guests reach each other only through the host.
    pub fn send(&self, bytes: &[u8]) {
        self.link.send(wire::data(bytes));
    }

    pub fn poll(&mut self) -> Vec<RoomEvent> {
        let mut events = Vec::new();
        if self.closed {
            return events;
        }
        for event in self.link.poll() {
            let frame = match event {
                LinkEvent::Frame(frame) => frame,
                LinkEvent::Closed => {
                    self.closed = true;
                    events.push(RoomEvent::Closed);
                    break;
                }
            };
            match Frame::decode(&frame) {
                Ok(Frame::Welcome { slot, present }) => {
                    self.me = Some(slot);
                    self.present = present.clone();
                    events.push(RoomEvent::Welcome { me: slot, present });
                }
                Ok(Frame::Joined(slot)) => {
                    if let Err(at) = self.present.binary_search(&slot) {
                        self.present.insert(at, slot);
                    }
                    events.push(RoomEvent::Joined(slot));
                }
                Ok(Frame::Left(slot)) => {
                    self.present.retain(|other| *other != slot);
                    events.push(RoomEvent::Left(slot));
                }
                Ok(Frame::Refused(reason)) => {
                    self.closed = true;
                    events.push(RoomEvent::Refused { peer: self.link.describe(), reason });
                    break;
                }
                Ok(Frame::Data(bytes)) => events.push(RoomEvent::Message { from: HOST, bytes }),
                Ok(Frame::Hello { .. }) | Err(_) => {}
            }
        }
        events
    }
}
