//! Opt-in card coverage. Catalog resolution and UI observations are separate.
use super::{PreviewCache, PreviewKind, PreviewSpec, slugify};
use crate::menu::MenyooState;
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;

#[derive(Default)]
pub(super) struct Session {
    checked: bool,
    sender: Option<mpsc::Sender<String>>,
    seen: HashSet<PathBuf>,
}

impl Session {
    pub(super) fn selected(&mut self, path: &Path) {
        if let Some(tx) = &self.sender
            && !self.seen.contains(path)
            && let Some(file) = path.file_name().and_then(|s| s.to_str())
        {
            self.seen.insert(path.to_owned());
            let _ = tx.send(file.to_owned());
        }
    }
}

impl PreviewCache {
    pub(crate) fn start_vehicle_audit(&mut self, state: &MenyooState) {
        if self.audit.checked || state.live_vehicles.is_empty() {
            return;
        }
        self.audit.checked = true;
        let root = state.stuff_dir.join("Cards");
        if !root.join("vehicle-audit.enabled").is_file() {
            return;
        }
        let stuff = state.stuff_dir.clone();
        let mut rows = Vec::new();
        for (kind, vehicles) in [
            ("live", &state.live_vehicles),
            ("built-in", &state.rvas.builtin_vehicles),
        ] {
            for v in vehicles {
                rows.push((kind, format!("{:016x}", v.hash64), v.name.clone()));
            }
        }
        for name in &state.saved_vehicles {
            rows.push(("saved", String::new(), name.clone()));
        }
        let (tx, rx) = mpsc::channel();
        let result = std::thread::Builder::new()
            .name("vehicle-card-audit".into())
            .spawn(move || {
                if let Err(e) = run_session(&stuff, &rows, rx) {
                    tracing::warn!("Vehicle card audit failed: {e}");
                }
            });
        if result.is_ok() {
            self.audit.sender = Some(tx);
        }
    }
}

fn run_session(
    stuff: &Path,
    rows: &[(&str, String, String)],
    rx: mpsc::Receiver<String>,
) -> io::Result<()> {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let out = stuff.join("Cards").join(format!("vehicle-audit-{ts}"));
    fs::create_dir(&out)?;
    let mut log = File::create(out.join("selected.txt"))?;
    write_report(stuff, rows, &out)?;
    for file in rx {
        writeln!(log, "{file}")?;
    }
    Ok(())
}

// The same resolver, decoder and negative cache used by the UI, in a private
// cache so that enumerating the catalog cannot evict the visible selection.
pub fn write_report(stuff: &Path, rows: &[(&str, String, String)], out: &Path) -> io::Result<()> {
    write_category_report(stuff, rows, out, PreviewKind::Vehicle)
}

pub fn write_category_report(
    stuff: &Path,
    rows: &[(&str, String, String)],
    out: &Path,
    category: PreviewKind,
) -> io::Result<()> {
    let mut cache = PreviewCache::default();
    let mut inventory = BTreeMap::new();
    for entry in fs::read_dir(stuff.join("Cards").join(category.folder()))? {
        let path = entry?.path();
        if path.is_file()
            && path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("png") || s.eq_ignore_ascii_case("webp"))
        {
            inventory.insert(
                path.file_name().unwrap().to_string_lossy().to_lowercase(),
                0usize,
            );
        }
    }
    // One logical portrait even when a legacy PNG sits beside its WebP.
    let mut catalog = BufWriter::new(File::create(out.join("catalog.tsv"))?);
    writeln!(catalog, "source\thash\tname\tpreview\tportrait_file")?;
    let mut counts = [0usize; 3];
    for (kind, id, name) in rows {
        let spec = PreviewSpec {
            kind: category,
            title: name.clone(),
            exact_slug: slugify(name),
            hash_hex: id.clone(),
            subtitle: String::new(),
            badge: String::new(),
            category_slug: String::new(),
        };
        let (status, file) = if let Some(path) = cache.resolve_portrait_card_path(stuff, &spec) {
            let file = path.file_name().unwrap().to_string_lossy().to_string();
            *inventory.entry(file.to_lowercase()).or_default() += 1;
            counts[0] += 1;
            ("portrait", file)
        } else if cache.resolve(stuff, &spec).is_some() {
            counts[1] += 1;
            ("thumbnail", String::new())
        } else {
            counts[2] += 1;
            ("missing", String::new())
        };
        let mut title = name.replace(['\r', '\n', '\t'], " ");
        if title.starts_with(['=', '+', '-', '@']) {
            title.insert(0, '\'');
        }
        writeln!(catalog, "{kind}\t{id}\t{title}\t{status}\t{file}")?;
    }
    catalog.flush()?;
    let overlaps: Vec<_> = inventory
        .keys()
        .filter_map(|name| {
            let stem = name.strip_suffix(".webp")?;
            let png = format!("{stem}.png");
            let other = inventory.get(&png)?;
            Some(if *other > 0 { name.to_owned() } else { png })
        })
        .collect();
    for key in overlaps {
        inventory.remove(&key);
    }
    let mut cards = BufWriter::new(File::create(out.join("portraits.tsv"))?);
    writeln!(cards, "file\tcatalog_matches")?;
    for (name, n) in &inventory {
        writeln!(cards, "{name}\t{n}")?;
    }
    cards.flush()?;
    let matched = inventory.values().filter(|n| **n > 0).count();
    fs::write(
        out.join("summary.txt"),
        format!(
            "rows={}\nportrait_rows={}\nthumbnail_rows={}\nmissing_rows={}\nportrait_files={}\nmatched_files={}\nunmatched_files={}\n",
            rows.len(),
            counts[0],
            counts[1],
            counts[2],
            inventory.len(),
            matched,
            inventory.len() - matched
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::previews::{ResolvedPreview, write_rgba_png};

    fn car(id: u64) -> PreviewSpec {
        PreviewSpec {
            kind: PreviewKind::Vehicle,
            title: "Shared title".into(),
            exact_slug: "shared_title".into(),
            hash_hex: format!("{id:016x}"),
            subtitle: String::new(),
            badge: String::new(),
            category_slug: String::new(),
        }
    }

    #[test]
    fn model_bindings_disambiguate_shared_titles_and_preserve_hash_overrides() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let dir = root.join("Cards/vehicles");
        let thumbs = root.join("Previews/vehicles");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(&thumbs).unwrap();
        for name in ["one", "two", "shared_title"] {
            write_rgba_png(&dir.join(format!("{name}.png")), 2, 3, &[255; 24]).unwrap();
        }
        fs::write(
            dir.join("models.txt"),
            concat!(
                "\u{FEFF}0X0000000000000001=one.png\n",
                "0000000000000002=two.png\n",
                "0000000000000003=-\n",
                "0000000000000004=one.png\n0000000000000004=two.png\n",
                "0000000000000005=../evil.png\n",
                "0000000000000006=missing.png\n",
                "1=invalid.png\n0000000000000007=abcéabc\n",
            ),
        )
        .unwrap();
        let mut cache = PreviewCache::default();
        let resolve = |c: &mut PreviewCache, id| c.resolve_portrait_card_path(root, &car(id));
        assert_eq!(resolve(&mut cache, 1), Some(dir.join("one.png")));
        assert_eq!(resolve(&mut cache, 2), Some(dir.join("two.png")));
        assert_eq!(resolve(&mut cache, 3), None);
        assert_eq!(resolve(&mut cache, 4), None);
        assert_eq!(resolve(&mut cache, 5), Some(dir.join("shared_title.png")));
        assert_eq!(resolve(&mut cache, 6), None);
        assert_eq!(cache.cards.models[&PreviewKind::Vehicle].len(), 5);
        write_rgba_png(&thumbs.join("0000000000000003.png"), 2, 3, &[255; 24]).unwrap();
        assert!(matches!(
            cache.resolve_with_cards(root, &car(3)),
            Some(ResolvedPreview::Landscape(_))
        ));
        let hash = dir.join("0000000000000001.png");
        write_rgba_png(&hash, 2, 3, &[255; 24]).unwrap();
        cache.clear();
        assert_eq!(resolve(&mut cache, 1), Some(hash.clone()));
        fs::write(&hash, b"invalid").unwrap();
        cache.clear();
        assert_eq!(resolve(&mut cache, 1), Some(dir.join("one.png")));
        fs::remove_file(dir.join("models.txt")).unwrap();
        cache.clear();
        assert_eq!(resolve(&mut cache, 1), Some(dir.join("shared_title.png")));
    }

    #[test]
    fn audit_separates_catalog_matches_and_actual_ui_requests() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let dir = root.join("Cards/vehicles");
        fs::create_dir_all(&dir).unwrap();
        for name in ["one", "two", "other"] {
            write_rgba_png(&dir.join(format!("{name}.png")), 2, 3, &[255; 24]).unwrap();
        }
        fs::write(
            dir.join("index.txt"),
            "title_shared=one.png\nsecond=two.png\n",
        )
        .unwrap();
        let rows = vec![
            ("live", car(1).hash_hex, "Shared title".into()),
            ("built-in", car(2).hash_hex, "Second".into()),
            ("saved", String::new(), "No match".into()),
        ];
        let mut ui = PreviewCache::default();
        let (tx, rx) = mpsc::channel();
        ui.audit.sender = Some(tx);
        for _ in 0..3 {
            assert!(ui.resolve_with_cards(root, &car(1)).is_some());
        }
        ui.clear();
        run_session(root, &rows, rx).unwrap();
        let report = fs::read_dir(root.join("Cards"))
            .unwrap()
            .flatten()
            .find(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("vehicle-audit-")
            })
            .unwrap()
            .path();
        assert_eq!(
            fs::read_to_string(report.join("selected.txt")).unwrap(),
            "one.png\n"
        );
        let summary = fs::read_to_string(report.join("summary.txt")).unwrap();
        assert!(summary.contains("matched_files=2\n"));
        assert!(summary.contains("unmatched_files=1\n"));
        assert!(summary.contains("missing_rows=1\n"));
    }
}
