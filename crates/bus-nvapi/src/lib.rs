//! Isolated NVIDIA NVAPI user-mode I2C bridge.
//!
//! All `unsafe` Win32/FFI calls for loading `nvapi64.dll` live exclusively inside
//! this crate so the rest of halo-iro remains memory-safe. Zero kernel drivers
//! or admin privileges are required to talk to NVIDIA GPU lighting chips.

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[cfg(windows)]
pub mod playback;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::Session;

pub const NVAPI_ID_INITIALIZE: u32 = 0x0150_E828;
pub const NVAPI_ID_ENUM_PHYSICAL_GPUS: u32 = 0xE5AC_921F;
pub const NVAPI_ID_GPU_GET_PCI_IDENTIFIERS: u32 = 0x2DDF_B66E;
pub const NVAPI_ID_I2C_READ_EX: u32 = 0x4D7B_0709;
pub const NVAPI_ID_I2C_WRITE_EX: u32 = 0x283A_C65A;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedNvidiaGpu {
    pub index: usize,
    pub pci_device_id: u32,
    pub pci_subsystem_id: u32,
    pub vendor_name: String,
}

#[derive(Debug, Error)]
pub enum NvApiError {
    #[error("NVAPI interface or arguments unavailable: {0}")]
    Invalid(&'static str),
    #[error("nvapi64.dll not found (non-NVIDIA system or driver unavailable)")]
    DllNotFound,
    #[error("NVAPI call failed with status code {0}")]
    Status(i32),
    #[error("NVAPI is only supported on Windows")]
    UnsupportedPlatform,
}

/// Safe trait consumed by GPU RGB drivers (e.g., MSI RTX 3080 Suprim).
pub trait GpuI2cTransport: Send + Sync {
    fn i2c_read(
        &mut self,
        gpu_index: usize,
        i2c_addr: u8,
        reg: &[u8],
        out: &mut [u8],
    ) -> Result<(), NvApiError>;
    fn i2c_write(
        &mut self,
        gpu_index: usize,
        i2c_addr: u8,
        reg: &[u8],
        data: &[u8],
    ) -> Result<(), NvApiError>;
}

/// Placeholder bridge ready for Milestone 3 implementation via dynamic `nvapi64.dll` lookup.
pub struct NvApiBridge;

impl NvApiBridge {
    /// Check whether `nvapi64.dll` is present in System32 on Windows.
    pub fn is_driver_present() -> bool {
        #[cfg(target_os = "windows")]
        {
            std::path::Path::new(r"C:\Windows\System32\nvapi64.dll").exists()
        }
        #[cfg(not(target_os = "windows"))]
        {
            false
        }
    }
}
