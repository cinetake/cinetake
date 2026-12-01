use std::collections::HashMap;

use super::*;

pub(super) struct Dependency {
    pub source: PathBuf,
    pub name: String,
    pub size: u64,
}

pub(super) fn collect(
    project: &Project,
    cancel: &AtomicBool,
) -> Result<(Project, Vec<Dependency>)> {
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
    let mut result = project.clone();
    let mut files = Vec::new();
    let mut names = HashMap::<PathBuf, String>::new();
    let mut error = None;
    result.for_each_path_mut(|path| {
        if error.is_some() || path.as_os_str().is_empty() {
            return;
        }
        let mut add = || -> Result<String> {
            check_cancel(cancel)?;
            let canonical = path.canonicalize().map_err(|e| {
                if e.kind() == io::ErrorKind::NotFound {
                    PackageError::MissingFile(path.clone())
                } else {
                    e.into()
                }
            })?;
            if let Some(name) = names.get(&canonical) {
                return Ok(name.clone());
            }
            let metadata = fs::metadata(&canonical)?;
            if !metadata.is_file() {
                return Err(invalid("dependency is not a regular file"));
            }
            if metadata.len() > MAX_FILE_BYTES || files.len() + 1 >= MAX_FILES {
                return Err(invalid("too many or oversized dependencies"));
            }
            let extension = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("bin")
                .to_ascii_lowercase();
            let extension = if !extension.is_empty()
                && extension.len() <= 12
                && extension.bytes().all(|b| b.is_ascii_alphanumeric())
            {
                &extension
            } else {
                "bin"
            };
            let name = format!("files/{:08}.{extension}", files.len());
            files.push(Dependency {
                source: canonical.clone(),
                name: name.clone(),
                size: metadata.len(),
            });
            names.insert(canonical, name.clone());
            Ok(name)
        };
        match add() {
            Ok(name) => *path = PathBuf::from(name),
            Err(reason) => error = Some(reason),
        }
    });
    if let Some(error) = error {
        return Err(error);
    }
    Ok((result, files))
}

/// Accept precisely the names emitted by this format, on every host OS. This
/// excludes drive prefixes, backslashes, alternate streams and device names.
pub(super) fn valid_asset_name(name: &str) -> bool {
    let Some(tail) = name.strip_prefix("files/") else {
        return false;
    };
    let Some((number, extension)) = tail.split_once('.') else {
        return false;
    };
    number.len() == 8
        && number.bytes().all(|b| b.is_ascii_digit())
        && !extension.is_empty()
        && extension.len() <= 12
        && extension
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}
