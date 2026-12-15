use std::{
    net::{Ipv4Addr, SocketAddr},
    thread,
    time::{Duration, Instant},
};

use super::*;

fn wait_for<T>(mut poll: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(value) = poll() {
            return value;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "timed out");
        thread::sleep(Duration::from_millis(5));
    }
}

const TEST: Discovery = Discovery { magic: *b"TEST", port: 47_391, protocol: 7 };

#[test]
fn beacon_packet_layout_is_magic_protocol_port_name() {
    let discovery = Discovery { port: 47_392, ..TEST };
    let socket = std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, discovery.port)).unwrap();
    socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let _beacon = Beacon::start(discovery, "host", 0x1234).unwrap();
    let mut buffer = [0u8; 128];
    let (len, _) = socket.recv_from(&mut buffer).unwrap();
    assert_eq!(&buffer[..len], b"TEST\x07\x00\x34\x12host");
}

#[test]
fn scanner_lists_beacons_of_its_own_discovery_only() {
    let mut scanner = Scanner::start(TEST).unwrap();
    let _other_protocol = Beacon::start(Discovery { protocol: 8, ..TEST }, "stranger", 1).unwrap();
    let _other_magic = Beacon::start(Discovery { magic: *b"ELSE", ..TEST }, "stranger", 2).unwrap();
    let _ours = Beacon::start(TEST, "friend", 4242).unwrap();
    let host = wait_for(|| scanner.hosts().into_iter().next());
    assert_eq!(host.name, "friend");
    assert_eq!(host.addr.port(), 4242);
    thread::sleep(Duration::from_millis(600));
    assert!(scanner.hosts().iter().all(|host| host.name == "friend"));
}

#[test]
fn frames_round_trip_in_order_and_close_is_reported() {
    let listener = Listener::bind(0).unwrap();
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, listener.port()));
    let mut client = Link::connect(addr, Duration::from_secs(2)).unwrap();
    let mut server = wait_for(|| listener.accept().unwrap());

    for i in 0..50u8 {
        client.send(vec![i; i as usize]);
    }
    let mut received = Vec::new();
    while received.len() < 50 {
        received.extend(wait_for(|| Some(server.poll()).filter(|events| !events.is_empty())));
    }
    for (i, event) in received.iter().enumerate() {
        assert_eq!(*event, LinkEvent::Frame(vec![i as u8; i]));
    }

    server.send(b"pong".to_vec());
    let reply = wait_for(|| client.poll().into_iter().next());
    assert_eq!(reply, LinkEvent::Frame(b"pong".to_vec()));

    drop(server);
    let closed = wait_for(|| client.poll().into_iter().next());
    assert_eq!(closed, LinkEvent::Closed);
}
