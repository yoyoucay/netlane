//! The encoders of Windows and of the graphics card, through Media Foundation.

use std::{
    ffi::CStr,
    mem::{ManuallyDrop, transmute},
    ptr::null_mut,
    slice,
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::{E_NOTIMPL, HMODULE},
        Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D},
        Media::MediaFoundation::*,
        System::{
            Com::CoTaskMemFree,
            LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
            Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_BOOL, VT_UI4},
        },
    },
    core::{GUID, HRESULT, Interface, PCSTR, w},
};

use super::failed;
use crate::{
    error::{Error, Result},
    stream::{AUDIO_KBIT, AUDIO_RATE, Plan},
};

type Raw = *mut core::ffi::c_void;

type AnyFunction = unsafe extern "system" fn() -> isize;
type Start = unsafe extern "system" fn(u32, u32) -> HRESULT;
type Enumerate = unsafe extern "system" fn(
    GUID,
    u32,
    *const MFT_REGISTER_TYPE_INFO,
    *const MFT_REGISTER_TYPE_INFO,
    *mut *mut Option<IMFActivate>,
    *mut u32,
) -> HRESULT;
type Create = unsafe extern "system" fn(*mut Raw) -> HRESULT;
type CreateMemory = unsafe extern "system" fn(u32, *mut Raw) -> HRESULT;
type CreateSurface = unsafe extern "system" fn(*const GUID, Raw, u32, i32, *mut Raw) -> HRESULT;
type CreateManager = unsafe extern "system" fn(*mut u32, *mut Raw) -> HRESULT;

/// Loaded when it is needed: editions of Windows without media features do not have it, and
/// netlane has to start there too.
#[derive(Clone, Copy)]
pub struct Media {
    enumerate: Enumerate,
    media_type: Create,
    sample: Create,
    memory: CreateMemory,
    surface: CreateSurface,
    manager: CreateManager,
}

/// Calls a function that makes an object.
fn make<T: Interface>(call: impl FnOnce(*mut Raw) -> HRESULT) -> windows::core::Result<T> {
    let mut object = null_mut();
    call(&raw mut object).ok()?;
    if object.is_null() {
        return Err(windows::core::Error::empty());
    }
    // SAFETY: Windows has just made an object of this kind, and nobody else holds it.
    Ok(unsafe { T::from_raw(object) })
}

impl Media {
    pub fn load() -> Result<Self> {
        // SAFETY: a fixed name from the folder of the system. The library stays loaded.
        let library =
            unsafe { LoadLibraryExW(w!("mfplat.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
                .map_err(|_| Error::NoMediaFeatures)?;
        // SAFETY: the types are those of the documentation.
        unsafe {
            let start = transmute::<AnyFunction, Start>(function(library, c"MFStartup")?);
            start(MF_VERSION, MFSTARTUP_LITE)
                .ok()
                .map_err(failed("media start"))?;
            Ok(Self {
                enumerate: transmute::<AnyFunction, Enumerate>(function(library, c"MFTEnumEx")?),
                media_type: transmute::<AnyFunction, Create>(function(
                    library,
                    c"MFCreateMediaType",
                )?),
                sample: transmute::<AnyFunction, Create>(function(library, c"MFCreateSample")?),
                memory: transmute::<AnyFunction, CreateMemory>(function(
                    library,
                    c"MFCreateMemoryBuffer",
                )?),
                surface: transmute::<AnyFunction, CreateSurface>(function(
                    library,
                    c"MFCreateDXGISurfaceBuffer",
                )?),
                manager: transmute::<AnyFunction, CreateManager>(function(
                    library,
                    c"MFCreateDXGIDeviceManager",
                )?),
            })
        }
    }

    fn media_type(&self, values: &[(GUID, Value)]) -> windows::core::Result<IMFMediaType> {
        // SAFETY: plain calls with live locals.
        unsafe {
            let media: IMFMediaType = make(|object| (self.media_type)(object))?;
            for (key, value) in values {
                match value {
                    Value::Kind(kind) => media.SetGUID(key, kind)?,
                    Value::Number(number) => media.SetUINT32(key, *number)?,
                    Value::Pair(high, low) => {
                        media.SetUINT64(key, u64::from(*high) << 32 | u64::from(*low))?;
                    }
                }
            }
            Ok(media)
        }
    }

    fn sample(
        &self,
        buffer: &IMFMediaBuffer,
        time: Duration,
        length: Duration,
    ) -> windows::core::Result<IMFSample> {
        // SAFETY: plain calls with live objects.
        unsafe {
            let sample: IMFSample = make(|object| (self.sample)(object))?;
            sample.AddBuffer(buffer)?;
            sample.SetSampleTime(ticks(time))?;
            sample.SetSampleDuration(ticks(length))?;
            Ok(sample)
        }
    }

    fn memory(&self, size: u32) -> windows::core::Result<IMFMediaBuffer> {
        // SAFETY: plain call.
        make(|object| unsafe { (self.memory)(size, object) })
    }

    fn filled(&self, data: &[u8]) -> windows::core::Result<IMFMediaBuffer> {
        let size = data.len() as u32;
        let buffer = self.memory(size)?;
        let mut place = null_mut();
        // SAFETY: the buffer has room for `size` bytes while it is locked.
        unsafe {
            buffer.Lock(&raw mut place, None, None)?;
            place.copy_from_nonoverlapping(data.as_ptr(), data.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(size)?;
        }
        Ok(buffer)
    }

    fn encoders(
        &self,
        category: GUID,
        flags: MFT_ENUM_FLAG,
        major: GUID,
        sub: GUID,
    ) -> Vec<IMFActivate> {
        let output = MFT_REGISTER_TYPE_INFO {
            guidMajorType: major,
            guidSubtype: sub,
        };
        let (mut list, mut count) = (null_mut(), 0);
        let flags = (flags | MFT_ENUM_FLAG_SORTANDFILTER).0 as u32;
        // SAFETY: Windows fills a list with `count` entries, which are taken out of it before the
        // memory of the list is freed.
        unsafe {
            let found = (self.enumerate)(
                category,
                flags,
                std::ptr::null(),
                &raw const output,
                &raw mut list,
                &raw mut count,
            );
            if found.is_err() || list.is_null() {
                return Vec::new();
            }
            let encoders = (0..count as usize)
                .filter_map(|index| list.add(index).read())
                .collect();
            CoTaskMemFree(Some(list.cast()));
            encoders
        }
    }
}

fn function(library: HMODULE, name: &CStr) -> Result<AnyFunction> {
    // SAFETY: the library is loaded and the name ends with a zero.
    unsafe { GetProcAddress(library, PCSTR(name.as_ptr().cast())) }.ok_or(Error::NoMediaFeatures)
}

enum Value {
    Kind(GUID),
    Number(u32),
    Pair(u32, u32),
}

/// Media Foundation counts in steps of 100 nanoseconds.
fn ticks(time: Duration) -> i64 {
    (time.as_nanos() / 100) as i64
}

fn from_ticks(ticks: i64) -> Duration {
    Duration::from_nanos(ticks.max(0) as u64 * 100)
}

fn variant(kind: windows::Win32::System::Variant::VARENUM, value: VARIANT_0_0_0) -> VARIANT {
    VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                vt: kind,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: value,
            }),
        },
    }
}

fn number(value: u32) -> VARIANT {
    variant(VT_UI4, VARIANT_0_0_0 { ulVal: value })
}

/// Something that came out of an encoder.
pub struct Encoded {
    pub time: Duration,
    /// How much later it is shown than decoded.
    pub shift: Duration,
    pub data: Vec<u8>,
}

/// An encoder with one input and one output.
struct Transform {
    media: Media,
    inner: IMFTransform,
    input: u32,
    output: u32,
}

impl Transform {
    fn new(media: Media, inner: IMFTransform) -> windows::core::Result<Self> {
        let (mut input, mut output) = ([0], [0]);
        // SAFETY: both lists have room for the one stream that encoders have.
        let named = unsafe { inner.GetStreamIDs(&mut input, &mut output) };
        match named {
            // Then the numbers begin with zero.
            Err(error) if error.code() == E_NOTIMPL => (input, output) = ([0], [0]),
            other => other?,
        }
        Ok(Self {
            media,
            inner,
            input: input[0],
            output: output[0],
        })
    }

    fn begin(&self) -> windows::core::Result<()> {
        // SAFETY: plain calls.
        unsafe {
            self.inner
                .ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            self.inner
                .ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)
        }
    }

    fn put(&self, sample: &IMFSample) -> windows::core::Result<()> {
        // SAFETY: the encoder keeps its own reference to the sample.
        unsafe { self.inner.ProcessInput(self.input, sample, 0) }
    }

    /// `None` if the encoder first wants more.
    fn take(&self) -> windows::core::Result<Option<(IMFSample, Encoded)>> {
        const OWN: u32 =
            (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0) as u32;
        // SAFETY: the sample in the buffer is taken out again, whoever made it.
        unsafe {
            loop {
                let info = self.inner.GetOutputStreamInfo(self.output)?;
                let room = if info.dwFlags & OWN == 0 {
                    let buffer = self.media.memory(info.cbSize.max(1024))?;
                    Some(self.media.sample(&buffer, Duration::ZERO, Duration::ZERO)?)
                } else {
                    None
                };
                let mut slot = MFT_OUTPUT_DATA_BUFFER {
                    dwStreamID: self.output,
                    pSample: ManuallyDrop::new(room),
                    dwStatus: 0,
                    pEvents: ManuallyDrop::new(None),
                };
                let mut status = 0;
                let result =
                    self.inner
                        .ProcessOutput(0, std::slice::from_mut(&mut slot), &raw mut status);
                let sample = ManuallyDrop::take(&mut slot.pSample);
                drop(ManuallyDrop::take(&mut slot.pEvents));
                match result {
                    Ok(()) => {
                        let Some(sample) = sample else {
                            return Ok(None);
                        };
                        let encoded = read(&sample)?;
                        return Ok(Some((sample, encoded)));
                    }
                    Err(error) if error.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => {
                        return Ok(None);
                    }
                    Err(error) if error.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                        let media = self.inner.GetOutputAvailableType(self.output, 0)?;
                        self.inner.SetOutputType(self.output, &media, 0)?;
                    }
                    Err(error) => return Err(error),
                }
            }
        }
    }
}

fn read(sample: &IMFSample) -> windows::core::Result<Encoded> {
    // SAFETY: the bytes are copied while the buffer is locked.
    unsafe {
        let buffer = sample.ConvertToContiguousBuffer()?;
        let (mut data, mut length) = (null_mut(), 0);
        buffer.Lock(&raw mut data, None, Some(&raw mut length))?;
        let copy = slice::from_raw_parts(data, length as usize).to_vec();
        buffer.Unlock()?;
        let shown = from_ticks(sample.GetSampleTime().unwrap_or_default());
        // Only there if an encoder changes the order.
        let decoded = sample
            .GetUINT64(&MFSampleExtension_DecodeTimestamp)
            .map_or(shown, |ticks| from_ticks(ticks as i64));
        Ok(Encoded {
            time: decoded,
            shift: shown.saturating_sub(decoded),
            data: copy,
        })
    }
}

/// Makes H.264.
pub struct VideoEncoder {
    transform: Transform,
    /// Of encoders on a graphics card. They say when they want something.
    events: Option<IMFMediaEventGenerator>,
    settings: Option<ICodecAPI>,
    wanted: u32,
    /// Keeps the device known to the encoder.
    _manager: Option<IMFDXGIDeviceManager>,
    pub name: String,
}

/// Viewers can only begin at a key picture, and services ask for one every two seconds.
const KEY_EVERY_SECONDS: u32 = 2;

impl VideoEncoder {
    /// Prefers the graphics card, which costs the game least.
    pub fn open(media: Media, device: &ID3D11Device, plan: Plan) -> Result<Self> {
        let list = |flags| {
            media.encoders(
                MFT_CATEGORY_VIDEO_ENCODER,
                flags,
                MFMediaType_Video,
                MFVideoFormat_H264,
            )
        };
        let mut reasons = Vec::new();
        for (flags, device) in [
            (MFT_ENUM_FLAG_HARDWARE, Some(device)),
            (MFT_ENUM_FLAG_SYNCMFT, None),
        ] {
            for activate in list(flags) {
                let name = name(&activate);
                match Self::build(media, &activate, device, plan, name.clone()) {
                    Ok(encoder) => return Ok(encoder),
                    Err(error) => reasons.push(format!("{name}: 0x{:08X}", error.code().0)),
                }
            }
        }
        Err(Error::Recording(format!(
            "no encoder works ({})",
            reasons.join(", ")
        )))
    }

    fn build(
        media: Media,
        activate: &IMFActivate,
        device: Option<&ID3D11Device>,
        plan: Plan,
        name: String,
    ) -> windows::core::Result<Self> {
        // SAFETY: plain calls with live objects, in the order that the documentation asks for.
        unsafe {
            let inner: IMFTransform = activate.ActivateObject()?;
            let mut manager = None;
            if let Some(device) = device {
                inner
                    .GetAttributes()?
                    .SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;
                let mut token = 0;
                let made: IMFDXGIDeviceManager =
                    make(|object| (media.manager)(&raw mut token, object))?;
                made.ResetDevice(device, token)?;
                inner.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, made.as_raw() as usize)?;
                manager = Some(made);
            }
            let transform = Transform::new(media, inner)?;
            let settings = transform.inner.cast::<ICodecAPI>().ok();
            // Some encoders take these only before their types are set, others only after.
            tune(settings.as_ref(), plan);
            let common = [
                (MF_MT_MAJOR_TYPE, Value::Kind(MFMediaType_Video)),
                (MF_MT_FRAME_SIZE, Value::Pair(plan.width, plan.height)),
                (MF_MT_FRAME_RATE, Value::Pair(plan.fps, 1)),
                (MF_MT_PIXEL_ASPECT_RATIO, Value::Pair(1, 1)),
                (
                    MF_MT_INTERLACE_MODE,
                    Value::Number(MFVideoInterlace_Progressive.0 as u32),
                ),
            ];
            let to = media.media_type(&common)?;
            to.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            to.SetUINT32(&MF_MT_AVG_BITRATE, plan.video_kbit * 1000)?;
            to.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Main.0 as u32)?;
            transform.inner.SetOutputType(transform.output, &to, 0)?;
            let from = media.media_type(&common)?;
            from.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            transform.inner.SetInputType(transform.input, &from, 0)?;
            tune(settings.as_ref(), plan);
            let events = match device {
                Some(_) => Some(transform.inner.cast()?),
                None => None,
            };
            transform.begin()?;
            Ok(Self {
                transform,
                events,
                settings,
                wanted: 0,
                _manager: manager,
                name,
            })
        }
    }

    pub fn is_on_processor(&self) -> bool {
        self.events.is_none()
    }

    /// Takes what is finished, without waiting.
    pub fn collect(&mut self) -> Result<Vec<Encoded>> {
        let broken = failed("video encoder");
        let mut done = Vec::new();
        let Some(events) = &self.events else {
            while let Some((_, encoded)) = self.transform.take().map_err(&broken)? {
                done.push(self.complete(encoded));
            }
            return Ok(done);
        };
        loop {
            // SAFETY: plain calls.
            let kind = unsafe {
                match events.GetEvent(MF_EVENT_FLAG_NO_WAIT) {
                    Err(error) if error.code() == MF_E_NO_EVENTS_AVAILABLE => return Ok(done),
                    event => event.and_then(|event| {
                        event.GetStatus()?.ok()?;
                        event.GetType()
                    }),
                }
            }
            .map_err(&broken)?;
            if kind == METransformNeedInput.0 as u32 {
                self.wanted += 1;
            } else if kind == METransformHaveOutput.0 as u32
                && let Some((_, encoded)) = self.transform.take().map_err(&broken)?
            {
                done.push(self.complete(encoded));
            }
        }
    }

    /// Some encoders tell the headers only once, beside the stream.
    fn complete(&self, mut encoded: Encoded) -> Encoded {
        use crate::stream::flv;
        if flv::is_key_picture(&encoded.data) && flv::video_header(&encoded.data).is_none() {
            // SAFETY: the list is as long as the encoder says.
            let header = unsafe {
                self.transform
                    .inner
                    .GetOutputCurrentType(self.transform.output)
                    .and_then(|media| {
                        let size = media.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER)?;
                        let mut header = vec![0; size as usize];
                        media.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut header, None)?;
                        Ok(header)
                    })
            };
            if let Ok(mut header) = header {
                header.append(&mut encoded.data);
                encoded.data = header;
            }
        }
        encoded
    }

    /// An encoder on the card that is behind wants nothing for a while.
    pub fn is_hungry(&self) -> bool {
        self.events.is_none() || self.wanted > 0
    }

    pub fn put_texture(
        &mut self,
        texture: &ID3D11Texture2D,
        time: Duration,
        length: Duration,
    ) -> Result<()> {
        let media = self.transform.media;
        // SAFETY: the buffer keeps its own reference to the texture.
        let buffer: IMFMediaBuffer = make(|object| unsafe {
            (media.surface)(&ID3D11Texture2D::IID, texture.as_raw(), 0, 0, object)
        })
        .map_err(failed("video buffer"))?;
        // SAFETY: plain calls.
        unsafe {
            let size = buffer
                .cast::<IMF2DBuffer>()
                .and_then(|flat| flat.GetContiguousLength());
            size.and_then(|size| buffer.SetCurrentLength(size))
                .map_err(failed("video buffer"))?;
        }
        self.put(&buffer, time, length)
    }

    pub fn put_bytes(&mut self, data: &[u8], time: Duration, length: Duration) -> Result<()> {
        let buffer = self
            .transform
            .media
            .filled(data)
            .map_err(failed("video buffer"))?;
        self.put(&buffer, time, length)
    }

    fn put(&mut self, buffer: &IMFMediaBuffer, time: Duration, length: Duration) -> Result<()> {
        let sample = self.transform.media.sample(buffer, time, length);
        sample
            .and_then(|sample| self.transform.put(&sample))
            .map_err(failed("video encoder"))?;
        self.wanted = self.wanted.saturating_sub(1);
        Ok(())
    }

    pub fn ask_for_key_picture(&self) {
        if let Some(settings) = &self.settings {
            let one = number(1);
            // SAFETY: plain call. An encoder that cannot do it keeps to its usual distance.
            let _ = unsafe { settings.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &raw const one) };
        }
    }

    pub fn key_every(fps: u32) -> u64 {
        u64::from(fps * KEY_EVERY_SECONDS)
    }
}

/// Best effort: encoders know different settings, and the types already have the most important.
fn tune(settings: Option<&ICodecAPI>, plan: Plan) {
    let Some(settings) = settings else {
        return;
    };
    let yes = variant(
        VT_BOOL,
        VARIANT_0_0_0 {
            boolVal: true.into(),
        },
    );
    for (key, value) in [
        (
            CODECAPI_AVEncCommonRateControlMode,
            number(eAVEncCommonRateControlMode_CBR.0 as u32),
        ),
        (
            CODECAPI_AVEncCommonMeanBitRate,
            number(plan.video_kbit * 1000),
        ),
        (
            CODECAPI_AVEncMPVGOPSize,
            number(plan.fps * KEY_EVERY_SECONDS),
        ),
        (CODECAPI_AVEncMPVDefaultBPictureCount, number(0)),
        (CODECAPI_AVLowLatencyMode, yes),
    ] {
        // SAFETY: the value lives until the call returns.
        let _ = unsafe { settings.SetValue(&raw const key, &raw const value) };
    }
}

fn name(activate: &IMFActivate) -> String {
    let mut buffer = [0; 128];
    let mut length = 0;
    // SAFETY: the buffer knows its own length.
    let read = unsafe {
        activate.GetString(
            &MFT_FRIENDLY_NAME_Attribute,
            &mut buffer,
            Some(&raw mut length),
        )
    };
    match read {
        Ok(()) => String::from_utf16_lossy(&buffer[..(length as usize).min(buffer.len())]),
        Err(_) => "encoder".into(),
    }
}

/// Makes AAC from 16-bit stereo.
pub struct AudioEncoder(Transform);

impl AudioEncoder {
    pub fn open(media: Media) -> Result<Self> {
        let list = media.encoders(
            MFT_CATEGORY_AUDIO_ENCODER,
            MFT_ENUM_FLAG_SYNCMFT,
            MFMediaType_Audio,
            MFAudioFormat_AAC,
        );
        let activate = list.first().ok_or(Error::NoMediaFeatures)?;
        Self::build(media, activate).map_err(failed("sound encoder"))
    }

    fn build(media: Media, activate: &IMFActivate) -> windows::core::Result<Self> {
        let common = [
            (MF_MT_MAJOR_TYPE, Value::Kind(MFMediaType_Audio)),
            (MF_MT_AUDIO_BITS_PER_SAMPLE, Value::Number(16)),
            (MF_MT_AUDIO_SAMPLES_PER_SECOND, Value::Number(AUDIO_RATE)),
            (MF_MT_AUDIO_NUM_CHANNELS, Value::Number(2)),
        ];
        // SAFETY: plain calls with live objects.
        unsafe {
            let transform = Transform::new(media, activate.ActivateObject()?)?;
            let from = media.media_type(&common)?;
            from.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
            from.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
            from.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, AUDIO_RATE * 4)?;
            transform.inner.SetInputType(transform.input, &from, 0)?;
            let to = media.media_type(&common)?;
            to.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)?;
            to.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, AUDIO_KBIT * 1000 / 8)?;
            transform.inner.SetOutputType(transform.output, &to, 0)?;
            transform.begin()?;
            Ok(Self(transform))
        }
    }

    pub fn encode(&self, data: &[u8], time: Duration, length: Duration) -> Result<Vec<Encoded>> {
        let run = || {
            let buffer = self.0.media.filled(data)?;
            self.0.put(&self.0.media.sample(&buffer, time, length)?)?;
            let mut done = Vec::new();
            while let Some((_, encoded)) = self.0.take()? {
                done.push(encoded);
            }
            Ok(done)
        };
        run().map_err(failed("sound encoder"))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::stream::flv;

    const PLAN: Plan = Plan {
        width: 1280,
        height: 720,
        fps: 30,
        video_kbit: 3000,
    };

    #[test]
    #[ignore = "needs the media features of a real Windows"]
    fn encodes_on_the_processor() {
        let _com = super::super::Com::start();
        let media = Media::load().unwrap();
        let list = media.encoders(
            MFT_CATEGORY_VIDEO_ENCODER,
            MFT_ENUM_FLAG_SYNCMFT,
            MFMediaType_Video,
            MFVideoFormat_H264,
        );
        let encoder = list.first().unwrap();
        let mut encoder = VideoEncoder::build(media, encoder, None, PLAN, name(encoder)).unwrap();
        let length = Duration::from_secs(1) / PLAN.fps;
        let picture = vec![128; (PLAN.width * PLAN.height * 3 / 2) as usize];
        let mut done = Vec::new();
        for index in 0..150 {
            encoder.put_bytes(&picture, length * index, length).unwrap();
            done.extend(encoder.collect().unwrap());
        }
        // Encoders can hold some back.
        assert!(done.len() > 60, "{}", done.len());
        assert!(flv::video_header(&done[0].data).is_some());
    }

    #[test]
    #[ignore = "needs the media features of a real Windows"]
    fn encodes_sound() {
        let _com = super::super::Com::start();
        let encoder = AudioEncoder::open(Media::load().unwrap()).unwrap();
        let length = Duration::from_micros(21_333);
        let blocks: usize = (0..50)
            .map(|index| {
                encoder
                    .encode(&[0; 4096], length * index, length)
                    .unwrap()
                    .len()
            })
            .sum();
        assert!(blocks > 40, "{blocks}");
    }
}
