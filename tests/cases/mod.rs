//! What the tests read projects from.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::project::{Files, Project};

/// A project of a few files, written in a test.
pub struct Mem(pub BTreeMap<String, String>);

impl Mem {
    pub fn of(files: &[(&str, &str)]) -> Mem {
        let files = files
            .iter()
            .map(|(path, text)| (path.to_string(), text.to_string()));
        Mem(files.collect())
    }
}

impl Files for Mem {
    fn paths(&self) -> Vec<String> {
        self.0.keys().cloned().collect()
    }

    fn read(&self, path: &str) -> Option<String> {
        self.0.get(path).cloned()
    }

    fn name(&self) -> String {
        "project".into()
    }
}

/// A folder on this computer.
pub struct Disk(pub PathBuf);

impl Disk {
    fn walk(&self, folder: &Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if name != ".git" && name != "target" {
                    self.walk(&path, out);
                }
            } else if kind.is_file() {
                let within = path.strip_prefix(&self.0).unwrap();
                out.push(within.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}

impl Files for Disk {
    fn paths(&self) -> Vec<String> {
        let mut out = Vec::new();
        self.walk(&self.0, &mut out);
        out.sort();
        out
    }

    fn read(&self, path: &str) -> Option<String> {
        let at = self.0.join(path);
        // As Clew does: text of 4 MiB at the most.
        let size = std::fs::metadata(&at).ok()?.len();
        (size <= 4 * 1024 * 1024).then(|| std::fs::read_to_string(at).ok())?
    }

    fn name(&self) -> String {
        let name = self.0.file_name().unwrap_or_default();
        name.to_string_lossy().to_string()
    }
}

/// One of the projects kept beside the tests.
pub fn case(name: &str) -> Project {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("cases")
        .join(name);
    Project::read(&Disk(folder))
}

pub fn project(files: &[(&str, &str)]) -> Project {
    Project::read(&Mem::of(files))
}
