use super::*;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

fn directory(label: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "ct-g8-restricted-{label}-{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
        NEXT.fetch_add(1, Ordering::Relaxed),
    ));
    fs::create_dir(&path).unwrap();
    // The process registry deliberately pins successful fixtures until exit.
    // Keep only these small owned inputs; no user paths or devices are involved.
    eprintln!("RETAINED_GENERATED_TEST_ARTIFACTS={}", path.display());
    path
}

fn wav(path: &Path) {
    let samples: Vec<i16> = (0..1600).map(|n| ((n % 17) * 100 - 800) as i16).collect();
    let len = samples.len() as u32 * 2;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    bytes.extend_from_slice(&16000u32.to_le_bytes());
    bytes.extend_from_slice(&32000u32.to_le_bytes());
    bytes.extend_from_slice(&[2, 0, 16, 0]);
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&len.to_le_bytes());
    for value in samples {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    fs::write(path, bytes).unwrap();
}

#[test]
fn registered_primary_wav_keeps_independent_cursors_and_process_pins() {
    let dir = directory("wav");
    let path = dir.join("source.wav");
    wav(&path);
    let original = fs::read(&path).unwrap();
    let ordinary = crate::probe(&path).unwrap();
    let lease = LocalInputLease::register(std::slice::from_ref(&path)).unwrap();
    assert_eq!(lease.probe(&path).unwrap(), ordinary);
    let file = windows::lookup(&path).unwrap().unwrap();
    let mut a = FileCursor {
        file: Arc::clone(&file),
        position: 0,
    };
    let mut b = FileCursor { file, position: 0 };
    let mut head = [0; 4];
    a.read_exact(&mut head).unwrap();
    assert_eq!(&head, b"RIFF");
    b.seek(SeekFrom::Start(8)).unwrap();
    b.read_exact(&mut head).unwrap();
    assert_eq!(&head, b"WAVE");
    a.read_exact(&mut head).unwrap();
    assert_eq!(head, original[4..8]);

    let mut first = crate::AudioDecoder::open(&path, Some(0), 16000, 1).unwrap();
    let mut second =
        crate::AudioDecoder::open(&path.canonicalize().unwrap(), Some(0), 16000, 1).unwrap();
    assert_eq!(
        first.next_chunk().unwrap().unwrap().samples,
        second.next_chunk().unwrap().unwrap().samples
    );
    drop(lease);
    assert_eq!(crate::probe(&path).unwrap(), ordinary);
    assert!(fs::OpenOptions::new().write(true).open(&path).is_err());
    assert!(fs::remove_file(&path).is_err());
    assert_eq!(fs::read(path).unwrap(), original);
}

#[test]
fn granted_concat_cannot_open_its_existing_secondary_file() {
    let dir = directory("concat");
    wav(&dir.join("secondary.wav"));
    let playlist = dir.join("input.ffconcat");
    fs::write(&playlist, b"ffconcat version 1.0\nfile secondary.wav\n").unwrap();
    // The ordinary route proves that the generated playlist and secondary file
    // are usable. Only the registered route must refuse this nested open.
    assert_eq!(crate::probe(&playlist).unwrap().audio.len(), 1);
    let lease = LocalInputLease::register(std::slice::from_ref(&playlist)).unwrap();
    assert!(lease.probe(&playlist).is_err());
    assert!(crate::AudioDecoder::open(&playlist, None, 16000, 1).is_err());
    drop(lease);
    assert!(crate::probe(&playlist).is_err());
    let mut output = std::ptr::dangling_mut::<ffi::AVIOContext>();
    // SAFETY: refusal never dereferences context, URL, options or the initial
    // output value; the output pointer itself points at this live local.
    let result = unsafe {
        deny_secondary(
            std::ptr::null_mut(),
            &mut output,
            c"file:anything".as_ptr(),
            1,
            std::ptr::null_mut(),
        )
    };
    assert_eq!(result, ffi::AVERROR(ffi::EACCES));
    assert!(output.is_null());
}

#[test]
fn registration_is_atomic_and_bmp_uses_its_primary_bytes() {
    let dir = directory("bmp");
    let path = dir.join("still.bmp");
    // A literal 2x2 24-bit BMP; two padded rows, all pixels the same BGR value.
    let mut bmp = vec![0u8; 70];
    bmp[..2].copy_from_slice(b"BM");
    bmp[2..6].copy_from_slice(&70u32.to_le_bytes());
    bmp[10..14].copy_from_slice(&54u32.to_le_bytes());
    bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
    bmp[18..22].copy_from_slice(&2u32.to_le_bytes());
    bmp[22..26].copy_from_slice(&2u32.to_le_bytes());
    bmp[26..28].copy_from_slice(&1u16.to_le_bytes());
    bmp[28..30].copy_from_slice(&24u16.to_le_bytes());
    bmp[34..38].copy_from_slice(&16u32.to_le_bytes());
    for row in bmp[54..].as_chunks_mut::<8>().0 {
        row[..6].copy_from_slice(&[12, 34, 56, 12, 34, 56]);
    }
    fs::write(&path, &bmp).unwrap();
    assert!(LocalInputLease::register(&[path.clone(), dir.join("missing.wav")]).is_err());
    assert!(windows::lookup(&path).unwrap().is_none());
    let original = crate::probe(&path).unwrap();
    let lease = LocalInputLease::register(std::slice::from_ref(&path)).unwrap();
    assert_eq!(lease.probe(&path).unwrap(), original);
    let mut decoder = crate::VideoDecoder::open(&path, None).unwrap();
    let frame = decoder.frame_at(ct_model::Time::ZERO).unwrap().unwrap();
    assert_eq!((frame.width, frame.height), (2, 2));
    assert_eq!(frame.pixel(0, 0), [56, 34, 12, 255]);
    assert_eq!(fs::read(path).unwrap(), bmp);
}

#[test]
fn primary_only_scope_restores_nested_and_unwound_thread_state() {
    assert!(!PRIMARY_FILES_ONLY.with(Cell::get));
    with_primary_files_only(|| {
        assert!(PRIMARY_FILES_ONLY.with(Cell::get));
        with_primary_files_only(|| assert!(PRIMARY_FILES_ONLY.with(Cell::get)));
        assert!(PRIMARY_FILES_ONLY.with(Cell::get));
        assert!(
            !std::thread::spawn(|| PRIMARY_FILES_ONLY.with(Cell::get))
                .join()
                .unwrap()
        );
    });
    assert!(!PRIMARY_FILES_ONLY.with(Cell::get));
    assert!(
        std::panic::catch_unwind(|| with_primary_files_only(|| panic!("owned scope unwind")))
            .is_err()
    );
    assert!(!PRIMARY_FILES_ONLY.with(Cell::get));
}

#[test]
fn primary_only_scope_refuses_concat_without_persistently_registering_ordinary_paths() {
    let dir = directory("scoped");
    let path = dir.join("source.wav");
    wav(&path);
    let original = fs::read(&path).unwrap();
    let playlist = dir.join("input.ffconcat");
    fs::write(&playlist, b"ffconcat version 1.0\nfile source.wav\n").unwrap();
    let normal = crate::probe(&path).unwrap();
    assert_eq!(crate::probe(&playlist).unwrap().audio.len(), 1);
    with_primary_files_only(|| {
        assert_eq!(crate::probe(&path).unwrap(), normal);
        assert!(crate::probe(&playlist).is_err());
        assert!(crate::AudioDecoder::open(&playlist, None, 16000, 1).is_err());
    });
    assert!(windows::lookup(&path).unwrap().is_none());
    assert!(windows::lookup(&playlist).unwrap().is_none());
    assert_eq!(crate::probe(&playlist).unwrap().audio.len(), 1);
    assert!(fs::OpenOptions::new().write(true).open(&path).is_ok());
    assert_eq!(fs::read(path).unwrap(), original);
}

#[test]
fn input_allowlist_admits_only_the_named_demuxers() {
    let dir = directory("allowlist");
    let path = dir.join("source.wav");
    wav(&path);
    let normal = crate::probe(&path).unwrap();
    let probe = |demuxers| with_input_allowlist(demuxers, c"pcm_s16le", || crate::probe(&path));
    assert_eq!(probe(c"mov,wav").unwrap(), normal);
    // Not named: refused before the WAV header reader runs.
    assert!(probe(c"mov,flac,mp3").is_err());
    // The scope is the call: nothing of it is left afterwards, also after a panic.
    assert!(ALLOWLIST.with(Cell::get).is_none());
    let unwound = std::panic::catch_unwind(|| {
        with_input_allowlist(c"mov", c"h264", || panic!("owned scope unwind"))
    });
    assert!(unwound.is_err());
    assert!(ALLOWLIST.with(Cell::get).is_none() && !PRIMARY_FILES_ONLY.with(Cell::get));
    assert_eq!(crate::probe(&path).unwrap(), normal);

    // The layout of the same file: one stream, sound, starting at zero.
    let layout = crate::stream_layout(&path).unwrap();
    assert_eq!(
        (layout.streams, layout.video.len(), layout.audio.len()),
        (1, 0, 1)
    );
    assert_eq!(layout.audio[0].start.ticks(), 0);
    // 1600 samples at 16 kHz, as the file states its length.
    assert_eq!(
        layout.audio[0].duration,
        Some(ct_model::Time::from_millis(100))
    );
    // What it holds, counted from its packets: 1600 samples of two bytes.
    let extents = crate::stream_extents(&path).unwrap();
    assert_eq!(extents.len(), 1);
    assert_eq!((extents[0].index, extents[0].bytes), (0, 3200));
    assert!(extents[0].packets >= 1);
}
