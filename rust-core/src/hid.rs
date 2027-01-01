//! Raw HID transport for the Rainy75 V2 (VID 0x36B0, 0xFF60/0x61 vendor page,
//! 256 byte report 0 in both directions).

use std::ffi::c_void;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
    SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
    SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
};
use windows::Win32::Devices::HumanInterfaceDevice::{
    HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetHidGuid, HidD_GetPreparsedData,
    HidD_SetNumInputBuffers, HidP_GetCaps, HIDD_ATTRIBUTES, HIDP_CAPS, PHIDP_PREPARSED_DATA,
};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
    OPEN_EXISTING,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

pub const VID: u16 = 0x36B0;
pub const PID_USB: u16 = 0x3075;
pub const PID_WIRELESS: u16 = 0x3071;
pub const REPORT_LEN: usize = 256;
pub const MODEL_ID: u16 = 4384;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Link {
    Usb,
    Wireless,
}

impl Link {
    pub fn label(&self) -> &'static str {
        match self {
            Link::Usb => "USB 有线",
            Link::Wireless => "2.4G 接收器",
        }
    }
}

#[derive(Clone)]
pub struct Info {
    pub path: String,
    pub product: String,
    pub link: Link,
    pub input_len: usize,
    pub output_len: usize,
}

fn last_err() -> u32 {
    unsafe { windows::Win32::Foundation::GetLastError().0 }
}

/// Enumerate matching interfaces. Only the vendor collection with two 256 byte
/// report 0 endpoints is considered, exactly like the official driver.
pub fn enumerate() -> Vec<Info> {
    let mut out = Vec::new();
    unsafe {
        let guid = HidD_GetHidGuid();
        let set = match SetupDiGetClassDevsW(Some(&guid), PCWSTR::null(), None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE) {
            Ok(h) => h,
            Err(_) => return out,
        };
        let mut i = 0u32;
        loop {
            let mut did = SP_DEVICE_INTERFACE_DATA {
                cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                ..Default::default()
            };
            if SetupDiEnumDeviceInterfaces(set, None, &guid, i, &mut did).is_err() {
                break;
            }
            i += 1;
            let mut need = 0u32;
            let _ = SetupDiGetDeviceInterfaceDetailW(set, &did, None, 0, Some(&mut need), None);
            if need == 0 {
                continue;
            }
            let mut buf = vec![0u8; need as usize];
            let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail).cbSize = if cfg!(target_pointer_width = "64") { 8 } else { 6 };
            if SetupDiGetDeviceInterfaceDetailW(
                set,
                &did,
                Some(detail),
                need,
                Some(&mut need),
                None,
            )
            .is_err()
            {
                continue;
            }
            let path_ptr = std::ptr::addr_of!((*detail).DevicePath) as *const u16;
            let mut len = 0usize;
            while *path_ptr.add(len) != 0 {
                len += 1;
            }
            let path = String::from_utf16_lossy(std::slice::from_raw_parts(path_ptr, len));
            // 先用接口路径做 VID/PID 预筛选，避免逐个打开无关 HID 接口。
            if !is_target_interface(&path) {
                continue;
            }
            if let Some(info) = probe(&path) {
                out.push(info);
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(set);
    }
    out
}

fn probe(path: &str) -> Option<Info> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let handle = CreateFileW(
            PCWSTR(wide.as_ptr()),
            0x8000_0000 | 0x4000_0000,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
        .ok()?;
        let mut attr = HIDD_ATTRIBUTES {
            Size: std::mem::size_of::<HIDD_ATTRIBUTES>() as u32,
            ..Default::default()
        };
        if !HidD_GetAttributes(handle, &mut attr) {
            let _ = CloseHandle(handle);
            return None;
        }
        let link = match (attr.VendorID, attr.ProductID) {
            (VID, PID_USB) => Link::Usb,
            (VID, PID_WIRELESS) => Link::Wireless,
            _ => {
                let _ = CloseHandle(handle);
                return None;
            }
        };
        let mut preparsed: PHIDP_PREPARSED_DATA = PHIDP_PREPARSED_DATA::default();
        if !HidD_GetPreparsedData(handle, &mut preparsed) {
            let _ = CloseHandle(handle);
            return None;
        }
        let mut caps = HIDP_CAPS::default();
        let st = HidP_GetCaps(preparsed, &mut caps);
        let _ = HidD_FreePreparsedData(preparsed);
        if st.0 < 0 {
            let _ = CloseHandle(handle);
            return None;
        }
        if caps.UsagePage != 0xFF60 || caps.Usage != 0x61 {
            let _ = CloseHandle(handle);
            return None;
        }
        let input_len = caps.InputReportByteLength as usize;
        let output_len = caps.OutputReportByteLength as usize;
        if input_len != REPORT_LEN || output_len != REPORT_LEN {
            let _ = CloseHandle(handle);
            return None;
        }
        let _ = CloseHandle(handle);
        Some(Info {
            path: path.to_string(),
            product: format!("Rainy75 V2 ({:04X}:{:04X})", attr.VendorID, attr.ProductID),
            link,
            input_len,
            output_len,
        })
    }
}

const ERROR_IO_PENDING: u32 = 997;
const ERROR_OPERATION_ABORTED: u32 = 995;
const WAIT_TIMEOUT_CODE: u32 = 258;

enum WaitOutcome {
    Done(u32),
    Timeout,
    Failed(u32),
}

/// Waits for an overlapped request that returned ERROR_IO_PENDING. On timeout
/// the request is cancelled and drained before returning, so `ov` and the
/// caller's stack buffer are never touched again by the kernel.
unsafe fn wait_pending(
    handle: HANDLE,
    event: HANDLE,
    ov: &OVERLAPPED,
    timeout_ms: u32,
) -> WaitOutcome {
    let w = unsafe { WaitForSingleObject(event, timeout_ms) }.0;
    if w == 0 {
        let mut n = 0u32;
        return if unsafe { GetOverlappedResult(handle, ov, &mut n, false) }.is_ok() {
            WaitOutcome::Done(n)
        } else {
            let e = last_err();
            if e == ERROR_OPERATION_ABORTED {
                WaitOutcome::Timeout
            } else {
                WaitOutcome::Failed(e)
            }
        };
    }
    unsafe {
        let _ = CancelIoEx(handle, Some(ov));
        let mut n = 0u32;
        // Blocking wait for the cancellation (or a late completion) to finish.
        let res = GetOverlappedResult(handle, ov, &mut n, true);
        if res.is_err() {
            let e = last_err();
            if e != ERROR_OPERATION_ABORTED {
                return WaitOutcome::Failed(e);
            }
        }
    }
    if w == WAIT_TIMEOUT_CODE {
        WaitOutcome::Timeout
    } else {
        WaitOutcome::Failed(w)
    }
}

/// Case-insensitive comparison of Windows device interface paths.
pub fn same_path(a: &str, b: &str) -> bool {
    let a = a.strip_prefix("\\\\?\\").unwrap_or(a);
    let b = b.strip_prefix("\\\\?\\").unwrap_or(b);
    a.eq_ignore_ascii_case(b)
}

/// True when a device-interface path belongs to a Rainy75 V2 (USB or 2.4G).
pub fn is_target_interface(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.contains("vid_36b0") && (p.contains("pid_3075") || p.contains("pid_3071"))
}

/// True when the exact interface path is currently present.
pub fn device_exists(path: &str) -> bool {
    enumerate().iter().any(|i| same_path(&i.path, path))
}

pub struct Device {
    handle: HANDLE,
    read_event: HANDLE,
    write_event: HANDLE,
    pub info_link: Link,
    pub product: String,
    pub path: String,
}

impl Device {
    pub fn open(info: &Info) -> Option<Device> {
        let mut wpath: Vec<u16> = info.path.encode_utf16().chain(std::iter::once(0)).collect();
        let handle = unsafe {
            CreateFileW(
                PCWSTR(wpath.as_mut_ptr()),
                0x8000_0000 | 0x4000_0000,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0x4000_0000), // FILE_FLAG_OVERLAPPED
                None,
            )
        };
        let handle = match handle {
            Ok(h) => h,
            Err(_) => return None,
        };
        unsafe {
            let _ = HidD_SetNumInputBuffers(handle, 64);
            let read_event = match CreateEventW(None, false, false, PCWSTR::null()) {
                Ok(e) => e,
                Err(_) => {
                    let _ = CloseHandle(handle);
                    return None;
                }
            };
            let write_event = match CreateEventW(None, false, false, PCWSTR::null()) {
                Ok(e) => e,
                Err(_) => {
                    let _ = CloseHandle(read_event);
                    let _ = CloseHandle(handle);
                    return None;
                }
            };
            Some(Device {
                handle,
                read_event,
                write_event,
                info_link: info.link,
                product: info.product.clone(),
                path: info.path.clone(),
            })
        }
    }

    pub fn write_report(&self, data: &[u8], timeout_ms: u32) -> Result<(), String> {
        if data.len() > REPORT_LEN {
            return Err("报文过长".into());
        }
        let mut buf = [0u8; REPORT_LEN];
        buf[..data.len()].copy_from_slice(data);
        let mut ov = OVERLAPPED::default();
        ov.hEvent = self.write_event;
        let mut written = 0u32;
        let outcome = unsafe {
            let ok = WriteFile(self.handle, Some(&buf), Some(&mut written), Some(&mut ov));
            if ok.is_ok() {
                WaitOutcome::Done(written)
            } else {
                let err = last_err();
                if err == ERROR_IO_PENDING {
                    wait_pending(self.handle, self.write_event, &ov, timeout_ms)
                } else {
                    WaitOutcome::Failed(err)
                }
            }
        };
        match outcome {
            WaitOutcome::Done(_) => Ok(()),
            WaitOutcome::Timeout => Err("写入超时".into()),
            WaitOutcome::Failed(e) => Err(format!("写入失败（{}）", e)),
        }
    }

    /// Read one input report; returns Ok(None) on timeout. Transport-level
    /// failures (including device removal) are returned as Err so the worker
    /// can drop the stale session and trigger reconnection.
    pub fn read_report(&self, timeout_ms: u32) -> Result<Option<Vec<u8>>, String> {
        let mut buf = [0u8; REPORT_LEN];
        let mut ov = OVERLAPPED::default();
        ov.hEvent = self.read_event;
        let mut read = 0u32;
        let outcome = unsafe {
            let ok = ReadFile(self.handle, Some(&mut buf), Some(&mut read), Some(&mut ov));
            if ok.is_ok() {
                WaitOutcome::Done(read)
            } else {
                let err = last_err();
                if err == ERROR_IO_PENDING {
                    wait_pending(self.handle, self.read_event, &ov, timeout_ms)
                } else {
                    WaitOutcome::Failed(err)
                }
            }
        };
        match outcome {
            WaitOutcome::Done(n) => {
                let n = (n as usize).min(REPORT_LEN);
                Ok(Some(buf[..n].to_vec()))
            }
            WaitOutcome::Timeout => Ok(None),
            WaitOutcome::Failed(e) if e == ERROR_OPERATION_ABORTED => Ok(None),
            WaitOutcome::Failed(e) => Err(format!("读取失败（{}）", e)),
        }
    }

    pub fn drain(&self) {
        let _ = self.read_report(1);
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.read_event);
            let _ = CloseHandle(self.write_event);
            let _ = CloseHandle(self.handle);
        }
    }
}

#[allow(dead_code)]
fn _unused(_: *mut c_void, _: PWSTR) {}
