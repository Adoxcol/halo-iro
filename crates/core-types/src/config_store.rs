use crate::HaloConfig;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::PathBuf;

pub struct ConfigStore {
    path: PathBuf,
}

impl ConfigStore {
    pub fn from_appdata() -> io::Result<Self> {
        let root = std::env::var_os("APPDATA")
            .filter(|path| !path.is_empty())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA is unavailable"))?;
        Ok(Self {
            path: PathBuf::from(root).join("halo-iro").join("config.toml"),
        })
    }

    pub fn load(&self) -> io::Result<HaloConfig> {
        match fs::read_to_string(&self.path) {
            Ok(text) => {
                let mut cfg = HaloConfig::from_toml_str(&text)
                    .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
                let had_halo_iro = cfg
                    .profiles
                    .iter()
                    .any(|p| p.name.eq_ignore_ascii_case("halo-iro"));
                if !had_halo_iro {
                    if let Some(default_halo) = crate::default_profiles()
                        .into_iter()
                        .find(|p| p.name.eq_ignore_ascii_case("halo-iro"))
                    {
                        cfg.profiles.insert(0, default_halo);
                    }
                }
                let had_halo_iro_v2 = cfg
                    .profiles
                    .iter()
                    .any(|p| p.name.eq_ignore_ascii_case("halo-iro v2"));
                if !had_halo_iro_v2 {
                    if let Some(default_v2) = crate::default_profiles()
                        .into_iter()
                        .find(|p| p.name.eq_ignore_ascii_case("halo-iro v2"))
                    {
                        let idx = usize::from(
                            cfg.profiles
                                .first()
                                .is_some_and(|p| p.name.eq_ignore_ascii_case("halo-iro")),
                        );
                        cfg.profiles.insert(idx, default_v2);
                    }
                }
                if cfg.active_profile.as_deref() == Some("Pastel Daylight")
                    && matches!(
                        cfg.active_effect,
                        crate::EffectSpec::PastelDiffusion { speed, brightness, .. }
                            if (speed - 0.45).abs() < 0.01 && (brightness - 0.9).abs() < 0.01
                    )
                {
                    cfg.active_effect = crate::EffectSpec::default();
                    cfg.active_profile = Some("halo-iro".into());
                }
                if let Some(p) = cfg
                    .profiles
                    .iter_mut()
                    .find(|p| p.name.eq_ignore_ascii_case("halo-iro"))
                {
                    if matches!(
                        p.effect,
                        crate::EffectSpec::HaloIro {
                            speed,
                            brightness,
                            ..
                        } if (speed - 0.55).abs() < 0.01 && (brightness - 0.95).abs() < 0.01
                    ) {
                        p.effect = crate::EffectSpec::default();
                    }
                }
                if cfg.active_profile.as_deref() == Some("halo-iro")
                    && matches!(
                        cfg.active_effect,
                        crate::EffectSpec::HaloIro {
                            speed,
                            brightness,
                            ..
                        } if (speed - 0.55).abs() < 0.01 && (brightness - 0.95).abs() < 0.01
                    )
                {
                    cfg.active_effect = crate::EffectSpec::default();
                }
                // v0.5.1 upgrade: promote GPUs that were marked static_only prior to multi-LED
                // FullDynamic support, and normalize oversized pre-smart-layout fan scales.
                if cfg.config_version < 2 {
                    for (key, ovr) in &mut cfg.device_overrides {
                        if key.starts_with("msi-gpu-")
                            && ovr.sync_mode == Some(crate::DeviceSyncMode::StaticOnly)
                            && ovr.effect_override.is_none()
                            && ovr.color_override.is_none()
                        {
                            ovr.sync_mode = None;
                        }
                    }
                    cfg.device_overrides.retain(|_, ovr| {
                        ovr.sync_mode.is_some()
                            || ovr.brightness_override.is_some()
                            || ovr.effect_override.is_some()
                            || ovr.color_override.is_some()
                    });
                    for m in cfg.mappings.values_mut() {
                        if matches!(
                            m.category,
                            crate::DeviceCategory::CaseFans | crate::DeviceCategory::AioCooler
                        ) && m.scale > 2.2
                        {
                            m.scale = 1.35;
                        }
                    }
                    cfg.config_version = 2;
                }
                Ok(cfg)
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(HaloConfig::default()),
            Err(err) => Err(err),
        }
    }

    pub fn update(
        &self,
        change: impl FnOnce(&mut HaloConfig) -> io::Result<()>,
    ) -> io::Result<HaloConfig> {
        let parent = self
            .path
            .parent()
            .ok_or_else(|| io::Error::other("Missing config directory"))?;
        fs::create_dir_all(parent)?;
        // A separate lock file remains stable when the configuration is replaced.
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.path.with_extension("lock"))?;
        lock.lock()?;
        let mut config = self.load()?;
        change(&mut config)?;
        let text = config.to_toml_string().map_err(io::Error::other)?;
        let temp = self.path.with_extension("toml.tmp");
        let mut file = File::create(&temp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        for attempt in 0..5u64 {
            match fs::rename(&temp, &self.path) {
                Ok(()) => return Ok(config),
                Err(err) if attempt < 4 && err.kind() == io::ErrorKind::PermissionDenied => {
                    std::thread::sleep(std::time::Duration::from_millis(4 * (attempt + 1)));
                }
                Err(err) => return Err(err),
            }
        }
        unreachable!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_default_to_stable_and_survive_reopening() {
        let root = std::env::temp_dir().join(format!("halo-updates-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("config.toml");
        fs::write(&path, "target_fps = 40\n").unwrap();
        let store = ConfigStore { path: path.clone() };
        let old = store.load().unwrap();
        assert!(old.auto_updates && !old.beta_updates);
        store
            .update(|cfg| {
                cfg.auto_updates = false;
                cfg.beta_updates = true;
                Ok(())
            })
            .unwrap();
        let saved = ConfigStore { path: path.clone() }.load().unwrap();
        assert!(!saved.auto_updates && saved.beta_updates);
        assert_eq!(saved.target_fps, 40);
        fs::remove_file(path.with_extension("lock")).unwrap();
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn concurrent_updates_preserve_existing_values_and_invalid_toml() {
        let root =
            std::env::temp_dir().join(format!("halo-iro-config-test-{}", std::process::id()));
        let store = ConfigStore {
            path: root.join("config.toml"),
        };
        assert_eq!(store.load().unwrap().target_fps, 60);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    store
                        .update(|c| {
                            c.target_fps += 1;
                            Ok(())
                        })
                        .unwrap()
                });
            }
        });
        assert_eq!(store.load().unwrap().target_fps, 64);
        fs::write(&store.path, "[").unwrap();
        assert!(store.update(|_| Ok(())).is_err());
        assert_eq!(fs::read_to_string(&store.path).unwrap(), "[");
        fs::remove_file(&store.path).unwrap();
        fs::remove_file(store.path.with_extension("lock")).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
