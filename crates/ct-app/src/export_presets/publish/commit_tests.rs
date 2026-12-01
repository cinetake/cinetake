use super::*;
use std::fs;

const ENCODED: &[u8] = b"complete encoded output";
const ORIGINAL: &[u8] = b"original destination";

fn stage(directory: &Path) -> TempPath {
    let path = tempfile::Builder::new()
        .prefix(".ct-export-")
        .tempfile_in(directory)
        .unwrap()
        .into_temp_path();
    fs::write(&path, ENCODED).unwrap();
    path
}

#[test]
fn cancellation_during_successful_flush_refuses_publication_and_discards_staging() {
    let directory = tempfile::tempdir().unwrap();
    let output = directory.path().join("output.wav");
    let staging = stage(directory.path());
    let cancel = AtomicBool::new(false);

    let error = flush_and_publish(staging, &output, &cancel, |file| {
        file.sync_all()?;
        cancel.store(true, Ordering::Relaxed);
        Ok(())
    })
    .unwrap_err();
    assert!(ct_i18n::Language::ALL.into_iter().any(|language| {
        ct_i18n::Translator::new(language).format("batch-cancelled", None) == error
    }));
    assert!(!output.exists());
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
}

#[test]
fn successful_flush_publishes_unless_the_destination_appeared_in_the_meantime() {
    for competing_file in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let output = directory.path().join("output.wav");
        let staging = stage(directory.path());
        let cancel = AtomicBool::new(false);

        let result = flush_and_publish(staging, &output, &cancel, |file| {
            file.sync_all()?;
            if competing_file {
                fs::write(&output, ORIGINAL)?;
            }
            Ok(())
        });
        if competing_file {
            assert!(result.is_err());
            assert_eq!(fs::read(&output).unwrap(), ORIGINAL);
        } else {
            result.unwrap();
            assert_eq!(fs::read(&output).unwrap(), ENCODED);
        }
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }
}
