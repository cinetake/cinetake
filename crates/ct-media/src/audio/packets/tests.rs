use super::*;

fn packet(stream: usize, payload: &[u8]) -> Packet {
    let mut packet = Packet::copy(payload);
    packet.set_stream(stream);
    packet
}

#[test]
fn terminal_read_errors_are_reported_once_instead_of_eof_or_retry() {
    for error in [
        Error::Other {
            errno: ffmpeg_next::util::error::EIO,
        },
        Error::Exit,
    ] {
        let mut reads = 0;
        let result = selected(0, AudioDecodePolicy::Tolerant, &mut || false, || {
            reads += 1;
            assert_eq!(reads, 1, "a sticky terminal error must not spin");
            Err(error)
        });
        assert!(matches!(result, Err(MediaError::Ffmpeg(actual)) if actual == error));
        assert_eq!(reads, 1);
    }
}

#[test]
fn corruption_and_foreign_packets_can_recover_to_the_selected_payload() {
    let mut input = [
        Err(Error::InvalidData),
        Ok(packet(4, &[99])),
        Ok(packet(2, &[1, 2, 3])),
    ]
    .into_iter();
    let mut checks = 0;
    let result = selected(
        2,
        AudioDecodePolicy::Tolerant,
        &mut || {
            checks += 1;
            false
        },
        || input.next().unwrap(),
    );
    let packet = result.unwrap().unwrap();
    assert_eq!(checks, 3);
    assert_eq!(packet.data(), Some([1, 2, 3].as_slice()));
}

#[test]
fn cancellation_between_invalid_reads_leaves_the_next_packet_unread() {
    let mut checks = 0;
    let mut reads = 0;
    let result = selected(
        2,
        AudioDecodePolicy::Tolerant,
        &mut || {
            checks += 1;
            checks == 3
        },
        || {
            reads += 1;
            assert!(reads < 3, "a cancelled read consumed another packet");
            Err(Error::InvalidData)
        },
    );
    assert!(matches!(result, Err(MediaError::Cancelled)));
    assert_eq!(reads, 2);
}

#[test]
fn only_a_true_eof_returns_no_packet() {
    let result = selected(0, AudioDecodePolicy::Tolerant, &mut || false, || {
        Err(Error::Eof)
    });
    assert!(result.unwrap().is_none());
}
