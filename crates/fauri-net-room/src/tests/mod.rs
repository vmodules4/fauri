mod memory;
mod tcp;

use fauri_net_link::{BoxLink, LinkEvent, QueueEnd, queue_link};

use crate::Protocol;

const GAME: Protocol = Protocol { tag: "room-test", version: 3 };

/// Two `queue_link`s wired back to back; `pump` carries frames across.
struct Wire {
    a: QueueEnd,
    b: QueueEnd,
    a_closed: bool,
    b_closed: bool,
}

fn wire() -> (BoxLink, BoxLink, Wire) {
    let (a, a_end) = queue_link("a");
    let (b, b_end) = queue_link("b");
    (Box::new(a), Box::new(b), Wire { a: a_end, b: b_end, a_closed: false, b_closed: false })
}

impl Wire {
    fn pump(&mut self) {
        carry(&self.a, &self.b, &mut self.a_closed);
        carry(&self.b, &self.a, &mut self.b_closed);
    }
}

fn carry(from: &QueueEnd, to: &QueueEnd, closed: &mut bool) {
    if *closed {
        return;
    }
    let (frames, dropped) = from.take_outgoing();
    for frame in frames {
        let _ = to.incoming.send(LinkEvent::Frame(frame));
    }
    if dropped {
        *closed = true;
        let _ = to.incoming.send(LinkEvent::Closed);
    }
}
