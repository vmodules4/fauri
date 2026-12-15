//! A connection to one other player, whatever carries it.
//!
//! A game exchanges opaque byte frames with its rival (for a deterministic lockstep game: only
//! the inputs). Frames arrive whole, in order and exactly once, or the link reports
//! [`LinkEvent::Closed`]. Transports implement [`Link`]: `fauri-net-lan` over TCP, an online
//! provider's plugin over its relay network.
//!
//! [`queue_link`] is the building block for transports driven by someone else's thread or
//! tick: the game holds the [`QueueLink`], the transport the [`QueueEnd`].

use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

/// The largest frame a link must carry.
pub const MAX_FRAME: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkEvent {
    Frame(Vec<u8>),
    /// The peer went away (closed, crashed, network lost). No more events follow.
    Closed,
}

/// A reliable, ordered stream of byte frames to one peer. Non-blocking: `send` queues, `poll`
/// returns what arrived since the last call.
pub trait Link: Send {
    fn send(&self, frame: Vec<u8>);
    fn poll(&mut self) -> Vec<LinkEvent>;
    /// Who is on the other end, for logs and screens ("192.168.1.5:47330", "eos:0002b19d...").
    fn describe(&self) -> String;
}

pub type BoxLink = Box<dyn Link>;

/// `link`, but `events` (already taken from it) come out first. For a reader that polled a batch
/// and stopped at the frame it was waiting for: the frames after it must not be lost.
pub fn replay(link: BoxLink, events: Vec<LinkEvent>) -> BoxLink {
    if events.is_empty() {
        return link;
    }
    Box::new(Replay { events, link })
}

struct Replay {
    events: Vec<LinkEvent>,
    link: BoxLink,
}

impl Link for Replay {
    fn send(&self, frame: Vec<u8>) {
        self.link.send(frame);
    }

    fn poll(&mut self) -> Vec<LinkEvent> {
        let mut events = std::mem::take(&mut self.events);
        events.extend(self.link.poll());
        events
    }

    fn describe(&self) -> String {
        self.link.describe()
    }
}

/// The game's side of a link whose transport runs elsewhere.
pub struct QueueLink {
    outgoing: Sender<Vec<u8>>,
    incoming: Receiver<LinkEvent>,
    peer: String,
    closed: bool,
}

/// The transport's side: frames to send, and where to put what arrived.
pub struct QueueEnd {
    pub outgoing: Receiver<Vec<u8>>,
    pub incoming: Sender<LinkEvent>,
}

impl QueueEnd {
    /// The frames the game sent since the last call, and whether the game has dropped its side
    /// (the transport then sends these last frames and closes the connection).
    pub fn take_outgoing(&self) -> (Vec<Vec<u8>>, bool) {
        let mut frames = Vec::new();
        loop {
            match self.outgoing.try_recv() {
                Ok(frame) => frames.push(frame),
                Err(TryRecvError::Empty) => return (frames, false),
                Err(TryRecvError::Disconnected) => return (frames, true),
            }
        }
    }
}

/// A connected pair of ends; `peer` is what [`Link::describe`] returns.
pub fn queue_link(peer: impl Into<String>) -> (QueueLink, QueueEnd) {
    let (out_tx, out_rx) = channel();
    let (in_tx, in_rx) = channel();
    (
        QueueLink { outgoing: out_tx, incoming: in_rx, peer: peer.into(), closed: false },
        QueueEnd { outgoing: out_rx, incoming: in_tx },
    )
}

impl Link for QueueLink {
    fn send(&self, frame: Vec<u8>) {
        let _ = self.outgoing.send(frame);
    }

    fn poll(&mut self) -> Vec<LinkEvent> {
        let mut events = Vec::new();
        if self.closed {
            return events;
        }
        loop {
            match self.incoming.try_recv() {
                Ok(LinkEvent::Closed) | Err(TryRecvError::Disconnected) => {
                    self.closed = true;
                    events.push(LinkEvent::Closed);
                    break;
                }
                Ok(event) => events.push(event),
                Err(TryRecvError::Empty) => break,
            }
        }
        events
    }

    fn describe(&self) -> String {
        self.peer.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_link_carries_frames_both_ways_and_reports_close_once() {
        let (mut link, end) = queue_link("test");
        link.send(vec![1, 2]);
        link.send(vec![4]);
        assert_eq!(end.take_outgoing(), (vec![vec![1, 2], vec![4]], false));
        end.incoming.send(LinkEvent::Frame(vec![3])).unwrap();
        assert_eq!(link.poll(), vec![LinkEvent::Frame(vec![3])]);
        drop(end);
        assert_eq!(link.poll(), vec![LinkEvent::Closed]);
        assert_eq!(link.poll(), vec![]);
    }

    #[test]
    fn replay_hands_out_the_taken_events_first() {
        let (link, end) = queue_link("test");
        end.incoming.send(LinkEvent::Frame(vec![2])).unwrap();
        let mut link = replay(Box::new(link), vec![LinkEvent::Frame(vec![1])]);
        assert_eq!(link.poll(), vec![LinkEvent::Frame(vec![1]), LinkEvent::Frame(vec![2])]);
        assert_eq!(link.poll(), vec![]);
    }

    #[test]
    fn dropping_the_game_side_abandons_the_transport_side() {
        let (link, end) = queue_link("test");
        link.send(vec![9]);
        drop(link);
        assert_eq!(end.take_outgoing(), (vec![vec![9]], true));
    }
}
