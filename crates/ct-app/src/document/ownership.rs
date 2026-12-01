//! Independent editors, generated projects and private recovery directories only.
use super::*;
use std::fs;

fn edit(doc: &mut Document, red: u8) {
    doc.editor
        .apply("Set generated background", |p| {
            p.settings.background[0] = red;
            Ok::<_, ()>(())
        })
        .unwrap();
}

fn listed(directory: &Path) -> Vec<PathBuf> {
    autosave_files_in(&[directory.to_owned()])
}

#[test]
fn active_project_checkpoint_is_not_offered_but_released_or_legacy_files_are() {
    let dir = tempfile::tempdir().unwrap();
    let legacy = dir.path().join("earlier.ctproj");
    let unowned = Project::default();
    unowned.save(&legacy).unwrap();
    let mut writer = Document::new(Project::default(), None);
    edit(&mut writer, 73);
    writer.checkpoint_recovery_in(dir.path()).unwrap();
    let checkpoint = writer.autosave_file.clone();
    assert_ne!(checkpoint, legacy);
    assert_eq!(recover(&checkpoint).unwrap(), *writer.root_project());
    assert_eq!(
        listed(dir.path()),
        std::slice::from_ref(&legacy),
        "live checkpoint must be absent from discovery"
    );

    // Periodic writes replace the published file atomically. The later bytes must
    // stay protected just as the first publication was.
    edit(&mut writer, 91);
    writer.last_autosave -= AUTOSAVE_INTERVAL;
    writer.autosave_if_due();
    let latest = writer.root_project().clone();
    assert_eq!(recover(&checkpoint).unwrap(), latest);
    assert_eq!(listed(dir.path()), std::slice::from_ref(&legacy));
    drop(writer);
    let mut both = vec![checkpoint.clone(), legacy.clone()];
    both.sort();
    assert_eq!(listed(dir.path()), both);
    let mut adopted = Document::from_recovery(&checkpoint).unwrap();
    assert_eq!(adopted.root_project(), &latest);
    assert_eq!(listed(dir.path()), std::slice::from_ref(&legacy));
    adopted.discard_autosave();
    assert!(!checkpoint.exists());
    assert_eq!(listed(dir.path()), std::slice::from_ref(&legacy));
    assert_eq!(recover(&legacy).unwrap(), unowned);
}

#[test]
fn two_overlapping_claims_on_a_legacy_checkpoint_cannot_both_adopt_it() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("legacy.ctproj");
    let mut p = Project::default();
    p.settings.background[0] = 29;
    p.save(&source).unwrap();
    let bytes = fs::read(&source).unwrap();
    assert_eq!(listed(dir.path()), std::slice::from_ref(&source));
    let first = Document::from_recovery(&source).unwrap();
    assert_eq!(first.root_project(), &p);
    assert!(
        Document::from_recovery(&source).is_err(),
        "stale recovery offer must not adopt the active owner's checkpoint"
    );
    assert_eq!(fs::read(&source).unwrap(), bytes);
    drop(first);
    let legacy_again = Document::from_recovery(&source).unwrap();
    assert_eq!(legacy_again.root_project(), &p);
    assert_eq!(fs::read(&source).unwrap(), bytes);
}
