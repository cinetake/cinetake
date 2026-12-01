use super::*;
use crate::test_failure_artifacts::FailureArtifacts;
const PACKAGE:&[u8]=br#"{"version":1,"profile":"clip-color-v1","name":"Reviewed package","author":"Generated owner","license":"CC0-1.0","expression":"vec3f(1.0) - rgb","parameters":[],"required_capabilities":["clip-color"]}"#;
#[test]
fn effect_candidate_reuses_local_pins_and_bounded_utf8_parser_without_registration_or_model_effect()
{
    let directory = FailureArtifacts::new("ct-g8-effect-candidate-");
    let path = directory.path().join("selected.ctfx");
    fs::write(&path, PACKAGE).unwrap();
    let candidate = EffectCandidate::new(path.clone()).unwrap();
    assert!(candidate.display().contains("selected.ctfx"));
    assert!(fs::OpenOptions::new().write(true).open(&path).is_err());
    let package = candidate.prepare(&AtomicBool::new(false)).unwrap();
    assert_eq!(package.name, "Reviewed package");
    assert_eq!(package.author, "Generated owner");
    assert_eq!(package.license, "CC0-1.0");
    assert!(fs::remove_file(&path).is_err());
    drop(candidate);
    assert!(
        fs::OpenOptions::new().write(true).open(&path).is_ok(),
        "pure preapproval preparation never registers a permanent native lease"
    );
    let bad = directory.path().join("bad.ctfx");
    fs::write(&bad, [0xff, 0xfe]).unwrap();
    let candidate = EffectCandidate::new(bad.clone()).unwrap();
    assert!(candidate.prepare(&AtomicBool::new(false)).is_err());
    drop(candidate);
    assert!(fs::OpenOptions::new().write(true).open(&bad).is_ok());
    let oversized = directory.path().join("too-large.ctfx");
    File::create(&oversized)
        .unwrap()
        .set_len(MAX_PACKAGE_BYTES as u64 + 1)
        .unwrap();
    assert!(EffectCandidate::new(oversized).is_err());
    for path in [
        directory.path().join("missing.ctfx"),
        directory.path().join("selected.json"),
        PathBuf::from(r"\\localhost\share\selected.ctfx"),
        PathBuf::from(r"C:\NUL.ctfx"),
    ] {
        assert!(EffectCandidate::new(path).is_err());
    }
    assert_eq!(fs::read(&path).unwrap(), PACKAGE);
    directory.close().unwrap();
}
