//! Compatibility re-exports; see [`crate::gpu`] for multi-vendor NVAPI I2C drivers.
pub use crate::gpu::{
    detect, restore_gpu_default, test_msi_lavender as test_lavender, GpuDriver as MsiGpuDriver,
};
