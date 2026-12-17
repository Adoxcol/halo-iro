//! Isolated AMD Display Library (ADL) user-mode I2C bridge.
//!
//! Dynamically loads `atiadlxx.dll` on Windows without external SDK dependencies
//! or admin privileges so Sapphire, PowerColor, ASUS/MSI/Gigabyte AMD GPUs can
//! participate safely in lighting control.

use super::{DetectedAmdGpu, GpuI2cTransport, NvApiError};
use std::ffi::c_void;
use std::sync::Arc;
use windows_sys::Win32::{
    Foundation::FreeLibrary,
    System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
};

const ADL_OK: i32 = 0;
const ADL_MAX_PATH: usize = 256;
const ADL_DL_I2C_ACTIONREAD: i32 = 1;
const ADL_DL_I2C_ACTIONWRITE: i32 = 2;

type AdlMalloc = unsafe extern "system" fn(i32) -> *mut c_void;
type Adl2MainControlCreate = unsafe extern "C" fn(AdlMalloc, i32, *mut *mut c_void) -> i32;
type Adl2MainControlDestroy = unsafe extern "C" fn(*mut c_void) -> i32;
type Adl2AdapterInfoX4Get =
    unsafe extern "C" fn(*mut c_void, i32, *mut i32, *mut *mut AdapterInfoX2) -> i32;
type Adl2DisplayWriteAndReadI2c = unsafe extern "C" fn(*mut c_void, i32, *mut AdlI2c) -> i32;

unsafe extern "system" fn adl_malloc(size: i32) -> *mut c_void {
    if size <= 0 {
        return std::ptr::null_mut();
    }
    let layout = std::alloc::Layout::from_size_align(size as usize, 8).ok();
    match layout {
        Some(l) => unsafe { std::alloc::alloc_zeroed(l).cast() },
        None => std::ptr::null_mut(),
    }
}

#[repr(C)]
struct AdapterInfoX2 {
    i_size: i32,
    i_adapter_index: i32,
    str_udid: [u8; ADL_MAX_PATH],
    i_bus_number: i32,
    i_device_number: i32,
    i_function_number: i32,
    i_vendor_id: i32,
    str_adapter_name: [u8; ADL_MAX_PATH],
    str_display_name: [u8; ADL_MAX_PATH],
    i_present: i32,
    i_exist: i32,
    str_driver_path: [u8; ADL_MAX_PATH],
    str_driver_path_ext: [u8; ADL_MAX_PATH],
    str_pnp_string: [u8; ADL_MAX_PATH],
    i_os_display_index: i32,
    i_info_mask: i32,
    i_info_value: i32,
}

#[repr(C)]
struct AdlI2c {
    i_size: i32,
    i_line: i32,
    i_address: i32,
    i_offset: i32,
    i_action: i32,
    i_speed: i32,
    i_data_size: i32,
    pc_data: *mut u8,
}

struct Module(usize);
impl Drop for Module {
    fn drop(&mut self) {
        unsafe {
            FreeLibrary(self.0 as _);
        }
    }
}

impl Module {
    fn load() -> Result<Self, NvApiError> {
        let path: Vec<u16> = r"C:\Windows\System32\atiadlxx.dll"
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let h = unsafe {
            LoadLibraryExW(
                path.as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if h.is_null() {
            return Err(NvApiError::DllNotFound);
        }
        Ok(Self(h as usize))
    }

    unsafe fn proc<T>(&self, name: &std::ffi::CStr) -> Result<T, NvApiError> {
        let f = unsafe { GetProcAddress(self.0 as _, name.as_ptr().cast()) }
            .ok_or(NvApiError::Invalid("ADL function missing"))?;
        Ok(unsafe { std::mem::transmute_copy(&f) })
    }
}

fn c_str(buf: &[u8]) -> String {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).trim().to_string()
}

fn parse_pnp_ids(pnp: &str) -> Option<(u16, u16, u16, u16)> {
    let ven_idx = pnp.find("VEN_")?;
    let dev_idx = pnp.find("DEV_")?;
    let sub_idx = pnp.find("SUBSYS_")?;
    let ven = u16::from_str_radix(pnp.get(ven_idx + 4..ven_idx + 8)?, 16).ok()?;
    let dev = u16::from_str_radix(pnp.get(dev_idx + 4..dev_idx + 8)?, 16).ok()?;
    let sbd = u16::from_str_radix(pnp.get(sub_idx + 7..sub_idx + 11)?, 16).ok()?;
    let sbv = u16::from_str_radix(pnp.get(sub_idx + 11..sub_idx + 15)?, 16).ok()?;
    Some((ven, dev, sbv, sbd))
}

#[derive(Clone)]
pub struct AmdSession(Arc<AmdSessionData>);

pub struct AmdSessionData {
    _module: Module,
    context: usize,
    destroy: Adl2MainControlDestroy,
    xfer: Adl2DisplayWriteAndReadI2c,
    pub gpus: Vec<DetectedAmdGpu>,
}

impl std::ops::Deref for AmdSession {
    type Target = AmdSessionData;
    fn deref(&self) -> &AmdSessionData {
        &self.0
    }
}

impl Drop for AmdSessionData {
    fn drop(&mut self) {
        if self.context != 0 {
            unsafe {
                (self.destroy)(self.context as *mut c_void);
            }
        }
    }
}

impl AmdSession {
    pub fn open() -> Result<Self, NvApiError> {
        let module = Module::load()?;
        let create: Adl2MainControlCreate = unsafe { module.proc(c"ADL2_Main_Control_Create") }?;
        let destroy: Adl2MainControlDestroy = unsafe { module.proc(c"ADL2_Main_Control_Destroy") }?;
        let info_x4: Adl2AdapterInfoX4Get =
            unsafe { module.proc(c"ADL2_Adapter_AdapterInfoX4_Get") }?;
        let xfer: Adl2DisplayWriteAndReadI2c =
            unsafe { module.proc(c"ADL2_Display_WriteAndReadI2C") }?;

        let mut context: *mut c_void = std::ptr::null_mut();
        let status = unsafe { create(adl_malloc, 1, &mut context) };
        if status != ADL_OK || context.is_null() {
            return Err(NvApiError::Status(status));
        }

        let mut num_devices: i32 = 0;
        let mut info_ptr: *mut AdapterInfoX2 = std::ptr::null_mut();
        let status = unsafe { info_x4(context, -1, &mut num_devices, &mut info_ptr) };
        let mut gpus = Vec::new();
        if status == ADL_OK && !info_ptr.is_null() && num_devices > 0 {
            let slice = unsafe { std::slice::from_raw_parts(info_ptr, num_devices as usize) };
            let mut seen_buses = Vec::new();
            for item in slice {
                if seen_buses.contains(&item.i_bus_number) {
                    continue;
                }
                seen_buses.push(item.i_bus_number);
                let pnp = c_str(&item.str_pnp_string);
                if let Some((ven, dev, sbv, sbd)) = parse_pnp_ids(&pnp) {
                    if ven == 0x1002 {
                        let index = gpus.len();
                        gpus.push(DetectedAmdGpu {
                            index,
                            adapter_index: item.i_adapter_index,
                            pci_device_id: (u32::from(dev) << 16) | u32::from(ven),
                            pci_subsystem_id: (u32::from(sbd) << 16) | u32::from(sbv),
                            name: c_str(&item.str_adapter_name),
                        });
                    }
                }
            }
        }

        Ok(Self(Arc::new(AmdSessionData {
            _module: module,
            context: context as usize,
            destroy,
            xfer,
            gpus,
        })))
    }
}

impl GpuI2cTransport for AmdSession {
    fn i2c_read(
        &mut self,
        gpu_index: usize,
        addr: u8,
        reg: &[u8],
        out: &mut [u8],
    ) -> Result<(), NvApiError> {
        let gpu = self
            .gpus
            .get(gpu_index)
            .ok_or(NvApiError::Invalid("AMD GPU index"))?;
        if addr > 127 || reg.len() > 1 || out.is_empty() || out.len() > 128 {
            return Err(NvApiError::Invalid("invalid AMD ADL read length"));
        }
        let mut req = AdlI2c {
            i_size: std::mem::size_of::<AdlI2c>() as i32,
            i_line: 1,
            i_address: i32::from(addr) << 1,
            i_offset: reg.first().copied().map(i32::from).unwrap_or(0),
            i_action: ADL_DL_I2C_ACTIONREAD,
            i_speed: 100,
            i_data_size: out.len() as i32,
            pc_data: out.as_mut_ptr(),
        };
        let status =
            unsafe { (self.xfer)(self.context as *mut c_void, gpu.adapter_index, &mut req) };
        if status == ADL_OK {
            Ok(())
        } else {
            Err(NvApiError::Status(status))
        }
    }

    fn i2c_write(
        &mut self,
        gpu_index: usize,
        addr: u8,
        reg: &[u8],
        data: &[u8],
    ) -> Result<(), NvApiError> {
        let gpu = self
            .gpus
            .get(gpu_index)
            .ok_or(NvApiError::Invalid("AMD GPU index"))?;
        if addr > 127 || reg.len() > 16 || data.is_empty() || reg.len() + data.len() > 128 {
            return Err(NvApiError::Invalid("invalid AMD ADL write length"));
        }
        let mut buf = [0u8; 128];
        buf[..reg.len()].copy_from_slice(reg);
        buf[reg.len()..reg.len() + data.len()].copy_from_slice(data);
        let mut req = AdlI2c {
            i_size: std::mem::size_of::<AdlI2c>() as i32,
            i_line: 1,
            i_address: i32::from(addr) << 1,
            i_offset: 0,
            i_action: ADL_DL_I2C_ACTIONWRITE,
            i_speed: 100,
            i_data_size: (reg.len() + data.len()) as i32,
            pc_data: buf.as_mut_ptr(),
        };
        let status =
            unsafe { (self.xfer)(self.context as *mut c_void, gpu.adapter_index, &mut req) };
        if status == ADL_OK {
            Ok(())
        } else {
            Err(NvApiError::Status(status))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_windows_amd_pnp_identifiers() {
        let pnp = r"PCI\VEN_1002&DEV_744C&SUBSYS_E4441DA2&REV_C8\6&123456&0&00080009";
        assert_eq!(parse_pnp_ids(pnp), Some((0x1002, 0x744c, 0x1da2, 0xe444)));
    }
}
