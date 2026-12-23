use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    #[default]
    Title,
    Artist,
    Modified,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub folders: Vec<PathBuf>,
    pub wallpaper: Option<PathBuf>,
    pub volume: f32,
    pub shuffle: bool,
    pub repeats: u8,
    pub sort: Sort,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            folders: Vec::new(),
            wallpaper: None,
            volume: 0.8,
            shuffle: false,
            repeats: 1,
            sort: Sort::Title,
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        match toml::from_str::<Self>(&text) {
            Ok(mut config) => {
                config.volume = config.volume.clamp(0.0, 1.0);
                config.repeats = config.repeats.min(3);
                config
            }
            Err(error) => {
                let backup = path.with_extension("toml.bak");
                eprintln!(
                    "rustica: configuración ilegible, copia en {}: {error}",
                    backup.display()
                );
                let _ = fs::copy(path, backup);
                Self::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let text = toml::to_string(self).map_err(io::Error::other)?;
        let draft = path.with_extension("toml.tmp");
        fs::write(&draft, text)?;
        fs::rename(draft, path)
    }
}

pub struct Paths {
    pub config: PathBuf,
    pub database: PathBuf,
    pub covers: PathBuf,
}

impl Paths {
    pub fn prepare() -> io::Result<Self> {
        let config = base("XDG_CONFIG_HOME", ".config")?;
        let data = base("XDG_DATA_HOME", ".local/share")?;
        let covers = base("XDG_CACHE_HOME", ".cache")?.join("covers");
        for folder in [&config, &data, &covers] {
            fs::create_dir_all(folder)?;
        }
        Ok(Self {
            config: config.join("config.toml"),
            database: data.join("library.db"),
            covers,
        })
    }
}

pub fn home() -> PathBuf {
    env::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

fn base(variable: &str, fallback: &str) -> io::Result<PathBuf> {
    let root = env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::home_dir().map(|home| home.join(fallback)))
        .ok_or_else(|| io::Error::other("no se encontró la carpeta personal"))?;
    Ok(root.join("rustica"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_every_value() {
        let config = Config {
            folders: vec!["/música/uno".into()],
            wallpaper: Some("/fondo.png".into()),
            volume: 0.25,
            shuffle: true,
            repeats: 0,
            sort: Sort::Modified,
        };
        let text = toml::to_string(&config).unwrap();
        assert_eq!(toml::from_str::<Config>(&text).unwrap(), config);
    }

    #[test]
    fn missing_values_use_defaults() {
        let config: Config = toml::from_str("volume = 0.5").unwrap();
        assert_eq!(config.repeats, 1);
        assert!(config.folders.is_empty());
    }
}
