use super::{GAME, Wire, wire};
use crate::{
    Guest, HOST, Host, Protocol, Refusal, Room, RoomEvent,
    wire::{self as frames, Frame},
};

fn message(from: u8, bytes: &[u8]) -> RoomEvent {
    RoomEvent::Message { from, bytes: bytes.to_vec() }
}

fn connect(host: &mut Host, protocol: Protocol) -> (Guest, Wire) {
    let (host_side, guest_side, wire) = wire();
    host.accept(host_side);
    (Guest::join(protocol, guest_side), wire)
}

fn pump(wires: &mut [&mut Wire]) {
    wires.iter_mut().for_each(|wire| wire.pump());
}

#[test]
fn guests_join_exchange_messages_and_leave() {
    let mut host = Host::new(GAME, 3);
    assert_eq!(host.poll(), [RoomEvent::Welcome { me: HOST, present: vec![HOST] }]);

    let (mut one, mut w1) = connect(&mut host, GAME);
    pump(&mut [&mut w1]);
    assert_eq!(host.poll(), [RoomEvent::Joined(1)]);
    pump(&mut [&mut w1]);
    assert_eq!(one.poll(), [RoomEvent::Welcome { me: 1, present: vec![0, 1] }]);

    // A guest may send right after its hello: the host reads the hello first.
    let (mut two, mut w2) = connect(&mut host, GAME);
    two.send(b"early");
    pump(&mut [&mut w2]);
    assert_eq!(host.poll(), [RoomEvent::Joined(2), message(2, b"early")]);
    pump(&mut [&mut w1, &mut w2]);
    assert_eq!(one.poll(), [RoomEvent::Joined(2)]);
    assert_eq!(two.poll(), [RoomEvent::Welcome { me: 2, present: vec![0, 1, 2] }]);
    assert_eq!(host.present(), [0, 1, 2]);
    assert_eq!(one.present(), [0, 1, 2]);

    one.send(b"from one");
    host.broadcast(b"all");
    host.broadcast_except(1, b"not one");
    host.send(2, b"two only");
    pump(&mut [&mut w1, &mut w2]);
    assert_eq!(host.poll(), [message(0, b"all"), message(0, b"not one"), message(1, b"from one")]);
    pump(&mut [&mut w1, &mut w2]);
    assert_eq!(one.poll(), [message(0, b"all")]);
    assert_eq!(two.poll(), [message(0, b"all"), message(0, b"not one"), message(0, b"two only")]);

    drop(one);
    pump(&mut [&mut w1]);
    assert_eq!(host.poll(), [RoomEvent::Left(1)]);
    pump(&mut [&mut w2]);
    assert_eq!(two.poll(), [RoomEvent::Left(1)]);
    assert_eq!(two.present(), [0, 2]);

    // The freed slot is given to the next guest.
    let (mut three, mut w3) = connect(&mut host, GAME);
    pump(&mut [&mut w3]);
    assert_eq!(host.poll(), [RoomEvent::Joined(1)]);
    pump(&mut [&mut w3]);
    assert_eq!(three.me(), None);
    assert_eq!(three.poll(), [RoomEvent::Welcome { me: 1, present: vec![0, 1, 2] }]);

    drop(host);
    pump(&mut [&mut w2]);
    assert_eq!(two.poll(), [RoomEvent::Joined(1), RoomEvent::Closed]);
    assert!(two.is_closed());
}

fn refused(host: &mut Host, protocol: Protocol) -> (RoomEvent, RoomEvent) {
    let (mut guest, mut wire) = connect(host, protocol);
    wire.pump();
    let on_host = host.poll().pop().unwrap();
    wire.pump();
    let on_guest = guest.poll().pop().unwrap();
    assert!(guest.is_closed());
    (on_host, on_guest)
}

fn reason(event: RoomEvent) -> Refusal {
    match event {
        RoomEvent::Refused { reason, .. } => reason,
        other => panic!("not a refusal: {other:?}"),
    }
}

#[test]
fn wrong_protocol_and_full_rooms_are_refused_with_a_reason() {
    let mut host = Host::new(GAME, 2);
    host.poll();
    let (on_host, on_guest) = refused(&mut host, Protocol { version: 4, ..GAME });
    assert_eq!(reason(on_host), Refusal::WrongVersion { host: 3, guest: 4 });
    assert_eq!(reason(on_guest), Refusal::WrongVersion { host: 3, guest: 4 });
    assert_eq!(reason(refused(&mut host, Protocol { tag: "other", ..GAME }).1), Refusal::WrongGame);

    let (_guest, mut wire) = connect(&mut host, GAME);
    wire.pump();
    assert_eq!(host.poll(), [RoomEvent::Joined(1)]);
    assert_eq!(reason(refused(&mut host, GAME).1), Refusal::Full { max: 2 });
    assert_eq!(host.present(), [0, 1]);
    assert_eq!(Refusal::Full { max: 2 }.to_string(), "the room is full (2 players)");
}

#[test]
fn a_first_frame_that_is_not_a_hello_is_refused() {
    let mut host = Host::new(GAME, 4);
    host.poll();
    let (host_side, guest_side, mut wire) = wire();
    host.accept(host_side);
    fauri_net_link::Link::send(&*guest_side, frames::data(b"hi"));
    wire.pump();
    assert_eq!(reason(host.poll().pop().unwrap()), Refusal::Malformed);
}

#[test]
fn the_room_reads_the_same_on_host_and_guest() {
    let mut host = Room::Host(Host::new(GAME, 2));
    assert_eq!(host.me(), Some(HOST));
    host.to_host(b"me");
    assert_eq!(host.poll(), [RoomEvent::Welcome { me: 0, present: vec![0] }, message(0, b"me")]);

    let (host_side, guest_side, mut w) = wire();
    host.host_mut().unwrap().accept(host_side);
    let mut guest = Room::Guest(Guest::join(GAME, guest_side));
    assert_eq!(guest.me(), None);
    guest.to_host(b"you");
    w.pump();
    assert_eq!(host.poll(), [RoomEvent::Joined(1), message(1, b"you")]);
    w.pump();
    guest.poll();
    assert_eq!((guest.me(), guest.present()), (Some(1), vec![0, 1]));
}

#[test]
fn frames_round_trip() {
    let frames = [
        Frame::Hello { tag: "x".into(), version: 9 },
        Frame::Welcome { slot: 2, present: vec![0, 2] },
        Frame::Refused(Refusal::WrongVersion { host: 1, guest: 2 }),
        Frame::Refused(Refusal::Full { max: 3 }),
        Frame::Joined(4),
        Frame::Left(5),
        Frame::Data(vec![1, 2, 3]),
        Frame::Data(vec![]),
    ];
    for frame in frames {
        assert_eq!(Frame::decode(&frame.encode()), Ok(frame));
    }
    assert!(Frame::decode(&[]).is_err());
    assert!(Frame::decode(&[4, 1, 0]).is_err());
}
