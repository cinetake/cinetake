//! Cameras through Media Foundation: listing, choosing a capture mode and reading BGRA
//! pictures with a source reader.
//!
//! The Media Foundation libraries are loaded at run time: Windows editions without the
//! media features lack them, and the program must still start there (without webcam).

use std::ffi::c_void;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, unbounded};
use ct_model::FrameRate;
use windows::Win32::Media::MediaFoundation::{
    IMF2DBuffer, IMFActivate, IMFAttributes, IMFMediaBuffer, IMFMediaEvent, IMFMediaSource,
    IMFMediaType, IMFSample, IMFSourceReader, IMFSourceReaderCallback,
    IMFSourceReaderCallback_Impl, MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK, MF_MT_DEFAULT_STRIDE,
    MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
    MF_SOURCE_READER_ALL_STREAMS, MF_SOURCE_READER_ASYNC_CALLBACK,
    MF_SOURCE_READER_DISCONNECT_MEDIASOURCE_ON_SHUTDOWN,
    MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
    MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED, MF_SOURCE_READERF_ENDOFSTREAM,
    MF_SOURCE_READERF_ERROR, MF_VERSION, MFMediaType_Video, MFSTARTUP_NOSOCKET, MFVideoFormat_I420,
    MFVideoFormat_IYUV, MFVideoFormat_MJPG, MFVideoFormat_NV12, MFVideoFormat_RGB24,
    MFVideoFormat_RGB32, MFVideoFormat_YUY2,
};
use windows::Win32::System::Com::{
    COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::core::{GUID, HRESULT, HSTRING, Interface, PCWSTR, PWSTR, Ref, implement};

use crate::webcam::{
    CameraDevice, CameraFormat, CameraFrame, CameraMode, CameraResolution, FrameSource,
    MAX_MODE_ATTEMPTS, WebcamError, rank_modes,
};

/// `MF_E_NOT_FOUND`-like results of opening a camera that is gone.
const NOT_FOUND: [HRESULT; 2] = [
    HRESULT(0x8007_0002_u32 as i32), // ERROR_FILE_NOT_FOUND
    HRESULT(0xC00D_36D5_u32 as i32), // MF_E_NOT_FOUND
];

/// The system's text for an error, or its code where there is none.
fn device_error(err: windows::core::Error) -> WebcamError {
    let text = err.message().trim().to_owned();
    WebcamError::Device(if text.is_empty() {
        // A code reads the same in every language.
        format!("0x{:08X}", err.code().0 as u32)
    } else {
        text
    })
}

// ---------------------------------------------------------------- run-time linking

type CreateAttributes = unsafe extern "system" fn(*mut *mut c_void, u32) -> HRESULT;
type EnumDeviceSources =
    unsafe extern "system" fn(*mut c_void, *mut *mut *mut c_void, *mut u32) -> HRESULT;
type CreateDeviceSource = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
type CreateMediaType = unsafe extern "system" fn(*mut *mut c_void) -> HRESULT;
type CreateSourceReader =
    unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;
type Startup = unsafe extern "system" fn(u32, u32) -> HRESULT;

/// The Media Foundation functions used here.
struct Api {
    create_attributes: CreateAttributes,
    enum_device_sources: EnumDeviceSources,
    create_device_source: CreateDeviceSource,
    create_media_type: CreateMediaType,
    create_source_reader: CreateSourceReader,
}

/// Loads Media Foundation and starts it once per process.
fn api() -> Result<&'static Api, WebcamError> {
    static API: OnceLock<Result<Api, String>> = OnceLock::new();
    API.get_or_init(load)
        .as_ref()
        .map_err(|err| WebcamError::Unavailable(err.clone()))
}

fn load() -> Result<Api, String> {
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    let library = |name: &str| {
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: a NUL-terminated name; only the system folder is searched. The
        // libraries stay loaded for the life of the process.
        let module = unsafe {
            LoadLibraryExW(
                wide.as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if module.is_null() {
            Err(format!(
                "{name} is not available (Media Feature Pack missing?)"
            ))
        } else {
            Ok(module)
        }
    };
    let (mfplat, mf, readwrite) = (
        library("mfplat.dll")?,
        library("mf.dll")?,
        library("mfreadwrite.dll")?,
    );
    let function = |module, name: &str| {
        let name = format!("{name}\0");
        // SAFETY: a NUL-terminated name in a loaded module.
        unsafe { GetProcAddress(module, name.as_ptr()) }.ok_or_else(|| format!("{name} missing"))
    };
    // SAFETY: the signatures match the documented Media Foundation functions.
    unsafe {
        let startup: Startup = cast(function(mfplat, "MFStartup")?);
        startup(MF_VERSION, MFSTARTUP_NOSOCKET)
            .ok()
            .map_err(|e| format!("MFStartup: {}", e.message()))?;
        Ok(Api {
            create_attributes: cast(function(mfplat, "MFCreateAttributes")?),
            enum_device_sources: cast(function(mf, "MFEnumDeviceSources")?),
            create_device_source: cast(function(mf, "MFCreateDeviceSource")?),
            create_media_type: cast(function(mfplat, "MFCreateMediaType")?),
            create_source_reader: cast(function(readwrite, "MFCreateSourceReaderFromMediaSource")?),
        })
    }
}

/// A function looked up at run time, as the function pointer type `F` it really is.
///
/// # Safety
/// `F` must be a function pointer with the function's actual signature.
unsafe fn cast<F: Copy>(function: unsafe extern "system" fn() -> isize) -> F {
    assert_eq!(size_of::<F>(), size_of_val(&function));
    // SAFETY: both are function pointers of the same size; the caller vouches for the
    // signature.
    unsafe { std::mem::transmute_copy(&function) }
}

impl Api {
    fn attributes(&self, size: u32) -> windows::core::Result<IMFAttributes> {
        let mut raw = std::ptr::null_mut();
        // SAFETY: the function fills `raw` with a new reference on success.
        unsafe {
            (self.create_attributes)(&mut raw, size).ok()?;
            Ok(IMFAttributes::from_raw(raw))
        }
    }

    fn media_type(&self) -> windows::core::Result<IMFMediaType> {
        let mut raw = std::ptr::null_mut();
        // SAFETY: as above.
        unsafe {
            (self.create_media_type)(&mut raw).ok()?;
            Ok(IMFMediaType::from_raw(raw))
        }
    }

    fn device_source(&self, attributes: &IMFAttributes) -> windows::core::Result<IMFMediaSource> {
        let mut raw = std::ptr::null_mut();
        // SAFETY: as above; `attributes` stays alive for the call.
        unsafe {
            (self.create_device_source)(attributes.as_raw(), &mut raw).ok()?;
            Ok(IMFMediaSource::from_raw(raw))
        }
    }

    fn source_reader(
        &self,
        source: &IMFMediaSource,
        attributes: &IMFAttributes,
    ) -> windows::core::Result<IMFSourceReader> {
        let mut raw = std::ptr::null_mut();
        // SAFETY: as above.
        unsafe {
            (self.create_source_reader)(source.as_raw(), attributes.as_raw(), &mut raw).ok()?;
            Ok(IMFSourceReader::from_raw(raw))
        }
    }
}

// ---------------------------------------------------------------- COM

/// Joins the calling thread to the multithreaded COM apartment while it lives.
struct ComThread {
    initialized: bool,
}

impl ComThread {
    fn enter() -> Self {
        crate::win::ensure_mta();
        // SAFETY: plain COM call. A thread that is already in a single-threaded
        // apartment (the UI thread) keeps it; Media Foundation works there too.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self {
            initialized: hr.is_ok(),
        }
    }
}

impl Drop for ComThread {
    fn drop(&mut self) {
        if self.initialized {
            // SAFETY: balances the successful CoInitializeEx on this thread.
            unsafe { CoUninitialize() };
        }
    }
}

// ---------------------------------------------------------------- devices

/// Attributes that select video capture devices, optionally one by its device path.
fn capture_attributes(api: &Api, link: Option<&str>) -> windows::core::Result<IMFAttributes> {
    let attributes = api.attributes(2)?;
    // SAFETY: plain attribute calls; the string outlives the call that copies it.
    unsafe {
        attributes.SetGUID(
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        )?;
        if let Some(link) = link {
            let link = HSTRING::from(link);
            attributes.SetString(
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
                PCWSTR(link.as_ptr()),
            )?;
        }
    }
    Ok(attributes)
}

fn string(attributes: &IMFAttributes, key: &GUID) -> Option<String> {
    let mut value = PWSTR::null();
    let mut length = 0;
    // SAFETY: the string is allocated by the call and freed here.
    unsafe {
        attributes
            .GetAllocatedString(key, &mut value, &mut length)
            .ok()?;
        let text = value.to_string().ok();
        CoTaskMemFree(Some(value.0 as *const c_void));
        text
    }
}

/// The cameras Media Foundation offers (webcams, capture cards, virtual cameras).
pub fn devices() -> Result<Vec<CameraDevice>, WebcamError> {
    let _com = ComThread::enter();
    let api = api()?;
    let attributes = capture_attributes(api, None).map_err(device_error)?;
    let mut list: *mut *mut c_void = std::ptr::null_mut();
    let mut count = 0u32;
    // SAFETY: the function allocates an array of `count` references; each is taken
    // over (and released) here, then the array is freed.
    unsafe {
        (api.enum_device_sources)(attributes.as_raw(), &mut list, &mut count)
            .ok()
            .map_err(device_error)?;
        if list.is_null() {
            return Ok(Vec::new());
        }
        let mut devices = Vec::new();
        for i in 0..count as usize {
            let raw = *list.add(i);
            if raw.is_null() {
                continue;
            }
            let activate = IMFActivate::from_raw(raw);
            let id = string(
                &activate,
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
            );
            let name = string(&activate, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME);
            if let Some(id) = id {
                devices.push(CameraDevice {
                    name: name.unwrap_or_else(|| id.clone()),
                    id,
                });
            }
        }
        CoTaskMemFree(Some(list as *const c_void));
        Ok(devices)
    }
}

// ---------------------------------------------------------------- modes

fn format_of(subtype: GUID) -> CameraFormat {
    match subtype {
        s if s == MFVideoFormat_NV12 => CameraFormat::Nv12,
        s if s == MFVideoFormat_YUY2 => CameraFormat::Yuy2,
        s if s == MFVideoFormat_I420 || s == MFVideoFormat_IYUV => CameraFormat::Nv12,
        s if s == MFVideoFormat_MJPG => CameraFormat::Mjpeg,
        s if s == MFVideoFormat_RGB32 || s == MFVideoFormat_RGB24 => CameraFormat::Rgb,
        _ => CameraFormat::Other,
    }
}

/// Splits a packed `(high << 32) | low` attribute value.
fn pair(value: u64) -> (u32, u32) {
    ((value >> 32) as u32, value as u32)
}

/// The capture mode a media type describes (`None` for other than video).
fn describe(media_type: &IMFMediaType) -> Option<CameraMode> {
    // SAFETY: plain attribute reads.
    unsafe {
        if media_type.GetGUID(&MF_MT_MAJOR_TYPE).ok()? != MFMediaType_Video {
            return None;
        }
        let subtype = media_type.GetGUID(&MF_MT_SUBTYPE).ok()?;
        let (width, height) = pair(media_type.GetUINT64(&MF_MT_FRAME_SIZE).ok()?);
        let rate = match media_type.GetUINT64(&MF_MT_FRAME_RATE).map(pair) {
            Ok((num, den)) if num > 0 && den > 0 => FrameRate::new(num, den),
            _ => FrameRate::FPS_30,
        };
        (width > 0 && height > 0).then_some(CameraMode {
            width,
            height,
            rate,
            format: format_of(subtype),
        })
    }
}

// ---------------------------------------------------------------- camera

/// Pixel layout of the pictures the reader hands out.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Output {
    Bgra,
    Nv12,
}

#[derive(Debug, Clone, Copy)]
struct Layout {
    output: Output,
    width: u32,
    height: u32,
    /// Bytes from one row to the next; negative for bottom-up pictures.
    stride: i32,
}

const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

/// How long [`MfCamera::next_frame`] waits for a picture before it returns `Ok(None)`,
/// so the camera thread can look whether to stop.
const QUIET: Duration = Duration::from_millis(100);

/// The source reader's answer to one request for a picture.
struct Delivery {
    status: HRESULT,
    flags: u32,
    sample: Option<IMFSample>,
    /// When it arrived.
    at: Instant,
}

// SAFETY: Media Foundation samples are free-threaded; a delivery only moves from the
// reader's work queue thread to the camera thread.
unsafe impl Send for Delivery {}

/// Passes the source reader's answers, which arrive on a Media Foundation work queue
/// thread, to the camera thread.
#[implement(IMFSourceReaderCallback)]
struct ReaderCallback {
    deliveries: Sender<Delivery>,
}

impl IMFSourceReaderCallback_Impl for ReaderCallback_Impl {
    fn OnReadSample(
        &self,
        status: HRESULT,
        _stream: u32,
        flags: u32,
        _timestamp: i64,
        sample: Ref<IMFSample>,
    ) -> windows::core::Result<()> {
        let _ = self.deliveries.send(Delivery {
            status,
            flags,
            sample: sample.cloned(),
            at: Instant::now(),
        });
        Ok(())
    }

    fn OnFlush(&self, _stream: u32) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnEvent(&self, _stream: u32, _event: Ref<IMFMediaEvent>) -> windows::core::Result<()> {
        Ok(())
    }
}

/// An open camera. Lives on the thread that opened it.
///
/// The source reader runs asynchronously: a synchronous read waits for a picture
/// without a limit (and cannot be cancelled), so a camera that sends nothing, such as a
/// capture card without a signal, could never be stopped.
pub struct MfCamera {
    reader: Option<IMFSourceReader>,
    source: IMFMediaSource,
    deliveries: Receiver<Delivery>,
    /// Whether a picture has been asked for and not delivered yet.
    waiting: bool,
    mode: CameraMode,
    modes: Vec<CameraMode>,
    layout: Layout,
    /// Last, so COM objects are released before the thread leaves the apartment.
    _com: ComThread,
}

/// Opens camera `id` (its device path) in the best mode for `resolution`.
pub fn open(id: &str, resolution: CameraResolution) -> Result<MfCamera, WebcamError> {
    let com = ComThread::enter();
    let api = api()?;
    let attributes = capture_attributes(api, Some(id)).map_err(device_error)?;
    let source = api.device_source(&attributes).map_err(|err| {
        if NOT_FOUND.contains(&err.code()) {
            WebcamError::NotFound
        } else {
            device_error(err)
        }
    })?;
    let (deliveries, received) = unbounded();
    let callback: IMFSourceReaderCallback = ReaderCallback { deliveries }.into();
    match configure(api, &source, &callback, resolution) {
        Ok((reader, mode, modes, layout)) => Ok(MfCamera {
            reader: Some(reader),
            source,
            deliveries: received,
            waiting: false,
            mode,
            modes,
            layout,
            _com: com,
        }),
        Err(err) => {
            // SAFETY: the source is not used afterwards.
            let _ = unsafe { source.Shutdown() };
            Err(err)
        }
    }
}

/// Picks the device mode (trying the best few for `resolution`) and creates a reader
/// that converts it to BGRA (or NV12) and answers through `callback`.
fn configure(
    api: &Api,
    source: &IMFMediaSource,
    callback: &IMFSourceReaderCallback,
    resolution: CameraResolution,
) -> Result<(IMFSourceReader, CameraMode, Vec<CameraMode>, Layout), WebcamError> {
    // SAFETY: plain Media Foundation calls on live objects.
    unsafe {
        let descriptor = source
            .CreatePresentationDescriptor()
            .map_err(device_error)?;
        let mut selected = Default::default();
        let mut stream = None;
        descriptor
            .GetStreamDescriptorByIndex(0, &mut selected, &mut stream)
            .map_err(device_error)?;
        let stream = stream.ok_or(WebcamError::Unsupported)?;
        let handler = stream.GetMediaTypeHandler().map_err(device_error)?;
        let mut types = Vec::new();
        let mut modes = Vec::new();
        for i in 0..handler.GetMediaTypeCount().map_err(device_error)? {
            if let Ok(media_type) = handler.GetMediaTypeByIndex(i)
                && let Some(mode) = describe(&media_type)
            {
                types.push(media_type);
                modes.push(mode);
            }
        }
        let current = handler
            .GetCurrentMediaType()
            .ok()
            .and_then(|t| describe(&t))
            .and_then(|c| modes.iter().position(|m| *m == c));
        let mut last_error = WebcamError::Unsupported;
        for index in rank_modes(&modes, current, resolution)
            .into_iter()
            .take(MAX_MODE_ATTEMPTS)
        {
            if let Err(err) = handler.SetCurrentMediaType(&types[index]) {
                last_error = device_error(err);
                continue;
            }
            match reader(api, source, callback) {
                Ok((reader, layout)) => return Ok((reader, modes[index], modes, layout)),
                Err(err) => {
                    log::debug!("camera mode {:?} unusable: {err}", modes[index]);
                    last_error = err;
                }
            }
        }
        Err(last_error)
    }
}

/// A source reader for the source's current mode that hands out BGRA, or NV12 where
/// the system cannot convert to BGRA, through `callback`.
fn reader(
    api: &Api,
    source: &IMFMediaSource,
    callback: &IMFSourceReaderCallback,
) -> Result<(IMFSourceReader, Layout), WebcamError> {
    let attributes = api.attributes(3).map_err(device_error)?;
    // SAFETY: plain Media Foundation calls on live objects.
    unsafe {
        attributes
            .SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)
            .map_err(device_error)?;
        attributes
            .SetUnknown(&MF_SOURCE_READER_ASYNC_CALLBACK, callback)
            .map_err(device_error)?;
        // The source is shut down by the camera itself, so a reader for a mode that
        // does not work can be dropped and another mode tried.
        attributes
            .SetUINT32(&MF_SOURCE_READER_DISCONNECT_MEDIASOURCE_ON_SHUTDOWN, 1)
            .map_err(device_error)?;
        let reader = api
            .source_reader(source, &attributes)
            .map_err(device_error)?;
        let mut last_error = None;
        for (subtype, output) in [
            (MFVideoFormat_RGB32, Output::Bgra),
            (MFVideoFormat_NV12, Output::Nv12),
        ] {
            let wanted = api.media_type().map_err(device_error)?;
            wanted
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(device_error)?;
            wanted
                .SetGUID(&MF_MT_SUBTYPE, &subtype)
                .map_err(device_error)?;
            match reader.SetCurrentMediaType(STREAM, None, &wanted) {
                Ok(()) => {
                    let layout = layout(&reader, output)?;
                    return Ok((reader, layout));
                }
                Err(err) => last_error = Some(device_error(err)),
            }
        }
        Err(last_error.unwrap_or(WebcamError::Unsupported))
    }
}

/// Size and row layout of the reader's current output.
fn layout(reader: &IMFSourceReader, output: Output) -> Result<Layout, WebcamError> {
    // SAFETY: plain Media Foundation calls on a live reader.
    unsafe {
        let current = reader.GetCurrentMediaType(STREAM).map_err(device_error)?;
        let (width, height) = pair(current.GetUINT64(&MF_MT_FRAME_SIZE).map_err(device_error)?);
        let stride = match current.GetUINT32(&MF_MT_DEFAULT_STRIDE) {
            Ok(stride) => stride as i32,
            // Media Foundation's rule: RGB is stored bottom-up, YUV top-down.
            Err(_) => match output {
                Output::Bgra => -(width as i32 * 4),
                Output::Nv12 => width as i32,
            },
        };
        if width == 0 || height == 0 {
            log::warn!("the camera reports no picture size");
            return Err(WebcamError::Unsupported);
        }
        Ok(Layout {
            output,
            width,
            height,
            stride,
        })
    }
}

impl MfCamera {
    /// Copies a locked picture: `first` points at the top row, rows are `pitch` bytes
    /// apart, and `length` bytes from `base` are readable (`None`: unknown, then only
    /// the rows of the picture itself are read).
    ///
    /// # Safety
    /// The rows (and for NV12 the chroma rows behind them) must be readable.
    unsafe fn copy(&self, first: *const u8, pitch: isize, length: Option<usize>) -> Vec<u8> {
        let Layout {
            output,
            width,
            height,
            ..
        } = self.layout;
        let (w, h) = (width as usize, height as usize);
        // SAFETY: the caller guarantees the rows are readable.
        let row = |y: usize, bytes: usize| unsafe {
            std::slice::from_raw_parts(first.offset(y as isize * pitch), bytes)
        };
        match output {
            Output::Bgra => {
                let mut bgra = Vec::with_capacity(w * h * 4);
                for y in 0..h {
                    bgra.extend_from_slice(row(y, w * 4));
                }
                // The fourth byte of RGB32 is undefined.
                for alpha in bgra.iter_mut().skip(3).step_by(4) {
                    *alpha = 255;
                }
                bgra
            }
            Output::Nv12 => {
                let luma_rows = nv12_chroma_row(length, pitch.unsigned_abs(), h);
                let mut bgra = Vec::with_capacity(w * h * 4);
                for y in 0..h {
                    nv12_row(row(y, w), row(luma_rows + y / 2, w & !1), &mut bgra);
                }
                bgra
            }
        }
    }

    /// The picture of a sample as tightly packed BGRA.
    fn picture(&self, sample: &IMFSample) -> Result<Vec<u8>, WebcamError> {
        // SAFETY: buffers are locked while their memory is read and unlocked after.
        unsafe {
            let buffer: IMFMediaBuffer =
                sample.ConvertToContiguousBuffer().map_err(device_error)?;
            let length = buffer.GetCurrentLength().ok().map(|l| l as usize);
            if let Ok(buffer_2d) = buffer.cast::<IMF2DBuffer>() {
                let mut first = std::ptr::null_mut();
                let mut pitch = 0;
                buffer_2d
                    .Lock2D(&mut first, &mut pitch)
                    .map_err(device_error)?;
                let picture = self.copy(first, pitch as isize, length);
                let _ = buffer_2d.Unlock2D();
                return Ok(picture);
            }
            let mut base = std::ptr::null_mut();
            let mut locked = 0;
            buffer
                .Lock(&mut base, None, Some(&raw mut locked))
                .map_err(device_error)?;
            let stride = self.layout.stride as isize;
            let rows = self.layout.height as usize;
            // The length also places the NV12 chroma rows that copy() reads; it must
            // cover them, not only the luma rows.
            let needed = required_bytes(self.layout.output, stride.unsigned_abs(), rows);
            let picture = if (locked as usize) < needed {
                log::warn!("the camera delivered a short picture: {locked} of {needed} bytes");
                Err(WebcamError::Faulty)
            } else {
                // Bottom-up pictures start with their last row.
                let first = if stride < 0 {
                    base.add(stride.unsigned_abs() * (rows - 1))
                } else {
                    base
                };
                Ok(self.copy(first, stride, Some(locked as usize)))
            };
            let _ = buffer.Unlock();
            picture
        }
    }
}

impl FrameSource for MfCamera {
    fn mode(&self) -> CameraMode {
        self.mode
    }

    fn modes(&self) -> Vec<CameraMode> {
        self.modes.clone()
    }

    fn next_frame(&mut self) -> Result<Option<CameraFrame>, WebcamError> {
        let Some(reader) = &self.reader else {
            return Err(WebcamError::Stopped);
        };
        if !self.waiting {
            // SAFETY: an asynchronous request; the answer comes through the callback.
            unsafe { reader.ReadSample(STREAM, 0, None, None, None, None) }
                .map_err(device_error)?;
            self.waiting = true;
        }
        let delivery = match self.deliveries.recv_timeout(QUIET) {
            Ok(delivery) => delivery,
            // The request stays open; the next call waits for it again.
            Err(RecvTimeoutError::Timeout) => return Ok(None),
            // The reader let go of its callback: it was shut down.
            Err(RecvTimeoutError::Disconnected) => return Err(WebcamError::Stopped),
        };
        self.waiting = false;
        delivery.status.ok().map_err(device_error)?;
        let flags = delivery.flags as i32;
        if flags & MF_SOURCE_READERF_ERROR.0 != 0 {
            return Err(WebcamError::Faulty);
        }
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 != 0 {
            return Err(WebcamError::Disconnected);
        }
        if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 != 0 {
            self.layout = layout(reader, self.layout.output)?;
        }
        // No sample: a gap in the stream.
        let Some(sample) = delivery.sample else {
            return Ok(None);
        };
        let bgra = self.picture(&sample)?;
        Ok(Some(CameraFrame {
            bgra: Arc::new(bgra),
            width: self.layout.width,
            height: self.layout.height,
            captured: delivery.at,
            sequence: 0,
        }))
    }
}

impl Drop for MfCamera {
    fn drop(&mut self) {
        if let Some(reader) = self.reader.take()
            && self.waiting
        {
            // Cancels the open request; in asynchronous mode this does not wait.
            // SAFETY: a plain call on the live reader.
            let _ = unsafe { reader.Flush(MF_SOURCE_READER_ALL_STREAMS.0 as u32) };
        }
        // SAFETY: the reader is gone; nothing uses the source afterwards.
        if let Err(err) = unsafe { self.source.Shutdown() } {
            log::debug!("closing the camera: {err}");
        }
    }
}

/// Bytes a plainly locked picture of `rows` rows `pitch` bytes apart must hold. NV12
/// keeps a chroma plane of half the rows (rounded up) behind its luma rows.
fn required_bytes(output: Output, pitch: usize, rows: usize) -> usize {
    let rows = match output {
        Output::Bgra => rows,
        Output::Nv12 => rows.saturating_add(rows.div_ceil(2)),
    };
    pitch.saturating_mul(rows)
}

/// The row at which the NV12 chroma plane starts. Drivers may pad the luma plane
/// below the picture; the buffer length (`None`: unknown) tells by how much.
/// Every chroma row read stays within `length` when it holds [`required_bytes`].
fn nv12_chroma_row(length: Option<usize>, pitch: usize, height: usize) -> usize {
    length
        .map(|len| len / pitch.max(1) * 2 / 3)
        .unwrap_or(height)
        .max(height)
}

/// Converts one row of NV12 (BT.601, limited range: what cameras deliver) to BGRA.
fn nv12_row(luma: &[u8], chroma: &[u8], out: &mut Vec<u8>) {
    for (x, &y) in luma.iter().enumerate() {
        let i = x & !1;
        let (u, v) = match chroma.get(i..i + 2) {
            Some(&[u, v]) => (u as i32 - 128, v as i32 - 128),
            _ => (0, 0),
        };
        let c = 298 * (y as i32 - 16) + 128;
        let channel = |value: i32| (value >> 8).clamp(0, 255) as u8;
        out.extend_from_slice(&[
            channel(c + 516 * u),
            channel(c - 100 * u - 208 * v),
            channel(c + 409 * v),
            255,
        ]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nv12_converts_with_studio_range() {
        let convert = |y: u8, u: u8, v: u8| {
            let mut out = Vec::new();
            nv12_row(&[y, y], &[u, v], &mut out);
            [out[2], out[1], out[0], out[3]]
        };
        assert_eq!(convert(16, 128, 128), [0, 0, 0, 255]);
        assert_eq!(convert(235, 128, 128), [255, 255, 255, 255]);
        let [r, g, b, _] = convert(81, 90, 240);
        assert!(r >= 250 && g <= 5 && b <= 5, "red: {r} {g} {b}");
        let [r, g, b, _] = convert(145, 54, 34);
        assert!(r <= 5 && g >= 250 && b <= 5, "green: {r} {g} {b}");
    }

    #[test]
    fn nv12_buffers_must_hold_their_chroma_rows() {
        let (pitch, height) = (640, 480);
        // A luma-only (truncated) NV12 buffer is too short; BGRA needs no chroma.
        assert!(pitch * height < required_bytes(Output::Nv12, pitch, height));
        assert_eq!(required_bytes(Output::Nv12, pitch, height), pitch * 720);
        assert_eq!(
            required_bytes(Output::Bgra, pitch * 4, height),
            pitch * 4 * 480
        );
        assert_eq!(required_bytes(Output::Nv12, 64, 5), 64 * 8);
        // Tight and luma-padded buffers place the chroma plane where it starts.
        assert_eq!(nv12_chroma_row(Some(pitch * 720), pitch, height), 480);
        assert_eq!(nv12_chroma_row(Some(pitch * 768), pitch, height), 512);
        assert_eq!(nv12_chroma_row(None, pitch, height), 480);
        // Every accepted length keeps the last chroma row read inside the buffer.
        for height in 1..40 {
            for pitch in [2, 6, 64] {
                let needed = required_bytes(Output::Nv12, pitch, height);
                for length in needed..needed + 3 * pitch {
                    let chroma = nv12_chroma_row(Some(length), pitch, height);
                    let last_row = chroma + (height - 1) / 2;
                    assert!(
                        (last_row + 1) * pitch <= length,
                        "height {height}, pitch {pitch}, length {length}: row {last_row}"
                    );
                }
            }
        }
    }

    #[test]
    fn packed_values_split_into_their_halves() {
        assert_eq!(pair((1920 << 32) | 1080), (1920, 1080));
        assert_eq!(format_of(MFVideoFormat_MJPG), CameraFormat::Mjpeg);
        assert_eq!(format_of(GUID::zeroed()), CameraFormat::Other);
    }

    #[test]
    fn listing_cameras_works_without_any() {
        // Machines without cameras (or without Media Foundation) get an empty list or
        // an error, never a crash.
        match devices() {
            Ok(list) => println!("{} camera(s): {list:?}", list.len()),
            Err(err) => println!("cameras unavailable: {err}"),
        }
        assert!(matches!(
            open(r"\\?\no-such-camera", CameraResolution::Default),
            Err(WebcamError::NotFound | WebcamError::Unavailable(_) | WebcamError::Device(_))
        ));
    }

    /// A camera that sends nothing (here: paused, like a capture card without a signal)
    /// keeps no read waiting, so it can be stopped and released:
    /// `cargo test -p ct-capture --lib sends_nothing -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a camera"]
    fn a_camera_that_sends_nothing_can_be_stopped() {
        let device = devices()
            .unwrap()
            .into_iter()
            .next()
            .expect("a camera is connected");
        let (result_tx, result_rx) = std::sync::mpsc::channel();
        // The camera lives on a thread of its own, like in a `Webcam`.
        std::thread::spawn(move || {
            let mut camera = open(&device.id, CameraResolution::Default).unwrap();
            let mut pictures = 0;
            while pictures < 3 {
                pictures += camera.next_frame().unwrap().is_some() as u32;
            }
            // SAFETY: a plain call on the live source.
            unsafe { camera.source.Pause() }.unwrap();
            // Pictures still on their way come at once; then none does.
            let paused = Instant::now();
            let quiet = loop {
                let asked = Instant::now();
                match camera.next_frame() {
                    Ok(Some(_)) if paused.elapsed() < Duration::from_secs(2) => {}
                    Ok(Some(_)) => break Err("the paused camera keeps sending".to_owned()),
                    Ok(None) => break Ok(asked.elapsed()),
                    Err(err) => break Err(err.to_string()),
                }
            };
            let releasing = Instant::now();
            drop(camera);
            let _ = result_tx.send((quiet, releasing.elapsed()));
        });
        let (quiet, released) = result_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the camera thread does not hang");
        let quiet = quiet.unwrap();
        println!("no picture: answered after {quiet:?}; released in {released:?}");
        assert!(quiet < Duration::from_millis(500), "{quiet:?}");
        assert!(released < Duration::from_millis(500), "{released:?}");
    }
}
