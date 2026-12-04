use super::*;

fn manifest(version: &str, url: &str) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({"version": version, "release_url": url})).unwrap()
}

#[test]
fn orders_release_versions_and_ignores_build_metadata() {
    let url = "https://releases.example.com/cinetake/v0.1.0";
    let stable = manifest("0.1.0", url);
    assert_eq!(
        read_release(&stable, "0.1.0-rc.9"),
        Ok(Some(Release {
            version: "0.1.0".into(),
            url: url.into()
        }))
    );
    assert_eq!(read_release(&stable, "0.1.0"), Ok(None));
    assert_eq!(read_release(&stable, "0.2.0"), Ok(None));
    assert_eq!(
        read_release(&manifest("0.1.0+build.3", url), "0.1.0+build.2"),
        Ok(None)
    );

    let preview = manifest("0.2.0-rc.10", url);
    assert!(read_release(&preview, "0.2.0-rc.9").unwrap().is_some());
    assert_eq!(read_release(&preview, "0.1.0"), Ok(None));
}

#[test]
fn refuses_invalid_response_and_non_https_links() {
    assert_eq!(read_release(b"<html>", "0.1.0"), Err(Failure::CheckFailed));
    for url in [
        "http://updates.example.com/release",
        "https://publisher.example@untrusted.example/release",
        "https://publisher.example\\@untrusted.example/release",
        "https://publisher.example:123/release",
        "file:///release.exe",
        "https://updates.example.com/release\n",
    ] {
        assert_eq!(
            read_release(&manifest("0.2.0", url), "0.1.0"),
            Err(Failure::CheckFailed),
            "{url:?}"
        );
    }
    assert_eq!(
        read_release(&manifest("latest", "https://updates.example.com/"), "0.1.0"),
        Err(Failure::CheckFailed)
    );
}

#[test]
fn manual_check_takes_over_pending_automatic_check() {
    let (sender, receiver) = crossbeam_channel::bounded(1);
    let mut state = State {
        pending: Some(receiver),
        attempted: true,
        ..Default::default()
    };
    state.check_manually(&Context::default());
    assert!(state.open);
    sender.send(Ok(None)).unwrap();
    assert!(state.poll().is_none());
    assert_eq!(state.result, Some(Ok(None)));
    assert!(state.pending.is_none());
}

#[cfg(windows)]
#[test]
fn winhttp_checks_feed_and_refuses_oversize_and_redirect() {
    use crate::win_http::Url;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::time::{Duration, Instant};

    fn fetch_fixture(status: &str, extra_header: &str, body: Vec<u8>) -> std::io::Result<Vec<u8>> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = Url::parse(&format!(
            "http://{}/windows.json",
            listener.local_addr().unwrap()
        ))
        .unwrap();
        let headers = format!(
            "HTTP/1.1 {status}\r\n{extra_header}Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let server = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(8);
            let mut socket = loop {
                match listener.accept() {
                    Ok((socket, _)) => break socket,
                    Err(error)
                        if error.kind() == std::io::ErrorKind::WouldBlock
                            && Instant::now() < deadline =>
                    {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(error) => panic!("waiting for update request: {error}"),
                }
            };
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            socket
                .set_write_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut request = BufReader::new(&socket);
            let mut line = String::new();
            assert_ne!(request.read_line(&mut line).unwrap(), 0);
            assert_eq!(line, "GET /windows.json HTTP/1.1\r\n");
            loop {
                line.clear();
                assert_ne!(request.read_line(&mut line).unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                assert_request_header_is_anonymous(&line);
            }
            let _ = socket
                .write_all(headers.as_bytes())
                .and_then(|_| socket.write_all(&body));
        });
        let result = fetch_manifest(&url);
        server.join().unwrap();
        result
    }

    let body = manifest("0.2.0", "https://release.example.com/cinetake/0.2.0");
    let fetched = fetch_fixture("200 OK", "", body.clone()).unwrap();
    assert_eq!(fetched, body);
    assert!(read_release(&fetched, "0.1.0").unwrap().is_some());
    assert!(fetch_fixture("200 OK", "", vec![b' '; 8193]).is_err());

    // A redirect to this same listener must not be followed: after one response
    // it closes, so only the direct HTTP status error is acceptable.
    let redirect = fetch_fixture("302 Found", "Location: /elsewhere\r\n", Vec::new());
    assert_eq!(
        redirect.unwrap_err().to_string(),
        "update feed returned a non-200 response"
    );
}

/// The request carries no identifying data: no cookies, credentials, language,
/// referrer, product version or system details. Only these headers may appear.
#[cfg(windows)]
fn assert_request_header_is_anonymous(line: &str) {
    let (name, value) = line.trim_end().split_once(':').expect("header line");
    let value = value.trim();
    match name.to_ascii_lowercase().as_str() {
        "host" => assert!(value.starts_with("127.0.0.1:"), "{line:?}"),
        "user-agent" => assert_eq!(value, "Cinetake-Updater/1"),
        "accept" => assert_eq!(value, "application/json"),
        "accept-encoding" => assert_eq!(value, "identity"),
        "connection" => assert_eq!(value.to_ascii_lowercase(), "keep-alive"),
        _ => panic!("unexpected request header {line:?}"),
    }
}

/// Waits for the worker of a started check; returns the notice it raised.
#[cfg(windows)]
fn finish(state: &mut State) -> Option<String> {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let notice = state.poll().map(str::to_owned);
        if state.pending.is_none() {
            return notice;
        }
        assert!(
            std::time::Instant::now() < until,
            "update check must finish"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn build_without_feed_reports_the_missing_source_and_never_checks_automatically() {
    if configured() {
        return; // a release build with an embedded feed
    }
    let ctx = Context::default();
    let mut state = State::default();
    state.check_automatically(&ctx);
    assert!(!state.attempted && state.pending.is_none() && state.result.is_none());
    state.check_manually(&ctx);
    assert!(state.open && state.pending.is_none());
    assert_eq!(state.result, Some(Err(Failure::Unconfigured)));
}

#[cfg(windows)]
#[test]
fn unreachable_feed_fails_quietly_without_network() {
    const UNRESOLVABLE: &str = "https://updates.cinetake-feed.invalid/windows.json";
    // `.invalid` never resolves (RFC 6761); nothing listens on a closed loopback port.
    let closed = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let closed_url = format!("http://127.0.0.1:{closed}/windows.json");
    assert!(fetch_manifest(&crate::win_http::Url::parse(&closed_url).unwrap()).is_err());
    assert_eq!(check(UNRESOLVABLE), Err(Failure::CheckFailed));
    // A malformed embedded feed is reported as a missing source, not fetched.
    assert_eq!(
        check("http://updates.example.com/feed.json"),
        Err(Failure::Unconfigured)
    );

    let ctx = Context::default();
    // Automatic: no notice and no dialog when the check fails.
    let mut automatic = State {
        notify: true,
        ..Default::default()
    };
    automatic.start_from(&ctx, Some(UNRESOLVABLE));
    assert_eq!(finish(&mut automatic), None);
    assert!(!automatic.open);
    assert_eq!(automatic.result, Some(Err(Failure::CheckFailed)));

    // Manual: the open dialog shows the failure; a retry shows progress again.
    let mut manual = State {
        open: true,
        ..Default::default()
    };
    manual.start_from(&ctx, Some(UNRESOLVABLE));
    assert_eq!(finish(&mut manual), None);
    assert!(manual.open);
    assert_eq!(manual.result, Some(Err(Failure::CheckFailed)));
    manual.start_from(&ctx, Some(UNRESOLVABLE));
    assert_eq!(manual.result, None);
    finish(&mut manual);
    assert_eq!(manual.result, Some(Err(Failure::CheckFailed)));
}

#[test]
fn update_messages_exist_in_core_locales() {
    use ct_i18n::{Language, Translator, Value};
    let plain = [
        "action-check-for-updates",
        "prefs-auto-check-updates",
        "updates-checking",
        "updates-open-release",
        "updates-current",
        "updates-unconfigured",
        "updates-failed",
    ];
    let with_version = ["updates-available", "updates-available-notice"];
    let mut seen = std::collections::BTreeSet::new();
    for language in [Language::English, Language::German, Language::Russian] {
        let ids = ct_i18n::message_ids(language);
        let translator = Translator::new(language);
        for id in plain.iter().chain(&with_version) {
            assert!(ids.contains(*id), "{} lacks {id}", language.code());
        }
        for id in plain {
            let text = translator.format(id, None);
            assert!(
                !text.is_empty() && text != id && !text.contains('{'),
                "{id}: {text}"
            );
            assert!(seen.insert(text), "{} repeats a text", language.code());
        }
        for id in with_version {
            let text = translator.format_args(id, &[("version", Value::from("9.8.7"))]);
            assert!(
                text.contains("9.8.7") && !text.contains('{'),
                "{id}: {text}"
            );
        }
        // The notice names the menu entry with its translated label.
        let notice = translator.format_args(
            "updates-available-notice",
            &[("version", Value::from("9.8.7"))],
        );
        for label in ["menu-help", "action-check-for-updates"] {
            let label = translator.format(label, None);
            assert!(notice.contains(&label), "{notice} lacks {label}");
        }
    }
}
