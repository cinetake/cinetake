//! Explicit CLI ranges use exact ticks; shared dialog/builder policy is unchanged.

use ct_model::{Project, Time};

use crate::export_presets::ValidationError;

fn tick(value: &str, flag: &str) -> Result<Time, String> {
    if value.is_empty()
        || !value.bytes().all(|byte| byte.is_ascii_digit())
        || (value.len() > 1 && value.starts_with('0'))
    {
        return Err(format!("{flag} requires canonical nonnegative i64 ticks"));
    }
    value
        .parse::<i64>()
        .map(Time::from_ticks)
        .map_err(|_| format!("{flag} requires canonical nonnegative i64 ticks"))
}

pub(super) fn parse(
    start: Option<&str>,
    end: Option<&str>,
) -> Result<Option<(Time, Time)>, String> {
    let (start, end) = match (start, end) {
        (None, None) => return Ok(None),
        (Some(start), Some(end)) => (tick(start, "--start-ticks")?, tick(end, "--end-ticks")?),
        _ => return Err("--start-ticks and --end-ticks must be supplied together".into()),
    };
    if start >= end {
        return Err("--start-ticks must be less than --end-ticks".into());
    }
    Ok(Some((start, end)))
}

/// Run only for an explicit CLI pair, before delivery construction or rendering.
pub(super) fn validate(project: &Project, range: Option<(Time, Time)>) -> Result<(), String> {
    let Some((start, end)) = range else {
        return Ok(());
    };
    let content_end = project
        .timeline
        .checked_end()
        .ok_or_else(|| ValidationError::Range.localized())?;
    if start < Time::ZERO || start >= end || start > content_end || end > content_end {
        return Err("explicit export range must satisfy 0 <= start < end <= content end".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        cli::parse_export_args,
        export_delivery::{self, Delivery},
    };
    use ct_model::{FrameRate, time::TICKS_PER_SECOND};

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn explicit_range_requires_paired_canonical_ticks_and_unique_new_flags() {
        assert_eq!(TICKS_PER_SECOND, 705_600_000);
        assert_eq!(parse(None, None).unwrap(), None);
        assert_eq!(
            parse(Some("0"), Some("9223372036854775807")).unwrap(),
            Some((Time::ZERO, Time::MAX))
        );
        assert!(parse(Some("0"), None).is_err());
        assert!(parse(None, Some("1")).is_err());
        assert!(parse(Some("1"), Some("1")).is_err());
        assert!(parse(Some("2"), Some("1")).is_err());
        for value in [
            "",
            "00",
            "01",
            "+1",
            "-0",
            "-1",
            "1.0",
            "1e2",
            " 1",
            "1 ",
            "١",
            "9223372036854775808",
        ] {
            assert!(parse(Some(value), Some("2")).is_err(), "start {value:?}");
            assert!(parse(Some("0"), Some(value)).is_err(), "end {value:?}");
        }
        for flags in [
            vec!["--start-ticks", "0"],
            vec!["--end-ticks", "1"],
            vec!["--start-ticks", "0", "--end-ticks"],
            vec![
                "--start-ticks",
                "0",
                "--start-ticks",
                "0",
                "--end-ticks",
                "1",
            ],
            vec!["--start-ticks", "0", "--end-ticks", "1", "--end-ticks", "1"],
        ] {
            let mut values = vec!["p.ctproj", "out.mp4"];
            values.extend(flags);
            assert!(parse_export_args(&args(&values)).is_err());
        }
        // Preserve the established duplicate policy for unrelated flags.
        let parsed = parse_export_args(&args(&[
            "p.ctproj", "out.mp4", "--fps", "24", "--fps", "25",
        ]))
        .unwrap();
        assert_eq!(parsed.options.frame_rate, Some(FrameRate::FPS_25));
        assert_eq!(parsed.options.range, None);
    }

    #[test]
    fn explicit_range_is_bounded_by_content_without_changing_the_project_or_default() {
        let mut project = Project::default();
        project
            .timeline
            .captions
            .add(Time::ZERO, Time::from_millis(20), "cue".into());
        let original = project.clone();
        assert!(validate(&project, None).is_ok());
        assert!(validate(&project, Some((Time::ZERO, Time::from_millis(20)))).is_ok());
        assert!(
            validate(
                &project,
                Some((Time::from_millis(7), Time::from_millis(13)))
            )
            .is_ok()
        );
        for range in [
            (Time::from_millis(-1), Time::from_millis(10)),
            (Time::ZERO, Time::from_millis(21)),
            (Time::from_millis(20), Time::from_millis(21)),
            (Time::from_millis(21), Time::from_millis(22)),
            (Time::from_millis(10), Time::from_millis(10)),
            (Time::from_millis(11), Time::from_millis(10)),
        ] {
            assert!(validate(&project, Some(range)).is_err());
        }
        assert_eq!(project, original);
        let empty = Project::default();
        assert!(validate(&empty, None).is_ok());
        assert!(validate(&empty, Some((Time::ZERO, Time::from_millis(1)))).is_err());
    }

    #[test]
    fn all_shared_deliveries_receive_the_same_exact_cli_range() {
        let _settings = crate::app::tests::settings();
        let directory = tempfile::tempdir().unwrap();
        let mut project = Project::default();
        project.settings.canvas = [32, 24];
        project.settings.frame_rate = FrameRate::new(10, 1);
        project
            .timeline
            .captions
            .add(Time::ZERO, Time::from_ticks(1_411_200_000), "cue".into());
        let original = project.clone();
        let range = (Time(352_800_000), Time(1_058_400_000));
        for delivery in Delivery::ALL {
            let file = if delivery.is_web_package() {
                "out.zip"
            } else {
                "out.mp4"
            };
            let parsed = parse_export_args(&args(&[
                "p.ctproj",
                file,
                "--delivery",
                delivery.id(),
                "--start-ticks",
                "352800000",
                "--end-ticks",
                "1058400000",
                "--software",
            ]))
            .unwrap();
            assert_eq!(parsed.delivery, delivery);
            assert_eq!(parsed.options.range, Some(range));
            validate(&project, parsed.options.range).unwrap();
            let prepared = export_delivery::build(
                &project,
                &parsed.options,
                delivery,
                directory.path().join(file),
                "Generated range",
                ct_i18n::Language::English,
            )
            .unwrap();
            assert_eq!(prepared.render_job().range, range);
            assert!(!directory.path().join(file).exists());
        }
        assert_eq!(project, original);
    }
}
