//! Strict record seam for bounded, source-qualified click observation.
//! Unlike the normal tolerant cursor reader, a malformed record is an error.
use super::{Click, MouseButton};
use crate::Time;
use serde::Deserialize;

// serde_json::IgnoredAny skips unknown structures iteratively, bypassing the
// normal recursion counter. Walk values without retaining them instead, using
// deserialize_any so every nested object/array consumes the default depth budget.
struct Syntax;
impl<'de> Deserialize<'de> for Syntax {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = Syntax;
            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a bounded JSON value")
            }
            fn visit_unit<E>(self) -> Result<Syntax, E> {
                Ok(Syntax)
            }
            fn visit_bool<E>(self, _: bool) -> Result<Syntax, E> {
                Ok(Syntax)
            }
            fn visit_i64<E>(self, _: i64) -> Result<Syntax, E> {
                Ok(Syntax)
            }
            fn visit_u64<E>(self, _: u64) -> Result<Syntax, E> {
                Ok(Syntax)
            }
            fn visit_f64<E>(self, _: f64) -> Result<Syntax, E> {
                Ok(Syntax)
            }
            fn visit_str<E>(self, _: &str) -> Result<Syntax, E> {
                Ok(Syntax)
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> Result<Syntax, A::Error> {
                while seq.next_element::<Syntax>()?.is_some() {}
                Ok(Syntax)
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Syntax, A::Error> {
                while map.next_entry::<Syntax, Syntax>()?.is_some() {}
                Ok(Syntax)
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

#[derive(Deserialize)]
struct Kind {
    kind: String,
}

#[derive(Deserialize)]
struct ClickLine {
    t: Option<Time>,
    button: Option<MouseButton>,
    down: bool,
    x: Option<f32>,
    y: Option<f32>,
}

/// Validate one complete JSON record without decoding/retaining cursor images.
/// Unknown non-click kinds are ignored after full JSON syntax validation. The
/// caller owns byte/event limits, UTF-8 decoding, cancellation and source clocks.
pub fn parse_checked_click_record(line: &str) -> Result<Option<Click>, String> {
    serde_json::from_str::<Syntax>(line).map_err(|e| e.to_string())?;
    // Ignored fields use serde's IgnoredAny, so image strings are not retained.
    let kind: Kind = serde_json::from_str(line).map_err(|e| e.to_string())?;
    if kind.kind != "click" {
        return Ok(None);
    }
    let record: ClickLine = serde_json::from_str(line).map_err(|e| e.to_string())?;
    if record.x.is_some_and(|x| !x.is_finite())
        || record.y.is_some_and(|y| !y.is_finite())
        || record.t.is_some_and(|t| t < Time::ZERO)
    {
        return Err("invalid click numeric field".into());
    }
    if !record.down {
        return Ok(None);
    }
    Ok(Some(Click {
        t: record.t.ok_or("click-down has no source time")?,
        button: record.button.ok_or("click-down has no button")?,
        down: true,
        x: record.x.unwrap_or(0.0),
        y: record.y.unwrap_or(0.0),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_click_records_ignore_images_without_decoding_and_retain_exact_clocks() {
        assert_eq!(
            parse_checked_click_record(r#"{"kind":"image","rgba":"not-base64","width":9}"#),
            Ok(None)
        );
        assert_eq!(
            parse_checked_click_record(r#"{"kind":"future","extra":[{"a":true}]}"#),
            Ok(None)
        );
        let click = parse_checked_click_record(
            r#"{"kind":"click","t":7056000,"button":"Right","down":true,"x":2.5}"#,
        )
        .unwrap()
        .unwrap();
        assert_eq!(click.t, Time::from_millis(10));
        assert_eq!(click.button, MouseButton::Right);
        assert_eq!((click.x, click.y), (2.5, 0.0));
    }

    #[test]
    fn strict_click_records_refuse_damaged_and_invalid_click_fields() {
        for line in [
            r#"{"kind":"image","rgba":"unterminated}"#,
            r#"{"kind":"click","t":-1,"button":"Left","down":true}"#,
            r#"{"kind":"click","t":9223372036854775808,"button":"Left","down":true}"#,
            r#"{"kind":"click","button":"Left","down":true}"#,
            r#"{"kind":"click","t":0,"down":true}"#,
            r#"{"kind":"click","t":0,"button":"Left","down":true,"x":1e100}"#,
            r#"{"kind":"click","t":0,"button":"left","down":true}"#,
        ] {
            assert!(parse_checked_click_record(line).is_err(), "{line}");
        }
        let deep = format!(
            "{{\"kind\":\"future\",\"a\":{}0{}}}",
            "[".repeat(200),
            "]".repeat(200)
        );
        assert!(parse_checked_click_record(&deep).is_err());
    }
}
