use super::*;

fn settings(directory: &Path) -> Settings {
    let mut settings = Settings::default();
    settings.paths.recordings = Some(directory.join("recordings"));
    settings.paths.media_cache = Some(directory.join("cache"));
    settings
}

#[test]
fn actual_cache_namespace_must_be_a_writable_directory_before_apply() {
    let directory = tempfile::tempdir().unwrap();
    let mut candidate = settings(directory.path());
    let saved = directory.path().join("settings.json");
    candidate.save_to(&saved).unwrap();
    let original = std::fs::read(&saved).unwrap();
    let cache = candidate.media_cache_dir();
    std::fs::create_dir_all(&cache).unwrap();
    let namespace = crate::media_cache::namespace_directory(&cache);
    std::fs::write(&namespace, b"unrelated file").unwrap();
    candidate.performance.preview_quality = crate::settings::PreviewQuality::Half;
    assert!(validate_and_save(&candidate, Some(&saved)).is_err());
    assert_eq!(std::fs::read(saved).unwrap(), original);
    assert_eq!(std::fs::read(namespace).unwrap(), b"unrelated file");
}

#[test]
fn selected_cache_path_is_validated_even_when_disk_cache_is_disabled() {
    let directory = tempfile::tempdir().unwrap();
    let mut candidate = settings(directory.path());
    std::fs::write(candidate.media_cache_dir(), b"not a directory").unwrap();
    candidate.performance.cache_limit_mib = 0;
    assert!(validate_and_save(&candidate, None).is_err());
}

#[cfg(any(unix, windows))]
#[test]
fn actual_cache_namespace_must_not_redirect_to_another_directory() {
    let directory = tempfile::tempdir().unwrap();
    let candidate = settings(directory.path());
    let cache = candidate.media_cache_dir();
    let target = directory.path().join("external");
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::create_dir(&target).unwrap();
    let sentinel = target.join("keep.txt");
    std::fs::write(&sentinel, b"unrelated data").unwrap();
    let link = crate::media_cache::namespace_directory(&cache);
    #[cfg(unix)]
    std::os::unix::fs::symlink(&target, &link).unwrap();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Directory junctions require no developer mode or symbolic-link privilege.
        // -File passes both fixture paths as data even when the profile has spaces.
        let script = directory.path().join("junction.ps1");
        std::fs::write(&script, b"param([string]$Link,[string]$Target)\n$ErrorActionPreference='Stop'\nNew-Item -ItemType Junction -Path $Link -Value $Target | Out-Null\n").unwrap();
        let result = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(script)
            .arg(&link)
            .arg(&target)
            .creation_flags(0x08000000)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "junction fixture: {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    assert!(validate_and_save(&candidate, None).is_err());
    assert_eq!(std::fs::read(sentinel).unwrap(), b"unrelated data");
    assert_eq!(std::fs::read_dir(target).unwrap().count(), 1);
}
