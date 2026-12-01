use super::super::*;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub fn app() -> EditorApp {
    EditorApp::new(
        &Context::default(),
        crate::app::tests::settings(),
        None,
        None,
    )
}

pub fn change(document: &mut Document, value: u8) {
    document
        .editor
        .apply("Synthetic background", |project| {
            project.settings.background[0] = value;
            Ok::<_, ()>(())
        })
        .unwrap();
}

pub struct Fixture {
    directory: tempfile::TempDir,
    pub source: PathBuf,
}

impl Fixture {
    pub fn new() -> Self {
        // Keep normal absolute paths for PowerShell 5's Junction provider. Its
        // New-Item does not reliably accept Windows verbatim (\\?\) targets.
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        assert!(workspace.is_absolute());
        let directory = tempfile::Builder::new()
            .prefix(".autosave-adoption-")
            .tempdir_in(workspace.join("target"))
            .unwrap();
        let recovery = directory.path().join("recovery");
        fs::create_dir(&recovery).unwrap();
        Self {
            source: recovery.join("Recovered project Ä.ctproj"),
            directory,
        }
    }

    pub fn root(&self) -> &Path {
        self.directory.path()
    }

    pub fn relative_source(&self) -> PathBuf {
        // Cargo may start this test from the crate or workspace directory. Keep
        // process cwd unchanged so parallel tests cannot observe a different cwd.
        let cwd = std::env::current_dir().unwrap().canonicalize().unwrap();
        let from: Vec<_> = cwd.components().collect();
        // The file need not exist yet, but the owned parent always does. Resolve
        // both sides consistently without introducing a verbatim Junction target.
        let source = self
            .source
            .parent()
            .unwrap()
            .canonicalize()
            .unwrap()
            .join(self.source.file_name().unwrap());
        let to: Vec<_> = source.components().collect();
        let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
        assert!(common > 0, "fixture and cwd share a filesystem root");
        let mut relative = PathBuf::new();
        for _ in common..from.len() {
            relative.push("..");
        }
        for part in &to[common..] {
            relative.push(part.as_os_str());
        }
        relative
    }

    pub fn write_project(&self) -> Project {
        let mut project = Project::default();
        project.settings.background = [19, 41, 73, 255];
        project.timeline.add_track(0);
        fs::write(&self.source, project.to_json(None).unwrap()).unwrap();
        // Match the serializer/loader's existing version normalization.
        crate::document::recover(&self.source).unwrap()
    }

    #[cfg(any(windows, unix))]
    pub fn directory_alias(&self) -> PathBuf {
        let alias = self.root().join("alias");
        let original = self.source.parent().unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(original, &alias).unwrap();
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let script = self.root().join("junction.ps1");
            fs::write(&script, b"param([string]$Link,[string]$Target)\n$ErrorActionPreference='Stop'\nNew-Item -ItemType Junction -Path $Link -Value $Target | Out-Null\n").unwrap();
            let result = std::process::Command::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                ])
                .arg(&script)
                .arg(&alias)
                .arg(original)
                .creation_flags(0x08000000)
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "owned junction fixture: {}",
                String::from_utf8_lossy(&result.stderr)
            );
        }
        assert_eq!(
            alias.canonicalize().expect("owned alias resolves"),
            original.canonicalize().unwrap(),
            "the alias must name the exact owned recovery directory",
        );
        alias
    }

    #[cfg(any(windows, unix))]
    pub fn remove_directory_alias(&self, alias: &Path) {
        assert_eq!(alias.parent(), Some(self.root()));
        #[cfg(windows)]
        fs::remove_dir(alias).unwrap();
        #[cfg(unix)]
        fs::remove_file(alias).unwrap();
    }

    pub fn clean(self) {
        self.directory
            .close()
            .expect("remove only the private recovery fixture");
    }
}

pub struct Snapshot {
    project: Project,
    document: u64,
    revision: u64,
    undo: Option<u64>,
    path: Option<PathBuf>,
    scope: Vec<ct_model::ClipId>,
    dirty: bool,
}

impl Snapshot {
    pub fn of(app: &EditorApp) -> Self {
        Self {
            project: app.root_project().clone(),
            document: app.doc.instance_id(),
            revision: app.doc.editor.revision(),
            undo: app.doc.editor.undo_id(),
            path: app.doc.path.clone(),
            scope: app.doc.editor.path().to_vec(),
            dirty: app.doc.is_dirty(),
        }
    }
    pub fn assert_unchanged(&self, app: &EditorApp) {
        assert_eq!(app.root_project(), &self.project);
        assert_eq!(app.doc.instance_id(), self.document);
        assert_eq!(app.doc.editor.revision(), self.revision);
        assert_eq!(app.doc.editor.undo_id(), self.undo);
        assert_eq!(app.doc.path, self.path);
        assert_eq!(app.doc.editor.path(), self.scope);
        assert_eq!(app.doc.is_dirty(), self.dirty);
    }
}
