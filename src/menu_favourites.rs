//! Portable menu bookmarks. Symbolic identifiers are resolved against the live menu;
//! no serialized action is ever executed. Separate from legacy location Favourites.ini.
use std::io::{self, Write};
use std::path::Path;

pub const LIMIT: usize = 256;
const HEADER: &str = "# Menyoo menu favourites v1";
const FILE: &str = "MenuFavourites.tsv";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuFavourite {
    pub page: String,
    pub label: String,
    pub action: String,
}

fn escape(value: &str) -> String {
    value.replace('%', "%25").replace('\t', "%09").replace('\r', "%0D").replace('\n', "%0A")
}

fn unescape(value: &str) -> String {
    value.replace("%09", "\t").replace("%0D", "\r").replace("%0A", "\n").replace("%25", "%")
}

fn invalid() -> io::Error { io::Error::new(io::ErrorKind::InvalidData, "Invalid menu favourites file") }

pub fn load(dir: &Path) -> io::Result<Vec<MenuFavourite>> {
    let path = dir.join(FILE);
    let metadata = match std::fs::metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    if metadata.len() > 4 * 1024 * 1024 { return Err(invalid()); }
    let text = std::fs::read_to_string(path)?;
    let mut lines = text.lines();
    if lines.next() != Some(HEADER) { return Err(invalid()); }
    let mut result = Vec::new();
    for line in lines {
        if line.is_empty() { continue; }
        let fields: Vec<_> = line.split('\t').collect();
        if fields.len() != 3 || fields.iter().any(|field| field.is_empty() || field.len() > 8192) { return Err(invalid()); }
        let entry = MenuFavourite { page: unescape(fields[0]), label: unescape(fields[1]), action: unescape(fields[2]) };
        if !result.contains(&entry) { result.push(entry); }
        if result.len() > LIMIT { return Err(invalid()); }
    }
    Ok(result)
}

pub fn save(dir: &Path, entries: &[MenuFavourite]) -> io::Result<()> {
    if entries.len() > LIMIT { return Err(invalid()); }
    let mut text = format!("{HEADER}\n");
    for entry in entries {
        let fields = [&entry.page, &entry.label, &entry.action].map(|field| escape(field));
        if fields.iter().any(|field| field.is_empty() || field.len() > 8192) { return Err(invalid()); }
        text.push_str(&format!("{}\t{}\t{}\n", fields[0], fields[1], fields[2]));
    }
    if text.len() > 4 * 1024 * 1024 { return Err(invalid()); }
    std::fs::create_dir_all(dir)?;
    let temp = dir.join("MenuFavourites.tsv.tmp");
    let mut file = std::fs::File::create(&temp)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    // Same-directory rename replaces the old file atomically on Windows.
    std::fs::rename(temp, dir.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_unicode_and_escaped_fields_and_replaces_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load(dir.path()).unwrap().is_empty());
        let entry = MenuFavourite { page: "PlayerOptions".into(), label: "Café\t100%09\nNew row".into(), action: "Test(1)".into() };
        save(dir.path(), &[entry.clone()]).unwrap();
        assert_eq!(load(dir.path()).unwrap(), vec![entry]);
        save(dir.path(), &[]).unwrap();
        assert!(load(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn malformed_file_is_reported_without_replacing_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let original = "unexpected version\nnot a bookmark";
        std::fs::write(&path, original).unwrap();
        assert!(load(dir.path()).is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), original);
    }

    #[test]
    fn excessive_list_is_rejected_and_old_file_preserved() {
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), &[]).unwrap();
        let entry = MenuFavourite { page: "Settings".into(), label: "Settings".into(), action: "None".into() };
        assert!(save(dir.path(), &vec![entry; LIMIT + 1]).is_err());
        assert!(load(dir.path()).unwrap().is_empty());
    }
}
