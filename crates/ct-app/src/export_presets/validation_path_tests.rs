//! Missing sources and outputs still have a single protected Windows identity.
use super::*;

#[test]
fn missing_project_paths_match_extended_and_ordinary_windows_spelling() {
    let directory = tempfile::tempdir().unwrap();
    let ordinary = directory.path().join("missing.zip");
    let extended = directory.path().canonicalize().unwrap().join("missing.zip");
    assert!(!ordinary.exists());
    assert!(!extended.exists());
    assert_eq!(identity(&ordinary), identity(&extended));
    let project = Project::default();
    for (saved, output) in [(&ordinary, &extended), (&extended, &ordinary)] {
        assert_eq!(
            validate_destination(&project, Some(saved), output),
            Err(ValidationError::Source)
        );
    }
    assert!(validate_destination(&project, None, &ordinary).is_ok());
    let nested = ordinary.parent().unwrap().join("child/../missing.zip");
    assert_eq!(identity(&nested), identity(&ordinary));
    assert!(!ordinary.exists());
    assert!(!extended.exists());
}
