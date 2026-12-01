//! Different destination paths must never share a temporary basename.

use std::sync::Barrier;

use super::{OwnedDirectory, entries, project};
use ct_model::{Project, Time};

#[test]
fn concurrent_same_basename_saves_keep_extensions_and_directories_independent() {
    let directory = OwnedDirectory::new();
    let nested = directory.path().join("nested");
    std::fs::create_dir(&nested).unwrap();
    for parent in [directory.path(), nested.as_path()] {
        std::fs::write(parent.join("edit.tmp-save"), b"unrelated staging neighbor").unwrap();
    }
    let destinations = [
        directory.path().join("edit.ctproj"),
        directory.path().join("edit.json"),
        nested.join("edit.ctproj"),
        nested.join("edit.json"),
    ];
    let barrier = Barrier::new(destinations.len());
    std::thread::scope(|scope| {
        let workers: Vec<_> = destinations
            .iter()
            .enumerate()
            .map(|(index, destination)| {
                let barrier = &barrier;
                scope.spawn(move || {
                    let mut expected = project(1280 + index as u32 * 8);
                    expected.timeline.add_marker(
                        Time::ZERO,
                        format!("independent document {index} / ").repeat(4096),
                    );
                    // Synchronize the start, never subsequent iterations: a failed worker
                    // must not leave another waiting at a barrier after an assertion.
                    barrier.wait();
                    for _ in 0..8 {
                        expected.save(destination).unwrap();
                        assert_eq!(Project::load(destination).unwrap(), expected);
                    }
                })
            })
            .collect();
        for worker in workers {
            worker.join().unwrap();
        }
    });
    for parent in [directory.path(), nested.as_path()] {
        assert_eq!(
            std::fs::read(parent.join("edit.tmp-save")).unwrap(),
            b"unrelated staging neighbor"
        );
    }
    assert_eq!(
        entries(directory.path()),
        ["edit.ctproj", "edit.json", "edit.tmp-save", "nested"]
    );
    assert_eq!(
        entries(&nested),
        ["edit.ctproj", "edit.json", "edit.tmp-save"]
    );
}
