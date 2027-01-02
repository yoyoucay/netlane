//! The picture of the game, made as large as the stream wants it.

use std::{
    mem::ManuallyDrop,
    ptr::null_mut,
    sync::mpsc::Sender,
    thread,
    time::{Duration, Instant},
};

use windows::{
    Graphics::{
        Capture::{
            Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem,
            GraphicsCaptureSession,
        },
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::{HMODULE, HWND, RECT},
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP},
            Direct3D11::*,
            Dxgi::{
                Common::{DXGI_FORMAT_NV12, DXGI_RATIONAL, DXGI_SAMPLE_DESC},
                IDXGIDevice,
            },
        },
        System::WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
        },
    },
    core::{Interface, factory},
};

use super::{
    Common,
    codec::{Media, VideoEncoder},
    failed, game_closed,
};
use crate::{
    error::{Error, Result},
    stream::{Job, Plan, Setup, Trouble, publisher::Packet},
    sys::overlay::game_window,
};

/// What the recorder has to know before the sound can begin.
pub struct Ready {
    pub setup: Setup,
    pub process: u32,
}

const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;

pub fn run(job: &Job, common: &Common, ready: &Sender<Result<Ready>>) {
    let studio = Studio::open(job);
    match studio {
        Ok((mut studio, answer)) => {
            let _ = ready.send(Ok(answer));
            if let Err(error) = studio.record(job, common) {
                common.fail(error.into());
            }
        }
        Err(error) => {
            let _ = ready.send(Err(error));
        }
    }
}

/// Where the pictures come from.
enum Film {
    Window {
        /// The card, the way the camera of Windows wants it.
        card: IDirect3DDevice,
        pool: Direct3D11CaptureFramePool,
        session: GraphicsCaptureSession,
        /// Windows only sends a picture when something has changed, so the last one is kept.
        last: Option<Direct3D11CaptureFrame>,
    },
    /// Wine cannot record windows. With this, everything after the camera can be tried there.
    #[cfg(debug_assertions)]
    Made(ID3D11Texture2D),
}

/// The picture of one window.
struct Camera {
    window: HWND,
    film: Film,
    size: SizeInt32,
}

/// Whether the picture is made up, see `docs/testing.md`.
fn is_made_up() -> bool {
    cfg!(debug_assertions) && std::env::var_os("FAKE_GAME").is_some()
}

impl Camera {
    fn open(window: HWND, device: &ID3D11Device, plan: Plan) -> windows::core::Result<Self> {
        #[cfg(debug_assertions)]
        if is_made_up() {
            return Self::made(window, device, plan);
        }
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        // SAFETY: a window that is gone only makes the call fail.
        let item: GraphicsCaptureItem = unsafe { interop.CreateForWindow(window)? };
        let size = item.Size()?;
        // SAFETY: plain call with a live device.
        let card = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)? };
        let card: IDirect3DDevice = card.cast()?;
        // One is shown, one is filled, and one is kept.
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&card, FORMAT, 3, size)?;
        let session = pool.CreateCaptureSession(&item)?;
        // Not every version of Windows has these. Then there is a yellow frame around the game.
        let _ = session.SetIsBorderRequired(false);
        let _ = session.SetIsCursorCaptureEnabled(true);
        session.StartCapture()?;
        Ok(Self {
            window,
            film: Film::Window {
                card,
                pool,
                session,
                last: None,
            },
            size,
        })
    }

    /// Dark on the left and bright on the right, in the size of the stream.
    #[cfg(debug_assertions)]
    fn made(window: HWND, device: &ID3D11Device, plan: Plan) -> windows::core::Result<Self> {
        let (width, height) = (plan.width, plan.height);
        let bright = (0..width * height).map(|index| 16 + (index % width * 219 / width) as u8);
        let colours = std::iter::repeat_n(128, (width * height / 2) as usize);
        let pixels: Vec<u8> = bright.chain(colours).collect();
        let data = D3D11_SUBRESOURCE_DATA {
            pSysMem: pixels.as_ptr().cast(),
            SysMemPitch: width,
            SysMemSlicePitch: 0,
        };
        Ok(Self {
            window,
            film: Film::Made(texture(device, plan, false, Some(&data))?),
            size: SizeInt32 {
                Width: width as i32,
                Height: height as i32,
            },
        })
    }

    /// Takes the newest picture, if there is a new one. Returns whether the size has changed.
    fn look(&mut self) -> windows::core::Result<bool> {
        #[cfg_attr(not(debug_assertions), allow(irrefutable_let_patterns))]
        let Film::Window {
            card, pool, last, ..
        } = &mut self.film
        else {
            return Ok(false);
        };
        while let Ok(frame) = pool.TryGetNextFrame() {
            *last = Some(frame);
        }
        let Some(frame) = last else {
            return Ok(false);
        };
        let size = frame.ContentSize()?;
        if size == self.size || size.Width < 1 || size.Height < 1 {
            return Ok(false);
        }
        self.size = size;
        *last = None;
        pool.Recreate(&*card, FORMAT, 3, size)?;
        Ok(true)
    }

    fn texture(&self) -> windows::core::Result<Option<ID3D11Texture2D>> {
        let last = match &self.film {
            Film::Window { last, .. } => last,
            #[cfg(debug_assertions)]
            Film::Made(texture) => return Ok(Some(texture.clone())),
        };
        let Some(frame) = last else {
            return Ok(None);
        };
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        // SAFETY: the surface belongs to a frame that is kept until the next one comes.
        unsafe { access.GetInterface() }.map(Some)
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        #[cfg_attr(not(debug_assertions), allow(irrefutable_let_patterns))]
        if let Film::Window { pool, session, .. } = &self.film {
            let _ = session.Close();
            let _ = pool.Close();
        }
    }
}

/// Changes the size and the colours on the graphics card.
struct Scaler {
    device: ID3D11VideoDevice,
    context: ID3D11VideoContext,
    list: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
}

/// Where a picture goes, so that it keeps its shape. Black is left beside or above it.
fn fit(size: SizeInt32, plan: Plan) -> RECT {
    let (width, height) = (i64::from(size.Width.max(1)), i64::from(size.Height.max(1)));
    let (wide, high) = (i64::from(plan.width), i64::from(plan.height));
    let (w, h) = if width * high > height * wide {
        (wide, height * wide / width)
    } else {
        (width * high / height, high)
    };
    // The colours of two neighbours are stored together.
    let (w, h) = ((w & !1).max(2) as i32, (h & !1).max(2) as i32);
    let left = ((plan.width as i32 - w) / 2) & !1;
    let top = ((plan.height as i32 - h) / 2) & !1;
    RECT {
        left,
        top,
        right: left + w,
        bottom: top + h,
    }
}

impl Scaler {
    fn new(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        from: SizeInt32,
        plan: Plan,
    ) -> windows::core::Result<Self> {
        let place = fit(from, plan);
        let rate = DXGI_RATIONAL {
            Numerator: plan.fps,
            Denominator: 1,
        };
        let content = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: rate,
            InputWidth: from.Width as u32,
            InputHeight: from.Height as u32,
            OutputFrameRate: rate,
            OutputWidth: plan.width,
            OutputHeight: plan.height,
            Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED,
        };
        // Bits of the documentation: full range in, and the range and colours of HD video out.
        const FULL: u32 = 2 << 4;
        const VIDEO: u32 = 1 << 2 | 1 << 4;
        let (into, out) = (
            D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: FULL },
            D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: VIDEO },
        );
        // SAFETY: plain calls; all descriptions live until the calls return.
        unsafe {
            let (device, context): (ID3D11VideoDevice, ID3D11VideoContext) =
                (device.cast()?, context.cast()?);
            let list = device.CreateVideoProcessorEnumerator(&raw const content)?;
            let processor = device.CreateVideoProcessor(&list, 0)?;
            context.VideoProcessorSetStreamColorSpace(&processor, 0, &raw const into);
            context.VideoProcessorSetOutputColorSpace(&processor, &raw const out);
            context.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            context.VideoProcessorSetStreamDestRect(&processor, 0, true, Some(&raw const place));
            Ok(Self {
                device,
                context,
                list,
                processor,
            })
        }
    }

    fn draw(&self, from: &ID3D11Texture2D, to: &ID3D11Texture2D) -> windows::core::Result<()> {
        let input = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
            ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
            ..Default::default()
        };
        let output = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
            ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
            ..Default::default()
        };
        let (mut source, mut target) = (None, None);
        // SAFETY: the views live until the call returns, and the one in the stream is dropped here.
        unsafe {
            self.device.CreateVideoProcessorInputView(
                from,
                &self.list,
                &raw const input,
                Some(&raw mut source),
            )?;
            self.device.CreateVideoProcessorOutputView(
                to,
                &self.list,
                &raw const output,
                Some(&raw mut target),
            )?;
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: true.into(),
                pInputSurface: ManuallyDrop::new(source),
                ..Default::default()
            };
            let result =
                self.context
                    .VideoProcessorBlt(&self.processor, target.as_ref(), 0, slice(&stream));
            ManuallyDrop::drop(&mut stream.pInputSurface);
            result
        }
    }
}

fn slice<T>(one: &T) -> &[T] {
    std::slice::from_ref(one)
}

struct Studio {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    camera: Camera,
    scaler: Option<Scaler>,
    encoder: VideoEncoder,
    /// An encoder on the card works on several at once.
    targets: Vec<ID3D11Texture2D>,
    /// For an encoder on the processor.
    readable: Option<ID3D11Texture2D>,
    plan: Plan,
}

impl Studio {
    fn open(job: &Job) -> Result<(Self, Ready)> {
        const TARGETS: usize = 10;
        let (window, process) = find(job).ok_or(Error::NoGameWindow)?;
        if !is_made_up() && !GraphicsCaptureSession::IsSupported().unwrap_or(false) {
            return Err(Error::Recording(
                "this Windows cannot record windows".into(),
            ));
        }
        let (device, context) = open_card().map_err(failed("graphics card"))?;
        let encoder = VideoEncoder::open(Media::load()?, &device, job.plan)?;
        let camera =
            Camera::open(window, &device, job.plan).map_err(failed("picture of the game"))?;
        let on_processor = encoder.is_on_processor();
        let make =
            |readable| texture(&device, job.plan, readable, None).map_err(failed("video memory"));
        let targets = (0..if on_processor { 1 } else { TARGETS })
            .map(|_| make(false))
            .collect::<Result<_>>()?;
        let readable = on_processor.then(|| make(true)).transpose()?;
        let ready = Ready {
            setup: Setup {
                encoder: encoder.name.clone(),
                on_processor,
                silent: false,
            },
            process,
        };
        let studio = Self {
            device,
            context,
            camera,
            scaler: None,
            encoder,
            targets,
            readable,
            plan: job.plan,
        };
        Ok((studio, ready))
    }

    fn record(&mut self, job: &Job, common: &Common) -> Result<()> {
        const PAUSE: Duration = Duration::from_millis(2);
        const LOOK_EVERY: Duration = Duration::from_secs(1);
        /// Games can close one window and open another while they start.
        const WITHOUT_WINDOW: Duration = Duration::from_secs(60);
        let length = Duration::from_secs(1) / self.plan.fps;
        let (mut due, mut sent) = (common.time(), 0u64);
        let mut looked = Instant::now();
        let mut gone: Option<Instant> = None;
        while !common.is_over() {
            for encoded in self.encoder.collect()? {
                (common.sink)(Packet::Picture {
                    time: encoded.time.as_millis() as u32,
                    shift: encoded.shift.as_millis() as u32,
                    data: encoded.data,
                });
            }
            if looked.elapsed() > LOOK_EVERY {
                looked = Instant::now();
                match find(job) {
                    Some((window, _)) => {
                        gone = None;
                        if window != self.camera.window {
                            self.camera = Camera::open(window, &self.device, self.plan)
                                .map_err(failed("picture of the game"))?;
                            self.scaler = None;
                        }
                    }
                    None if gone.get_or_insert(looked).elapsed() > WITHOUT_WINDOW => {
                        common.fail(Trouble {
                            text: game_closed(),
                            detail: String::new(),
                        });
                        return Ok(());
                    }
                    None => {}
                }
            }
            let now = common.time();
            if now < due {
                thread::sleep(PAUSE.min(due - now));
                continue;
            }
            if !self.encoder.is_hungry() {
                thread::sleep(PAUSE);
                continue;
            }
            if self.camera.look().map_err(failed("picture of the game"))? {
                self.scaler = None;
            }
            if let Some(picture) = self
                .camera
                .texture()
                .map_err(failed("picture of the game"))?
            {
                if sent.is_multiple_of(VideoEncoder::key_every(self.plan.fps)) {
                    self.encoder.ask_for_key_picture();
                }
                self.encode(&picture, now, length, sent)?;
                sent += 1;
            }
            due += length;
            // After a long pause, pictures are left out and not made up for.
            if now > due + length * 4 {
                due = now + length;
            }
        }
        Ok(())
    }

    fn encode(
        &mut self,
        picture: &ID3D11Texture2D,
        time: Duration,
        length: Duration,
        number: u64,
    ) -> Result<()> {
        let mut target = &self.targets[number as usize % self.targets.len()];
        if is_made_up() {
            target = picture;
        } else {
            if self.scaler.is_none() {
                let size = self.camera.size;
                let made = Scaler::new(&self.device, &self.context, size, self.plan);
                self.scaler = Some(made.map_err(failed("picture size"))?);
            }
            if let Some(scaler) = &self.scaler {
                let drawn = scaler.draw(picture, target);
                drawn.map_err(failed("picture size"))?;
            }
        }
        match &self.readable {
            None => self.encoder.put_texture(target, time, length),
            Some(readable) => {
                let bytes = read(&self.context, target, readable, self.plan)
                    .map_err(failed("picture from the card"))?;
                self.encoder.put_bytes(&bytes, time, length)
            }
        }
    }
}

fn find(job: &Job) -> Option<(HWND, u32)> {
    game_window(&job.programs).map(|(window, process)| (HWND(window), process))
}

fn open_card() -> windows::core::Result<(ID3D11Device, ID3D11DeviceContext)> {
    let mut last = windows::core::Error::empty();
    // Without a working driver, Windows draws on the processor.
    for kind in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
        let (mut device, mut context) = (None, None);
        // SAFETY: both are live locals that Windows fills.
        let made = unsafe {
            D3D11CreateDevice(
                None,
                kind,
                HMODULE(null_mut()),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&raw mut device),
                None,
                Some(&raw mut context),
            )
        };
        match (made, device, context) {
            (Ok(()), Some(device), Some(context)) => {
                // The encoder uses the device on threads of its own.
                let threads: ID3D11Multithread = context.cast()?;
                // SAFETY: plain call.
                let _ = unsafe { threads.SetMultithreadProtected(true) };
                return Ok((device, context));
            }
            (Err(error), ..) => last = error,
            _ => {}
        }
    }
    Err(last)
}

fn texture(
    device: &ID3D11Device,
    plan: Plan,
    readable: bool,
    data: Option<&D3D11_SUBRESOURCE_DATA>,
) -> windows::core::Result<ID3D11Texture2D> {
    let description = D3D11_TEXTURE2D_DESC {
        Width: plan.width,
        Height: plan.height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_NV12,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: if readable {
            D3D11_USAGE_STAGING
        } else {
            D3D11_USAGE_DEFAULT
        },
        BindFlags: if readable {
            0
        } else {
            D3D11_BIND_RENDER_TARGET.0 as u32
        },
        CPUAccessFlags: if readable {
            D3D11_CPU_ACCESS_READ.0 as u32
        } else {
            0
        },
        MiscFlags: 0,
    };
    let mut texture = None;
    // SAFETY: both are live locals.
    unsafe {
        device.CreateTexture2D(
            &raw const description,
            data.map(std::ptr::from_ref),
            Some(&raw mut texture),
        )?
    };
    texture.ok_or_else(windows::core::Error::empty)
}

/// Brings a picture to the processor: first the brightness of all rows, then the colours.
fn read(
    context: &ID3D11DeviceContext,
    from: &ID3D11Texture2D,
    through: &ID3D11Texture2D,
    plan: Plan,
) -> windows::core::Result<Vec<u8>> {
    let (width, rows) = (plan.width as usize, plan.height as usize * 3 / 2);
    let mut bytes = Vec::with_capacity(width * rows);
    let mut map = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: a mapped NV12 picture has `rows` rows, each `RowPitch` bytes after the one before.
    unsafe {
        context.CopyResource(through, from);
        context.Map(through, 0, D3D11_MAP_READ, 0, Some(&raw mut map))?;
        for row in 0..rows {
            let start = map.pData.cast::<u8>().add(row * map.RowPitch as usize);
            bytes.extend(std::slice::from_raw_parts(start, width));
        }
        context.Unmap(through, 0);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_keep_their_shape() {
        let plan = Plan {
            width: 1280,
            height: 720,
            fps: 60,
            video_kbit: 4500,
        };
        let fit = |width, height| {
            let place = fit(
                SizeInt32 {
                    Width: width,
                    Height: height,
                },
                plan,
            );
            (place.left, place.top, place.right, place.bottom)
        };
        assert_eq!(fit(1920, 1080), (0, 0, 1280, 720));
        assert_eq!(fit(3440, 1440), (0, 92, 1280, 626));
        assert_eq!(fit(1024, 768), (160, 0, 1120, 720));
        assert_eq!(fit(0, 0), (280, 0, 1000, 720));
    }
}
