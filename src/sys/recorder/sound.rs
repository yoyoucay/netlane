//! What the speakers would play, of the game alone or of the whole PC.

use std::{
    mem::ManuallyDrop,
    sync::mpsc::{self, Sender},
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::{CloseHandle, E_FAIL, HANDLE},
        Media::Audio::*,
        System::{
            Com::{
                BLOB, CLSCTX_ALL, CoCreateInstance,
                StructuredStorage::{
                    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
                },
            },
            Threading::{CreateEventW, WaitForSingleObject},
            Variant::VT_BLOB,
        },
    },
    core::{IUnknown, Interface, Ref, implement},
};

use super::{
    Common,
    codec::{AudioEncoder, Media},
    failed,
};
use crate::{
    error::Result,
    stream::{AUDIO_RATE, Sound, publisher::Packet},
};

/// AAC always takes this many at once.
const BLOCK: usize = 1024;
/// 16 bits for each of two sides.
const FRAME: usize = 4;

/// Says through `ready` whether the stream has to do without sound.
pub fn run(sound: Sound, process: u32, common: &Common, ready: &Sender<bool>) {
    let encoder = match Media::load().and_then(AudioEncoder::open) {
        Ok(encoder) => encoder,
        Err(error) => {
            // A stream without sound is better than none.
            crate::report::remember(&error);
            let _ = ready.send(true);
            return;
        }
    };
    let source = match sound {
        Sound::Off => None,
        Sound::Game => Source::of_game(process).ok(),
        Sound::Everything => Source::of_pc().ok(),
    };
    let _ = ready.send(source.is_none() && sound != Sound::Off);
    if let Err(error) = record(source, &encoder, common) {
        common.fail(error.into());
    }
}

/// Services want sound all the time, and Windows gives none while nothing plays. So this counts
/// along with the clock and fills the gaps with silence.
fn record(mut source: Option<Source>, encoder: &AudioEncoder, common: &Common) -> Result<()> {
    const LATE: Duration = Duration::from_millis(120);
    let length_of = |frames: u64| Duration::from_micros(frames * 1_000_000 / u64::from(AUDIO_RATE));
    let start = common.time();
    let mut waiting: Vec<u8> = Vec::new();
    let mut done: u64 = 0;
    while !common.is_over() {
        if let Some(open) = &source {
            // The player can unplug the headphones. Then the stream goes on without sound.
            if open.read(&mut waiting).is_err() {
                source = None;
            }
        } else {
            std::thread::sleep(Duration::from_millis(20));
        }
        let now = common.time().saturating_sub(start);
        let have = length_of(done + (waiting.len() / FRAME) as u64);
        if now > have + LATE {
            let missing = (now - have).as_micros() as u64 * u64::from(AUDIO_RATE) / 1_000_000;
            waiting.resize(waiting.len() + missing as usize * FRAME, 0);
        } else if have > now + LATE {
            // The clock of the sound card runs a little faster than ours.
            let extra = (have - now).as_micros() as u64 * u64::from(AUDIO_RATE) / 1_000_000;
            let extra = (extra as usize * FRAME).min(waiting.len());
            waiting.truncate(waiting.len() - extra);
        }
        while waiting.len() >= BLOCK * FRAME {
            let time = start + length_of(done);
            let block = waiting.drain(..BLOCK * FRAME).collect::<Vec<u8>>();
            for encoded in encoder.encode(&block, time, length_of(BLOCK as u64))? {
                (common.sink)(Packet::Sound {
                    time: encoded.time.as_millis() as u32,
                    data: encoded.data,
                });
            }
            done += BLOCK as u64;
        }
    }
    Ok(())
}

struct Event(HANDLE);

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: made by `CreateEventW` and closed only here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct Source {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    filled: Event,
}

impl Source {
    fn of_game(process: u32) -> Result<Self> {
        Self::open(&activate(process).map_err(failed("sound of the game"))?)
            .map_err(failed("sound of the game"))
    }

    fn of_pc() -> Result<Self> {
        // SAFETY: plain calls.
        let client = unsafe {
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .and_then(|devices| devices.GetDefaultAudioEndpoint(eRender, eConsole))
                .and_then(|device| device.Activate::<IAudioClient>(CLSCTX_ALL, None))
        };
        client
            .and_then(|client| Self::open(&client))
            .map_err(failed("sound of the PC"))
    }

    fn open(client: &IAudioClient) -> windows::core::Result<Self> {
        const ROOM: i64 = 2_000_000;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 2,
            nSamplesPerSec: AUDIO_RATE,
            nAvgBytesPerSec: AUDIO_RATE * FRAME as u32,
            nBlockAlign: FRAME as u16,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        // SAFETY: `format` lives until the call returns, and the event as long as the client.
        unsafe {
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK
                    | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                ROOM,
                0,
                &raw const format,
                None,
            )?;
            let filled = Event(CreateEventW(None, false, false, None)?);
            client.SetEventHandle(filled.0)?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self {
                client: client.clone(),
                capture,
                filled,
            })
        }
    }

    /// Waits a moment for sound and appends it.
    fn read(&self, to: &mut Vec<u8>) -> windows::core::Result<()> {
        const MOMENT_MS: u32 = 20;
        // SAFETY: Windows lends `frames` frames until they are given back.
        unsafe {
            WaitForSingleObject(self.filled.0, MOMENT_MS);
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.capture.GetBuffer(
                    &raw mut data,
                    &raw mut frames,
                    &raw mut flags,
                    None,
                    None,
                )?;
                let size = frames as usize * FRAME;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    to.resize(to.len() + size, 0);
                } else {
                    to.extend(std::slice::from_raw_parts(data, size));
                }
                self.capture.ReleaseBuffer(frames)?;
            }
        }
        Ok(())
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        // SAFETY: plain call.
        let _ = unsafe { self.client.Stop() };
    }
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Done(Sender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Done_Impl {
    fn ActivateCompleted(
        &self,
        _: Ref<'_, IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

/// The sound of one program and of those it has started. Needs Windows 10 from 2020.
fn activate(process: u32) -> windows::core::Result<IAudioClient> {
    const PATIENCE: Duration = Duration::from_secs(5);
    let mut wish = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: process,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    // Not dropped: it points to a local, which Windows would try to free.
    let wrapped = ManuallyDrop::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_BLOB,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: PROPVARIANT_0_0_0 {
                    blob: BLOB {
                        cbSize: size_of_val(&wish) as u32,
                        pBlobData: (&raw mut wish).cast(),
                    },
                },
            }),
        },
    });
    let (sender, done) = mpsc::channel();
    let handler: IActivateAudioInterfaceCompletionHandler = Done(sender).into();
    // SAFETY: `wrapped` and `wish` live until Windows has answered or the time is up; Windows
    // copies them during the first call.
    unsafe {
        let operation = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&raw const *wrapped),
            &handler,
        )?;
        if done.recv_timeout(PATIENCE).is_err() {
            return Err(E_FAIL.into());
        }
        let (mut result, mut client): (_, Option<IUnknown>) = (E_FAIL, None);
        operation.GetActivateResult(&raw mut result, &raw mut client)?;
        result.ok()?;
        client.ok_or(E_FAIL)?.cast()
    }
}
