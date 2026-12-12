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
            Ok(text) => HaloConfig::from_toml_str(&text)
                .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err)),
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
        fs::rename(temp, &self.path)?;
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
