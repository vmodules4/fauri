//! Framed TCP link: a reliable, ordered channel of byte frames between two peers.

use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread,
    time::Duration,
};

use crate::MAX_FRAME;

pub use fauri_net_link::LinkEvent;

/// Accepts one incoming peer.
pub struct Listener {
    listener: TcpListener,
}

impl Listener {
    pub fn bind(port: u16) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))?;
        listener.set_nonblocking(true)?;
        Ok(Self { listener })
    }

    pub fn port(&self) -> u16 {
        self.listener.local_addr().map(|addr| addr.port()).unwrap_or(0)
    }

    /// Non-blocking: `Ok(None)` while nobody has connected yet.
    pub fn accept(&self) -> io::Result<Option<Link>> {
        match self.listener.accept() {
            Ok((stream, _)) => Link::from_stream(stream).map(Some),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(None),
            Err(error) => Err(error),
        }
    }
}

/// A reliable, ordered stream of byte frames to one peer.
pub struct Link {
    outgoing: Sender<Vec<u8>>,
    incoming: Receiver<LinkEvent>,
    stream: TcpStream,
    peer: SocketAddr,
    closed: bool,
}

impl Link {
    /// Blocking connect with a timeout (call from a worker thread or accept the short stall).
    pub fn connect(addr: SocketAddr, timeout: Duration) -> io::Result<Self> {
        Self::from_stream(TcpStream::connect_timeout(&addr, timeout)?)
    }

    fn from_stream(stream: TcpStream) -> io::Result<Self> {
        stream.set_nonblocking(false)?;
        stream.set_nodelay(true)?;
        let peer = stream.peer_addr()?;
        let (outgoing, outgoing_rx) = mpsc::channel::<Vec<u8>>();
        let (incoming_tx, incoming) = mpsc::channel::<LinkEvent>();

        let mut writer = stream.try_clone()?;
        thread::Builder::new().name("lan-link-tx".into()).spawn(move || {
            for frame in outgoing_rx {
                let header = (frame.len() as u32).to_le_bytes();
                if writer.write_all(&header).and_then(|_| writer.write_all(&frame)).is_err() {
                    break;
                }
            }
            let _ = writer.shutdown(std::net::Shutdown::Both);
        })?;

        let mut reader = stream.try_clone()?;
        thread::Builder::new().name("lan-link-rx".into()).spawn(move || {
            loop {
                let mut header = [0u8; 4];
                if reader.read_exact(&mut header).is_err() {
                    break;
                }
                let len = u32::from_le_bytes(header) as usize;
                if len > MAX_FRAME {
                    break;
                }
                let mut frame = vec![0u8; len];
                if reader.read_exact(&mut frame).is_err() {
                    break;
                }
                if incoming_tx.send(LinkEvent::Frame(frame)).is_err() {
                    return;
                }
            }
            let _ = incoming_tx.send(LinkEvent::Closed);
        })?;

        Ok(Self {
            outgoing,
            incoming,
            stream,
            peer,
            closed: false,
        })
    }

    pub fn peer(&self) -> SocketAddr {
        self.peer
    }

    pub fn send(&self, frame: Vec<u8>) {
        debug_assert!(frame.len() <= MAX_FRAME);
        let _ = self.outgoing.send(frame);
    }

    /// Drains everything received since the last call.
    pub fn poll(&mut self) -> Vec<LinkEvent> {
        let mut events = Vec::new();
        while !self.closed {
            match self.incoming.try_recv() {
                Ok(event) => {
                    self.closed = event == LinkEvent::Closed;
                    events.push(event);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.closed = true;
                    events.push(LinkEvent::Closed);
                }
            }
        }
        events
    }
}

impl fauri_net_link::Link for Link {
    fn send(&self, frame: Vec<u8>) {
        Link::send(self, frame);
    }

    fn poll(&mut self) -> Vec<LinkEvent> {
        Link::poll(self)
    }

    fn describe(&self) -> String {
        self.peer.to_string()
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
    }
}
