use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Chapter {
    pub time_ms: u64,
    pub name: String,
}

impl Chapter {
    pub fn seconds(&self) -> f64 {
        self.time_ms as f64 / 1000.0
    }
}

#[derive(Default)]
pub struct Chapters {
    path: Option<PathBuf>,
    pub entries: Vec<Chapter>,
}

impl Chapters {
    pub fn open(media: &Path) -> Result<Self> {
        let mut name = media.as_os_str().to_owned();
        name.push(".chapters.json");
        let path = PathBuf::from(name);
        let mut entries: Vec<Chapter> = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).context("Invalid chapter sidecar")?,
            Err(e) if e.kind() == ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e.into()),
        };
        entries.sort_by_key(|c| c.time_ms);
        ensure!(
            entries.windows(2).all(|w| w[0].time_ms != w[1].time_ms),
            "Duplicate chapter timestamps"
        );
        Ok(Self {
            path: Some(path),
            entries,
        })
    }

    pub fn available(&self) -> bool {
        self.path.is_some()
    }

    pub fn save(&mut self, mut entries: Vec<Chapter>) -> Result<()> {
        let path = self.path.as_ref().context("No chapter sidecar available")?;
        entries.sort_by_key(|c| c.time_ms);
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(format!(".{}.tmp", std::process::id()));
        let tmp = PathBuf::from(tmp);
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&tmp)?;
        let result = (|| -> Result<()> {
            serde_json::to_writer_pretty(&mut file, &entries)?;
            file.write_all(b"\n")?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp, path)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result?;
        self.entries = entries;
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub struct SeekRange {
    pub start: f64,
    pub end: f64,
}

impl SeekRange {
    pub fn at(self, fraction: f64) -> f64 {
        self.start + (self.end - self.start).max(0.0) * fraction.clamp(0.0, 1.0)
    }
    pub fn fraction(self, time: f64) -> f64 {
        if self.end <= self.start {
            return 0.0;
        }
        ((time - self.start) / (self.end - self.start)).clamp(0.0, 1.0)
    }
    pub fn contains(self, time: f64) -> bool {
        (self.start..=self.end).contains(&time)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn growing_window_preserves_absolute_positions() {
        let range = SeekRange {
            start: 9000.0,
            end: 10800.0,
        };
        assert_eq!(range.at(0.5), 9900.0);
        let grown = SeekRange {
            end: 12600.0,
            ..range
        };
        assert_eq!(grown.fraction(9900.0), 0.25);
        assert!(!grown.contains(8999.0));
        assert_eq!(grown.at(-1.0), 9000.0);
    }

    #[test]
    fn sidecars_round_trip_independently_while_media_is_open() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("chronos-chapters-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        for ext in ["mkv", "ts"] {
            let media = dir.join(format!("Recording.{ext}"));
            let mut recording = fs::File::create(&media)?;
            let mut chapters = Chapters::open(&media)?;
            chapters.save(vec![Chapter {
                time_ms: 9000123,
                name: "First".into(),
            }])?;
            recording.write_all(b"more data")?;
            let mut reopened = Chapters::open(&media)?;
            assert_eq!(chapters.entries, reopened.entries);
            let mut edited = reopened.entries.clone();
            edited[0].name = "Renamed".into();
            reopened.save(edited)?;
            assert_eq!(Chapters::open(&media)?.entries[0].name, "Renamed");
            reopened.save(vec![])?;
            assert!(Chapters::open(&media)?.entries.is_empty());
            assert_eq!(fs::read(media)?, b"more data");
        }
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
