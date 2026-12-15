//! The room over real TCP on 127.0.0.1 (`fauri-net-lan`): a host and two guests, plus one guest
//! of another version.

use std::{
    net::{Ipv4Addr, SocketAddr},
    thread,
    time::{Duration, Instant},
};

use fauri_net_lan::{Link, Listener};

use super::GAME;
use crate::{Guest, Host, Protocol, Refusal, RoomEvent};

/// Polls `step` until it has gathered `count` events (accepting new connections meanwhile).
fn gather(count: usize, mut step: impl FnMut() -> Vec<RoomEvent>) -> Vec<RoomEvent> {
    let start = Instant::now();
    let mut events = Vec::new();
    while events.len() < count {
        events.extend(step());
        assert!(start.elapsed() < Duration::from_secs(5), "timed out with {events:?}");
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(events.len(), count, "{events:?}");
    events
}

fn host_step<'a>(host: &'a mut Host, listener: &'a Listener) -> impl FnMut() -> Vec<RoomEvent> + 'a {
    move || {
        while let Some(link) = listener.accept().unwrap() {
            host.accept(Box::new(link));
        }
        host.poll()
    }
}

fn join(addr: SocketAddr, protocol: Protocol) -> Guest {
    Guest::join(protocol, Box::new(Link::connect(addr, Duration::from_secs(2)).unwrap()))
}

#[test]
fn three_peers_over_tcp() {
    let listener = Listener::bind(0).unwrap();
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, listener.port()));
    let mut host = Host::new(GAME, 3);
    assert_eq!(host.poll().len(), 1);

    let mut one = join(addr, GAME);
    assert_eq!(gather(1, host_step(&mut host, &listener)), [RoomEvent::Joined(1)]);
    assert_eq!(gather(1, || one.poll()), [RoomEvent::Welcome { me: 1, present: vec![0, 1] }]);
    let mut two = join(addr, GAME);
    assert_eq!(gather(1, host_step(&mut host, &listener)), [RoomEvent::Joined(2)]);
    assert_eq!(gather(1, || two.poll()), [RoomEvent::Welcome { me: 2, present: vec![0, 1, 2] }]);
    assert_eq!(gather(1, || one.poll()), [RoomEvent::Joined(2)]);

    let mut stranger = join(addr, Protocol { version: GAME.version + 1, ..GAME });
    let on_host = gather(1, host_step(&mut host, &listener));
    assert!(matches!(on_host[0], RoomEvent::Refused { reason: Refusal::WrongVersion { host: 3, guest: 4 }, .. }));
    let on_stranger = gather(1, || stranger.poll());
    assert!(matches!(on_stranger[0], RoomEvent::Refused { reason: Refusal::WrongVersion { host: 3, guest: 4 }, .. }));

    host.broadcast(b"go");
    two.send(b"ready");
    let message = |from, bytes: &[u8]| RoomEvent::Message { from, bytes: bytes.to_vec() };
    assert_eq!(gather(2, host_step(&mut host, &listener)), [message(0, b"go"), message(2, b"ready")]);
    assert_eq!(gather(1, || one.poll()), [message(0, b"go")]);
    assert_eq!(gather(1, || two.poll()), [message(0, b"go")]);

    drop(one);
    assert_eq!(gather(1, host_step(&mut host, &listener)), [RoomEvent::Left(1)]);
    assert_eq!(gather(1, || two.poll()), [RoomEvent::Left(1)]);
    assert_eq!(host.present(), [0, 2]);
}
