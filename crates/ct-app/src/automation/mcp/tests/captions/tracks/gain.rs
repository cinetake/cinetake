//! Real inspect output reads saved gain without model validation or source I/O.
use super::*;
use crate::automation::protocol::TrackGain;

fn gain_read(
    fixture: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: &Request,
) -> Reply {
    let bits: Vec<_> = fixture
        .app
        .root_project()
        .timeline
        .tracks
        .iter()
        .map(|track| track.volume.to_bits())
        .collect();
    let reply = super::exchange(fixture, send, replies, request);
    assert_eq!(
        fixture
            .app
            .root_project()
            .timeline
            .tracks
            .iter()
            .map(|track| track.volume.to_bits())
            .collect::<Vec<_>>(),
        bits,
        "each read must preserve even the stored signed-zero bit"
    );
    reply
}

#[test]
fn actual_mcp_track_gain_pages_retry_raw_observation_and_history_are_read_only() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    fixture.app.doc.editor.apply_untracked(|project| {
        project.timeline.add_track(1);
        project.timeline.add_track(2);
        let tracks = &mut project.timeline.tracks;
        tracks[0].id = TrackId(9_007_199_254_740_993);
        tracks[0].volume = 0.75;
        tracks[1].volume = -0.0;
        tracks[1].locked = true;
        tracks[2].volume = f32::NEG_INFINITY;
        tracks[2].hidden = true;
        tracks[2].muted = true;
    });
    fixture.app.set_selection(vec![fixture.clip]);
    fixture.app.state.playhead = Time(19);
    fixture.app.state.timeline.range = Some((Time(5), Time(17)));
    // Deliberately raw saved metadata, including a nonfinite value that ordinary
    // model edits would refuse. This is an observation, not a gain-write proof.
    let original = fixture.app.root_project().clone();
    let bits: Vec<_> = original
        .timeline
        .tracks
        .iter()
        .map(|track| track.volume.to_bits())
        .collect();
    fixture
        .app
        .reopen_live_edit(None, "Gain inspection cannot finish human typing");
    let (pipe, token) = fixture.credentials();
    let (send, input) = mpsc::sync_channel(1);
    let (output, replies) = mpsc::channel();
    let (done, completion) = mpsc::channel();
    fixture.own_worker(thread::spawn(move || {
        let result = (|| -> io::Result<()> {
            let mut client = Client::connect(&pipe, &token)?;
            serve(
                Input {
                    lines: input,
                    current: Cursor::new(Vec::new()),
                },
                Output {
                    line: Vec::new(),
                    replies: output,
                },
                |request| client.exchange(request),
            )
        })();
        let _ = done.send(result);
    }));
    send.send(lines(&ready())).unwrap();
    assert_eq!(
        answer(&mut fixture, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 1,
    };
    let root = gain_read(&mut fixture, &send, &replies, &inspect);
    assert!(bootstrap(&root).busy);
    let current = bootstrap(&root).document.clone();
    let mut tracks = request(2);
    tracks.document = Some(current.clone());
    tracks.command = Command::InspectTracks {
        offset: U64(0),
        limit: 2,
    };
    let first = gain_read(&mut fixture, &send, &replies, &tracks);
    assert_eq!(page(&first).track_count, U64(3));
    assert_eq!(page(&first).next_offset, Some(U64(2)));
    assert_eq!(page(&first).tracks[0].id, U64(9_007_199_254_740_993));
    assert_eq!(
        serde_json::to_value(&page(&first).tracks[0].gain).unwrap(),
        json!({"state":"finite","linear_gain":"0.75"})
    );
    assert_eq!(
        serde_json::to_value(&page(&first).tracks[1].gain).unwrap(),
        json!({"state":"finite","linear_gain":"-0"})
    );
    assert!(page(&first).tracks[1].locked);
    let mut tail = tracks.clone();
    tail.sequence = U64(3);
    tail.command = Command::InspectTracks {
        offset: U64(2),
        limit: 2,
    };
    let tail = gain_read(&mut fixture, &send, &replies, &tail);
    assert_eq!(page(&tail).tracks.len(), 1);
    assert_eq!(page(&tail).tracks[0].gain, Some(TrackGain::Invalid {}));
    assert!(page(&tail).tracks[0].hidden && page(&tail).tracks[0].muted);
    assert_eq!(page(&tail).next_offset, None);
    assert_eq!(fixture.app.root_project(), &original);
    assert_eq!(
        fixture
            .app
            .root_project()
            .timeline
            .tracks
            .iter()
            .map(|track| track.volume.to_bits())
            .collect::<Vec<_>>(),
        bits
    );
    assert!(fixture.app.has_open_live_edit());
    // A generated raw observation changes revision while the old receipt stays
    // its original bounded page. No successful ordinary editing is claimed.
    fixture
        .app
        .doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[0].volume = -1.25);
    assert_eq!(gain_read(&mut fixture, &send, &replies, &tracks), first);
    let mut stale = tracks.clone();
    stale.sequence = U64(4);
    assert_eq!(
        gain_read(&mut fixture, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    inspect.sequence = U64(5);
    let updated = gain_read(&mut fixture, &send, &replies, &inspect);
    tracks.sequence = U64(6);
    tracks.document = Some(bootstrap(&updated).document.clone());
    let updated = gain_read(&mut fixture, &send, &replies, &tracks);
    assert_eq!(
        serde_json::to_value(&page(&updated).tracks[0].gain).unwrap(),
        json!({"state":"finite","linear_gain":"-1.25"})
    );
    assert!(fixture.app.has_open_live_edit());
    assert_eq!(
        fixture.app.root_project().timeline.tracks[0]
            .volume
            .to_bits(),
        (-1.25_f32).to_bits()
    );
    fixture.app.finish_live_edit();
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
