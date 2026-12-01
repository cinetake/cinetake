use super::*;
use std::ffi::OsString;

pub(super) struct Case {
    pub fixture: Fixture,
    pub id: String,
    originals: Vec<(PathBuf, Vec<u8>)>,
}

impl Case {
    pub fn new(label: &str) -> Self {
        let fixture = Fixture::new(label);
        let session = fixture.registry.begin(&fixture.output).unwrap();
        let id = session.id().to_owned();
        let paths = session.paths().clone();
        fs::write(&paths.media, b"owned generated interrupted media evidence").unwrap();
        fs::write(&paths.cursor, b"owned generated cursor evidence").unwrap();
        let dir = fixture.registry.root().join(&id);
        let originals = [
            paths.media,
            paths.cursor,
            dir.join("session.json"),
            dir.join("journal.jsonl"),
        ]
        .into_iter()
        .map(|path| {
            let bytes = fs::read(&path).unwrap();
            (path, bytes)
        })
        .collect();
        drop(session);
        let case = Self {
            fixture,
            id,
            originals,
        };
        case.assert_offer_and_originals();
        case
    }

    pub fn dir(&self) -> PathBuf {
        self.fixture.registry.root().join(&self.id)
    }

    pub fn entries(&self) -> Vec<OsString> {
        entries(&self.dir())
    }

    pub fn assert_originals(&self) {
        for (path, bytes) in &self.originals {
            assert_eq!(
                fs::read(path).unwrap(),
                *bytes,
                "original {} changed",
                path.display()
            );
        }
    }

    pub fn assert_offer_and_originals(&self) {
        let offers = self.fixture.registry.discover().unwrap();
        assert_eq!(offers.len(), 1, "same recovery offer must remain visible");
        assert_eq!(offers[0].id, self.id);
        self.assert_originals();
    }
}

pub(super) fn entries(directory: &Path) -> Vec<OsString> {
    let mut entries: Vec<_> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    entries.sort();
    entries
}
