//! The pictures of one class, kept for a summary to hand out at the end.
//!
//! Each picture goes straight to a file, so a long class takes no memory and
//! a crash loses nothing. Only the list lives here.

use serde::{Deserialize, Serialize};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use teach_core::export;
use teach_core::image::Image;
use teach_ui::Format;

pub const FILE: &str = "class.json";
/// After this long without a picture, the next one starts a new class.
const PAUSE: u64 = 3 * 3600;

/// Local date and time, plus seconds on a clock that never goes back.
#[derive(Clone, Copy, Debug, Default)]
pub struct Clock {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub seconds: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shot {
    /// File name inside the class folder.
    pub file: String,
    /// Left out of the summary when false; the file stays.
    pub kept: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Class {
    folder: PathBuf,
    name: String,
    shots: Vec<Shot>,
    last: u64,
    /// The class before, to come back from "new class" pressed by mistake.
    before: Option<Box<Class>>,
    /// Tells whether a picture is the same as the last one.
    #[serde(skip)]
    fingerprint: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Added {
    New,
    /// The picture was already the last of the class.
    Already,
}

impl Class {
    /// The class in progress, as it was left. Files deleted since are gone
    /// from the list too.
    pub fn parse(data: Option<Vec<u8>>) -> Class {
        let mut class: Class = data
            .and_then(|d| serde_json::from_slice(&d).ok())
            .unwrap_or_default();
        class.forget_missing();
        class
    }

    pub fn to_json(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).unwrap_or_default()
    }

    pub fn shots(&self) -> &[Shot] {
        &self.shots
    }

    pub fn path(&self, index: usize) -> Option<PathBuf> {
        Some(self.folder.join(&self.shots.get(index)?.file))
    }

    /// Exists once there is a picture.
    pub fn folder(&self) -> Option<&Path> {
        self.folder.is_dir().then_some(&*self.folder)
    }

    pub fn can_go_back(&self) -> bool {
        self.shots.is_empty() && self.before.is_some()
    }

    fn forget_missing(&mut self) {
        let folder = self.folder.clone();
        self.shots.retain(|s| folder.join(&s.file).is_file());
    }

    /// Keeps a picture, given with its PNG file. `root` is where classes go.
    pub fn add(&mut self, root: &Path, now: Clock, image: &Image, png: &[u8]) -> io::Result<Added> {
        if !self.shots.is_empty() && now.seconds.saturating_sub(self.last) > PAUSE {
            self.start_new();
        }
        let mut hasher = DefaultHasher::new();
        (image.w, image.h, &image.data).hash(&mut hasher);
        let fingerprint = hasher.finish();
        if fingerprint == self.fingerprint {
            if let Some(last) = self.shots.last_mut() {
                if self.folder.join(&last.file).is_file() {
                    last.kept = true;
                    self.last = now.seconds;
                    return Ok(Added::Already);
                }
            }
        }
        let time = format!("{:02}h{:02}", now.hour, now.minute);
        if self.shots.is_empty() {
            self.name = format!("{:04}-{:02}-{:02} {time}", now.year, now.month, now.day);
            let name = format!("Class {}", self.name);
            self.folder = free_path(|n| root.join(numbered(&name, "", n)));
        }
        fs::create_dir_all(&self.folder)?;
        let mut number = self.shots.len() + 1;
        let mut file = format!("{number:02} {time}.png");
        while self.folder.join(&file).exists() {
            number += 1;
            file = format!("{number:02} {time}.png");
        }
        write_whole(&self.folder.join(&file), |f| f.write_all(png))?;
        self.shots.push(Shot { file, kept: true });
        self.fingerprint = fingerprint;
        self.last = now.seconds;
        Ok(Added::New)
    }

    /// Leaves a picture out of the summary, or takes it back.
    pub fn toggle(&mut self, index: usize) {
        if let Some(s) = self.shots.get_mut(index) {
            s.kept = !s.kept;
        }
    }

    pub fn start_new(&mut self) {
        let mut old = std::mem::take(self);
        // One step back is enough; the folders keep everything anyway.
        old.before = None;
        self.before = Some(Box::new(old));
    }

    pub fn go_back(&mut self) {
        if let Some(old) = self.before.take() {
            *self = *old;
            self.forget_missing();
        }
    }

    /// What has to be done to export, to run away from the interface.
    /// Returns the files to hand out.
    pub fn export(&mut self, format: Format) -> impl FnOnce() -> io::Result<Vec<PathBuf>> + Send {
        self.forget_missing();
        let (folder, name) = (self.folder.clone(), self.name.clone());
        let pictures: Vec<PathBuf> = self
            .shots
            .iter()
            .filter(|s| s.kept)
            .map(|s| folder.join(&s.file))
            .collect();
        move || match format {
            Format::Png => Ok(pictures),
            Format::Pdf => {
                let title = format!("Class summary {name}");
                // An older version may be open in a reader, which locks it.
                let mut last = io::Error::from(io::ErrorKind::NotFound);
                for n in 1..10 {
                    let path = folder.join(numbered(&title, ".pdf", n));
                    match write_whole(&path, |f| export::pdf(f, &title, &pictures)) {
                        Ok(()) => return Ok(vec![path]),
                        Err(e) => last = e,
                    }
                }
                Err(last)
            }
            Format::WebP => {
                let to = folder.join("WebP");
                fs::create_dir_all(&to)?;
                let convert = |p: &PathBuf| {
                    let name = p.file_name().unwrap_or_default();
                    let path = to.join(name).with_extension("webp");
                    write_whole(&path, |f| export::webp(f, p))?;
                    Ok(path)
                };
                pictures.iter().map(convert).collect()
            }
        }
    }
}

/// `name.pdf`, then `name (2).pdf` and so on.
fn numbered(name: &str, end: &str, n: usize) -> String {
    match n {
        0 | 1 => format!("{name}{end}"),
        _ => format!("{name} ({n}){end}"),
    }
}

fn free_path(name: impl Fn(usize) -> PathBuf) -> PathBuf {
    (1..).map(name).find(|p| !p.exists()).unwrap_or_default()
}

/// A crash halfway never leaves a broken file under the final name.
fn write_whole(
    path: &Path,
    write: impl FnOnce(&mut BufWriter<fs::File>) -> io::Result<()>,
) -> io::Result<()> {
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    let done = (|| {
        let mut file = BufWriter::new(fs::File::create(&part)?);
        write(&mut file)?;
        file.flush()?;
        drop(file);
        fs::rename(&part, path)
    })();
    if done.is_err() {
        let _ = fs::remove_file(&part);
    }
    done
}
