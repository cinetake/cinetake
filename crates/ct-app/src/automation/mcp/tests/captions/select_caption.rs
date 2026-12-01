//! Caption selection is a UI-only command over the actual authenticated MCP route.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{DocumentRef, SelectionCaption};
use ct_model::captions::CaptionId;

fn select(sequence: &mut u64, document: &DocumentRef, caption: SelectionCaption) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = Some(document.clone());
    req.command = Command::SelectCaption { caption };
    req
}
fn selected(reply: &Reply, caption: SelectionCaption, changed: bool) -> DocumentRef {
    let Outcome::CaptionSelected {
        document,
        caption: actual,
        changed: actual_changed,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("actual caption-selection result expected");
    };
    assert_eq!(*actual, caption);
    assert_eq!(*actual_changed, changed);
    document.clone()
}
fn preserved(f: &Fixture) -> Value {
    json!({
        "project": f.app.root_project(),
        "revision": f.app.doc.editor.revision(),
        "epoch": f.app.doc.editor.identity_epoch(),
        "undo": f.app.doc.editor.undo_id(),
        "redo": f.app.doc.editor.redo_id(),
        "dirty": f.app.doc.is_dirty(),
        "clips": f.app.state.selection,
        "playhead": f.app.state.playhead,
        "player": f.app.player.position(),
        "playing": f.app.player.is_playing(),
        "range": f.app.state.timeline.range,
        "settings": f.app.settings,
        "tool": format!("{:?}", f.app.state.active_tool),
    })
}

#[test]
fn actual_mcp_select_caption_inspect_noop_clear_retry_and_dangling_clear_preserve_editor() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let cue = f
        .app
        .edit("Generated caption selection", |project| {
            Ok(project.timeline.captions.add(
                Time::from_millis(700),
                Time::from_millis(1400),
                "Literal caption <selection> & Unicode \u{754c}".into(),
            ))
        })
        .unwrap();
    f.app.set_selection(vec![f.clip]);
    let position = Time::from_millis(333) + Time(7);
    f.app.state.playhead = position;
    f.app.player.seek(position);
    f.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(1800)));
    crate::ui::captions::select(&mut f.app, None);
    let before = preserved(&f);
    let project = f.app.root_project().clone();
    let (pipe, token) = f.credentials();
    let (send, input) = mpsc::sync_channel(1);
    let (output, replies) = mpsc::channel();
    let (done, completion) = mpsc::channel();
    f.own_worker(thread::spawn(move || {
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
        answer(&mut f, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    let mut sequence = 1;
    let initial = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    assert_eq!(
        initial.selection.as_ref().unwrap().caption,
        SelectionCaption::None
    );
    let wanted = SelectionCaption::Id(U64(cue.0));
    let set = select(&mut sequence, &initial.document, wanted);
    let set_reply = exchange(&mut f, &send, &replies, &set);
    let document = selected(&set_reply, wanted, true);
    assert_eq!(f.app.state.timeline.captions.selected, Some(cue));
    assert_eq!(
        preserved(&f),
        before,
        "select must not seek or activate a tool"
    );
    let page = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    assert_eq!(page.document, document);
    assert_eq!(page.selected_clips, vec![U64(f.clip.0)]);
    assert_eq!(page.selection.as_ref().unwrap().clip_count, U64(1));
    assert_eq!(page.selection.as_ref().unwrap().caption, wanted);
    let noop = select(&mut sequence, &page.document, wanted);
    let document = selected(&exchange(&mut f, &send, &replies, &noop), wanted, false);
    assert_eq!(preserved(&f), before);
    let clear = select(&mut sequence, &document, SelectionCaption::None);
    let document = selected(
        &exchange(&mut f, &send, &replies, &clear),
        SelectionCaption::None,
        true,
    );
    assert_eq!(f.app.state.timeline.captions.selected, None);
    assert_eq!(
        exchange(&mut f, &send, &replies, &set),
        set_reply,
        "an old exact SelectCaption retry returns its receipt without reviving selection"
    );
    assert_eq!(f.app.state.timeline.captions.selected, None);
    let page = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    assert_eq!(page.document, document);
    assert_eq!(
        page.selection.as_ref().unwrap().caption,
        SelectionCaption::None
    );
    // Inspect observes raw UI metadata. Clear can recover a dangling old selection
    // without resolving it to a different cue or editing the caption track.
    let dangling = CaptionId(u64::MAX);
    f.app.state.timeline.captions.selected = Some(dangling);
    let page = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    assert_eq!(
        page.selection.as_ref().unwrap().caption,
        SelectionCaption::Id(U64(dangling.0))
    );
    let recovery = select(&mut sequence, &page.document, SelectionCaption::None);
    let document = selected(
        &exchange(&mut f, &send, &replies, &recovery),
        SelectionCaption::None,
        true,
    );
    let noop = select(&mut sequence, &document, SelectionCaption::None);
    selected(
        &exchange(&mut f, &send, &replies, &noop),
        SelectionCaption::None,
        false,
    );
    let page = fresh(&mut f, &send, &replies, sequence);
    assert_eq!(
        page.selection.as_ref().unwrap().caption,
        SelectionCaption::None
    );
    assert_eq!(page.selected_clips, vec![U64(f.clip.0)]);
    assert_eq!(f.app.root_project(), &project);
    assert_eq!(preserved(&f), before);
    assert_eq!(f.app.state.timeline.captions.selected, None);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
