//! cargo run --example audit_vehicle_cards -- <menyooStuff> <id-name.tsv> <new-output-dir>
use std::{env, fs, path::PathBuf};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args: Vec<_> = env::args_os().skip(1).map(PathBuf::from).collect();
    let (category, digits) = if args
        .first()
        .is_some_and(|s| s == std::path::Path::new("--weapons"))
    {
        args.remove(0);
        (menyoo_dx12::previews::PreviewKind::Weapon, 8)
    } else {
        (menyoo_dx12::previews::PreviewKind::Vehicle, 16)
    };
    let [stuff, input, out] = args.as_slice() else {
        return Err("expected stuff directory, TSV file and new output directory".into());
    };
    let mut rows = Vec::new();
    for line in fs::read_to_string(input)?
        .trim_start_matches('\u{feff}')
        .lines()
    {
        let (id, name) = line
            .split_once('\t')
            .ok_or("expected <hex ID><TAB><name>")?;
        let id = id.strip_prefix("0x").unwrap_or(id);
        if id.len() != digits || !id.bytes().all(|b| b.is_ascii_hexdigit()) || name.is_empty() {
            return Err("invalid ID or name".into());
        }
        rows.push(("offline", id.to_ascii_lowercase(), name.to_owned()));
    }
    fs::create_dir(out)?;
    menyoo_dx12::previews::vehicle_audit::write_category_report(stuff, &rows, out, category)?;
    print!("{}", fs::read_to_string(out.join("summary.txt"))?);
    Ok(())
}
