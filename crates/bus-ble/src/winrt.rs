use super::*;
use std::time::{Duration, Instant};
use tokio::{
    sync::watch,
    task::JoinHandle,
    time::{sleep, timeout},
};
use windows::{
    core::{Result as WinResult, GUID},
    Devices::Bluetooth::{
        Advertisement::{
            BluetoothLEAdvertisementReceivedEventArgs as Received,
            BluetoothLEAdvertisementWatcher as Watcher, BluetoothLEScanningMode,
        },
        BluetoothAddressType as AddressType, BluetoothCacheMode, BluetoothConnectionStatus,
        BluetoothLEDevice,
        GenericAttributeProfile::{
            GattCharacteristic, GattCharacteristicProperties as Properties,
            GattCommunicationStatus as StatusCode, GattDeviceService, GattWriteOption,
        },
    },
    Foundation::TypedEventHandler,
    Storage::Streams::DataWriter,
};

fn short(g: GUID) -> Option<u16> {
    let n = g.to_u128();
    ((n & !(0xffffu128 << 96)) == 0x00000000_0000_1000_8000_00805f9b34fb)
        .then_some((n >> 96) as u16)
}
fn service(id: u16) -> bool {
    matches!(id, 0xfff0 | 0xffe0 | 0xffd5 | 0xffe5)
}
fn characteristic(id: u16) -> Option<Protocol> {
    match id {
        0xfff3 | 0xffe1 => Some(Protocol::Elk),
        0xffd9 | 0xffe9 => Some(Protocol::Triones),
        _ => None,
    }
}
pub struct Scan {
    watcher: Watcher,
    token: i64,
    until: Instant,
    state: Shared,
}
impl Scan {
    pub fn start(state: Shared) -> WinResult<Self> {
        let watcher = Watcher::new()?;
        watcher.SetScanningMode(BluetoothLEScanningMode::Active)?;
        let shared = state.clone();
        {
            let mut s = state.lock().unwrap();
            s.nearby.clear();
            s.scanning = true;
            s.scan_error = None
        }
        let token = watcher.Received(&TypedEventHandler::<Watcher, Received>::new(
            move |_, event| {
                let Some(event) = event.as_ref() else {
                    return Ok(());
                };
                let adv = event.Advertisement()?;
                let name = adv.LocalName()?.to_string();
                let address = format!("{:012X}", event.BluetoothAddress()?);
                let random = event.BluetoothAddressType()? == AddressType::Random;
                let rssi = Some(event.RawSignalStrengthInDBm()?);
                let supported = adv
                    .ServiceUuids()?
                    .into_iter()
                    .filter_map(short)
                    .any(service);
                let mut s = shared.lock().unwrap();
                if !s.scanning || s.nearby.len() >= 256 && !s.nearby.contains_key(&address) {
                    return Ok(());
                }
                let item = s.nearby.entry(address.clone()).or_default();
                if !name.is_empty() {
                    item.protocol = guess(&name);
                    item.name = name;
                }
                item.service |= supported;
                item.address = address;
                item.random = random;
                item.rssi = rssi;
                Ok(())
            },
        ))?;
        watcher.Start()?;
        Ok(Self {
            watcher,
            token,
            until: Instant::now() + Duration::from_secs(10),
            state,
        })
    }
    pub fn finished(&self) -> bool {
        use windows::Devices::Bluetooth::Advertisement::BluetoothLEAdvertisementWatcherStatus;
        if self
            .watcher
            .Status()
            .is_ok_and(|s| s == BluetoothLEAdvertisementWatcherStatus::Aborted)
        {
            self.state.lock().unwrap().scan_error =
                Some("Scan stopped. Check that Bluetooth is turned on in Windows.".into());
            return true;
        }
        Instant::now() >= self.until
    }
}
impl Drop for Scan {
    fn drop(&mut self) {
        let _ = self.watcher.RemoveReceived(self.token);
        let _ = self.watcher.Stop();
        self.state.lock().unwrap().scanning = false;
    }
}

struct Gatt {
    device: BluetoothLEDevice,
    service: GattDeviceService,
    characteristic: GattCharacteristic,
}
impl Drop for Gatt {
    fn drop(&mut self) {
        self.maintain(false);
        let _ = self.service.Close();
        let _ = self.device.Close();
    }
}
impl Gatt {
    fn maintain(&self, active: bool) {
        if let Ok(session) = self.service.Session() {
            if session.CanMaintainConnection().unwrap_or(false) {
                let _ = session.SetMaintainConnection(active);
            }
        }
    }
    async fn connect(t: &Target) -> WinResult<Option<Self>> {
        let Some(addr) = halo_core_types::room::address(&t.address) else {
            return Ok(None);
        };
        let kind = if t.random {
            AddressType::Random
        } else {
            AddressType::Public
        };
        let device =
            BluetoothLEDevice::FromBluetoothAddressWithBluetoothAddressTypeAsync(addr, kind)?
                .await?;
        let result = device
            .GetGattServicesWithCacheModeAsync(BluetoothCacheMode::Uncached)?
            .await?;
        if result.Status()? != StatusCode::Success {
            return Err(windows::core::Error::from(windows::core::HRESULT(
                0x80004005u32 as i32,
            )));
        }
        let mut fallback = None;
        let mut services: Vec<_> = result.Services()?.into_iter().collect();
        services.sort_by_key(|s| !s.Uuid().ok().and_then(short).is_some_and(service));
        for svc in services {
            let Ok(chars) = svc.GetCharacteristicsAsync()?.await else {
                continue;
            };
            if chars.Status()? != StatusCode::Success {
                continue;
            }
            for c in chars.Characteristics()? {
                let Some(kind) = short(c.Uuid()?).and_then(characteristic) else {
                    continue;
                };
                if !c
                    .CharacteristicProperties()?
                    .contains(Properties::WriteWithoutResponse)
                {
                    continue;
                }
                if kind == t.protocol {
                    return Ok(Some(Self {
                        device,
                        service: svc,
                        characteristic: c,
                    }));
                }
                fallback.get_or_insert((svc.clone(), c));
            }
        }
        Ok(fallback.map(|(service, characteristic)| Self {
            device,
            service,
            characteristic,
        }))
    }
    async fn write(&self, data: &[u8]) -> WinResult<bool> {
        let writer = DataWriter::new()?;
        writer.WriteBytes(data)?;
        let buffer = writer.DetachBuffer()?;
        let status = self
            .characteristic
            .WriteValueWithOptionAsync(&buffer, GattWriteOption::WriteWithoutResponse)?
            .await?;
        Ok(status == StatusCode::Success)
    }
}
pub struct Link {
    tx: watch::Sender<(Target, bool)>,
    job: JoinHandle<()>,
}
impl Link {
    pub fn start(t: Target, state: Shared) -> Self {
        let (tx, rx) = watch::channel((t, false));
        Self {
            tx,
            job: tokio::task::spawn_local(drive(rx, state)),
        }
    }
    pub fn update(&self, t: Target) {
        self.tx.send_if_modified(|v| {
            if v.0 == t {
                false
            } else {
                v.0 = t;
                true
            }
        });
    }
    pub fn finish(&self) {
        self.tx.send_modify(|v| v.1 = true)
    }
    pub fn finished(&self) -> bool {
        self.job.is_finished()
    }
    pub async fn join(&mut self) {
        let _ = (&mut self.job).await;
    }
}
impl Drop for Link {
    fn drop(&mut self) {
        self.job.abort()
    }
}
const GAP: Duration = Duration::from_millis(155);
// Bound simultaneous GATT discovery, not the number of active strips.
static CONNECTING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
async fn drive(rx: watch::Receiver<(Target, bool)>, state: Shared) {
    let addr = rx.borrow().0.address.clone();
    let status = |v: &str| {
        state
            .lock()
            .unwrap()
            .links
            .insert(addr.clone(), v.to_owned());
    };
    let mut delay = 2;
    loop {
        let (initial, end) = rx.borrow().clone();
        if end {
            return;
        }
        status("Queued");
        let Ok(permit) = CONNECTING.acquire().await else {
            return;
        };
        status("Connecting");
        let attempt = timeout(Duration::from_secs(9), Gatt::connect(&initial)).await;
        drop(permit);
        if let Ok(Ok(Some(link))) = attempt {
            link.maintain(true);
            status("Connected");
            delay = 2;
            let mut power = None;
            let mut previous = None;
            let mut protocol = initial.protocol;
            loop {
                let (t, end) = rx.borrow().clone();
                if t.random != initial.random {
                    break;
                }
                if t.protocol != protocol {
                    previous = None;
                    power = None;
                    protocol = t.protocol;
                }
                if !link
                    .device
                    .ConnectionStatus()
                    .is_ok_and(|s| s == BluetoothConnectionStatus::Connected)
                {
                    break;
                }
                let action = if end {
                    if !t.power {
                        Action::Power(false)
                    } else if let Some(a) = t.handoff {
                        a
                    } else {
                        Action::Color(t.color)
                    }
                } else if power != Some(t.power) {
                    Action::Power(t.power)
                } else if t.power {
                    Action::Color(t.color)
                } else {
                    Action::Power(false)
                };
                if let Some(data) = packet(t.protocol, t.order, action) {
                    if previous.as_ref() != Some(&data) {
                        if !matches!(
                            timeout(Duration::from_millis(950), link.write(&data)).await,
                            Ok(Ok(true))
                        ) {
                            break;
                        }
                        previous = Some(data);
                        power = Some(t.power);
                    }
                }
                if end {
                    return;
                }
                sleep(GAP).await;
            }
            status("Reconnecting");
        } else if matches!(attempt, Ok(Ok(None))) {
            status("No compatible light characteristic");
            delay = 30;
        } else {
            status("Retrying")
        }
        sleep(Duration::from_secs(delay)).await;
        delay = (delay * 2).min(30);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn standard_gatt_ids_only() {
        let c = GUID::from_u128(0x0000fff3_0000_1000_8000_00805f9b34fb);
        assert_eq!(short(c).and_then(characteristic), Some(Protocol::Elk));
        assert_eq!(characteristic(0xffe9), Some(Protocol::Triones));
        assert!(short(GUID::from_u128(c.to_u128() + 1)).is_none());
    }
}
