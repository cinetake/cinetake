//! Bounded history/save stress with a content oracle, independent of state IDs.
//!
//! A different edit path may conservatively remain dirty despite identical bytes.
//! A false-clean result is never valid. Explicit savepoint round trips below also
//! require clean status, without reconstructing Editor's identity bookkeeping.

use ct_model::{Editor, Project};

struct Oracle {
    saved: Project,
    previous: Project,
    revision: u64,
}

impl Oracle {
    fn new(editor: &Editor) -> Self {
        Self {
            saved: editor.project().clone(),
            previous: editor.project().clone(),
            revision: 0,
        }
    }

    fn save(&mut self, editor: &mut Editor) {
        editor.mark_saved();
        self.saved = editor.project().clone();
        assert!(!editor.is_dirty());
    }

    fn check(&mut self, editor: &Editor, seed: u64, step: usize, operation: &str) {
        assert!(
            editor.revision() >= self.revision,
            "revision rewound: {seed}/{step}/{operation}"
        );
        if editor.project() != &self.previous {
            assert!(
                editor.revision() > self.revision,
                "content changed without invalidation: {seed}/{step}/{operation}"
            );
        }
        if !editor.is_dirty() {
            assert_eq!(
                editor.project(),
                &self.saved,
                "false clean: {seed}/{step}/{operation}"
            );
        }
        self.previous = editor.project().clone();
        self.revision = editor.revision();
    }
}

fn random(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

fn next_color(serial: &mut u32) -> [u8; 4] {
    *serial += 1;
    assert!(*serial < 0x0100_0000);
    [
        *serial as u8,
        (*serial >> 8) as u8,
        (*serial >> 16) as u8,
        255,
    ]
}

fn edit(editor: &mut Editor, serial: &mut u32) {
    let color = next_color(serial);
    editor
        .apply("Unique color", |project| {
            project.settings.background = color;
            Ok::<_, ()>(())
        })
        .unwrap();
}

fn live(editor: &mut Editor, serial: &mut u32) {
    let color = next_color(serial);
    editor.apply_untracked(|project| project.settings.background = color);
}

#[test]
fn seeded_mixed_history_never_reports_unsaved_content_as_clean() {
    let mut coverage = [0_usize; 12];
    let mut branches = 0;
    let mut reopened = 0;
    for seed in 1..=16_u64 {
        let mut rng = seed * 0x9E37_79B9;
        let mut serial = 0;
        let mut editor = Editor::new(Project::default());
        let mut oracle = Oracle::new(&editor);
        // IDs are opaque handles observed from the real editor, never an oracle
        // for state identity. Old/deleted handles exercise reopen's fallback.
        let mut observed_steps = Vec::new();
        for step in 0..600 {
            let operation = (random(&mut rng) % coverage.len() as u64) as usize;
            coverage[operation] += 1;
            match operation {
                0 => {
                    branches += usize::from(editor.can_redo());
                    edit(&mut editor, &mut serial);
                }
                1 => oracle.save(&mut editor),
                2 => {
                    editor.undo();
                }
                3 => {
                    editor.redo();
                }
                4 => {
                    let before = editor.project().clone();
                    let revision = editor.revision();
                    let dirty = editor.is_dirty();
                    let undo = editor.undo_id();
                    let redo = editor.redo_id();
                    editor.apply("No-op", |_| Ok::<_, ()>(())).unwrap();
                    let failed = editor.apply("Failed", |project| {
                        project.settings.background = next_color(&mut serial);
                        Err::<(), _>("expected failure")
                    });
                    assert_eq!(failed, Err("expected failure"));
                    assert_eq!(editor.project(), &before);
                    assert_eq!(editor.revision(), revision);
                    assert_eq!(editor.is_dirty(), dirty);
                    assert_eq!((editor.undo_id(), editor.redo_id()), (undo, redo));
                }
                5..=8 => {
                    let gesture = if operation >= 7 {
                        reopened += 1;
                        let since = if observed_steps.is_empty()
                            || random(&mut rng).is_multiple_of(3)
                        {
                            None
                        } else {
                            Some(observed_steps[(random(&mut rng) as usize) % observed_steps.len()])
                        };
                        editor.reopen_gesture(since, "Reopened gesture")
                    } else {
                        editor.begin_gesture("Live gesture")
                    };
                    let before = gesture.before().clone();
                    for _ in 0..(random(&mut rng) % 5 + 1) {
                        live(&mut editor, &mut serial);
                        oracle.check(&editor, seed, step, "live edit");
                        if random(&mut rng).is_multiple_of(3) {
                            oracle.save(&mut editor);
                        }
                    }
                    if random(&mut rng) & 1 == 0 {
                        editor.apply_untracked(|project| *project = before);
                        oracle.check(&editor, seed, step, "return to gesture start");
                        if random(&mut rng) & 1 == 0 {
                            oracle.save(&mut editor);
                        }
                    }
                    if operation.is_multiple_of(2) {
                        editor.cancel_gesture(gesture);
                    } else {
                        editor.end_gesture(gesture);
                    }
                }
                9 => {
                    oracle.save(&mut editor);
                    edit(&mut editor, &mut serial);
                    oracle.check(&editor, seed, step, "edit after save");
                    assert!(editor.undo());
                    assert_eq!(editor.project(), &oracle.saved);
                    assert!(!editor.is_dirty(), "Undo must restore the saved endpoint");
                    oracle.check(&editor, seed, step, "undo to saved endpoint");
                    assert!(editor.redo());
                    assert!(editor.is_dirty());
                }
                10 => {
                    edit(&mut editor, &mut serial);
                    oracle.save(&mut editor);
                    oracle.check(&editor, seed, step, "save edited endpoint");
                    assert!(editor.undo());
                    assert!(editor.is_dirty());
                    oracle.check(&editor, seed, step, "undo saved edit");
                    assert!(editor.redo());
                    assert_eq!(editor.project(), &oracle.saved);
                    assert!(!editor.is_dirty(), "Redo must restore the saved endpoint");
                }
                11 => {
                    // Preserve an existing redo branch across a returned saved
                    // alias. This checks interactions of both history features.
                    edit(&mut editor, &mut serial);
                    assert!(editor.undo());
                    oracle.check(&editor, seed, step, "prepare redo branch");
                    let redo = editor.redo_id();
                    let gesture = editor.begin_gesture("Returned alias with redo");
                    let before = gesture.before().clone();
                    live(&mut editor, &mut serial);
                    oracle.check(&editor, seed, step, "alias outward edit");
                    editor.apply_untracked(|project| *project = before);
                    oracle.save(&mut editor);
                    oracle.check(&editor, seed, step, "save returned alias");
                    if random(&mut rng) & 1 == 0 {
                        editor.end_gesture(gesture);
                    } else {
                        editor.cancel_gesture(gesture);
                    }
                    assert!(!editor.is_dirty());
                    assert_eq!(editor.redo_id(), redo);
                    oracle.check(&editor, seed, step, "finish returned alias");
                    assert!(editor.redo());
                    assert!(editor.is_dirty());
                    oracle.check(&editor, seed, step, "redo from canonical alias");
                    assert!(editor.undo());
                    assert_eq!(editor.project(), &oracle.saved);
                    assert!(!editor.is_dirty());
                }
                _ => unreachable!(),
            }
            oracle.check(&editor, seed, step, "completed operation");
            if let Some(id) = editor.undo_id() {
                observed_steps.push(id);
            }
        }
    }
    assert!(
        coverage.into_iter().all(|count| count >= 200),
        "every operation must be exercised: {coverage:?}"
    );
    assert!(
        branches >= 20,
        "new edits must abandon existing redo branches"
    );
    assert!(reopened >= 200);
}
