//! One macOS event tap shared by the desktop and audio daemon through private,
//! same-user Unix sockets. Only transient physical codes cross this local IPC
//! boundary. No text, history, files of input, TCP, or external transport.
use super::{macos::MacosTapListener, KeyCallback, KeyEvent, KeyEventKind, KeyListener};
use crate::{Error, Result};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    os::{
        fd::AsRawFd,
        unix::{
            fs::{OpenOptionsExt, PermissionsExt},
            net::{UnixListener, UnixStream},
        },
    },
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub struct SharedMacosListener {
    visual: bool,
    stop: Arc<AtomicBool>,
    healthy: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}
impl SharedMacosListener {
    pub fn new(visual: bool) -> Self {
        Self {
            visual,
            stop: Arc::new(AtomicBool::new(false)),
            healthy: Arc::new(AtomicBool::new(false)),
            thread: None,
        }
    }
}
impl KeyListener for SharedMacosListener {
    fn start(&mut self, callback: KeyCallback) -> Result<()> {
        let (ready_tx, ready_rx) = mpsc::channel();
        let stop = self.stop.clone();
        let healthy = self.healthy.clone();
        let visual = self.visual;
        stop.store(false, Ordering::Release);
        let handle = thread::Builder::new()
            .name("thocci-shared-input".into())
            .spawn(move || {
                let mut ready = Some(ready_tx);
                let start = Instant::now();
                let mut disconnected = Instant::now();
                while !stop.load(Ordering::Acquire) {
                    let connection = match connect(visual) {
                        Ok(stream) => Ok(stream),
                        Err(_) => {
                            if let Err(error) = ensure_broker() {
                                healthy.store(false, Ordering::Release);
                                if let Some(ready) = ready.take() {
                                    let _ = ready.send(Err(error));
                                }
                                break;
                            }
                            connect(visual)
                        }
                    };
                    match connection {
                        Ok(mut stream) => {
                            healthy.store(true, Ordering::Release);
                            if let Some(ready) = ready.take() {
                                let _ = ready.send(Ok(()));
                            }
                            let mut packet = [0; 3];
                            let mut offset = 0;
                            while !stop.load(Ordering::Acquire) {
                                match stream.read(&mut packet[offset..]) {
                                    Ok(0) => break,
                                    Ok(count) => {
                                        offset += count;
                                        if offset == packet.len() {
                                            callback(decode(packet));
                                            offset = 0;
                                        }
                                    }
                                    Err(e)
                                        if matches!(
                                            e.kind(),
                                            std::io::ErrorKind::WouldBlock
                                                | std::io::ErrorKind::TimedOut
                                                | std::io::ErrorKind::Interrupted
                                        ) => {}
                                    Err(_) => break,
                                }
                            }
                            // Clear visualization on owner handoff; audio receives no synthetic key.
                            if visual {
                                callback(KeyEvent {
                                    code: 0,
                                    kind: KeyEventKind::Up,
                                });
                            }
                            disconnected = Instant::now();
                        }
                        Err(e) => {
                            if start.elapsed() > Duration::from_secs(4) {
                                if let Some(ready) = ready.take() {
                                    let _ = ready.send(Err(e));
                                    break;
                                }
                            }
                            if disconnected.elapsed() > Duration::from_secs(1) {
                                healthy.store(false, Ordering::Release);
                            }
                            thread::sleep(Duration::from_millis(40));
                        }
                    }
                }
                healthy.store(false, Ordering::Release);
            })
            .map_err(|e| Error::new(e.to_string()))?;
        match ready_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => {
                self.thread = Some(handle);
                Ok(())
            }
            result => {
                self.stop.store(true, Ordering::Release);
                let _ = handle.join();
                match result { Ok(Err(e)) => Err(e), _ => Err(Error::new("Could not start shared macOS capture. Check Input Monitoring in System Settings.")) }
            }
        }
    }
    fn stop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        self.healthy.store(false, Ordering::Release);
    }
    fn is_healthy(&self) -> bool {
        self.healthy.load(Ordering::Acquire)
    }
}
impl Drop for SharedMacosListener {
    fn drop(&mut self) {
        self.stop();
    }
}

fn socket_paths() -> Result<(std::path::PathBuf, std::path::PathBuf)> {
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    crate::paths::state_dir().hash(&mut hash);
    let uid = unsafe { libc::geteuid() };
    let dir = std::path::PathBuf::from(format!("/tmp/thocci-input-{uid}-{:x}", hash.finish()));
    use std::os::unix::fs::MetadataExt;
    match fs::create_dir(&dir) {
        Ok(()) => fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e.into()),
    }
    let metadata = fs::symlink_metadata(&dir)?;
    if !metadata.is_dir() || metadata.uid() != uid || metadata.mode() & 0o077 != 0 {
        return Err(Error::new(
            "Input capture directory is not private to this user.",
        ));
    }
    Ok((dir.join("capture.sock"), dir.join("owner.lock")))
}
fn connect(visual: bool) -> Result<UnixStream> {
    let (socket, _) = socket_paths()?;
    let mut stream = UnixStream::connect(socket)?;
    if !same_user(&stream) {
        return Err(Error::new("Input capture peer is not the current user."));
    }
    stream.set_read_timeout(Some(Duration::from_millis(100)))?;
    stream.set_write_timeout(Some(Duration::from_millis(100)))?;
    stream.write_all(&[u8::from(visual)])?;
    let mut ack = [0];
    stream.read_exact(&mut ack)?;
    if ack != [1] {
        return Err(Error::new("Invalid capture handshake."));
    }
    Ok(stream)
}
fn same_user(stream: &UnixStream) -> bool {
    let mut uid = 0;
    let mut gid = 0;
    unsafe {
        libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) == 0 && uid == libc::geteuid()
    }
}
fn decode(packet: [u8; 3]) -> KeyEvent {
    KeyEvent {
        code: u16::from_le_bytes([packet[1], packet[2]]),
        kind: if packet[0] == 1 {
            KeyEventKind::Down
        } else {
            KeyEventKind::Up
        },
    }
}
struct Client {
    visual: bool,
    stream: UnixStream,
}
type Clients = Arc<Mutex<Vec<Client>>>;
fn publish(clients: &Clients, visual: bool, event: KeyEvent) {
    let code = event.code.to_le_bytes();
    let packet = [
        u8::from(matches!(event.kind, KeyEventKind::Down)),
        code[0],
        code[1],
    ];
    // Nonblocking, bounded kernel buffers. Slow/disconnected readers are dropped
    // and reconnect; the capture callback never waits on a renderer or audio.
    clients
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain_mut(|c| c.visual != visual || c.stream.write_all(&packet).is_ok());
}
fn ensure_broker() -> Result<()> {
    ensure_broker_at(socket_paths()?, |clients| {
        let visual_clients = clients.clone();
        let audio_clients = clients.clone();
        let mut tap = MacosTapListener::broadcast(Arc::new(move |event| {
            publish(&visual_clients, true, event)
        }));
        tap.start(Arc::new(move |event| publish(&audio_clients, false, event)))?;
        Ok(Box::new(tap))
    })
}
fn ensure_broker_at(
    (socket, lock): (std::path::PathBuf, std::path::PathBuf),
    start_tap: impl FnOnce(&Clients) -> Result<Box<dyn KeyListener>>,
) -> Result<()> {
    let owner = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(lock)?;
    // Exactly one owner may create a native tap, including during process handoff.
    if unsafe { libc::flock(owner.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Ok(());
    }
    let _ = fs::remove_file(&socket);
    let server = UnixListener::bind(&socket)?;
    fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))?;
    server.set_nonblocking(true)?;
    let clients: Clients = Arc::new(Mutex::new(vec![]));
    let mut tap = match start_tap(&clients) {
        Ok(tap) => tap,
        Err(e) => {
            let _ = fs::remove_file(&socket);
            return Err(e);
        }
    };
    thread::Builder::new()
        .name("thocci-input-broker".into())
        .spawn(move || {
            let _owner = owner;
            let mut idle = Instant::now();
            loop {
                while let Ok((mut stream, _)) = server.accept() {
                    if !same_user(&stream) {
                        continue;
                    }
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
                    let _ = stream.set_write_timeout(Some(Duration::from_millis(100)));
                    let mut role = [0];
                    if stream.read_exact(&mut role).is_ok()
                        && role[0] <= 1
                        && stream.write_all(&[1]).is_ok()
                        && stream.set_nonblocking(true).is_ok()
                    {
                        clients
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .push(Client {
                                visual: role[0] == 1,
                                stream,
                            });
                    }
                }
                {
                    let mut clients = clients.lock().unwrap_or_else(|e| e.into_inner());
                    // Detect closed clients even while nobody is typing.
                    clients.retain_mut(|c| {
                        let mut byte = [0];
                        match c.stream.read(&mut byte) {
                            Ok(0) => false,
                            Ok(_) => false,
                            Err(e) => matches!(
                                e.kind(),
                                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                            ),
                        }
                    });
                    if !clients.is_empty() {
                        idle = Instant::now();
                    } else if idle.elapsed() > Duration::from_millis(300) {
                        break;
                    }
                }
                if !tap.is_healthy() {
                    break;
                }
                thread::sleep(Duration::from_millis(20));
            }
            // Closing all streams wakes subscribers before releasing the owner lock.
            clients.lock().unwrap_or_else(|e| e.into_inner()).clear();
            tap.stop();
            let _ = fs::remove_file(socket);
        })
        .map_err(|e| Error::new(e.to_string()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_stream_fans_out_codes_only_to_the_requested_role() {
        let (audio_server, mut audio) = UnixStream::pair().unwrap();
        let (visual_server, mut visual) = UnixStream::pair().unwrap();
        assert!(same_user(&audio));
        audio
            .set_read_timeout(Some(Duration::from_millis(20)))
            .unwrap();
        visual
            .set_read_timeout(Some(Duration::from_millis(20)))
            .unwrap();
        let clients = Arc::new(Mutex::new(vec![
            Client {
                visual: false,
                stream: audio_server,
            },
            Client {
                visual: true,
                stream: visual_server,
            },
        ]));
        let down = KeyEvent {
            code: 125,
            kind: KeyEventKind::Down,
        };
        publish(&clients, true, down);
        let mut packet = [0; 3];
        visual.read_exact(&mut packet).unwrap();
        assert_eq!(decode(packet), down);
        assert!(audio.read_exact(&mut packet).is_err());
        publish(&clients, false, down);
        audio.read_exact(&mut packet).unwrap();
        assert_eq!(decode(packet), down);
        drop(visual);
        publish(&clients, true, down);
        assert_eq!(clients.lock().unwrap().len(), 1);
    }
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;
    struct FakeTap;
    impl KeyListener for FakeTap {
        fn start(&mut self, _: KeyCallback) -> Result<()> {
            Ok(())
        }
        fn stop(&mut self) {}
    }
    #[test]
    fn broker_has_one_owner_and_releases_capture_when_the_last_client_leaves() {
        let dir =
            std::path::PathBuf::from(format!("/tmp/thocci-broker-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir(&dir).unwrap();
        let socket = dir.join("capture.sock");
        let lock = dir.join("owner.lock");
        ensure_broker_at((socket.clone(), lock.clone()), |_| Ok(Box::new(FakeTap))).unwrap();
        ensure_broker_at((socket.clone(), lock.clone()), |_| {
            panic!("second tap must not start")
        })
        .unwrap();
        let mut client = UnixStream::connect(&socket).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        client.write_all(&[1]).unwrap();
        let mut ack = [0];
        client.read_exact(&mut ack).unwrap();
        assert_eq!(ack, [1]);
        drop(client);
        let deadline = Instant::now() + Duration::from_secs(2);
        while socket.exists() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(
            !socket.exists(),
            "idle broker must release the native capture and socket"
        );
        ensure_broker_at((socket.clone(), lock), |_| Ok(Box::new(FakeTap))).unwrap();
        assert!(
            socket.exists(),
            "capture ownership can be acquired after cleanup"
        );
        thread::sleep(Duration::from_millis(500));
        let _ = fs::remove_dir_all(dir);
    }
}
