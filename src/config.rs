use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

// GentooConfig (from main.rs lines ~250-260) encapsulates saved installer state.
use crate::installer::InstallerOptions;

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct GentooConfig {
    pub options: InstallerOptions,
    pub locales: Vec<String>,
    pub packages: Vec<String>,
    pub commands: Vec<String>,
}

impl GentooConfig {
    // Loading logic originates from the original main.rs gentoo.conf handling.
    pub fn load(path: &Path) -> io::Result<Self> {
        let contents = fs::read_to_string(path)?;
        toml::from_str(&contents).map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))
    }
}
