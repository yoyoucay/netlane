//! What Windows itself knows about graphics cards of every brand: DirectX lists them, and the
//! part that Task Manager uses too knows their temperature.

use std::ptr::null_mut;

use windows_sys::{
    Wdk::Graphics::Direct3D::{
        D3DKMT_ADAPTER_PERFDATA, D3DKMT_ADAPTER_PERFDATACAPS, D3DKMT_CLOSEADAPTER,
        D3DKMT_OPENADAPTERFROMLUID, D3DKMT_QUERYADAPTERINFO, D3DKMTCloseAdapter,
        D3DKMTOpenAdapterFromLuid, D3DKMTQueryAdapterInfo, KMTQAITYPE_ADAPTERPERFDATA,
        KMTQAITYPE_ADAPTERPERFDATA_CAPS, KMTQUERYADAPTERINFOTYPE,
    },
    Win32::Foundation::LUID,
    core::GUID,
};

use super::{
    from_wide,
    radeon::{Raw, function},
};
use crate::{
    error::{Error, Result},
    gpu::Adapter,
};

// windows-sys has no DXGI.
#[link(name = "dxgi", kind = "raw-dylib")]
unsafe extern "system" {
    fn CreateDXGIFactory1(id: *const GUID, factory: *mut Raw) -> i32;
}

/// DXGI_ADAPTER_DESC1 from dxgi.h.
#[repr(C)]
struct Description {
    name: [u16; 128],
    vendor: u32,
    device: u32,
    subsystem: u32,
    revision: u32,
    own_memory: usize,
    reserved_memory: usize,
    shared_memory: usize,
    id: LUID,
    flags: u32,
}

const SOFTWARE: u32 = 2;

/// Interface id of IDXGIFactory1.
const FACTORY: GUID = GUID::from_u128(0x770aae78_f26f_4dba_a829_253c83d1b387);

/// Positions in the function tables, from dxgi.h.
mod slot {
    pub const RELEASE: usize = 2;
    pub const FACTORY_ENUM_ADAPTERS: usize = 12;
    pub const ADAPTER_DESCRIPTION: usize = 10;
}

/// A counted reference to a DirectX object.
struct Com(Raw);

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: every COM object has Release at this position, and it is called once.
        unsafe {
            let release: unsafe extern "system" fn(Raw) -> u32 = function(self.0, slot::RELEASE);
            release(self.0);
        }
    }
}

/// Real graphics cards, without the software ones that Windows brings along.
pub fn graphics_adapters() -> Result<Vec<Adapter>> {
    let mut factory: Raw = null_mut();
    // SAFETY: the id belongs to the interface whose functions are used below.
    let code = unsafe { CreateDXGIFactory1(&FACTORY, &raw mut factory) };
    if code < 0 || factory.is_null() {
        return Err(Error::Gpu {
            action: "listing the graphics cards",
            code,
        });
    }
    let factory = Com(factory);
    let mut adapters = Vec::new();
    for position in 0.. {
        let mut adapter: Raw = null_mut();
        // SAFETY: the function at this position takes a number and returns a counted object.
        let code = unsafe {
            let next: unsafe extern "system" fn(Raw, u32, *mut Raw) -> i32 =
                function(factory.0, slot::FACTORY_ENUM_ADAPTERS);
            next(factory.0, position, &raw mut adapter)
        };
        // Any failure here means that there are no more.
        if code < 0 || adapter.is_null() {
            break;
        }
        let adapter = Com(adapter);
        // SAFETY: the description is plain numbers, for which zero is valid. The function at this
        // position fills it in.
        let (code, description) = unsafe {
            let mut description: Description = std::mem::zeroed();
            let describe: unsafe extern "system" fn(Raw, *mut Description) -> i32 =
                function(adapter.0, slot::ADAPTER_DESCRIPTION);
            let code = describe(adapter.0, &raw mut description);
            (code, description)
        };
        if code >= 0 && description.flags & SOFTWARE == 0 {
            adapters.push(read(&description));
        }
    }
    Ok(adapters)
}

fn read(description: &Description) -> Adapter {
    let card = Card::open(description.id);
    // SAFETY: each structure is the documented one for its question.
    let (now, limits): (D3DKMT_ADAPTER_PERFDATA, D3DKMT_ADAPTER_PERFDATACAPS) = unsafe {
        let card = card.as_ref();
        (
            card.and_then(|c| c.ask(KMTQAITYPE_ADAPTERPERFDATA))
                .unwrap_or_default(),
            card.and_then(|c| c.ask(KMTQAITYPE_ADAPTERPERFDATA_CAPS))
                .unwrap_or_default(),
        )
    };
    Adapter {
        name: from_wide(&description.name),
        vendor: description.vendor,
        own_memory: description.own_memory as u64,
        temperature: now.Temperature,
        slows_down_at: limits.TemperatureWarning,
        power: now.Power,
        fan_rpm: now.FanRPM,
        highest_fan_rpm: limits.MaxFanRPM,
    }
}

/// A card opened for questions to its driver.
struct Card(u32);

impl Card {
    fn open(id: LUID) -> Option<Self> {
        let mut open = D3DKMT_OPENADAPTERFROMLUID {
            AdapterLuid: id,
            hAdapter: 0,
        };
        // SAFETY: `open` is a live local with the id of a card that DirectX has just listed.
        let status = unsafe { D3DKMTOpenAdapterFromLuid(&raw mut open) };
        (status >= 0).then_some(Self(open.hAdapter))
    }

    /// `None` when the driver or this version of Windows does not know the question.
    ///
    /// # Safety
    /// `T` must be the structure that belongs to `question`.
    unsafe fn ask<T: Default>(&self, question: KMTQUERYADAPTERINFOTYPE) -> Option<T> {
        let mut answer = T::default();
        let mut query = D3DKMT_QUERYADAPTERINFO {
            hAdapter: self.0,
            Type: question,
            pPrivateDriverData: (&raw mut answer).cast(),
            PrivateDriverDataSize: size_of::<T>() as u32,
        };
        // SAFETY: the card is open and the buffer has the size given.
        let status = unsafe { D3DKMTQueryAdapterInfo(&raw mut query) };
        (status >= 0).then_some(answer)
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        let close = D3DKMT_CLOSEADAPTER { hAdapter: self.0 };
        // SAFETY: opened in `open` and closed once.
        unsafe { D3DKMTCloseAdapter(&raw const close) };
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn structures_have_the_size_windows_expects() {
        assert_eq!(size_of::<D3DKMT_ADAPTER_PERFDATA>(), 64);
        assert_eq!(size_of::<D3DKMT_ADAPTER_PERFDATACAPS>(), 40);
        assert_eq!(size_of::<D3DKMT_QUERYADAPTERINFO>(), 24);
        assert_eq!(size_of::<D3DKMT_OPENADAPTERFROMLUID>(), 12);
        assert_eq!(size_of::<Description>(), 312);
    }

    #[test]
    fn listed_cards_have_a_name() {
        for adapter in graphics_adapters().unwrap() {
            assert!(!adapter.name.is_empty());
        }
    }
}
