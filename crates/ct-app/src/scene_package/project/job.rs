//! An admitted project package becomes a project folder (spec 13.1, steps 3 to 5).
//!
//! One run, cancellable between and inside its stages: stage the package, have the
//! confined process check its media and write the editing copies, open the copies
//! in this process and compare them, build the project beside them, and give the
//! finished folder its name in one rename that replaces nothing.
//!
//! Everything is built in one private directory inside the destination's parent, so
//! the copies and the folder move by rename and the disk that is checked for room
//! is the disk that receives them. Whatever ends a run before the rename, nothing of
//! it remains: this run removes what it created, and says what it could not remove.
//! An open document is not touched here at all; opening the result is the caller's.

use super::{
    Admitted, Issue, Report, adapter,
    adapter::{Imported, Note},
    confined::{self, Limits, Runtime},
    copies, import,
    staging::{self, Staged},
};
use crate::scene_package::store;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

#[cfg(all(test, windows))]
mod tests;

/// The directory of the editing copies inside a project folder.
pub const MEDIA: &str = "media";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The package's files are written into the private directory.
    Staging,
    /// The confined process checks the media and writes the editing copies.
    Media,
    /// This process opens the copies and compares them with the declaration.
    Copies,
    /// The project is built beside its media.
    Project,
    /// The finished folder gets its name.
    Publishing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub stage: Stage,
    /// Bytes of the stage that are done and that there are; zero where a stage
    /// does not count.
    pub done: u64,
    pub total: u64,
}

/// A published project folder.
#[derive(Debug)]
pub struct Done {
    pub folder: PathBuf,
    /// The project file inside the folder.
    pub project: PathBuf,
    /// What the adapter wrote in the editor's terms, for the import report.
    pub notes: Vec<Note>,
    /// What the media check adds to the report: warnings and notes (MED-013, an
    /// assumed colour description).
    pub media: Report,
    /// How long each stage took.
    pub timings: Vec<(Stage, Duration)>,
    /// What of the private directory could not be removed after the folder was
    /// published.
    pub left_behind: Vec<PathBuf>,
}

/// Why a run ended without a project folder, and what of its own data is still
/// on disk.
#[derive(Debug)]
pub struct Failed {
    pub report: Report,
    pub left_behind: Vec<PathBuf>,
}

fn error(code: &str, message: String) -> Report {
    Report::blocked(Issue::error(code, "", message))
}

fn cancelled(cancel: &AtomicBool) -> Result<(), Report> {
    if cancel.load(Ordering::Acquire) {
        return Err(Report::blocked(Issue::refusal(
            "CANCELLED",
            "",
            "Import cancelled",
        )));
    }
    Ok(())
}

/// The folder an import into `parent` under `name` creates, if `name` is one plain
/// name: IO-011 otherwise, and when the folder is there already.
pub fn destination(parent: &Path, name: &str) -> Result<PathBuf, Report> {
    let plain = !name.is_empty()
        && name.trim() == name
        && !name.ends_with('.')
        && !name
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c));
    if !plain || !parent.is_absolute() {
        return Err(error(
            "IO-011",
            "The destination is not a folder name inside an existing folder.".into(),
        ));
    }
    let folder = parent.join(name);
    if fs::symlink_metadata(&folder).is_ok() {
        let said = Issue::error(
            "IO-011",
            "",
            format!("The destination exists already: {}", folder.display()),
        );
        return Err(Report::blocked(said.with([folder.display().to_string()])));
    }
    Ok(folder)
}

/// What this run created outside the staged package, and the staged package.
struct Work {
    root: PathBuf,
    staged: Option<Staged>,
    /// Files and directories, in the order of their creation.
    made: Vec<PathBuf>,
    left: Vec<PathBuf>,
}

impl Work {
    /// Removes what this run created, the last thing first, and the private
    /// directory if it is then empty. Returns what could not be removed.
    fn clear(mut self) -> Vec<PathBuf> {
        if let Some(staged) = self.staged.take() {
            // The copies directory is this run's own, made by the media check.
            let copies = staged.root().join(confined::COPIES);
            if copies.exists() && fs::remove_dir_all(&copies).is_err() {
                self.left.push(copies);
            }
            self.left.extend(staged.remove());
        }
        for path in self.made.drain(..).rev() {
            let removed = match fs::symlink_metadata(&path) {
                Ok(metadata) if metadata.is_dir() => fs::remove_dir(&path),
                Ok(_) => fs::remove_file(&path),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(error),
            };
            if removed.is_err() {
                self.left.push(path);
            }
        }
        if fs::remove_dir(&self.root).is_err() && self.root.exists() {
            self.left.push(self.root.clone());
        }
        self.left
    }
}

/// Imports `admitted` as the new project folder `folder` (see [`destination`]).
pub fn run(
    admitted: &Admitted,
    folder: &Path,
    runtime: &Runtime,
    limits: Limits,
    cancel: &AtomicBool,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<Done, Failed> {
    let early = |report| Failed {
        report,
        left_behind: Vec::new(),
    };
    let (Some(parent), Some(name)) = (folder.parent(), folder.file_name()) else {
        return Err(early(error(
            "IO-011",
            "The destination has no name.".into(),
        )));
    };
    let name = name.to_string_lossy().into_owned();
    destination(parent, &name).map_err(early)?;
    // What the editor cannot hold is known from the plan: refused before a byte
    // of the media is read.
    let plan = import::plan(&admitted.manifest);
    adapter::check(&plan).map_err(early)?;
    let root = tempfile::Builder::new()
        .prefix(".scene-import-")
        .tempdir_in(parent)
        .map_err(|e| {
            early(error(
                "IO-012",
                format!("Cannot create a working folder: {e}"),
            ))
        })?
        .keep();
    let mut work = Work {
        root,
        staged: None,
        made: Vec::new(),
        left: Vec::new(),
    };
    let context = Context {
        admitted,
        plan: &plan,
        folder,
        name: &name,
        runtime,
        limits,
        cancel,
        progress,
    };
    match build(&context, &mut work) {
        Ok(mut done) => {
            done.left_behind = work.clear();
            Ok(done)
        }
        Err(report) => Err(Failed {
            report,
            left_behind: work.clear(),
        }),
    }
}

struct Context<'a> {
    admitted: &'a Admitted,
    plan: &'a import::Plan,
    folder: &'a Path,
    name: &'a str,
    runtime: &'a Runtime,
    limits: Limits,
    cancel: &'a AtomicBool,
    progress: &'a (dyn Fn(Progress) + Sync),
}

fn build(context: &Context, work: &mut Work) -> Result<Done, Report> {
    let Context {
        admitted,
        cancel,
        progress,
        ..
    } = context;
    let io = |what: &str, e: io::Error| {
        let said = Issue::error("IO-012", "", format!("Cannot {what}: {e}"));
        Report::blocked(said.with([e.to_string()]))
    };
    let mut timings = Vec::new();
    let mut began = Instant::now();
    let mut next = |stage: Stage, timings: &mut Vec<(Stage, Duration)>, last: Option<Stage>| {
        if let Some(last) = last {
            timings.push((last, began.elapsed()));
        }
        began = Instant::now();
        progress(Progress {
            stage,
            done: 0,
            total: 0,
        });
    };

    next(Stage::Staging, &mut timings, None);
    cancelled(cancel)?;
    let staged = staging::stage(admitted, &work.root, cancel, |bytes| {
        progress(Progress {
            stage: Stage::Staging,
            done: bytes.bytes_done,
            total: bytes.bytes_total,
        })
    })
    .map_err(|failure| {
        work.left.extend(failure.left_behind);
        failure.report
    })?;
    let staged = work.staged.insert(staged);

    next(Stage::Media, &mut timings, Some(Stage::Staging));
    let checked = confined::check(
        staged,
        &admitted.manifest,
        context.runtime,
        context.limits,
        cancel,
    )?;

    next(Stage::Copies, &mut timings, Some(Stage::Media));
    let mut sources = copies::verify(&checked.copies, &checked.media, &admitted.manifest, cancel)?;

    next(Stage::Project, &mut timings, Some(Stage::Copies));
    cancelled(cancel)?;
    let project = work.root.join("project");
    let media = project.join(MEDIA);
    for directory in [&project, &media] {
        fs::create_dir(directory).map_err(|e| io("create the project folder", e))?;
        work.made.push(directory.clone());
    }
    // The copies the plan uses move beside the project; the others go with the
    // staging directory.
    for source in &mut sources {
        let moved = media.join(source.path.file_name().expect("a copy has a file name"));
        fs::rename(&source.path, &moved).map_err(|e| io("move an editing copy", e))?;
        work.made.push(moved.clone());
        source.path = moved;
    }
    let Imported {
        project: built,
        notes,
    } = adapter::project(context.plan, &sources)?;
    // Media paths are written relative to the project file, so the folder can be
    // given its name, and moved later, with its media.
    let text = built
        .to_json(Some(&project))
        .map_err(|e| error("IO-012", format!("Cannot write the project: {e}")))?;
    let file = project.join(format!("{}.{}", context.name, ct_brand::PROJECT_EXT));
    let mut written = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file)
        .map_err(|e| io("create the project file", e))?;
    work.made.push(file);
    written
        .write_all(text.as_bytes())
        .and_then(|()| written.sync_all())
        .map_err(|e| io("write the project file", e))?;
    drop(written);

    next(Stage::Publishing, &mut timings, Some(Stage::Project));
    // The last moment to stop: after the rename the project exists.
    cancelled(cancel)?;
    store::publish_directory(&project, context.folder).map_err(|e| {
        if fs::symlink_metadata(context.folder).is_ok() {
            let folder = context.folder.display();
            error(
                "IO-011",
                format!("The destination exists already: {folder}"),
            )
        } else {
            io("give the project folder its name", e)
        }
    })?;
    // What was made inside the folder has its final place now and is not this
    // run's to remove any more.
    work.made.clear();
    timings.push((Stage::Publishing, began.elapsed()));
    Ok(Done {
        folder: context.folder.to_owned(),
        project: context
            .folder
            .join(format!("{}.{}", context.name, ct_brand::PROJECT_EXT)),
        notes,
        media: checked.report,
        timings,
        left_behind: Vec::new(),
    })
}
