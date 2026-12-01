use std::collections::HashSet;
use std::io::Seek;

use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

use super::*;

pub(super) fn write(
    target: &mut (impl Write + Seek),
    json: &[u8],
    dependencies: &[dependencies::Dependency],
    cancel: &AtomicBool,
    state: &mut Progress,
    progress: &mut impl FnMut(Progress),
) -> Result<()> {
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let mut writer = ZipWriter::new(target);
    writer.start_file(project_file(), options)?;
    copy_bounded(
        &mut &json[..],
        &mut writer,
        json.len() as u64,
        cancel,
        state,
        progress,
    )?;
    for dependency in dependencies {
        check_cancel(cancel)?;
        let mut file = File::open(&dependency.source)?;
        writer.start_file(
            &dependency.name,
            options.large_file(dependency.size >= u32::MAX as u64),
        )?;
        copy_bounded(
            &mut file,
            &mut writer,
            dependency.size,
            cancel,
            state,
            progress,
        )?;
    }
    writer.finish()?;
    Ok(())
}

pub(super) fn inspect(archive: &mut ZipArchive<File>, cancel: &AtomicBool) -> Result<Progress> {
    let mut state = Progress {
        total_files: archive.len(),
        ..Default::default()
    };
    let mut project_found = false;
    let mut names = HashSet::new();
    let mut spans = Vec::new();
    for index in 0..archive.len() {
        check_cancel(cancel)?;
        let file = archive.by_index(index)?;
        let name = file.name()?;
        let is_project = name == project_file();
        // Unicode path extra fields can replace the central header's raw name.
        if (!is_project && !dependencies::valid_asset_name(&name))
            || !names.insert(name.into_owned())
        {
            return Err(invalid("unsafe or duplicate decoded entry name"));
        }
        project_found |= is_project;
        let mode = file.unix_mode().unwrap_or(0) & 0o170000;
        if !file.is_file()
            || (mode != 0 && mode != 0o100000)
            || file.encrypted()
            || file.compression() != CompressionMethod::Stored
            || file.compressed_size() != file.size()
            || file.size()
                > if is_project {
                    MAX_PROJECT_BYTES
                } else {
                    MAX_FILE_BYTES
                }
        {
            return Err(invalid(
                "unsupported entry type, compression, encryption or size",
            ));
        }
        state.total_bytes = state
            .total_bytes
            .checked_add(file.size())
            .filter(|&sum| sum <= MAX_TOTAL_BYTES)
            .ok_or_else(|| invalid("package too large"))?;
        let start = file
            .data_start()
            .ok_or_else(|| invalid("missing entry data offset"))?;
        let end = start
            .checked_add(file.size())
            .ok_or_else(|| invalid("entry offset overflow"))?;
        if end > file.central_header_start() {
            return Err(invalid("entry data overlaps ZIP metadata"));
        }
        if file.size() > 0 {
            spans.push((start, end));
        }
    }
    spans.sort_unstable();
    if spans.windows(2).any(|span| span[0].1 > span[1].0) {
        return Err(invalid("overlapping entry contents"));
    }
    if !project_found {
        return Err(invalid("missing project file"));
    }
    Ok(state)
}

pub(super) fn extract(
    archive: &mut ZipArchive<File>,
    directory: &Path,
    cancel: &AtomicBool,
    mut state: Progress,
    progress: &mut impl FnMut(Progress),
) -> Result<()> {
    fs::create_dir(directory.join("files"))?;
    let mut names = HashSet::new();
    for index in 0..archive.len() {
        check_cancel(cancel)?;
        let mut file = archive.by_index(index)?;
        let name = file.name()?.into_owned();
        let path = directory.join(&name);
        names.insert(name);
        let mut output = File::options().write(true).create_new(true).open(path)?;
        let size = file.size();
        copy_bounded(&mut file, &mut output, size, cancel, &mut state, progress)?;
        output.sync_all()?;
    }
    let json = fs::read_to_string(directory.join(project_file()))?;
    let mut project = Project::from_json(&json, None)?;
    project
        .validate_media_references()
        .map_err(PackageError::Invalid)?;
    if project
        .media
        .iter()
        .any(|item| item.path.as_os_str().is_empty())
    {
        return Err(invalid("empty media path"));
    }
    let mut referenced = HashSet::new();
    let mut valid = true;
    project.for_each_path_mut(|path| {
        if path.as_os_str().is_empty() {
            return;
        }
        let Some(name) = path.to_str() else {
            valid = false;
            return;
        };
        if !dependencies::valid_asset_name(name) || !names.contains(name) {
            valid = false;
        }
        referenced.insert(name.to_owned());
    });
    if !valid || referenced.len() + 1 != names.len() {
        return Err(invalid("project dependencies do not match the archive"));
    }
    Ok(())
}
