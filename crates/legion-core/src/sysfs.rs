use crate::error::{LegionError, Result};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Sysfs {
    root: PathBuf,
}

impl Default for Sysfs {
    fn default() -> Self {
        Self::new("/")
    }
}

impl Sysfs {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn path(&self, rel: impl AsRef<Path>) -> PathBuf {
        let rel = rel.as_ref();
        let trimmed = rel.strip_prefix("/").unwrap_or(rel);
        self.root.join(trimmed)
    }

    pub fn exists(&self, rel: impl AsRef<Path>) -> bool {
        self.path(rel).exists()
    }

    pub fn read_string(&self, rel: impl AsRef<Path>) -> Result<String> {
        let full = self.path(rel);
        fs::read_to_string(&full)
            .map(|s| s.trim().to_string())
            .map_err(|e| LegionError::from_io(&full, e))
    }

    pub fn read_string_opt(&self, rel: impl AsRef<Path>) -> Option<String> {
        self.read_string(rel).ok().filter(|s| !s.is_empty())
    }

    pub fn read_i64_opt(&self, rel: impl AsRef<Path>) -> Option<i64> {
        self.read_string_opt(rel)?.parse::<i64>().ok()
    }

    pub fn read_u32_opt(&self, rel: impl AsRef<Path>) -> Option<u32> {
        self.read_string_opt(rel)?.parse::<u32>().ok()
    }

    pub fn read_bool_opt(&self, rel: impl AsRef<Path>) -> Option<bool> {
        match self.read_string_opt(rel)?.as_str() {
            "1" | "Y" | "y" | "true" | "on" => Some(true),
            "0" | "N" | "n" | "false" | "off" => Some(false),
            _ => None,
        }
    }

    pub fn write_string(&self, rel: impl AsRef<Path>, value: &str) -> Result<()> {
        let full = self.path(rel);
        fs::write(&full, value).map_err(|e| LegionError::from_io(&full, e))
    }

    pub fn write_bool(&self, rel: impl AsRef<Path>, value: bool) -> Result<()> {
        self.write_string(rel, if value { "1" } else { "0" })
    }

    pub fn read_dir_entries(&self, rel: impl AsRef<Path>) -> Vec<PathBuf> {
        let full = self.path(rel);
        let Ok(rd) = fs::read_dir(&full) else {
            return Vec::new();
        };
        let mut entries: Vec<PathBuf> = rd.flatten().map(|entry| entry.path()).collect();
        entries.sort();
        entries
    }
}
