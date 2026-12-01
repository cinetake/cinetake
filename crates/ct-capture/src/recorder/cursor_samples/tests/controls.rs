use super::*;
use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn successful_shapes_are_written_once_and_unchanged_observations_do_not_read_the_clock() {
    let mut state = CursorSamples::default();
    let mut bytes = Vec::new();
    let now = Instant::now();
    {
        let mut writer = CursorWriter::new(&mut bytes, 320, 200).unwrap();
        state
            .record(
                &mut writer,
                ([5, 6], 11, true),
                now,
                || at(0),
                |_| Some(shape(100)),
            )
            .unwrap();
        state
            .record(
                &mut writer,
                ([5, 6], 11, true),
                now,
                || panic!("unchanged movement has no new timestamp"),
                |_| panic!("cached image is not acquired again"),
            )
            .unwrap();
        state
            .record(
                &mut writer,
                ([5, 6], 11, false),
                now,
                || at(20),
                |_| panic!("visibility does not invalidate the bitmap"),
            )
            .unwrap();
        state
            .record(
                &mut writer,
                ([10, 12], 11, true),
                now,
                || at(40),
                |_| panic!("movement does not invalidate the bitmap"),
            )
            .unwrap();
    }
    let track = parsed(&bytes);
    assert_eq!(track.images.len(), 1);
    assert_eq!(
        track.samples,
        vec![
            CursorSample {
                t: at(0),
                x: 5.0,
                y: 6.0,
                image: 1,
                visible: true
            },
            CursorSample {
                t: at(20),
                x: 5.0,
                y: 6.0,
                image: 1,
                visible: false
            },
            CursorSample {
                t: at(40),
                x: 10.0,
                y: 12.0,
                image: 1,
                visible: true
            },
        ]
    );
}

#[derive(Clone)]
struct Output {
    bytes: Rc<RefCell<Vec<u8>>>,
    failing: Rc<Cell<bool>>,
}

impl Write for Output {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.failing.get() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "owned image-write failure",
            ));
        }
        self.bytes.borrow_mut().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn failed_image_write_keeps_its_error_and_does_not_mark_the_shape_cached() {
    let output = Output {
        bytes: Default::default(),
        failing: Default::default(),
    };
    let mut writer = CursorWriter::new(output.clone(), 320, 200).unwrap();
    let mut state = CursorSamples::default();
    let now = Instant::now();
    output.failing.set(true);
    let error = state
        .record(
            &mut writer,
            ([5, 6], 11, true),
            now,
            || panic!("image failed before movement time"),
            |_| Some(shape(100)),
        )
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(error.to_string(), "owned image-write failure");
    assert!(state.images.is_empty());
    assert!(state.last.is_none());
    let failed_bytes = output.bytes.borrow().clone();
    output.failing.set(false);
    let error = state
        .record(
            &mut writer,
            ([5, 6], 11, true),
            now,
            || panic!("failed writer cannot acknowledge movement"),
            |_| Some(shape(100)),
        )
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(error.to_string(), "owned image-write failure");
    assert!(state.images.is_empty());
    assert!(state.last.is_none());
    assert_eq!(*output.bytes.borrow(), failed_bytes);
    let track = parsed(&output.bytes.borrow());
    assert!(track.images.is_empty());
    assert!(track.samples.is_empty());
}
