use super::*;
use std::ffi::{c_void, CStr};
use windows_sys::Win32::{
    Foundation::FreeLibrary,
    System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
};

type Status = i32;
type Query = unsafe extern "C" fn(u32) -> *const c_void;
type Init = unsafe extern "C" fn() -> Status;
type Enumerate = unsafe extern "C" fn(*mut usize, *mut i32) -> Status;
type Pci = unsafe extern "C" fn(usize, *mut u32, *mut u32, *mut u32, *mut u32) -> Status;
type Transfer = unsafe extern "C" fn(usize, *mut I2cInfo, *mut u32) -> Status;

#[repr(C)]
struct I2cInfo {
    version: u32,
    display_mask: u32,
    ddc: u8,
    address: u8,
    register: *mut u8,
    register_len: u32,
    data: *mut u8,
    len: u32,
    speed: u32,
    speed_khz: u32,
    port: u8,
    port_set: u32,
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
        let path: Vec<u16> = r"C:\Windows\System32\nvapi64.dll"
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
    fn query(&self, name: &CStr) -> Result<Query, NvApiError> {
        let f = unsafe { GetProcAddress(self.0 as _, name.as_ptr().cast()) }
            .ok_or(NvApiError::Invalid("nvapi_QueryInterface"))?;
        // NVIDIA exposes QueryInterface as a cdecl function of a single 32-bit ID.
        Ok(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, Query>(f) })
    }
}
fn check(code: i32) -> Result<(), NvApiError> {
    if code == 0 {
        Ok(())
    } else {
        Err(NvApiError::Status(code))
    }
}
// Retain the module and its physical handles until the last board drops.
#[derive(Clone)]
pub struct Session(std::sync::Arc<SessionData>);
pub struct SessionData {
    _module: Module,
    unload: Init,
    read: Transfer,
    write: Transfer,
    handles: Vec<usize>,
    pub gpus: Vec<DetectedNvidiaGpu>,
}
impl std::ops::Deref for Session {
    type Target = SessionData;
    fn deref(&self) -> &SessionData {
        &self.0
    }
}
impl Drop for SessionData {
    fn drop(&mut self) {
        unsafe {
            (self.unload)();
        }
    }
}
impl Session {
    pub fn open() -> Result<Self, NvApiError> {
        let module = Module::load()?;
        let query = module.query(c"nvapi_QueryInterface")?;
        macro_rules! resolve {
            ($id:expr,$ty:ty) => {{
                let ptr = unsafe { query($id) };
                if ptr.is_null() {
                    return Err(NvApiError::Invalid(stringify!($id)));
                }
                // Each fixed ID below is paired with its NVAPI entry point signature.
                unsafe { std::mem::transmute::<*const c_void, $ty>(ptr) }
            }};
        }
        let init = resolve!(NVAPI_ID_INITIALIZE, Init);
        let enumerate = resolve!(NVAPI_ID_ENUM_PHYSICAL_GPUS, Enumerate);
        let pci = resolve!(NVAPI_ID_GPU_GET_PCI_IDENTIFIERS, Pci);
        let read = resolve!(NVAPI_ID_I2C_READ_EX, Transfer);
        let write = resolve!(NVAPI_ID_I2C_WRITE_EX, Transfer);
        let unload = resolve!(0xD22BDD7E, Init);
        check(unsafe { init() })?;
        let mut session = SessionData {
            _module: module,
            unload,
            read,
            write,
            handles: Vec::new(),
            gpus: Vec::new(),
        };
        let mut handles = [0usize; 64];
        let mut count = 0;
        check(unsafe { enumerate(handles.as_mut_ptr(), &mut count) })?;
        let valid = handles
            .get(..count as usize)
            .ok_or(NvApiError::Invalid("physical GPU count"))?;
        for (index, &h) in valid.iter().enumerate() {
            let (mut device, mut subsystem, mut rev, mut ext) = (0, 0, 0, 0);
            check(unsafe { pci(h, &mut device, &mut subsystem, &mut rev, &mut ext) })?;
            session.handles.push(h);
            session.gpus.push(DetectedNvidiaGpu {
                index,
                pci_device_id: device,
                pci_subsystem_id: subsystem,
                vendor_name: "NVIDIA".into(),
            });
        }
        Ok(Self(std::sync::Arc::new(session)))
    }
    fn transfer(
        &mut self,
        call: Transfer,
        index: usize,
        addr: u8,
        reg: &[u8],
        data: &mut [u8],
    ) -> Result<(), NvApiError> {
        let h = *self
            .handles
            .get(index)
            .ok_or(NvApiError::Invalid("GPU index"))?;
        if addr > 127 || reg.len() > 16 || data.is_empty() || data.len() > 128 {
            return Err(NvApiError::Invalid("invalid I2C transfer size"));
        }
        let mut reg_buf = [0u8; 16];
        reg_buf[..reg.len()].copy_from_slice(reg);
        // Keep byte-register addressing separate from the payload even for
        // single-byte writes. Port 1 is non-DDC. NV_I2C_SPEED is an enum,
        // not the literal bus rate. Pin the validated Suprim bus to 100 kHz
        // instead of inheriting the last client’s frequency.
        const NVAPI_I2C_SPEED_100KHZ: u32 = 4;
        let gpu = &self.gpus[index];
        let suprim =
            gpu.pci_device_id == 0x221610de && gpu.pci_subsystem_id == 0x38971462 && addr == 0x68;
        let mut flags = 0;
        let mut info = I2cInfo {
            version: (3 << 16) | std::mem::size_of::<I2cInfo>() as u32,
            display_mask: 0,
            ddc: 0,
            address: addr << 1,
            register: if reg.is_empty() {
                std::ptr::null_mut()
            } else {
                reg_buf.as_mut_ptr()
            },
            register_len: reg.len() as u32,
            data: data.as_mut_ptr(),
            len: data.len() as u32,
            speed: 0xffff,
            speed_khz: if suprim { NVAPI_I2C_SPEED_100KHZ } else { 0 },
            port: 1,
            port_set: 1,
        };
        let status = unsafe { call(h, &mut info, &mut flags) };
        if status != 0 && std::env::var_os("HALO_IRO_TRACE_GPU").is_some() {
            let op = if std::ptr::fn_addr_eq(call, self.read) {
                "I2CReadEx"
            } else {
                "I2CWriteEx"
            };
            eprintln!("NvAPI_{op} port 1 address {addr:#04x} register {reg:02x?} status {status}");
        }
        check(status)?;
        if info.len != data.len() as u32 {
            return Err(NvApiError::Invalid("short I2C transfer"));
        }
        Ok(())
    }
}
impl GpuI2cTransport for Session {
    fn i2c_read(&mut self, i: usize, a: u8, r: &[u8], out: &mut [u8]) -> Result<(), NvApiError> {
        self.transfer(self.read, i, a, r, out)
    }
    fn i2c_write(&mut self, i: usize, a: u8, r: &[u8], v: &[u8]) -> Result<(), NvApiError> {
        if v.is_empty() || v.len() > 128 {
            return Err(NvApiError::Invalid("invalid I2C write length"));
        }
        let mut buf = [0u8; 128];
        buf[..v.len()].copy_from_slice(v);
        self.transfer(self.write, i, a, r, &mut buf[..v.len()])
    }
}
