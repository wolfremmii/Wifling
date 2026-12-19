//! The list of files offered to the phone.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use serde::Serialize;

/// What the user passed on the command line: separate files and folders.
#[derive(Debug, Clone, Default)]
pub struct Shared {
    sources: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub size: u64,
    #[serde(skip)]
    pub path: PathBuf,
}

impl Shared {
    pub fn new(sources: Vec<PathBuf>) -> Self {
        Self { sources }
    }

    /// Reads the current list from disk, so files added to a shared folder show up at once.
    /// Only files directly inside a folder are listed, without its subfolders.
    pub fn entries(&self) -> Vec<Entry> {
        let mut entries: Vec<Entry> = Vec::new();
        for source in &self.sources {
            if source.is_dir() {
                let Ok(children) = std::fs::read_dir(source) else {
                    continue;
                };
                // file_type() does not follow links, so a link cannot lead out of the folder.
                entries.extend(
                    children
                        .flatten()
                        .filter(|child| child.file_type().is_ok_and(|kind| kind.is_file()))
                        .filter(|child| !is_hidden(&child.file_name().to_string_lossy()))
                        .filter_map(|child| Entry::read(&child.path())),
                );
            } else {
                entries.extend(Entry::read(source));
            }
        }
        entries.sort_by_cached_key(|entry| (entry.name.to_lowercase(), entry.id.clone()));
        entries.dedup_by(|a, b| a.id == b.id);
        entries
    }

    /// Finds a file by the id from [`Shared::entries`]. The phone never sends a path, so it can
    /// only ask for files that are on the list.
    pub fn find(&self, id: &str) -> Option<Entry> {
        self.entries().into_iter().find(|entry| entry.id == id)
    }
}

/// Hidden files, unfinished uploads and files that Windows creates by itself.
fn is_hidden(name: &str) -> bool {
    name.starts_with('.')
        || name.eq_ignore_ascii_case("desktop.ini")
        || name.eq_ignore_ascii_case("thumbs.db")
}

impl Entry {
    fn read(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_string_lossy().into_owned();
        let metadata = std::fs::metadata(path).ok()?;
        if !metadata.is_file() {
            return None;
        }
        let mut hasher = DefaultHasher::new();
        path.hash(&mut hasher);
        Some(Self {
            id: format!("{:016x}", hasher.finish()),
            name,
            size: metadata.len(),
            path: path.to_path_buf(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn lists_files_of_a_folder_without_subfolders_and_hidden_files() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("b.txt"), "12345").unwrap();
        fs::write(folder.path().join("A.txt"), "1").unwrap();
        fs::write(folder.path().join(".hidden"), "").unwrap();
        fs::create_dir(folder.path().join("inner")).unwrap();
        fs::write(folder.path().join("inner").join("deep.txt"), "").unwrap();

        let entries = Shared::new(vec![folder.path().to_path_buf()]).entries();
        let names: Vec<_> = entries.iter().map(|e| (e.name.as_str(), e.size)).collect();
        assert_eq!(names, [("A.txt", 1), ("b.txt", 5)]);
    }

    #[test]
    fn notices_new_files_and_does_not_repeat_the_same_file() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("one.txt");
        fs::write(&file, "").unwrap();
        let shared = Shared::new(vec![folder.path().to_path_buf(), file]);
        assert_eq!(shared.entries().len(), 1);

        fs::write(folder.path().join("two.txt"), "").unwrap();
        assert_eq!(shared.entries().len(), 2);
    }

    #[test]
    fn finds_only_listed_files() {
        let folder = tempfile::tempdir().unwrap();
        let shared_file = folder.path().join("shared.txt");
        fs::write(&shared_file, "").unwrap();
        fs::write(folder.path().join("secret.txt"), "").unwrap();

        let shared = Shared::new(vec![shared_file]);
        let id = shared.entries()[0].id.clone();
        assert_eq!(shared.find(&id).unwrap().name, "shared.txt");
        assert!(shared.find("../secret.txt").is_none());
        assert!(shared.find("").is_none());
    }
}
