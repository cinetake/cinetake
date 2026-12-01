//! Tiny owned loopback HTTP fixture. It is never compiled into the application.
use super::super::{MODEL_NAME, Pin, Plan, VAD_NAME};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub(super) struct Source {
    pub plan: Plan,
    pub bodies: [Vec<u8>; 2],
    pub requests: Arc<AtomicUsize>,
    pub entered: crossbeam_channel::Receiver<()>,
    pub release: crossbeam_channel::Sender<()>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Source {
    pub fn new(held: bool) -> Self {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let bodies = [
            b"generated tiny speech model".to_vec(),
            b"generated tiny VAD model".to_vec(),
        ];
        let pins = std::array::from_fn(|index| Pin {
            name: [MODEL_NAME, VAD_NAME][index],
            url: format!("http://{address}/{}", ["model", "vad"][index]),
            bytes: bodies[index].len() as u64,
            sha: format!("{:x}", Sha256::digest(&bodies[index])),
        });
        let requests = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (entered_tx, entered) = crossbeam_channel::bounded(1);
        let (release, wait) = crossbeam_channel::bounded(1);
        let (work_stop, work_requests, work_bodies) =
            (stop.clone(), requests.clone(), bodies.clone());
        let worker = thread::spawn(move || {
            while !work_stop.load(Ordering::Acquire) {
                let (mut stream, peer) = match listener.accept() {
                    Ok(value) => value,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(1));
                        continue;
                    }
                    Err(_) => return,
                };
                assert!(peer.ip().is_loopback());
                // Windows accept inherits the listener's nonblocking mode.
                // Read a complete bounded request using the existing timeouts.
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                stream
                    .set_write_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut header = Vec::new();
                while !header.ends_with(b"\r\n\r\n") && header.len() < 8192 {
                    let mut byte = [0];
                    if stream.read_exact(&mut byte).is_err() {
                        break;
                    }
                    header.push(byte[0]);
                }
                let text = String::from_utf8_lossy(&header);
                eprintln!("owned HTTP request line: {:?}", text.lines().next());
                let index = match text.lines().next().unwrap_or("").split_whitespace().nth(1) {
                    Some("/model") => 0,
                    Some("/vad") => 1,
                    _ => {
                        let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                        continue;
                    }
                };
                let ordinal = work_requests.fetch_add(1, Ordering::SeqCst);
                let body = &work_bodies[index];
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                if stream.write_all(header.as_bytes()).is_err() {
                    continue;
                }
                if held && ordinal == 0 {
                    let _ = entered_tx.try_send(());
                    while !work_stop.load(Ordering::Acquire) {
                        match wait.recv_timeout(Duration::from_millis(20)) {
                            Ok(()) | Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
                                break;
                            }
                            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
                        }
                    }
                }
                let _ = stream.write_all(body);
            }
        });
        Self {
            plan: Plan {
                pins,
                loopback: true,
            },
            bodies,
            requests,
            entered,
            release,
            stop,
            worker: Some(worker),
        }
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = self.release.try_send(());
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
    }
}
