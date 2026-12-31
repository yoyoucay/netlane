//! AMD graphics cards through ADLX, which comes with the Radeon driver.
//!
//! ADLX objects start with a pointer to a table of functions. Only the positions used here are
//! listed. They come from the C part of the headers in AMD's SDK 2.0 (MIT licence) and are the same
//! as in SDK 1.0: <https://github.com/GPUOpen-LibrariesAndSDKs/ADLX>.
//! `tests/fake_adlx.c` checks them against those headers.

use std::{
    ffi::{CStr, c_char, c_void},
    marker::PhantomData,
    ptr::null_mut,
    sync::{Mutex, MutexGuard, PoisonError},
};

use windows_sys::{
    Win32::{
        Foundation::{FreeLibrary, HMODULE},
        System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
    },
    core::{PCWSTR, w},
};

use crate::{
    error::{Error, Result},
    gpu::{PowerLimit, Reading},
};

/// SDK 1.0, the oldest version, so that every driver with ADLX accepts it.
const SDK_VERSION: u64 = (1 << 48) | (5 << 16) | 30;

const NOT_SUPPORTED: i32 = 12;
const RESET_NEEDED: i32 = 18;

mod slot {
    pub const RELEASE: usize = 1;
    pub const QUERY_INTERFACE: usize = 2;

    pub const SYSTEM_GPUS: usize = 1;
    pub const SYSTEM_TUNING: usize = 8;
    pub const SYSTEM_MONITORING: usize = 9;

    pub const LIST_SIZE: usize = 3;
    pub const LIST_AT: usize = 11;

    pub const GPU_TYPE: usize = 5;
    pub const GPU_NAME: usize = 7;
    pub const GPU_PNP_STRING: usize = 9;

    pub const MONITORING_CURRENT_GPU: usize = 18;

    pub const METRICS_TEMPERATURE: usize = 7;
    pub const METRICS_HOTSPOT: usize = 8;
    pub const METRICS_CHIP_WATTS: usize = 9;
    pub const METRICS_BOARD_WATTS: usize = 10;
    pub const METRICS_FAN: usize = 11;

    pub const TUNING_POWER_SUPPORTED: usize = 11;
    pub const TUNING_POWER: usize = 17;

    pub const POWER_RANGE: usize = 3;
    pub const POWER_GET: usize = 4;
    pub const POWER_SET: usize = 5;
}

pub(super) type Raw = *mut *const *const c_void;
type Initialize = unsafe extern "C" fn(u64, *mut Raw) -> i32;
type Terminate = unsafe extern "C" fn() -> i32;
type Found = unsafe extern "system" fn() -> isize;

#[repr(C)]
#[derive(Default)]
struct IntRange {
    min: i32,
    max: i32,
    step: i32,
}

/// The driver has one interface per program. Whoever ends it ends it for all threads, so only one
/// `Gpu` exists at a time.
static IN_USE: Mutex<()> = Mutex::new(());

/// The loaded driver interface. It stays on the thread that opened it.
///
/// It keeps the power limit as it was when opened: changes made by another program, such as the
/// elevated copy of this one, only show after opening it again.
pub struct Gpu {
    library: HMODULE,
    terminate: Terminate,
    system: Raw,
    /// Last, because fields are dropped after `drop` has ended the interface.
    _in_use: MutexGuard<'static, ()>,
}

/// A counted reference to an ADLX object, which must not outlive the interface.
struct Object<'a> {
    raw: Raw,
    interface: PhantomData<&'a Gpu>,
}

impl Drop for Object<'_> {
    fn drop(&mut self) {
        // SAFETY: every counted object has Release at this position, and it is called once.
        unsafe {
            let release: unsafe extern "system" fn(Raw) -> i32 = function(self.raw, slot::RELEASE);
            release(self.raw);
        }
    }
}

/// # Safety
/// `raw` must be a live object whose table has a function of type `F` at `slot`.
pub(super) unsafe fn function<F: Copy>(raw: Raw, slot: usize) -> F {
    const { assert!(size_of::<F>() == size_of::<*const c_void>()) };
    // SAFETY: guaranteed by the caller; the size is checked above.
    unsafe { std::mem::transmute_copy(&*(*raw).add(slot)) }
}

fn succeeded(action: &'static str, code: i32) -> Result<()> {
    match code {
        // Done, was on already, or was initialised already.
        0..=2 => Ok(()),
        RESET_NEEDED => Err(Error::GpuAutoTuning),
        code => Err(Error::Gpu { action, code }),
    }
}

impl<'a> Object<'a> {
    /// # Safety
    /// The function at `slot` must take only a pointer to a `T`.
    unsafe fn get<T: Default>(&self, slot: usize, action: &'static str) -> Result<T> {
        let mut value = T::default();
        // SAFETY: the object is live and the signature is guaranteed by the caller.
        let code = unsafe {
            let call: unsafe extern "system" fn(Raw, *mut T) -> i32 = function(self.raw, slot);
            call(self.raw, &raw mut value)
        };
        succeeded(action, code).map(|()| value)
    }

    /// # Safety
    /// The function at `slot` must take only a pointer to a string that the object owns.
    unsafe fn text(&self, slot: usize, action: &'static str) -> Result<String> {
        let mut text: *const c_char = std::ptr::null();
        // SAFETY: the object is live, the signature is guaranteed by the caller, and the string
        // is copied while the object still exists.
        unsafe {
            let call: unsafe extern "system" fn(Raw, *mut *const c_char) -> i32 =
                function(self.raw, slot);
            succeeded(action, call(self.raw, &raw mut text))?;
            if text.is_null() {
                return Ok(String::new());
            }
            Ok(CStr::from_ptr(text).to_string_lossy().trim().to_owned())
        }
    }

    /// # Safety
    /// The function at `slot` must take a GPU and return a counted object.
    unsafe fn for_gpu(
        &self,
        slot: usize,
        gpu: &Object<'a>,
        action: &'static str,
    ) -> Result<Object<'a>> {
        // SAFETY: both objects are live and the signature is guaranteed by the caller.
        unsafe {
            let call: unsafe extern "system" fn(Raw, Raw, *mut Raw) -> i32 =
                function(self.raw, slot);
            Object::receive(action, |out| call(self.raw, gpu.raw, out))
        }
    }

    /// # Safety
    /// `call` must store a counted object in its argument when it succeeds.
    unsafe fn receive(
        action: &'static str,
        call: impl FnOnce(*mut Raw) -> i32,
    ) -> Result<Object<'a>> {
        let mut raw: Raw = null_mut();
        let code = call(&raw mut raw);
        succeeded(action, code)?;
        if raw.is_null() {
            return Err(Error::Gpu { action, code });
        }
        Ok(Object {
            raw,
            interface: PhantomData,
        })
    }
}

impl Gpu {
    /// `None` without a Radeon driver. Waits while another thread has it open.
    pub fn open() -> Result<Option<Self>> {
        let in_use = IN_USE.lock().unwrap_or_else(PoisonError::into_inner);
        // SAFETY: loads the driver's library from System32 only; null is checked.
        let library = unsafe {
            LoadLibraryExW(
                w!("amdadlx64.dll"),
                null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if library.is_null() {
            return Ok(None);
        }
        // SAFETY: the library is loaded, the names end with a zero byte, and the types are the
        // documented signatures of these functions.
        let functions = unsafe {
            GetProcAddress(library, c"ADLXInitialize".as_ptr().cast())
                .zip(GetProcAddress(library, c"ADLXTerminate".as_ptr().cast()))
                .map(|(initialize, terminate)| {
                    (
                        std::mem::transmute::<Found, Initialize>(initialize),
                        std::mem::transmute::<Found, Terminate>(terminate),
                    )
                })
        };
        let Some((initialize, terminate)) = functions else {
            // SAFETY: loaded above and not used afterwards.
            unsafe { FreeLibrary(library) };
            return Ok(None);
        };
        let mut system: Raw = null_mut();
        // SAFETY: `system` is a live local.
        let code = unsafe { initialize(SDK_VERSION, &raw mut system) };
        if let Err(error) = succeeded("starting the Radeon interface", code) {
            // SAFETY: loaded above; a failed start leaves nothing to end.
            unsafe { FreeLibrary(library) };
            return Err(error);
        }
        let gpu = Self {
            library,
            terminate,
            system,
            _in_use: in_use,
        };
        if gpu.system.is_null() || gpu.card()?.is_none() {
            return Ok(None);
        }
        Ok(Some(gpu))
    }

    pub fn read(&self) -> Result<Reading> {
        let card = self.card()?.ok_or(Error::NoGpu)?;
        let monitoring = self.service(slot::SYSTEM_MONITORING, "opening the sensors")?;
        // SAFETY: each position is documented with exactly these arguments. A sensor that a card
        // does not have reports an error, which means "not known" here.
        unsafe {
            let metrics =
                monitoring.for_gpu(slot::MONITORING_CURRENT_GPU, &card, "reading the sensors")?;
            let sensor = |slot| metrics.get::<f64>(slot, "reading a sensor").ok();
            Ok(Reading {
                id: card.text(slot::GPU_PNP_STRING, "reading the card's id")?,
                name: card.text(slot::GPU_NAME, "reading the card's name")?,
                temperature: sensor(slot::METRICS_TEMPERATURE),
                hotspot: sensor(slot::METRICS_HOTSPOT),
                watts: sensor(slot::METRICS_BOARD_WATTS)
                    .or_else(|| sensor(slot::METRICS_CHIP_WATTS)),
                power_percent: None,
                slows_down_at: None,
                fan_rpm: metrics.get(slot::METRICS_FAN, "reading the fan").ok(),
                limit: self
                    .power(&card)?
                    .map(|power| power_limit(&power))
                    .transpose()?
                    .map(|(limit, _)| limit),
            })
        }
    }

    /// Returns false when the card with this id is gone or has no power setting any more.
    pub fn set_power_limit(&self, id: &str, percent: i32) -> Result<bool> {
        let Some(card) = self.card()? else {
            return Ok(false);
        };
        // SAFETY: as in `read`.
        if unsafe { card.text(slot::GPU_PNP_STRING, "reading the card's id") }? != id {
            return Ok(false);
        }
        let Some(power) = self.power(&card)? else {
            return Ok(false);
        };
        let (limit, highest) = power_limit(&power)?;
        // Undoing a change that the driver refused must work, although it would refuse this too.
        if limit.percent == percent {
            return Ok(true);
        }
        // The value can come from the journal, so the driver's range is checked here again.
        if !(limit.lowest..=highest).contains(&percent) {
            return Err(Error::GpuLimit {
                percent,
                lowest: limit.lowest,
                step: limit.step,
            });
        }
        // SAFETY: the function at this position takes the new value only.
        let code = unsafe {
            let call: unsafe extern "system" fn(Raw, i32) -> i32 =
                function(power.raw, slot::POWER_SET);
            call(power.raw, percent)
        };
        succeeded("setting the power limit", code)?;
        // Some drivers accept a value and ignore it.
        let (now, _) = power_limit(&power)?;
        if now.percent == percent {
            Ok(true)
        } else {
            Err(Error::GpuLimitIgnored)
        }
    }

    fn service(&self, slot: usize, action: &'static str) -> Result<Object<'_>> {
        // SAFETY: the system object lives as long as `self`, and every position passed here is a
        // function that returns a counted object.
        unsafe {
            let call: unsafe extern "system" fn(Raw, *mut Raw) -> i32 = function(self.system, slot);
            Object::receive(action, |out| call(self.system, out))
        }
    }

    /// The separate card if there is one, else the one inside the processor.
    fn card(&self) -> Result<Option<Object<'_>>> {
        const DISCRETE: i32 = 2;
        let list = self.service(slot::SYSTEM_GPUS, "listing the graphics cards")?;
        let mut first = None;
        // SAFETY: both functions are documented with these arguments, and the position stays
        // below the size of the list.
        unsafe {
            let size: unsafe extern "system" fn(Raw) -> u32 = function(list.raw, slot::LIST_SIZE);
            let at: unsafe extern "system" fn(Raw, u32, *mut Raw) -> i32 =
                function(list.raw, slot::LIST_AT);
            for position in 0..size(list.raw) {
                let card =
                    Object::receive("opening a graphics card", |out| at(list.raw, position, out))?;
                if card.get::<i32>(slot::GPU_TYPE, "reading the card's type")? == DISCRETE {
                    return Ok(Some(card));
                }
                first.get_or_insert(card);
            }
        }
        Ok(first)
    }

    fn power<'a>(&'a self, card: &Object<'a>) -> Result<Option<Object<'a>>> {
        let tuning = self.service(slot::SYSTEM_TUNING, "opening the card's settings")?;
        let mut supported = 0u8;
        // SAFETY: the function takes a GPU and a one-byte bool.
        let code = unsafe {
            let call: unsafe extern "system" fn(Raw, Raw, *mut u8) -> i32 =
                function(tuning.raw, slot::TUNING_POWER_SUPPORTED);
            call(tuning.raw, card.raw, &raw mut supported)
        };
        if code == NOT_SUPPORTED || supported == 0 {
            return Ok(None);
        }
        succeeded("asking for the power setting", code)?;
        const NAME: PCWSTR = w!("IADLXManualPowerTuning");
        // SAFETY: the first function takes a GPU and returns a counted object, the second one a
        // name and returns a counted object of that type.
        unsafe {
            let general = tuning.for_gpu(slot::TUNING_POWER, card, "opening the power setting")?;
            let query: unsafe extern "system" fn(Raw, PCWSTR, *mut Raw) -> i32 =
                function(general.raw, slot::QUERY_INTERFACE);
            Object::receive("opening the power setting", |out| {
                query(general.raw, NAME, out)
            })
            .map(Some)
        }
    }
}

/// The limit and the highest value of the driver's range.
fn power_limit(power: &Object<'_>) -> Result<(PowerLimit, i32)> {
    // SAFETY: both functions of the power setting take a pointer to the given type only.
    let (range, percent) = unsafe {
        (
            power.get::<IntRange>(slot::POWER_RANGE, "reading the power range")?,
            power.get::<i32>(slot::POWER_GET, "reading the power limit")?,
        )
    };
    let limit = PowerLimit {
        percent,
        lowest: range.min,
        step: range.step.max(1),
    };
    Ok((limit, range.max))
}

impl Drop for Gpu {
    fn drop(&mut self) {
        // SAFETY: all objects borrow `self`, so they are released by now; both run once.
        unsafe {
            (self.terminate)();
            FreeLibrary(self.library);
        }
    }
}
