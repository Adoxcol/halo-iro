use halo_core_types::{
    ChannelInfo, ChannelMapping, Color, DeviceBus, DeviceDescriptor, DeviceError, DeviceTemplate,
    Point2D, RgbDevice,
};

/// In-memory virtual RGB device mirroring the maintainer's real hardware rig.
/// Allows testing the full 2D Canvas, Ping & Identify Wizard, and LED Calibrator
/// safely before hardware protocols are finalized.
pub struct VirtualDevice {
    descriptor: DeviceDescriptor,
    last_frames: Vec<Vec<Color>>,
}

impl VirtualDevice {
    pub fn new(descriptor: DeviceDescriptor) -> Self {
        let last_frames = descriptor
            .channels
            .iter()
            .map(|c| vec![Color::BLACK; c.default_led_count])
            .collect();
        Self {
            descriptor,
            last_frames,
        }
    }

    pub fn last_frame(&self, channel_index: usize) -> Option<&[Color]> {
        self.last_frames.get(channel_index).map(Vec::as_slice)
    }
}

impl RgbDevice for VirtualDevice {
    fn descriptor(&self) -> &DeviceDescriptor {
        &self.descriptor
    }

    fn write_channel(&mut self, channel_index: usize, leds: &[Color]) -> Result<(), DeviceError> {
        let slot = self
            .last_frames
            .get_mut(channel_index)
            .ok_or(DeviceError::InvalidChannel(channel_index))?;
        *slot = leds.to_vec();
        Ok(())
    }
}

/// Build virtual stand-ins for the primary test bench:
/// - DrunkDeer A75 Keyboard
/// - Gigabyte X870 Gaming WIFI6 (with unmapped ARGB_V2 headers for the Thermalright 8-Port Hub)
/// - MSI RTX 3080 Suprim
/// - G.Skill Trident Z5 Neo RGB DDR5 (2x16GB)
pub fn build_virtual_test_bench() -> (Vec<Box<dyn RgbDevice>>, Vec<ChannelMapping>) {
    let devices: Vec<Box<dyn RgbDevice>> = vec![
        Box::new(VirtualDevice::new(DeviceDescriptor {
            is_webhid_peripheral: true,
            default_sync_mode: halo_core_types::DeviceSyncMode::StaticOnly,
            id: "virtual::drunkdeer-a75".into(),
            vendor: "DrunkDeer".into(),
            model: "A75 Hall-Effect Keyboard".into(),
            bus: DeviceBus::UsbHid,
            requires_pawnio: false,
            fully_supported: true,
            channels: vec![ChannelInfo {
                default_sync_mode: halo_core_types::DeviceSyncMode::StaticOnly,
                index: 0,
                hardware_label: "Per-Key Matrix".into(),
                default_led_count: 82,
                max_led_count: 82,
                resizable: false,
                requires_user_mapping: false,
            }],
        })),
        Box::new(VirtualDevice::new(DeviceDescriptor {
            is_webhid_peripheral: false,
            default_sync_mode: halo_core_types::DeviceSyncMode::FullDynamic,
            id: "virtual::gigabyte-x870-ite".into(),
            vendor: "Gigabyte".into(),
            model: "X870 Gaming WIFI6 (ITE 0x5711)".into(),
            bus: DeviceBus::UsbHid,
            requires_pawnio: false,
            fully_supported: true,
            channels: vec![
                ChannelInfo {
                    default_sync_mode: halo_core_types::DeviceSyncMode::FullDynamic,
                    index: 0,
                    hardware_label: "ARGB_V2_1 (5V 3-Pin)".into(),
                    default_led_count: 12,
                    max_led_count: 120,
                    resizable: true,
                    requires_user_mapping: true,
                },
                ChannelInfo {
                    default_sync_mode: halo_core_types::DeviceSyncMode::FullDynamic,
                    index: 1,
                    hardware_label: "ARGB_V2_2 (5V 3-Pin)".into(),
                    default_led_count: 12,
                    max_led_count: 120,
                    resizable: true,
                    requires_user_mapping: true,
                },
            ],
        })),
        Box::new(VirtualDevice::new(DeviceDescriptor {
            is_webhid_peripheral: false,
            default_sync_mode: halo_core_types::DeviceSyncMode::FullDynamic,
            id: "virtual::msi-rtx3080-suprim".into(),
            vendor: "MSI".into(),
            model: "GeForce RTX 3080 Suprim".into(),
            bus: DeviceBus::NvapiI2c,
            requires_pawnio: false,
            fully_supported: true,
            channels: vec![ChannelInfo {
                default_sync_mode: halo_core_types::DeviceSyncMode::FullDynamic,
                index: 0,
                hardware_label: "Shroud & Side Bar".into(),
                default_led_count: 16,
                max_led_count: 16,
                resizable: false,
                requires_user_mapping: false,
            }],
        })),
        Box::new(VirtualDevice::new(DeviceDescriptor {
            is_webhid_peripheral: false,
            default_sync_mode: halo_core_types::DeviceSyncMode::FullDynamic,
            id: "virtual::gskill-z5-neo-ddr5".into(),
            vendor: "G.SKILL".into(),
            model: "Trident Z5 Neo RGB DDR5 (2x16GB)".into(),
            bus: DeviceBus::SmbusPawnIo,
            requires_pawnio: true,
            fully_supported: true,
            channels: vec![
                ChannelInfo {
                    default_sync_mode: halo_core_types::DeviceSyncMode::FullDynamic,
                    index: 0,
                    hardware_label: "DIMM Slot A2 (ENE DDR5)".into(),
                    default_led_count: 8,
                    max_led_count: 8,
                    resizable: false,
                    requires_user_mapping: false,
                },
                ChannelInfo {
                    default_sync_mode: halo_core_types::DeviceSyncMode::FullDynamic,
                    index: 1,
                    hardware_label: "DIMM Slot B2 (ENE DDR5)".into(),
                    default_led_count: 8,
                    max_led_count: 8,
                    resizable: false,
                    requires_user_mapping: false,
                },
            ],
        })),
    ];

    let default_mappings = vec![
        ChannelMapping {
            led_count_calibrated: false,
            sync_mode: None,
            device_id: "virtual::drunkdeer-a75".into(),
            channel_index: 0,
            nickname: None,
            auto_nickname: String::new(),
            category: Default::default(),
            auto_classified: false,
            hidden: false,
            locked: false,
            physical_positions: vec![],
            template: DeviceTemplate::Keyboard,
            led_count: 82,
            mirrored_copies: 1,
            position: Point2D { x: 0.48, y: 0.78 },
            scale: 1.25,
            rotation_deg: 0.0,
            enabled: true,
        },
        ChannelMapping {
            led_count_calibrated: false,
            sync_mode: None,
            device_id: "virtual::gigabyte-x870-ite".into(),
            channel_index: 0,
            nickname: None,
            auto_nickname: String::new(),
            category: Default::default(),
            auto_classified: false,
            hidden: false,
            locked: false,
            physical_positions: vec![],
            template: DeviceTemplate::MirroredFanHub,
            led_count: 12,
            mirrored_copies: 8,
            position: Point2D { x: 0.22, y: 0.34 },
            scale: 1.15,
            rotation_deg: 0.0,
            enabled: true,
        },
        ChannelMapping {
            led_count_calibrated: false,
            sync_mode: None,
            device_id: "virtual::msi-rtx3080-suprim".into(),
            channel_index: 0,
            nickname: None,
            auto_nickname: String::new(),
            category: Default::default(),
            auto_classified: false,
            hidden: false,
            locked: false,
            physical_positions: vec![],
            template: DeviceTemplate::Gpu,
            led_count: 16,
            mirrored_copies: 1,
            position: Point2D { x: 0.56, y: 0.44 },
            scale: 1.1,
            rotation_deg: 0.0,
            enabled: true,
        },
        ChannelMapping {
            led_count_calibrated: false,
            sync_mode: None,
            device_id: "virtual::gskill-z5-neo-ddr5".into(),
            channel_index: 0,
            nickname: None,
            auto_nickname: String::new(),
            category: Default::default(),
            auto_classified: false,
            hidden: false,
            locked: false,
            physical_positions: vec![],
            template: DeviceTemplate::RamStick,
            led_count: 8,
            mirrored_copies: 1,
            position: Point2D { x: 0.78, y: 0.28 },
            scale: 0.9,
            rotation_deg: 0.0,
            enabled: true,
        },
        ChannelMapping {
            led_count_calibrated: false,
            sync_mode: None,
            device_id: "virtual::gskill-z5-neo-ddr5".into(),
            channel_index: 1,
            nickname: None,
            auto_nickname: String::new(),
            category: Default::default(),
            auto_classified: false,
            hidden: false,
            locked: false,
            physical_positions: vec![],
            template: DeviceTemplate::RamStick,
            led_count: 8,
            mirrored_copies: 1,
            position: Point2D { x: 0.84, y: 0.28 },
            scale: 0.9,
            rotation_deg: 0.0,
            enabled: true,
        },
    ];

    (devices, default_mappings)
}
