//! Actual loaded renderer identity. Discovery is read-only and never searches PATH.
use super::check;
use crate::scene_package::capture::{FontEnvironment, RenderEnvironment};
use ct_render::GpuContext;
use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, atomic::AtomicBool};

pub(super) struct Environment {
    pub render: RenderEnvironment,
    gpu: Arc<GpuContext>,
}

impl Environment {
    pub fn capture(gpu: Arc<GpuContext>, cancel: &AtomicBool) -> io::Result<Self> {
        let render = snapshot(&gpu, cancel)?;
        Ok(Self { render, gpu })
    }

    pub fn verify(&self, cancel: &AtomicBool) -> io::Result<()> {
        let current = snapshot(&self.gpu, cancel)?;
        if current.renderer != self.render.renderer
            || current.renderer_files != self.render.renderer_files
            || current.fonts.identity != self.render.fonts.identity
            || current.fonts.files != self.render.fonts.files
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "renderer or font environment changed",
            ));
        }
        Ok(())
    }
}

fn snapshot(gpu: &GpuContext, cancel: &AtomicBool) -> io::Result<RenderEnvironment> {
    check(cancel)?;
    let mut font_hash = HashWriter::new(cancel);
    let files = ct_draw::write_font_environment(&mut font_hash)?;
    let fonts = FontEnvironment {
        identity: format!("sha256:{:x}", font_hash.hash.finalize()),
        files,
    };
    let renderer_files = loaded_binaries()?;
    let mut renderer = Sha256::new();
    part(&mut renderer, b"ct-scene-loaded-renderer-v1");
    for path in &renderer_files {
        check(cancel)?;
        let path_text = path
            .to_str()
            .ok_or_else(|| io::Error::other("renderer path is not Unicode"))?;
        part(&mut renderer, path_text.as_bytes());
        let (bytes, hash) = binary_hash(path, cancel)?;
        part(&mut renderer, &bytes.to_le_bytes());
        part(&mut renderer, &hash);
    }
    // These complete value-only Debug records contain no handles or pointers.
    // Their representation is versioned by the executable bytes above; do not
    // claim cross-build equivalence or drop newly added limits/adapter fields.
    for value in [
        format!("{:?}", gpu.device.adapter_info()),
        format!("{:?}", gpu.device.limits()),
        format!("{:?}", gpu.device.features()),
    ] {
        part(&mut renderer, value.as_bytes());
    }
    check(cancel)?;
    Ok(RenderEnvironment {
        renderer: format!("sha256:{:x}", renderer.finalize()),
        renderer_files,
        fonts,
    })
}

fn part(hash: &mut Sha256, value: &[u8]) {
    hash.update((value.len() as u64).to_le_bytes());
    hash.update(value);
}

struct HashWriter<'a> {
    hash: Sha256,
    cancel: &'a AtomicBool,
}
impl<'a> HashWriter<'a> {
    fn new(cancel: &'a AtomicBool) -> Self {
        Self {
            hash: Sha256::new(),
            cancel,
        }
    }
}
impl Write for HashWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        check(self.cancel)?;
        let count = bytes.len().min(64 * 1024);
        self.hash.update(&bytes[..count]);
        Ok(count)
    }
    fn flush(&mut self) -> io::Result<()> {
        check(self.cancel)
    }
}

fn binary_hash(path: &Path, cancel: &AtomicBool) -> io::Result<(u64, [u8; 32])> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
        };
        options
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let mut file = options.open(path)?;
    let before = file.metadata()?;
    if !before.is_file() || fs::symlink_metadata(path)?.file_type().is_symlink() {
        return Err(io::Error::other("renderer binary is not an ordinary file"));
    }
    let held = same_file::Handle::from_file(file.try_clone()?)?;
    let mut hash = HashWriter::new(cancel);
    let mut bytes = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        check(cancel)?;
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        bytes = bytes
            .checked_add(count as u64)
            .ok_or_else(|| io::Error::other("renderer binary size overflow"))?;
        if bytes > before.len() {
            return Err(io::Error::other("renderer binary changed"));
        }
        hash.hash.update(&buffer[..count]);
    }
    let after = file.metadata()?;
    if bytes != before.len()
        || after.len() != bytes
        || after.modified()? != before.modified()?
        || held != same_file::Handle::from_path(path)?
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "renderer binary changed",
        ));
    }
    check(cancel)?;
    Ok((bytes, hash.hash.finalize().into()))
}

#[cfg(windows)]
fn loaded_binaries() -> io::Result<Vec<PathBuf>> {
    use ct_media::ffmpeg::ffi;
    use std::collections::BTreeSet;
    use std::ffi::CStr;
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GetModuleFileNameW, GetModuleHandleExW,
        GetProcAddress,
    };
    use windows_sys::Win32::System::ProcessStatus::{K32EnumProcessModulesEx, LIST_MODULES_ALL};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    // Enumeration returns borrowed snapshot handles. Only this separately
    // acquired reference has a balancing FreeLibrary; no LoadLibrary is used.
    struct Module(HMODULE);
    impl Module {
        fn at(address: *const ()) -> io::Result<Self> {
            let mut handle = std::ptr::null_mut();
            // SAFETY: FROM_ADDRESS interprets the value as an address, not a
            // string. A stale snapshot address fails rather than being used.
            if unsafe {
                GetModuleHandleExW(
                    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
                    address.cast(),
                    &mut handle,
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(Self(handle))
        }
        fn path(&self) -> io::Result<PathBuf> {
            let mut name = vec![0u16; 32_768];
            // SAFETY: our reference keeps the module loaded during bounded lookup.
            let length = unsafe { GetModuleFileNameW(self.0, name.as_mut_ptr(), name.len() as u32) }
                as usize;
            if length == 0 {
                return Err(io::Error::last_os_error());
            }
            if length >= name.len() {
                return Err(io::Error::other("loaded renderer path is truncated"));
            }
            Ok(PathBuf::from(std::ffi::OsString::from_wide(
                &name[..length],
            )))
        }
    }
    impl Drop for Module {
        fn drop(&mut self) {
            // SAFETY: only handles acquired with a counted reference enter Module.
            unsafe {
                FreeLibrary(self.0);
            }
        }
    }

    type Version = unsafe extern "C" fn() -> u32;
    let components: [(&str, &CStr, Version); 7] = [
        ("avcodec", c"avcodec_version", ffi::avcodec_version),
        ("avformat", c"avformat_version", ffi::avformat_version),
        ("avutil", c"avutil_version", ffi::avutil_version),
        ("avfilter", c"avfilter_version", ffi::avfilter_version),
        ("avdevice", c"avdevice_version", ffi::avdevice_version),
        ("swscale", c"swscale_version", ffi::swscale_version),
        ("swresample", c"swresample_version", ffi::swresample_version),
    ];
    let compiled_majors = [
        ffi::LIBAVCODEC_VERSION_MAJOR,
        ffi::LIBAVFORMAT_VERSION_MAJOR,
        ffi::LIBAVUTIL_VERSION_MAJOR,
        ffi::LIBAVFILTER_VERSION_MAJOR,
        ffi::LIBAVDEVICE_VERSION_MAJOR,
        ffi::LIBSWSCALE_VERSION_MAJOR,
        ffi::LIBSWRESAMPLE_VERSION_MAJOR,
    ];
    // The Windows shared-SDK contract names each component with its ABI major.
    // Read the actual imported runtime version; a Rust function address can be
    // an executable import thunk and is not used as a DLL identity.
    let contracts = components
        .into_iter()
        .zip(compiled_majors)
        .map(|((prefix, symbol, version), major)| {
            // SAFETY: these are the linked FFmpeg no-argument C version functions.
            let version = unsafe { version() };
            if major <= 0 || version >> 16 != major as u32 {
                return Err(io::Error::other(
                    "loaded FFmpeg ABI differs from the compiled shared SDK",
                ));
            }
            Ok((format!("{prefix}-{major}.dll"), symbol, version))
        })
        .collect::<io::Result<Vec<_>>>()?;

    let mut raw = vec![std::ptr::null_mut(); 4096];
    let capacity = (raw.len() * size_of::<HMODULE>()) as u32;
    let mut needed = 0u32;
    // SAFETY: only this process is queried, the array is sized in bytes, and the
    // returned handles remain borrowed. Snapshot instability is a refusal, not
    // an unbounded retry or a partial inventory.
    if unsafe {
        K32EnumProcessModulesEx(
            GetCurrentProcess(),
            raw.as_mut_ptr(),
            capacity,
            &mut needed,
            LIST_MODULES_ALL,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    if needed == 0 || needed > capacity || !(needed as usize).is_multiple_of(size_of::<HMODULE>()) {
        return Err(io::Error::other(
            "loaded module inventory exceeds its bounds",
        ));
    }
    raw.truncate(needed as usize / size_of::<HMODULE>());
    let mut addresses = BTreeSet::new();
    let mut modules = Vec::with_capacity(raw.len());
    for handle in raw {
        if handle.is_null() || !addresses.insert(handle as usize) {
            return Err(io::Error::other("loaded module snapshot is inconsistent"));
        }
        let module = Module::at(handle.cast())?;
        if module.0 != handle {
            return Err(io::Error::other("loaded module identity changed"));
        }
        let path = module.path()?;
        modules.push((module, path));
    }

    let executable = std::env::current_exe()?.canonicalize()?;
    let mut paths = BTreeSet::from([executable.clone()]);
    for (name, symbol, expected_version) in contracts {
        let mut matches = modules.iter().filter(|(_, path)| {
            path.file_name()
                .and_then(|value| value.to_str())
                .is_some_and(|value| value.eq_ignore_ascii_case(&name))
        });
        let (module, path) = matches
            .next()
            .ok_or_else(|| io::Error::other("expected FFmpeg component is not loaded"))?;
        if matches.next().is_some() {
            return Err(io::Error::other(
                "loaded FFmpeg component name is ambiguous",
            ));
        }
        // SAFETY: module is retained and the statically known export name is NUL
        // terminated. No ordinal lookup, search path or library loading occurs.
        let procedure = unsafe { GetProcAddress(module.0, symbol.as_ptr().cast()) }
            .ok_or_else(|| io::Error::other("loaded FFmpeg version export is missing"))?;
        let export_owner = Module::at(procedure as *const ())?;
        if export_owner.0 != module.0 {
            return Err(io::Error::other(
                "loaded FFmpeg version export is forwarded or inconsistent",
            ));
        }
        // SAFETY: this named FFmpeg export has the documented C unsigned(void)
        // signature. Keep both module references alive while invoking it.
        let actual_version = unsafe {
            let version: Version = std::mem::transmute(procedure);
            version()
        };
        if actual_version != expected_version {
            return Err(io::Error::other(
                "loaded FFmpeg component version differs from the linked runtime",
            ));
        }
        let path = path.canonicalize()?;
        if path == executable || !paths.insert(path) {
            return Err(io::Error::other(
                "FFmpeg components do not identify distinct loaded libraries",
            ));
        }
    }
    Ok(paths.into_iter().collect())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn loaded_ffmpeg_modules_are_discovered_without_a_gpu_or_path_search() {
        let paths = loaded_binaries().unwrap();
        let executable = std::env::current_exe().unwrap().canonicalize().unwrap();
        assert_eq!(paths.len(), 8);
        assert!(paths.contains(&executable));
        for prefix in [
            "avcodec-",
            "avformat-",
            "avutil-",
            "avfilter-",
            "avdevice-",
            "swscale-",
            "swresample-",
        ] {
            let candidates: Vec<_> = paths
                .iter()
                .filter(|path| {
                    path.file_name()
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .to_ascii_lowercase()
                        .starts_with(prefix)
                })
                .collect();
            assert_eq!(candidates.len(), 1, "{prefix}");
            assert_ne!(*candidates[0], executable);
            assert_eq!(
                candidates[0]
                    .extension()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .to_ascii_lowercase(),
                "dll"
            );
            assert!(candidates[0].is_file());
        }
    }
}

#[cfg(not(windows))]
fn loaded_binaries() -> io::Result<Vec<PathBuf>> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "loaded renderer discovery is not implemented on this platform",
    ))
}
