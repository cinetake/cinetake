//! Each requested clip's own saved values; no derived clocks, source lookup or I/O.
use super::{ClipSourceClock, ClipSourceLength, I64, U64};
use ct_model::Clip;

pub(super) fn inspect(clip: &Clip) -> ClipSourceClock {
    ClipSourceClock {
        source_in: I64(clip.source_in.ticks()),
        source_len: clip.source_len.map_or(ClipSourceLength::None, |length| {
            ClipSourceLength::Ticks(I64(length.ticks()))
        }),
        speed_ppm: U64(u64::from(clip.speed.ppm())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::protocol::ClipInfo;
    use ct_model::{ClipSource, Speed, Time};
    use serde_json::json;

    #[test]
    fn saved_source_clock_wire_is_required_nullable_exact_signed_ticks_and_integer_ppm() {
        let old = json!({
            "id":"1","track":"1","track_index":"0","locked":false,
            "name":null,"name_truncated":false,"start":"0","duration":"352800000"
        });
        let row: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(row.source_clock, None, "old omission is unavailable");
        assert_eq!(serde_json::to_value(row).unwrap(), old);
        for wire in [
            json!({"source_in":"-9223372036854775808","source_len":null,"speed_ppm":"0"}),
            json!({"source_in":"9223372036854775807","source_len":"0","speed_ppm":"1000000"}),
            json!({"source_in":"9007199254740993","source_len":"-9223372036854775808","speed_ppm":"2000000"}),
            json!({"source_in":"0","source_len":"9223372036854775807","speed_ppm":"1234567"}),
        ] {
            let clock: ClipSourceClock = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(clock).unwrap(), wire);
            let mut current = old.clone();
            current["source_clock"] = wire;
            assert_eq!(
                serde_json::from_value::<ClipInfo>(current)
                    .unwrap()
                    .source_clock,
                Some(clock)
            );
        }
        for wire in [
            json!({"source_in":"0","speed_ppm":"1000000"}),
            json!({"source_len":null,"speed_ppm":"1000000"}),
            json!({"source_in":"0","source_len":null}),
            json!({"source_in":0,"source_len":null,"speed_ppm":"1000000"}),
            json!({"source_in":"0","source_len":0,"speed_ppm":"1000000"}),
            json!({"source_in":"0","source_len":null,"speed_ppm":1000000}),
            json!({"source_in":"-0","source_len":null,"speed_ppm":"1000000"}),
            json!({"source_in":"0","source_len":"+1","speed_ppm":"1000000"}),
            json!({"source_in":"0","source_len":null,"speed_ppm":"1.0"}),
            json!({"source_in":"0","source_len":null,"speed_ppm":"-1"}),
            json!({"source_in":"0","source_len":null,"speed_ppm":"1000000","origin":"0"}),
        ] {
            assert!(
                serde_json::from_value::<ClipSourceClock>(wire.clone()).is_err(),
                "{wire}"
            );
        }
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_millis(1000),
            ClipSource::Color([0; 4]),
            Time(i64::MIN),
            None,
        );
        for (speed, ppm, source_len, expected_len) in [
            (Speed::STILL, 0, None, ClipSourceLength::None),
            (
                Speed::NORMAL,
                1_000_000,
                Some(Time::ZERO),
                ClipSourceLength::Ticks(I64(0)),
            ),
            (
                Speed::from_ppm(2_000_000),
                2_000_000,
                Some(Time(i64::MAX)),
                ClipSourceLength::Ticks(I64(i64::MAX)),
            ),
            (
                Speed::from_ppm(1_234_567),
                1_234_567,
                Some(Time(-17)),
                ClipSourceLength::Ticks(I64(-17)),
            ),
        ] {
            clip.speed = speed;
            clip.source_len = source_len;
            let before = clip.clone();
            assert_eq!(
                inspect(&clip),
                ClipSourceClock {
                    source_in: I64(i64::MIN),
                    source_len: expected_len,
                    speed_ppm: U64(ppm),
                }
            );
            assert_eq!(clip, before, "readback does not normalize stored fields");
        }
    }
}
