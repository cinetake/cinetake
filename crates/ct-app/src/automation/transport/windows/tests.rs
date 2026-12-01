use super::*;
use windows_sys::Win32::Security::Authorization::{GetSecurityInfo, SE_KERNEL_OBJECT};
use windows_sys::Win32::Security::{ACCESS_ALLOWED_ACE, DACL_SECURITY_INFORMATION, GetAce};

fn finished(server: &Server) {
    let until = Instant::now() + Duration::from_secs(5);
    while !server.is_finished() && Instant::now() < until {
        thread::sleep(Duration::from_millis(1));
    }
    assert!(server.is_finished(), "owned pipe worker did not retire");
}

fn raw_client(endpoint: &str) -> OwnedHandle {
    let name = wide(endpoint);
    // SAFETY: this helper opens only the fresh owned test pipe.
    owned(unsafe {
        CreateFileW(
            name.as_ptr(),
            FILE_READ_DATA
                | FILE_WRITE_DATA
                | FILE_READ_ATTRIBUTES
                | FILE_WRITE_ATTRIBUTES
                | READ_CONTROL
                | SYNCHRONIZE,
            0,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_ANONYMOUS,
            null_mut(),
        )
    })
    .unwrap()
}

#[test]
fn pipe_has_one_explicit_logon_ace_and_fresh_bounded_credentials() {
    let first = credentials().unwrap();
    let second = credentials().unwrap();
    assert!(
        first.0 != second.0 && first.1 != second.1,
        "fresh session credentials unexpectedly repeated"
    );
    assert_eq!(first.0.len(), PREFIX.len() + 32);
    assert_eq!(first.1.len(), 64);
    let pipe = new_pipe(&first.0).unwrap();
    let mut descriptor = null_mut();
    let mut acl = null_mut();
    // SAFETY: output allocation is owned below; ACL points inside it.
    let status = unsafe {
        GetSecurityInfo(
            raw(&pipe),
            SE_KERNEL_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            &mut acl,
            null_mut(),
            &mut descriptor,
        )
    };
    assert_eq!(status, 0);
    let _descriptor = LocalAllocation(descriptor);
    assert!(!acl.is_null());
    assert_eq!(unsafe { (*acl).AceCount }, 1);
    let mut ace = null_mut();
    assert_ne!(unsafe { GetAce(acl, 0, &mut ace) }, 0);
    let ace = ace.cast::<ACCESS_ALLOWED_ACE>();
    assert_eq!(unsafe { (*ace).Header.AceType }, 0);
    assert_eq!(unsafe { (*ace).Mask }, 0x0012_019f);
    let sid = unsafe {
        std::ptr::addr_of!((*ace).SidStart)
            .cast_mut()
            .cast::<c_void>()
    };
    let mut converted = null_mut();
    assert_ne!(unsafe { ConvertSidToStringSidW(sid, &mut converted) }, 0);
    let _converted = LocalAllocation(converted.cast());
    let mut count = 0;
    while unsafe { *converted.add(count) } != 0 {
        count += 1;
        assert!(count < 184);
    }
    let actual =
        String::from_utf16(unsafe { std::slice::from_raw_parts(converted, count) }).unwrap();
    assert!(
        actual == logon_sid().unwrap(),
        "pipe ACE is not the current logon SID"
    );
}

#[test]
fn failed_auth_then_one_connection_round_trip_and_oversized_frame_retires() {
    let mut server = Server::start(|| {}).unwrap();
    let (endpoint, token) = server.credentials();
    let (endpoint, token) = (endpoint.to_owned(), token.to_owned());
    let mut wrong = token.clone();
    wrong.replace_range(..1, if token.starts_with('0') { "1" } else { "0" });
    assert!(Client::connect(&endpoint, &wrong).is_err());
    assert!(server.incoming().is_empty());
    let client_endpoint = endpoint.clone();
    let client_token = token.clone();
    let client = thread::spawn(move || {
        let mut client = Client::connect(&client_endpoint, &client_token).unwrap();
        let result = client.exchange(&vec![0x5a; MAX_MESSAGE_BYTES]).unwrap();
        assert_eq!(result.len(), MAX_MESSAGE_BYTES);
        assert!(result.iter().all(|byte| *byte == 0x5a));
        let pipe = client.pipe.as_ref().unwrap();
        write_all(
            pipe,
            &client.stop,
            &((MAX_MESSAGE_BYTES + 1) as u32).to_le_bytes(),
            Instant::now() + FRAME_TIMEOUT,
        )
        .unwrap();
        assert!(
            read_frame(
                pipe,
                &client.stop,
                MAX_REPLY_BYTES,
                Some(Instant::now() + FRAME_TIMEOUT)
            )
            .is_err()
        );
    });
    let incoming = server
        .incoming()
        .recv_timeout(Duration::from_secs(5))
        .unwrap();
    assert!(server.connected());
    assert_eq!(incoming.bytes.len(), MAX_MESSAGE_BYTES);
    assert!(incoming.bytes.iter().all(|byte| *byte == 0x5a));
    incoming.reply.send(incoming.bytes.into()).unwrap();
    client.join().unwrap();
    finished(&server);
    assert!(server.disconnected());
    assert!(!server.connected());
    assert!(server.incoming().is_empty());
    assert_eq!(
        server.join_finished().unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    assert!(Client::connect(&endpoint, &token).is_err());
}

struct ReaderJob {
    stop: Arc<OwnedHandle>,
    worker: Option<JoinHandle<io::Result<Vec<u8>>>>,
}
impl Drop for ReaderJob {
    fn drop(&mut self) {
        unsafe {
            SetEvent(raw(&self.stop));
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[test]
fn partial_frame_timeout_and_revocation_complete_owned_overlapped_io() {
    let (endpoint, _) = credentials().unwrap();
    let pipe = new_pipe(&endpoint).unwrap();
    let stop = Arc::new(event().unwrap());
    let worker_stop = Arc::clone(&stop);
    let worker = thread::spawn(move || {
        connect_pipe(&pipe, &worker_stop)?;
        read_frame(
            &pipe,
            &worker_stop,
            MAX_MESSAGE_BYTES,
            Some(Instant::now() + Duration::from_millis(150)),
        )
    });
    let mut reader = ReaderJob {
        stop,
        worker: Some(worker),
    };
    let client = raw_client(&endpoint);
    let client_stop = event().unwrap();
    write_all(&client, &client_stop, &[64], Instant::now() + FRAME_TIMEOUT).unwrap();
    let until = Instant::now() + Duration::from_secs(5);
    while !reader.worker.as_ref().unwrap().is_finished() && Instant::now() < until {
        thread::sleep(Duration::from_millis(1));
    }
    assert!(reader.worker.as_ref().unwrap().is_finished());
    assert_eq!(
        reader
            .worker
            .take()
            .unwrap()
            .join()
            .unwrap()
            .unwrap_err()
            .kind(),
        io::ErrorKind::TimedOut
    );
    assert!(write_all(&client, &client_stop, &[0], Instant::now() + FRAME_TIMEOUT).is_err());

    let mut server = Server::start(|| {}).unwrap();
    let endpoint = server.credentials().0.to_owned();
    let client = raw_client(&endpoint);
    write_all(&client, &client_stop, &[64], Instant::now() + FRAME_TIMEOUT).unwrap();
    server.stop();
    assert!(!server.connected());
    finished(&server);
    server.join_finished().unwrap();
    assert!(server.incoming().is_empty());
}
