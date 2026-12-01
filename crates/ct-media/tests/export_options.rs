use ct_media::{Container, MuxOptions, RateControl};

#[test]
fn mux_and_rate_validation_precedes_file_creation() {
    assert_eq!(MuxOptions::default().container, Container::Mp4);
    assert!(!MuxOptions::default().fast_start);
    assert!(
        MuxOptions {
            container: Container::WebM,
            fast_start: true
        }
        .validate()
        .is_err()
    );
    assert!(
        MuxOptions {
            container: Container::Mov,
            fast_start: true
        }
        .validate()
        .is_ok()
    );
    assert!(
        RateControl::Cbr {
            bitrate: 0,
            buffer: 1
        }
        .validate()
        .is_err()
    );
    assert!(
        RateControl::Vbr {
            average: 2_000_000,
            max: 1_000_000,
            buffer: 4_000_000
        }
        .validate()
        .is_err()
    );
    assert!(
        RateControl::Vbr {
            average: 1_000_000,
            max: 2_000_000,
            buffer: 4_000_000
        }
        .validate()
        .is_ok()
    );
}
