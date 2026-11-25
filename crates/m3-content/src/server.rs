//! The serving side: a listener thread plus one short-lived thread per client.

use std::io;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::error::Error;
use crate::hash::sha256;
use crate::manifest::{Manifest, PackId};
use crate::pack::{read_signed, verify_files};
use crate::serve::{Hosted, Served, serve};

/// Clients served at once; further connections are closed straight away.
const MAX_CLIENTS: usize = 64;
/// How often the listener thread looks whether it should stop.
const POLL: Duration = Duration::from_millis(20);

/// One finished client connection, as reported to a `start_with_log` callback.
#[derive(Debug)]
pub struct ClientLog {
    pub peer: SocketAddr,
    pub result: Result<Served, Error>,
}

type Log = dyn Fn(&ClientLog) + Send + Sync;

/// Serves one pack until dropped. Transfers already running finish on their own threads.
pub struct Server {
    addr: SocketAddr,
    pack_id: PackId,
    stop: Arc<AtomicBool>,
    listener: Option<JoinHandle<()>>,
}

impl Server {
    pub fn start(addr: SocketAddr, pack_dir: &Path) -> Result<Server, Error> {
        Server::start_with_log(addr, pack_dir, |_| {})
    }

    /// Like `start`; `log` is called from a client's thread when its connection ends.
    ///
    /// The pack's files are checked against its manifest here. The signature is not: the
    /// server holds no key, and clients verify it themselves.
    pub fn start_with_log(
        addr: SocketAddr,
        pack_dir: &Path,
        log: impl Fn(&ClientLog) + Send + Sync + 'static,
    ) -> Result<Server, Error> {
        let (manifest_bytes, signature) = read_signed(pack_dir)?;
        let manifest = Manifest::parse(&manifest_bytes)?;
        verify_files(pack_dir, &manifest)?;
        let id = PackId(sha256(&manifest_bytes));
        let dir = pack_dir.to_path_buf();
        let pack = Arc::new(Hosted { dir, id, manifest, manifest_bytes, signature });

        let listener = TcpListener::bind(addr)?;
        let addr = listener.local_addr()?;
        // Non-blocking so the thread can notice the stop flag without a wake-up connection.
        listener.set_nonblocking(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let log: Arc<Log> = Arc::new(log);
        let thread = thread::Builder::new()
            .name("m3-content-listener".to_owned())
            .spawn(move || listen(listener, flag, pack, log))?;
        Ok(Server { addr, pack_id: id, stop, listener: Some(thread) })
    }

    /// The bound address; with port 0 this is where the chosen port shows up.
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn pack_id(&self) -> PackId {
        self.pack_id
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.listener.take() {
            let _ = thread.join();
        }
    }
}

fn listen(listener: TcpListener, stop: Arc<AtomicBool>, pack: Arc<Hosted>, log: Arc<Log>) {
    let clients = Arc::new(AtomicUsize::new(0));
    while !stop.load(Ordering::Relaxed) {
        let Ok((stream, peer)) = listener.accept() else {
            thread::sleep(POLL);
            continue;
        };
        if clients.fetch_add(1, Ordering::Relaxed) >= MAX_CLIENTS {
            clients.fetch_sub(1, Ordering::Relaxed);
            continue;
        }
        let slot = Slot(clients.clone());
        let (pack, log) = (pack.clone(), log.clone());
        let spawned = thread::Builder::new().name("m3-content-client".to_owned()).spawn(move || {
            let _slot = slot;
            let result = handle(&stream, &pack);
            log(&ClientLog { peer, result });
        });
        // A failed spawn drops the closure, which frees the slot and closes the socket.
        drop(spawned);
    }
}

fn handle(stream: &TcpStream, pack: &Hosted) -> Result<Served, Error> {
    // On Windows an accepted socket inherits the listener's non-blocking mode.
    stream.set_nonblocking(false)?;
    stream.set_nodelay(true)?;
    let served = serve(stream, pack)?;
    // The client may still be reading; an error here changes nothing for it.
    let _: io::Result<()> = stream.shutdown(std::net::Shutdown::Write);
    Ok(served)
}

/// One of the `MAX_CLIENTS` places, given back even if the client thread panics.
struct Slot(Arc<AtomicUsize>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}
