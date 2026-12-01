use super::*;
use std::io::Cursor;
use std::sync::atomic::Ordering;

#[test]
fn stream_copy_rejects_truncated_growth_and_mid_copy_cancel() {
    for (data, size) in [(vec![1, 2], 3), (vec![1, 2, 3], 2)] {
        let result = copy_video(
            &mut Cursor::new(data),
            &mut Vec::new(),
            size,
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert!(matches!(result, Err(HtmlError::Io(_))));
    }
    let cancel = AtomicBool::new(false);
    let data = vec![7; BUFFER_BYTES + 20];
    let mut out = Vec::new();
    let result = copy_video(
        &mut Cursor::new(&data),
        &mut out,
        data.len() as u64,
        &cancel,
        &mut |progress| {
            if matches!(progress, Progress::Packaging { completed_bytes, .. } if completed_bytes > 0)
            {
                cancel.store(true, Ordering::Relaxed);
            }
        },
    );
    assert!(matches!(result, Err(HtmlError::Cancelled)));
    assert_eq!(
        out.len(),
        BUFFER_BYTES,
        "copy stops at its bounded next check"
    );
}

#[test]
fn archive_writer_propagates_a_real_write_failure() {
    struct Fail;
    impl Write for Fail {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::WriteZero.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    impl Seek for Fail {
        fn seek(&mut self, _: io::SeekFrom) -> io::Result<u64> {
            Ok(0)
        }
    }
    let directory = tempfile::tempdir().unwrap();
    let video = directory.path().join("generated.mp4");
    std::fs::write(&video, [1, 2, 3]).unwrap();
    let result = write(
        &mut Fail,
        &Documents {
            html: "generated".into(),
            training: false,
            scorm: None,
        },
        &video,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    assert!(result.is_err());
}
