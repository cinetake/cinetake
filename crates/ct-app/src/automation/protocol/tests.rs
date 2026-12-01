use super::*;
use serde_json::json;

#[test]
fn timeline_edits_use_bounded_canonical_id_lists_and_signed_ticks() {
    for wire in [
        json!({"edit":"move_clips","clips":["18446744073709551615"],"delta":"-9223372036854775808"}),
        json!({"edit":"split_clip","clip":"9007199254740993","time":"9223372036854775807"}),
        json!({"edit":"delete_clips","clips":["1","2"]}),
    ] {
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(edit).unwrap(), wire);
    }
    for wire in [
        json!({"edit":"move_clips","clips":[1],"delta":"1"}),
        json!({"edit":"move_clips","clips":["1"],"delta":1}),
        json!({"edit":"move_clips","clips":["01"],"delta":"0"}),
        json!({"edit":"split_clip","clip":"1","time":"+1"}),
        json!({"edit":"delete_clips","clips":["1"],"ripple":true}),
    ] {
        assert!(serde_json::from_value::<Edit>(wire).is_err());
    }
    for clips in [vec![], vec![U64(1), U64(1)], (1..=65).map(U64).collect()] {
        let request = Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![Edit::DeleteClips { clips }],
            },
        };
        assert_eq!(request.validate().unwrap_err().code, Code::InvalidRequest);
    }
    for name in ["move_clips", "split_clip", "delete_clips"] {
        assert!(
            Capabilities::default()
                .batch_edits
                .iter()
                .any(|edit| edit == name)
        );
    }
}

#[test]
fn recording_commands_remain_strict_canonical_dtos() {
    for (wire, expected) in [
        (
            json!({"command":"record_start","grant":"18446744073709551615"}),
            Command::RecordStart {
                grant: U64(u64::MAX),
            },
        ),
        (
            json!({"command":"record_set_paused","recording":"7","paused":false}),
            Command::RecordSetPaused {
                recording: U64(7),
                paused: false,
            },
        ),
        (
            json!({"command":"record_stop","recording":"7"}),
            Command::RecordStop { recording: U64(7) },
        ),
        (
            json!({"command":"record_status","recording":"7"}),
            Command::RecordStatus { recording: U64(7) },
        ),
    ] {
        assert_eq!(
            serde_json::from_value::<Command>(wire.clone()).unwrap(),
            expected
        );
        assert_eq!(serde_json::to_value(expected).unwrap(), wire);
    }
    for invalid in [
        json!({"command":"record_start","grant":7}),
        json!({"command":"record_start","grant":"07"}),
        json!({"command":"record_start","grant":"7","path":"unapproved.mp4"}),
        json!({"command":"record_set_paused","recording":"7","paused":"true"}),
        json!({"command":"record_set_paused","recording":"7"}),
        json!({"command":"record_status","recording":"7","region":[0,0,10,10]}),
    ] {
        assert!(serde_json::from_value::<Command>(invalid).is_err());
    }
}

#[test]
fn recording_states_grants_and_platform_advertisement_are_explicit() {
    let states = [
        (RecordingState::Queued, "queued"),
        (RecordingState::Countdown, "countdown"),
        (RecordingState::Starting, "starting"),
        (RecordingState::Recording, "recording"),
        (RecordingState::Paused, "paused"),
        (RecordingState::Retiring, "retiring"),
        (RecordingState::Importing, "importing"),
        (RecordingState::Completed, "completed"),
        (RecordingState::Failed, "failed"),
        (RecordingState::Recoverable, "recoverable"),
        (RecordingState::Cancelled, "cancelled"),
    ];
    for (state, text) in states {
        let outcome = Outcome::Recording {
            recording: U64(9),
            state,
        };
        let wire = json!({"kind":"recording","recording":"9","state":text});
        assert_eq!(serde_json::to_value(&outcome).unwrap(), wire);
        assert_eq!(serde_json::from_value::<Outcome>(wire).unwrap(), outcome);
    }
    assert!(serde_json::from_value::<RecordingState>(json!("done")).is_err());
    let legacy = json!({"kind":"grants","save":"1","export":null,"project":null,"media":"2"});
    assert_eq!(
        serde_json::from_value::<Outcome>(legacy).unwrap(),
        Outcome::Grants {
            save: Some(U64(1)),
            export: None,
            export_profile: None,
            project: None,
            media: Some(U64(2)),
            recording: None,
            lut: None,
            color_effect: None,
        }
    );
    let current = Outcome::Grants {
        save: None,
        export: None,
        export_profile: None,
        project: None,
        media: None,
        recording: Some(U64(3)),
        lut: None,
        color_effect: None,
    };
    assert_eq!(serde_json::to_value(current).unwrap()["recording"], "3");
    let capabilities = Capabilities::default();
    assert_eq!(capabilities.recording, cfg!(windows));
    for name in [
        "record_start",
        "record_set_paused",
        "record_stop",
        "record_status",
    ] {
        assert_eq!(
            capabilities.commands.iter().any(|command| command == name),
            cfg!(windows)
        );
    }
}

#[path = "tests/unit_commands.rs"]
mod unit_commands;

#[path = "tests/track_camera.rs"]
mod track_camera;

#[path = "tests/frame_rate.rs"]
mod frame_rate;
