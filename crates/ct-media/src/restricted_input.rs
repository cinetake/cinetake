//! Process-local input grants with a file-backed primary stream and no secondary I/O.
//!
//! Registration is Windows-only. Entries are deliberately retained for the process
//! lifetime: dropping a lease, closing a document or disabling automation cannot
//! turn an already granted path back into an unrestricted FFmpeg input. Callers
//! must validate and pin the local path and its ancestors before registration.
//! This is parser access control, not an operating-system sandbox.

use std::cell::Cell;
use std::ffi::CStr;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Arc, Mutex};

use ffmpeg::ffi;
use ffmpeg_next as ffmpeg;

thread_local! {
    static PRIMARY_FILES_ONLY: Cell<bool> = const { Cell::new(false) };
    static ALLOWLIST: Cell<Option<(&'static CStr, &'static CStr)>> = const { Cell::new(None) };
}

/// Like [`with_primary_files_only`], and every input this call opens may use only
/// the named demuxers, and its own stream analysis only the named decoders (FFmpeg's
/// `format_whitelist` and `codec_whitelist`, comma separated). A file of any other
/// format fails to open before that format's header reader runs. A decoder the
/// caller opens afterwards is the caller's to choose: compare the reported codec
/// with the same list first.
pub fn with_input_allowlist<T>(
    demuxers: &'static CStr,
    decoders: &'static CStr,
    work: impl FnOnce() -> T,
) -> T {
    struct Restore(Option<(&'static CStr, &'static CStr)>);
    impl Drop for Restore {
        fn drop(&mut self) {
            ALLOWLIST.with(|list| list.set(self.0));
        }
    }
    let previous = ALLOWLIST.with(|list| list.replace(Some((demuxers, decoders))));
    let _restore = Restore(previous);
    with_primary_files_only(work)
}

/// Opens inputs initiated by this synchronous call through file-backed primary
/// I/O with secondary protocols refused. The caller must validate/pin its local
/// file inventory first. Already opened contexts retain their original policy;
/// spawned Rust threads do not inherit this scope. Native callbacks on contexts
/// opened here keep the refusal after the scope returns. No process registry,
/// user setting or ordinary input outside this call is changed.
pub fn with_primary_files_only<T>(work: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            PRIMARY_FILES_ONLY.with(|flag| flag.set(self.0));
        }
    }
    let previous = PRIMARY_FILES_ONLY.with(|flag| flag.replace(true));
    let _restore = Restore(previous);
    work()
}

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::LocalInputLease;

#[cfg(not(windows))]
#[derive(Debug)]
pub struct LocalInputLease;

#[cfg(not(windows))]
impl LocalInputLease {
    pub fn register(_paths: &[std::path::PathBuf]) -> io::Result<Self> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "restricted input grants currently require Windows",
        ))
    }

    pub fn probe(&self, _path: &Path) -> crate::Result<ct_model::MediaInfo> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "unsupported input grant").into())
    }
}

/// Ordinary sources keep FFmpeg's filename-based route, opened as one literal file
/// (never an image-sequence pattern). A registered source always
/// uses the pinned bytes, including when its caller's lease has already been dropped.
pub(crate) fn open(path: &Path) -> Result<ffmpeg::format::context::Input, ffmpeg::Error> {
    // A file named as an editing copy is opened as what the editor wrote and as
    // nothing else, whoever asks (see `editing_copy`).
    if crate::editing_copy::named(path) {
        use crate::editing_copy::{DECODERS, DEMUXERS, check};
        // A marked name may only narrow the surrounding caller's grant.
        let mut decoders = DECODERS;
        if let Some((formats, codecs)) = ALLOWLIST.get() {
            let contains = |list: &CStr, name: &[u8]| {
                list.to_bytes()
                    .split(|b| *b == b',')
                    .any(|part| part == name)
            };
            if !contains(formats, b"matroska") {
                return Err(denied());
            }
            decoders = match (contains(codecs, b"ffv1"), contains(codecs, b"pcm_f32le")) {
                (true, true) => DECODERS,
                (true, false) => c"ffv1",
                (false, true) => c"pcm_f32le",
                (false, false) => return Err(denied()),
            };
        }
        let input = with_input_allowlist(DEMUXERS, decoders, || open_as_named(path))?;
        check(&input)?;
        if decoders != DECODERS
            && !input
                .streams()
                .all(|stream| stream.parameters().id().name().as_bytes() == decoders.to_bytes())
        {
            return Err(denied());
        }
        return Ok(input);
    }
    open_as_named(path)
}

fn open_as_named(path: &Path) -> Result<ffmpeg::format::context::Input, ffmpeg::Error> {
    #[cfg(windows)]
    if let Some(file) = windows::lookup(path).map_err(|_| denied())? {
        return open_file(file);
    }
    if PRIMARY_FILES_ONLY.with(Cell::get) {
        let file = std::fs::File::open(path).map_err(|_| denied())?;
        if !file.metadata().map_err(|_| denied())?.is_file() {
            return Err(denied());
        }
        return open_file(Arc::new(Mutex::new(file)));
    }
    // FFmpeg's filename API panics on names that are not UTF-8 C strings, and
    // Windows names can hold unpaired surrogates. Open such a file by its handle
    // and probe its bytes (never a secondary input) instead.
    if path.to_str().is_none_or(|text| text.contains('\0')) {
        let file =
            std::fs::File::open(path).map_err(|_| ffmpeg::Error::Other { errno: ffi::ENOENT })?;
        if !file.metadata().is_ok_and(|metadata| metadata.is_file()) {
            return Err(ffmpeg::Error::Other { errno: ffi::EINVAL });
        }
        return open_file(Arc::new(Mutex::new(file)));
    }
    // An ordinary source is one literal file. Without this, the image2 demuxer
    // expands `%d`-style names into a numbered sequence of sibling files.
    let mut options = ffmpeg::Dictionary::new();
    options.set("pattern_type", "none");
    ffmpeg::format::input_with_dictionary(path, options)
}

fn denied() -> ffmpeg::Error {
    ffmpeg::Error::Other { errno: ffi::EACCES }
}

/// An independent logical cursor; seeking and reading the shared handle happen
/// under one lock. File::try_clone would share the OS cursor and is not sufficient.
#[derive(Debug)]
struct FileCursor {
    file: Arc<Mutex<std::fs::File>>,
    position: u64,
}

impl Read for FileCursor {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        let mut file = self
            .file
            .lock()
            .map_err(|_| io::Error::other("input lock poisoned"))?;
        file.seek(SeekFrom::Start(self.position))?;
        let read = file.read(bytes)?;
        self.position = self
            .position
            .checked_add(read as u64)
            .ok_or_else(|| io::Error::other("input position overflow"))?;
        Ok(read)
    }
}

impl Seek for FileCursor {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let position = match from {
            SeekFrom::Start(position) => i128::from(position),
            SeekFrom::Current(offset) => i128::from(self.position) + i128::from(offset),
            SeekFrom::End(offset) => {
                let file = self
                    .file
                    .lock()
                    .map_err(|_| io::Error::other("input lock poisoned"))?;
                i128::from(file.metadata()?.len()) + i128::from(offset)
            }
        };
        // FFmpeg's seek callback returns signed positions; never alias an error code.
        if !(0..=i128::from(i64::MAX)).contains(&position) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid input seek",
            ));
        }
        self.position = position as u64;
        Ok(self.position)
    }
}

fn open_file(
    file: Arc<Mutex<std::fs::File>>,
) -> Result<ffmpeg::format::context::Input, ffmpeg::Error> {
    crate::init();
    let mut stream =
        ffmpeg::format::context::StreamIo::from_read_seek(FileCursor { file, position: 0 })?;
    // SAFETY: this context is uniquely owned until transferred to Input. StreamIo
    // owns its callback state/buffer and outlives avformat_close_input on all paths.
    unsafe {
        let mut context = ffi::avformat_alloc_context();
        if context.is_null() {
            return Err(ffmpeg::Error::Other { errno: ffi::ENOMEM });
        }
        (*context).pb = stream.as_mut_ptr();
        (*context).flags |= ffi::AVFMT_FLAG_CUSTOM_IO;
        (*context).io_open = Some(deny_secondary);

        // Nested demuxers such as concat copy protocol lists, but do not all copy
        // io_open. A non-null empty whitelist denies every protocol before its
        // url_open callback. The primary has already been opened by Rust.
        let option = ffi::av_opt_set(
            context.cast(),
            c"protocol_whitelist".as_ptr(),
            c"".as_ptr(),
            0,
        );
        if option < 0 {
            ffi::avformat_free_context(context);
            return Err(ffmpeg::Error::from(option));
        }
        if let Some((demuxers, decoders)) = ALLOWLIST.with(Cell::get) {
            for (name, list) in [
                (c"format_whitelist", demuxers),
                (c"codec_whitelist", decoders),
            ] {
                let option = ffi::av_opt_set(context.cast(), name.as_ptr(), list.as_ptr(), 0);
                if option < 0 {
                    ffi::avformat_free_context(context);
                    return Err(ffmpeg::Error::from(option));
                }
            }
        }

        // Probe only actual bytes. No filename/pattern hint may turn this primary
        // into an image sequence, device or URL-based input. NOFILE demuxers do not
        // use our primary stream and are refused before their read_header runs.
        let score = ffi::av_probe_input_buffer2(
            (*context).pb,
            &mut (*context).iformat,
            c"".as_ptr(),
            context.cast(),
            0,
            0,
        );
        if score < 0 || (*context).iformat.is_null() {
            ffi::avformat_free_context(context);
            return Err(if score < 0 {
                ffmpeg::Error::from(score)
            } else {
                denied()
            });
        }
        if (*(*context).iformat).flags & ffi::AVFMT_NOFILE != 0 {
            ffi::avformat_free_context(context);
            return Err(denied());
        }
        let format = (*context).iformat;
        let result =
            ffi::avformat_open_input(&mut context, c"".as_ptr(), format, std::ptr::null_mut());
        if result < 0 {
            // avformat_open_input frees and nulls a supplied context on failure;
            // CUSTOM_IO deliberately leaves our StreamIo for Rust to release.
            return Err(ffmpeg::Error::from(result));
        }
        let result = ffi::avformat_find_stream_info(context, std::ptr::null_mut());
        if result < 0 {
            ffi::avformat_close_input(&mut context);
            return Err(ffmpeg::Error::from(result));
        }
        Ok(ffmpeg::format::context::Input::wrap_with_custom_io(
            context, stream,
        ))
    }
}

unsafe extern "C" fn deny_secondary(
    _context: *mut ffi::AVFormatContext,
    output: *mut *mut ffi::AVIOContext,
    _url: *const std::ffi::c_char,
    _flags: std::ffi::c_int,
    _options: *mut *mut ffi::AVDictionary,
) -> std::ffi::c_int {
    if !output.is_null() {
        // SAFETY: the callback's output pointer is supplied by FFmpeg. Refusal
        // publishes no context and performs no filesystem/network operation.
        unsafe { *output = std::ptr::null_mut() };
    }
    ffi::AVERROR(ffi::EACCES)
}

#[cfg(all(test, windows))]
mod tests;
