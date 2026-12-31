//! How much each process uses the graphics card, from the counters that Task Manager uses too.

use std::ptr::null;

use windows_sys::{
    Win32::System::Performance::{
        PDH_CSTATUS_NO_INSTANCE, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER,
        PDH_HQUERY, PDH_INVALID_DATA, PDH_MORE_DATA, PDH_NO_DATA, PdhAddEnglishCounterW,
        PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
    },
    core::w,
};

use crate::error::{Error, Result};

const SUCCESS: u32 = 0;

pub struct GpuLoad {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}

impl GpuLoad {
    pub fn open() -> Result<Self> {
        let mut load = Self {
            query: std::ptr::null_mut(),
            counter: std::ptr::null_mut(),
        };
        // SAFETY: the out pointers are live fields. The English name works in every language.
        unsafe {
            check(
                "opening the usage counters",
                PdhOpenQueryW(null(), 0, &raw mut load.query),
            )?;
            check(
                "finding the usage counters",
                PdhAddEnglishCounterW(
                    load.query,
                    w!(r"\GPU Engine(*)\Utilization Percentage"),
                    0,
                    &raw mut load.counter,
                ),
            )?;
            // Usage is measured between two readings, and this is the first.
            collect(load.query)?;
        }
        Ok(load)
    }

    /// Usage since the last call, as (counter name, percent). The name contains the process id.
    pub fn sample(&mut self) -> Result<Vec<(String, f64)>> {
        // SAFETY: the query was opened in `open`.
        if !unsafe { collect(self.query) }? {
            return Ok(Vec::new());
        }
        let mut bytes = 0;
        let mut count = 0;
        // Programs come and go between asking for the size and reading.
        for _ in 0..3 {
            let mut buffer = vec![0u64; (bytes as usize).div_ceil(size_of::<u64>())];
            let items = if buffer.is_empty() {
                std::ptr::null_mut()
            } else {
                buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>()
            };
            // SAFETY: `bytes` is at most the size of the buffer, whose u64 storage is aligned for
            // the items. A null buffer goes with a size of zero and only asks for the size.
            let code = unsafe {
                PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &raw mut bytes,
                    &raw mut count,
                    items,
                )
            };
            match code {
                PDH_MORE_DATA => {}
                SUCCESS if items.is_null() => return Ok(Vec::new()),
                SUCCESS => {
                    // SAFETY: on success the buffer starts with `count` items, whose names point
                    // into the same buffer and end with a zero.
                    return Ok(unsafe { std::slice::from_raw_parts(items, count as usize) }
                        .iter()
                        // Counters of a program that has just started have no value yet.
                        .filter(|item| item.FmtValue.CStatus <= 1)
                        // SAFETY: the name is valid as said above, and the format asked for is double.
                        .map(|item| unsafe {
                            (text(item.szName), item.FmtValue.Anonymous.doubleValue)
                        })
                        .collect());
                }
                code if means_unused(code) => return Ok(Vec::new()),
                code => return Err(failure("reading the usage", code)),
            }
        }
        Ok(Vec::new())
    }
}

impl Drop for GpuLoad {
    fn drop(&mut self) {
        if !self.query.is_null() {
            // SAFETY: opened in `open` and closed once, together with its counter.
            unsafe { PdhCloseQuery(self.query) };
        }
    }
}

/// Returns false when no program uses the card.
///
/// # Safety
/// The query must be open.
unsafe fn collect(query: PDH_HQUERY) -> Result<bool> {
    // SAFETY: guaranteed by the caller.
    match unsafe { PdhCollectQueryData(query) } {
        SUCCESS => Ok(true),
        code if means_unused(code) => Ok(false),
        code => Err(failure("reading the usage", code)),
    }
}

fn means_unused(code: u32) -> bool {
    matches!(
        code,
        PDH_NO_DATA | PDH_INVALID_DATA | PDH_CSTATUS_NO_INSTANCE
    )
}

/// # Safety
/// `start` must point to text that ends with a zero.
unsafe fn text(start: *const u16) -> String {
    // SAFETY: guaranteed by the caller; reading stops at the zero.
    unsafe {
        let length = (0..).take_while(|&i| *start.add(i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(start, length))
    }
}

fn check(action: &'static str, code: u32) -> Result<()> {
    if code == SUCCESS {
        Ok(())
    } else {
        Err(failure(action, code))
    }
}

fn failure(action: &'static str, code: u32) -> Error {
    Error::GpuLoad { action, code }
}
