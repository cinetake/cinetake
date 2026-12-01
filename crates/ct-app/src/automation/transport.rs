//! Ephemeral, explicit-session transport. Application work stays on the UI thread.
use crossbeam_channel::Sender;

pub struct Incoming {
    pub bytes: Vec<u8>,
    /// One bounded response slot. A dropped receiver means the session retired.
    pub reply: Sender<Outgoing>,
}

pub struct Outgoing {
    pub bytes: Vec<u8>,
    /// Write this terminal acknowledgement, then end the accepted connection.
    pub close: bool,
}
impl From<Vec<u8>> for Outgoing {
    fn from(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            close: false,
        }
    }
}
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{Client, Server};

#[cfg(not(windows))]
mod unsupported {
    use super::Incoming;
    use crossbeam_channel::Receiver;
    use std::io;

    fn unavailable<T>() -> io::Result<T> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "local automation transport is currently available on Windows",
        ))
    }

    pub struct Server {
        incoming: Receiver<Incoming>,
    }
    impl Server {
        pub fn start(_: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
            unavailable()
        }
        pub fn credentials(&self) -> (&str, &str) {
            ("", "")
        }
        pub fn incoming(&self) -> &Receiver<Incoming> {
            &self.incoming
        }
        pub fn connected(&self) -> bool {
            false
        }
        pub fn disconnected(&self) -> bool {
            false
        }
        pub fn stop(&mut self) {}
        pub fn is_finished(&self) -> bool {
            true
        }
        pub fn join_finished(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    pub struct Client;
    impl Client {
        pub fn connect(_: &str, _: &str) -> io::Result<Self> {
            unavailable()
        }
        pub fn exchange(&mut self, _: &[u8]) -> io::Result<Vec<u8>> {
            unavailable()
        }
    }
}
#[cfg(not(windows))]
pub use unsupported::{Client, Server};
