use super::*;
use std::fs::{File, OpenOptions};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::{marker::PhantomData, ptr, rc::Rc};
use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SERVICE_DOES_NOT_EXIST};
use windows_sys::Win32::System::Services::{
    CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceStatus, SC_HANDLE,
    SC_MANAGER_CONNECT, SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_STATUS, SERVICE_STOPPED,
};
use windows_sys::Win32::{
    Foundation::{WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::{
        Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject},
        IO::DeviceIoControl,
    },
};

struct ServiceHandle(SC_HANDLE);
impl Drop for ServiceHandle {
    fn drop(&mut self) {
        unsafe { CloseServiceHandle(self.0) };
    }
}

/// A restricted token may read the service registration even when SCM queries are denied.
pub(super) fn service_state() -> Result<DriverState, PawnIoError> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE,
    };
    match running_service() {
        Ok(()) => Ok(DriverState::Running),
        Err(PawnIoError::AccessDenied) => {
            let mut key = ptr::null_mut();
            let code = unsafe {
                RegOpenKeyExW(
                    HKEY_LOCAL_MACHINE,
                    windows_sys::core::w!(r"SYSTEM\CurrentControlSet\Services\PawnIO"),
                    0,
                    KEY_QUERY_VALUE,
                    &mut key,
                )
            };
            if code == 0 {
                unsafe { RegCloseKey(key) };
                Ok(DriverState::Registered)
            } else if code == windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND {
                Err(PawnIoError::NotInstalled)
            } else {
                Err(access_error(std::io::Error::from_raw_os_error(code as i32)))
            }
        }
        Err(e) => Err(e),
    }
}

/// Returns the directory of the PawnIO service ImagePath, when readable.
pub(super) fn service_module_dir() -> Option<std::path::PathBuf> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegGetValueW, RegOpenKeyExW, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE,
        RRF_RT_REG_SZ,
    };
    let mut key = ptr::null_mut();
    let code = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            windows_sys::core::w!(r"SYSTEM\CurrentControlSet\Services\PawnIO"),
            0,
            KEY_QUERY_VALUE,
            &mut key,
        )
    };
    if code != 0 {
        return None;
    }
    let mut buffer = [0u16; 520];
    let mut len = u32::try_from(buffer.len() * 2).unwrap_or(0);
    let result = unsafe {
        RegGetValueW(
            key,
            ptr::null(),
            windows_sys::core::w!("ImagePath"),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut len,
        )
    };
    unsafe { RegCloseKey(key) };
    if result != 0 || len < 2 {
        return None;
    }
    let image = String::from_utf16_lossy(&buffer[..(len as usize / 2 - 1)])
        .trim_matches('"')
        .to_string();
    std::path::Path::new(&image)
        .parent()
        .map(std::path::Path::to_path_buf)
}

fn running_service() -> Result<(), PawnIoError> {
    // Query-only SCM access works independently of the INF's driver image path.
    let scm = unsafe { OpenSCManagerW(ptr::null(), ptr::null(), SC_MANAGER_CONNECT) };
    if scm.is_null() {
        return Err(access_error(std::io::Error::last_os_error()));
    }
    let scm = ServiceHandle(scm);
    let service =
        unsafe { OpenServiceW(scm.0, windows_sys::core::w!("PawnIO"), SERVICE_QUERY_STATUS) };
    if service.is_null() {
        let e = std::io::Error::last_os_error();
        return Err(
            if e.raw_os_error() == Some(ERROR_SERVICE_DOES_NOT_EXIST as i32) {
                PawnIoError::NotInstalled
            } else {
                access_error(e)
            },
        );
    }
    let service = ServiceHandle(service);
    let mut status = SERVICE_STATUS::default();
    if unsafe { QueryServiceStatus(service.0, &mut status) } == 0 {
        return Err(access_error(std::io::Error::last_os_error()));
    }
    match status.dwCurrentState {
        SERVICE_RUNNING => Ok(()),
        SERVICE_STOPPED => Err(PawnIoError::ServiceStopped),
        other => Err(PawnIoError::ServiceUnavailable(other)),
    }
}

fn access_error(e: std::io::Error) -> PawnIoError {
    if e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) {
        PawnIoError::AccessDenied
    } else {
        io(e)
    }
}

pub(super) fn open_device() -> Result<File, PawnIoError> {
    match OpenOptions::new()
        .read(true)
        .write(true)
        .open(r"\\.\PawnIO")
    {
        Ok(file) => Ok(file),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            open_native_device().map_err(access_error)
        }
        Err(e) => Err(access_error(e)),
    }
}

fn open_native_device() -> std::io::Result<File> {
    use windows_sys::Wdk::{
        Foundation::OBJECT_ATTRIBUTES,
        Storage::FileSystem::{NtCreateFile, FILE_OPEN, FILE_SYNCHRONOUS_IO_NONALERT},
    };
    use windows_sys::Win32::{
        Foundation::{
            RtlNtStatusToDosError, GENERIC_READ, GENERIC_WRITE, OBJ_CASE_INSENSITIVE,
            UNICODE_STRING,
        },
        Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, SYNCHRONIZE},
        System::IO::IO_STATUS_BLOCK,
    };
    let mut name: Vec<u16> = r"\Device\PawnIO".encode_utf16().collect();
    let len = (name.len() * 2) as u16;
    let path = UNICODE_STRING {
        Length: len,
        MaximumLength: len,
        Buffer: name.as_mut_ptr(),
    };
    let attrs = OBJECT_ATTRIBUTES {
        Length: std::mem::size_of::<OBJECT_ATTRIBUTES>() as u32,
        ObjectName: &path,
        Attributes: OBJ_CASE_INSENSITIVE,
        ..Default::default()
    };
    let mut file = ptr::null_mut();
    // All buffers live through this synchronous FILE_OPEN. Successful handles are owned by File.
    let status = unsafe {
        NtCreateFile(
            &mut file,
            GENERIC_READ | GENERIC_WRITE | SYNCHRONIZE,
            &attrs,
            &mut IO_STATUS_BLOCK::default(),
            ptr::null(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            FILE_OPEN,
            FILE_SYNCHRONOUS_IO_NONALERT,
            ptr::null(),
            0,
        )
    };
    if status < 0 {
        return Err(std::io::Error::from_raw_os_error(
            unsafe { RtlNtStatusToDosError(status) } as i32,
        ));
    }
    Ok(unsafe { File::from_raw_handle(file) })
}

fn io(e: impl std::fmt::Display) -> PawnIoError {
    PawnIoError::SmbusIo(e.to_string())
}

/// Windows mutex ownership is thread-affine. The marker prevents moving a live guard.
pub struct BusGuard {
    handle: OwnedHandle,
    thread: PhantomData<Rc<()>>,
}
impl BusGuard {
    pub fn acquire() -> Result<Self, PawnIoError> {
        let name: Vec<u16> = GLOBAL_SMBUS_MUTEX.encode_utf16().chain(Some(0)).collect();
        let raw = unsafe { CreateMutexW(ptr::null(), 0, name.as_ptr()) };
        if raw.is_null() {
            return Err(io(std::io::Error::last_os_error()));
        }
        let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
        match unsafe { WaitForSingleObject(raw, 500) } {
            WAIT_OBJECT_0 => Ok(Self {
                handle,
                thread: PhantomData,
            }),
            WAIT_ABANDONED => {
                unsafe { ReleaseMutex(raw) };
                Err(io("SMBus mutex abandoned during a transaction"))
            }
            WAIT_TIMEOUT => Err(PawnIoError::MutexTimeout(GLOBAL_SMBUS_MUTEX)),
            _ => Err(io(std::io::Error::last_os_error())),
        }
    }
}
impl Drop for BusGuard {
    fn drop(&mut self) {
        unsafe { ReleaseMutex(self.handle.as_raw_handle()) };
    }
}

pub struct Controller {
    file: File,
}
impl Controller {
    pub fn open(opt_in: bool) -> Result<Self, PawnIoError> {
        if !opt_in {
            return Err(PawnIoError::OptedOut);
        }
        service_state()?;
        let mut errors = Vec::new();
        for module in [MODULE_AMD_PIIX4, MODULE_INTEL_I801] {
            let file = open_device()?;
            let result = (|| {
                let path = locate_module(module).ok_or_else(|| {
                    io(format!(
                        "{module} not found; download the official signed SMBus modules into {}",
                        modules_dir().display()
                    ))
                })?;
                let blob =
                    std::fs::read(&path).map_err(|e| io(format!("{}: {e}", path.display())))?;
                let controller = Self { file };
                let _guard = BusGuard::acquire()?;
                controller.ioctl(0x821, &blob, &mut [])?;
                let mut identity = [0u64; 3];
                controller.call("ioctl_identity", &[], &mut identity)?;
                let vendor = identity[2] as u16;
                if identity[1] == 0
                    || !matches!(
                        (module, vendor),
                        (MODULE_AMD_PIIX4, 0x1022) | (MODULE_INTEL_I801, 0x8086)
                    )
                {
                    return Err(io("Unexpected SMBus PCI identity"));
                }
                Ok(controller)
            })();
            match result {
                Ok(bus) => return Ok(bus),
                Err(e) => errors.push(format!("{module}: {e}")),
            }
        }
        Err(io(errors.join(", ")))
    }
    fn ioctl(&self, n: u32, input: &[u8], out: &mut [u64]) -> Result<(), PawnIoError> {
        let mut written = 0;
        let output_len = std::mem::size_of_val(out) as u32;
        let ok = unsafe {
            DeviceIoControl(
                self.file.as_raw_handle(),
                (41394 << 16) | (n << 2),
                input.as_ptr().cast(),
                u32::try_from(input.len()).map_err(io)?,
                out.as_mut_ptr().cast(),
                output_len,
                &mut written,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io(std::io::Error::last_os_error()));
        }
        if written != output_len {
            return Err(io("Incomplete PawnIO response"));
        }
        Ok(())
    }
    fn call(&self, name: &str, args: &[u64], out: &mut [u64]) -> Result<(), PawnIoError> {
        let mut input = vec![0; 32];
        input[..name.len()].copy_from_slice(name.as_bytes());
        for arg in args {
            input.extend(arg.to_le_bytes());
        }
        self.ioctl(0x841, &input, out)
    }
    // Restrict these transactions to lighting addresses. No SPD (50-57), MR11 or PMIC.
    pub fn dimm_read(
        &self,
        _guard: &BusGuard,
        a: u8,
        r: u8,
        word: bool,
    ) -> Result<u16, PawnIoError> {
        if !matches!((a,r,word),(0x18..=0x1f|0x58..=0x5f,0x40|0x42..=0x44|0xa0..=0xaf,false)|
            (0x20..=0x23|0x39..=0x3c,0x81|0xa0..=0xaf,false)|(0x58..=0x67,1..=4|6,true))
        {
            return Err(io("Invalid DIMM query"));
        }
        let mut data = [0];
        self.call(
            "ioctl_smbus_xfer",
            &[a.into(), 1, r.into(), if word { 3 } else { 2 }],
            &mut data,
        )?;
        u16::try_from(data[0]).map_err(io)
    }
    pub fn dimm_write(
        &self,
        _guard: &BusGuard,
        a: u8,
        r: u8,
        value: u16,
        word: bool,
    ) -> Result<(), PawnIoError> {
        let allowed = match (a, r, word) {
            (0x18..=0x1f | 0x58..=0x5f, 0x90..=0xaf, true) => true,
            (0x18..=0x1f | 0x58..=0x5f, 0x61 | 0x21 | 0xa4 | 0xa6, false) => value == 0,
            (0x18..=0x1f | 0x58..=0x5f, 0xb0..=0xb2, false) => true,
            (0x58..=0x67, 8, false) => matches!(value, 0x53 | 0x44),
            (0x58..=0x67, 9 | 0x20 | 0x50..=0x73, false) => true,
            (0x20..=0x23 | 0x39..=0x3c, 0, true) => {
                matches!(value.swap_bytes(),0x1025..=0x102a|0x1030..=0x1035|0x820f|0x82ee..=0x82f0|0x8300..=0x8307|0x8340..=0x8347|0x8380..=0x8387)
            }
            (0x20..=0x23 | 0x39..=0x3c, 1, false) => true,
            _ => false,
        };
        if !allowed || (!word && value > 255) {
            return Err(io("Invalid DIMM lighting command"));
        }
        self.call(
            "ioctl_smbus_xfer",
            &[
                a.into(),
                0,
                r.into(),
                if word { 3 } else { 2 },
                value.into(),
            ],
            &mut [],
        )
    }
    /// Read-only RAM catalog probes. No selector writes, address assignment,
    /// PMIC access or SPD hub transactions. Guard is mandatory at the API boundary.
    pub fn read_catalog(&self, _guard: &BusGuard, a: u8, r: u8) -> Result<u8, PawnIoError> {
        if !matches!((a,r),(0x18..=0x1f|0x58..=0x5f,0x43|0x44)|(0x20..=0x23|0x39..=0x3c,0xa0..=0xaf))
        {
            return Err(io("Unrecognized RAM discovery register"));
        }
        let mut data = [0];
        self.call("ioctl_smbus_xfer", &[a.into(), 1, r.into(), 2], &mut data)?;
        u8::try_from(data[0]).map_err(io)
    }
    /// Only the ENE address window and documented register selectors are exposed.
    pub fn read_ene(&self, _guard: &BusGuard, addr: u8, reg: u8) -> Result<u8, PawnIoError> {
        if !(0x70..=0x76).contains(&addr) || !(reg == 0x81 || (0xa0..=0xaf).contains(&reg)) {
            return Err(io("Invalid ENE read"));
        }
        let mut out = [0];
        self.call(
            "ioctl_smbus_xfer",
            &[addr.into(), 1, reg.into(), 2],
            &mut out,
        )?;
        u8::try_from(out[0]).map_err(io)
    }
    pub fn select_ene(
        &self,
        _guard: &BusGuard,
        addr: u8,
        register: u16,
    ) -> Result<(), PawnIoError> {
        if !(0x70..=0x76).contains(&addr)
            || !matches!(register,0x1000..=0x100f | 0x1030..=0x1035 | 0x1c02 | 0x8000..=0x800e | 0x8010..=0x801e | 0x8020..=0x8023 | 0x80a0 | 0x8100..=0x811d | 0x8160..=0x817d)
        {
            return Err(io("Invalid ENE register"));
        }
        self.call(
            "ioctl_smbus_xfer",
            &[addr.into(), 0, 0, 3, register.swap_bytes().into()],
            &mut [],
        )
    }
    pub fn write_ene(&self, _guard: &BusGuard, addr: u8, value: u8) -> Result<(), PawnIoError> {
        if !(0x70..=0x76).contains(&addr) {
            return Err(io("Invalid ENE address"));
        }
        self.call(
            "ioctl_smbus_xfer",
            &[addr.into(), 0, 1, 2, value.into()],
            &mut [],
        )
    }
}

/// Downloads one release asset by URL into memory.
fn download_asset(url: &str, label: &str) -> Result<Vec<u8>, PawnIoError> {
    let mut blob = Vec::new();
    let mut reader = ureq::get(url)
        .set("User-Agent", "halo-iro")
        .call()
        .map_err(|e| io(format!("{label}: download failed: {e}")))?
        .into_reader();
    reader
        .read_to_end(&mut blob)
        .map_err(|e| io(format!("{label}: read failed: {e}")))?;
    Ok(blob)
}

/// Fetches the official signed SMBus modules from the PawnIO.Modules GitHub
/// release into `%APPDATA%\halo-iro\pawnio-modules`. Never bundled: the
/// binaries are downloaded only when the user explicitly asks for them.
/// The release attaches the `.bin` modules directly; a `.zip` archive is
/// only used as a fallback when no direct assets are listed.
pub(super) fn fetch_signed_modules() -> Result<(), PawnIoError> {
    let repo = "namazso/PawnIO.Modules";
    let api = format!("https://api.github.com/repos/{repo}/releases/latest");
    let json = ureq::get(&api)
        .set("User-Agent", "halo-iro")
        .call()
        .map_err(|e| io(format!("PawnIO.Modules release lookup failed: {e}")))?
        .into_string()
        .map_err(|e| io(format!("PawnIO.Modules release parse failed: {e}")))?;
    let dir = modules_dir();
    std::fs::create_dir_all(&dir).map_err(|e| io(format!("{}: {e}", dir.display())))?;

    // Preferred path: the release lists the signed modules as individual
    // .bin assets, so download each one straight into the module directory.
    let direct = bin_module_assets(&json);
    if !direct.is_empty() {
        let mut saved = Vec::new();
        for (name, url) in direct {
            let blob = download_asset(&url, name)?;
            if blob.is_empty() {
                return Err(io(format!("{name}: downloaded asset was empty")));
            }
            let target = dir.join(name);
            std::fs::write(&target, &blob).map_err(|e| io(format!("{}: {e}", target.display())))?;
            saved.push(name);
        }
        println!("Saved {} into {}", saved.join(", "), dir.display());
        return Ok(());
    }

    // Fallback: older releases shipped the modules inside a ZIP archive.
    let url = zip_asset_url(&json)
        .ok_or_else(|| io("No SMBus module assets found for PawnIO.Modules"))?;
    let blob = download_asset(&url, "PawnIO.Modules")?;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(blob))
        .map_err(|e| io(format!("PawnIO.Modules archive invalid: {e}")))?;
    let mut saved = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| io(format!("PawnIO.Modules archive entry: {e}")))?;
        let name = std::path::Path::new(entry.name())
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if !name.eq_ignore_ascii_case(MODULE_AMD_PIIX4)
            && !name.eq_ignore_ascii_case(MODULE_INTEL_I801)
        {
            continue;
        }
        let mut blob = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut blob)
            .map_err(|e| io(format!("{name}: {e}")))?;
        if blob.is_empty() {
            return Err(io(format!("{name}: archive entry was empty")));
        }
        let target = dir.join(if name.eq_ignore_ascii_case(MODULE_AMD_PIIX4) {
            MODULE_AMD_PIIX4
        } else {
            MODULE_INTEL_I801
        });
        std::fs::write(&target, &blob).map_err(|e| io(format!("{}: {e}", target.display())))?;
        saved.push(
            target
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
        );
    }
    if saved.is_empty() {
        return Err(io("Release archive contains no SMBus modules"));
    }
    println!("Saved {} into {}", saved.join(", "), dir.display());
    Ok(())
}
