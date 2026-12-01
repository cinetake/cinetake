use super::*;

#[test]
fn rapid_documents_never_share_an_autosave_identity() {
    let mut names = std::collections::HashSet::new();
    for _ in 0..1000 {
        let document = Document::new(Project::default(), None);
        assert!(
            names.insert(document.autosave_file),
            "independent documents cannot replace each other's crash checkpoint"
        );
    }
}

fn demanded_checkpoint_for(stem: &str) {
    let temp = tempfile::tempdir().unwrap();
    // Canonicalization gives Windows a verbatim path. Test the file-system
    // component itself, independently of legacy total-path parsing rules.
    let root = temp.path().canonicalize().unwrap();
    let original = root.join(format!("{stem}.ctproj"));
    let original_bytes = Project::default().to_json(Some(&root)).unwrap();
    std::fs::write(&original, &original_bytes).unwrap();
    let mut doc = Document::open(&original).expect("the user's project name is valid");
    assert!(!doc.is_dirty());
    let checkpoints = root.join("generated-recovery");
    let file = checkpoints.join(doc.autosave_file.file_name().unwrap());
    doc.autosave_file = file.clone(); // Preserve the actual application's generated basename.

    let edit = |doc: &mut Document, value| {
        doc.editor
            .apply("Generated edit", |p| {
                p.settings.background[0] = value;
                Ok::<_, ()>(())
            })
            .unwrap();
    };
    edit(&mut doc, 33);
    let first = doc.root_project().clone();
    let undo = doc.editor.undo_id();
    doc.last_autosave -= AUTOSAVE_INTERVAL;
    doc.autosave_if_due();
    assert!(
        file.is_file(),
        "the scheduled autosave must publish for this valid project filename"
    );
    assert_eq!(recover(&file).unwrap(), first);
    assert_eq!(doc.editor.undo_id(), undo);

    edit(&mut doc, 119);
    let latest = doc.root_project().clone();
    let after = doc.editor.undo_id();
    doc.checkpoint_recovery_in(&checkpoints)
        .expect("the explicit checkpoint uses the same valid identity");
    assert_eq!(doc.autosave_file, file);
    assert_eq!(recover(&file).unwrap(), latest);
    assert!(doc.is_dirty() && doc.editor.undo_id() == after);
    assert!(doc.editor.undo());
    assert_eq!(doc.root_project(), &first);
    assert!(doc.editor.redo());
    assert_eq!(doc.root_project(), &latest);
    assert!(autosave_files_in(std::slice::from_ref(&checkpoints)).is_empty());
    drop(doc);

    assert_eq!(
        autosave_files_in(std::slice::from_ref(&checkpoints)),
        std::slice::from_ref(&file)
    );
    let mut adopted = Document::from_recovery(&file).unwrap();
    assert!(adopted.is_dirty());
    assert_eq!(adopted.root_project(), &latest);
    adopted
        .save_as(&file)
        .expect("in-place promotion must support the same checkpoint basename");
    drop(adopted);
    assert!(autosave_files_in(&[checkpoints]).is_empty());
    assert_eq!(Document::open(&file).unwrap().root_project(), &latest);
    assert_eq!(std::fs::read(&original).unwrap(), original_bytes.as_bytes());
}

#[test]
fn near_limit_ascii_project_survives_both_checkpoints_and_promotion() {
    demanded_checkpoint_for(&"a".repeat(247));
}

#[test]
fn near_limit_unicode_project_survives_both_checkpoints_and_promotion() {
    demanded_checkpoint_for(&format!("{}{}", "u".repeat(240), "ä猫"));
}

fn portable_prefix_and_serial(stem: &str) -> (String, u64) {
    let path = PathBuf::from(format!("{stem}.ctproj"));
    let name = recovery::fresh_checkpoint_path(Some(&path));
    let encoded = name.file_name().unwrap().to_str().unwrap();
    assert!(
        encoded.len() <= 255,
        "generated component must fit a 255-byte filesystem"
    );
    assert!(
        encoded.encode_utf16().count() <= 255,
        "generated component must fit a Windows filename"
    );
    let (prefix_and_stamp, serial) = encoded
        .strip_suffix(".ctproj")
        .unwrap()
        .rsplit_once('-')
        .unwrap();
    let (prefix_and_stamp, pid) = prefix_and_stamp.rsplit_once('-').unwrap();
    let (prefix, stamp) = prefix_and_stamp.rsplit_once('-').unwrap();
    assert_eq!(pid.parse::<u32>().unwrap(), std::process::id());
    assert!(stamp.parse::<u128>().is_ok());
    assert!(!prefix.is_empty() && stem.starts_with(prefix));
    (prefix.to_owned(), serial.parse::<u64>().unwrap())
}

#[test]
fn short_unicode_names_keep_the_complete_stem_and_unique_identity_suffix() {
    let stem = "Kurs-Überblick-講義";
    let (prefix, serial) = portable_prefix_and_serial(stem);
    let (other, later) = portable_prefix_and_serial(stem);
    assert_eq!(prefix, stem);
    assert_eq!(other, stem);
    assert_ne!(serial, later);
}

#[test]
fn multibyte_checkpoint_names_fit_portable_limits_even_when_the_native_name_is_short() {
    // Valid as an input on both a 255-byte and a 255-UTF-16-unit filesystem.
    // Counting characters alone would generate a nonportable checkpoint.
    let long = "猫".repeat(81);
    let (prefix, serial) = portable_prefix_and_serial(&long);
    let (other, later) = portable_prefix_and_serial(&long);
    assert!(long.starts_with(&prefix) && long.starts_with(&other));
    assert_ne!(serial, later, "distinct serials survive truncation");
}

#[cfg(any(windows, unix))]
#[test]
fn checkpoint_through_directory_alias_keeps_the_published_file() {
    let temporary = tempfile::tempdir().unwrap();
    let original = temporary.path().join("original");
    let alias = temporary.path().join("alias");
    std::fs::create_dir(&original).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&original, &alias).unwrap();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let script = temporary.path().join("junction.ps1");
        std::fs::write(&script, b"param([string]$Link,[string]$Target)\n$ErrorActionPreference='Stop'\nNew-Item -ItemType Junction -Path $Link -Value $Target | Out-Null\n").unwrap();
        let result = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(script)
            .arg(&alias)
            .arg(&original)
            .creation_flags(0x08000000)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "junction fixture: {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    let mut document = Document::new(Project::default(), None);
    document.autosave_file = original.join("recording.ctproj");
    document
        .editor
        .apply("Place recording", |project| -> Result<(), ()> {
            project.timeline.add_track(0);
            Ok(())
        })
        .unwrap();
    document.checkpoint_recovery_in(&original).unwrap();
    document.checkpoint_recovery_in(&alias).unwrap();
    assert!(
        document.autosave_file.is_file(),
        "successful checkpoint must still exist after an equivalent path spelling"
    );
    assert_eq!(
        recover(&document.autosave_file).unwrap(),
        *document.root_project()
    );
    assert!(original.join("recording.ctproj").is_file());
}
