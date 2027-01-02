//! Pauses Wi-Fi background scans, which cause regular lag spikes on many adapters.

use std::{ffi::c_void, io, ptr::null};

use windows_sys::{
    Win32::{
        Foundation::{ERROR_SERVICE_NOT_ACTIVE, ERROR_SUCCESS, FreeLibrary, HANDLE, HMODULE},
        NetworkManagement::WiFi::{
            WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO, WLAN_INTERFACE_INFO_LIST,
            WLAN_INTF_OPCODE, wlan_interface_state_connected,
            wlan_intf_opcode_background_scan_enabled, wlan_intf_opcode_current_connection,
            wlan_intf_opcode_media_streaming_mode,
        },
        System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
    },
    core::{BOOL, GUID, PCSTR, w},
};

use crate::error::{Error, Result};

/// What GetProcAddress returns for any function.
type Found = unsafe extern "system" fn() -> isize;
type Open = unsafe extern "system" fn(u32, *const c_void, *mut u32, *mut HANDLE) -> u32;
type Close = unsafe extern "system" fn(HANDLE, *const c_void) -> u32;
type Enumerate =
    unsafe extern "system" fn(HANDLE, *const c_void, *mut *mut WLAN_INTERFACE_INFO_LIST) -> u32;
type Free = unsafe extern "system" fn(*const c_void);
type Set = unsafe extern "system" fn(
    HANDLE,
    *const GUID,
    WLAN_INTF_OPCODE,
    u32,
    *const c_void,
    *const c_void,
) -> u32;

type Query = unsafe extern "system" fn(
    HANDLE,
    *const GUID,
    WLAN_INTF_OPCODE,
    *const c_void,
    *mut u32,
    *mut *mut c_void,
    *mut i32,
) -> u32;

/// Strength in percent, or `None` if the way to the internet has no Wi-Fi.
pub fn wifi_signal() -> Option<u8> {
    if !super::windows::is_on_wifi() {
        return None;
    }
    let wifi = QuietWifi::open().ok()??;
    let adapters = wifi.connected().ok()?;
    adapters.iter().find_map(|adapter| wifi.signal(adapter))
}

/// Windows ties both settings to this session, so they also end when the program crashes.
pub struct QuietWifi {
    api: Api,
    session: HANDLE,
}

/// Loaded by hand: Windows Server has no wlanapi.dll, and linking to it would stop netlane there.
struct Api {
    library: HMODULE,
    close: Close,
    enumerate: Enumerate,
    free: Free,
    set: Set,
    query: Query,
}

// SAFETY: the WLAN API allows a session handle to be used from any thread.
unsafe impl Send for QuietWifi {}

impl QuietWifi {
    /// `None` on machines without Wi-Fi support.
    pub fn open() -> Result<Option<Self>> {
        const CLIENT_VERSION: u32 = 2;
        // SAFETY: loads a system library from System32 only; null is checked.
        let library = unsafe {
            LoadLibraryExW(
                w!("wlanapi.dll"),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if library.is_null() {
            return Ok(None);
        }
        let Some((open, api)) = Api::load(library) else {
            // SAFETY: loaded above and not used afterwards.
            unsafe { FreeLibrary(library) };
            return Ok(None);
        };
        let mut version = 0;
        let mut session: HANDLE = std::ptr::null_mut();
        // SAFETY: both out pointers are live locals.
        match unsafe { open(CLIENT_VERSION, null(), &raw mut version, &raw mut session) } {
            ERROR_SUCCESS => Ok(Some(Self { api, session })),
            ERROR_SERVICE_NOT_ACTIVE => Ok(None),
            code => Err(failure("opening Wi-Fi settings", code)),
        }
    }

    /// Pauses scans on every connected adapter. Returns false when none is connected.
    pub fn refresh(&mut self) -> Result<bool> {
        self.set_all(true)
    }

    fn set_all(&self, quiet: bool) -> Result<bool> {
        let adapters = self.connected()?;
        for adapter in &adapters {
            self.set(
                adapter,
                wlan_intf_opcode_background_scan_enabled,
                !quiet,
                "pausing Wi-Fi scans",
            )?;
            // Some drivers do not know this mode. Pausing scans matters more and has worked.
            let _ = self.set(
                adapter,
                wlan_intf_opcode_media_streaming_mode,
                quiet,
                "Wi-Fi streaming mode",
            );
        }
        Ok(!adapters.is_empty())
    }

    fn set(
        &self,
        adapter: &GUID,
        option: WLAN_INTF_OPCODE,
        on: bool,
        action: &'static str,
    ) -> Result<()> {
        let value = BOOL::from(on);
        // SAFETY: the session is open and `value` is a BOOL of the given size, as both options need.
        let code = unsafe {
            (self.api.set)(
                self.session,
                adapter,
                option,
                size_of::<BOOL>() as u32,
                (&raw const value).cast(),
                null(),
            )
        };
        if code == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(failure(action, code))
        }
    }

    fn signal(&self, adapter: &GUID) -> Option<u8> {
        let (mut size, mut data) = (0, std::ptr::null_mut());
        // SAFETY: the session is open and the out pointers are live locals. Without interest in
        // the kind of value, the last one may be null.
        let code = unsafe {
            (self.api.query)(
                self.session,
                adapter,
                wlan_intf_opcode_current_connection,
                null(),
                &raw mut size,
                &raw mut data,
                std::ptr::null_mut(),
            )
        };
        if code != ERROR_SUCCESS || data.is_null() {
            return None;
        }
        // SAFETY: the data belongs to this option if it is large enough, and is freed once.
        unsafe {
            let strength = (size as usize >= size_of::<WLAN_CONNECTION_ATTRIBUTES>()).then(|| {
                let connection = data.cast::<WLAN_CONNECTION_ATTRIBUTES>();
                (*connection).wlanAssociationAttributes.wlanSignalQuality
            });
            (self.api.free)(data);
            strength.map(|percent| percent.min(100) as u8)
        }
    }

    fn connected(&self) -> Result<Vec<GUID>> {
        let mut list = std::ptr::null_mut();
        // SAFETY: the session is open and `list` is a live local.
        let code = unsafe { (self.api.enumerate)(self.session, null(), &raw mut list) };
        if code != ERROR_SUCCESS || list.is_null() {
            return Err(failure("listing Wi-Fi adapters", code));
        }
        // SAFETY: on success the list holds dwNumberOfItems entries, and is freed once after use.
        unsafe {
            let adapters = std::slice::from_raw_parts(
                (&raw const (*list).InterfaceInfo).cast::<WLAN_INTERFACE_INFO>(),
                (*list).dwNumberOfItems as usize,
            );
            let connected = adapters
                .iter()
                .filter(|a| a.isState == wlan_interface_state_connected)
                .map(|a| a.InterfaceGuid)
                .collect();
            (self.api.free)(list.cast());
            Ok(connected)
        }
    }
}

impl Drop for QuietWifi {
    fn drop(&mut self) {
        // Closing the session ends both settings too, so a failure here changes nothing.
        let _ = self.set_all(false);
        // SAFETY: opened in `open` and closed once; the library is not used afterwards.
        unsafe {
            (self.api.close)(self.session, null());
            FreeLibrary(self.api.library);
        }
    }
}

impl Api {
    fn load(library: HMODULE) -> Option<(Open, Self)> {
        let find = |name: PCSTR| {
            // SAFETY: the library is loaded and the name ends with a zero byte.
            unsafe { GetProcAddress(library, name) }
        };
        // SAFETY: each type is the documented signature of the function with that name.
        unsafe {
            Some((
                std::mem::transmute::<Found, Open>(find(c"WlanOpenHandle".as_ptr().cast())?),
                Self {
                    library,
                    close: std::mem::transmute::<Found, Close>(find(
                        c"WlanCloseHandle".as_ptr().cast(),
                    )?),
                    enumerate: std::mem::transmute::<Found, Enumerate>(find(
                        c"WlanEnumInterfaces".as_ptr().cast(),
                    )?),
                    free: std::mem::transmute::<Found, Free>(find(
                        c"WlanFreeMemory".as_ptr().cast(),
                    )?),
                    set: std::mem::transmute::<Found, Set>(find(
                        c"WlanSetInterface".as_ptr().cast(),
                    )?),
                    query: std::mem::transmute::<Found, Query>(find(
                        c"WlanQueryInterface".as_ptr().cast(),
                    )?),
                },
            ))
        }
    }
}

fn failure(action: &'static str, code: u32) -> Error {
    Error::Os(action, io::Error::from_raw_os_error(code as i32))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn opens_and_closes_on_any_machine() {
        if let Some(mut wifi) = QuietWifi::open().unwrap() {
            wifi.refresh().unwrap();
        }
    }
}
