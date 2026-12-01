use super::*;
use crate::test_failure_artifacts::FailureArtifacts;
#[test]
fn lut_choice_uses_existing_pinned_regular_local_policy_and_16mib_single_cube_bound() {
    let directory = FailureArtifacts::new("ct-g8-lut-policy-");
    let path = directory.path().join("selected.cube");
    fs::write(&path, b"LUT_3D_SIZE 2\n").unwrap();
    let candidate = LutCandidate::new(path.clone()).unwrap();
    assert!(candidate.display().contains("selected.cube"));
    assert!(fs::OpenOptions::new().write(true).open(&path).is_err());
    assert!(fs::remove_file(&path).is_err());
    assert!(fs::rename(directory.path(), directory.path().with_extension("moved")).is_err());
    drop(candidate);
    assert!(fs::OpenOptions::new().write(true).open(&path).is_ok());
    let big = directory.path().join("oversize.cube");
    File::create(&big)
        .unwrap()
        .set_len(MAX_LUT_BYTES as u64 + 1)
        .unwrap();
    assert!(LutCandidate::new(big).is_err());
    for path in [
        directory.path().to_owned(),
        directory.path().join("missing.cube"),
        directory.path().join("selected.txt"),
        PathBuf::from(r"\\localhost\share\selected.cube"),
        PathBuf::from(r"C:\NUL.cube"),
    ] {
        assert!(LutCandidate::new(path).is_err());
    }
    directory.close().unwrap();
}
