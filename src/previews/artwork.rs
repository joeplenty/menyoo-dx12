//! A WebP and a PNG with the same stem represent one preview.
//! Try the compact file first. A missing or unreadable WebP leaves the PNG usable.
use crate::postfx::{load_png_backdrop, load_png_native, scale_preview};
use image_webp::WebPDecoder;
use std::io::Read;
use std::path::{Path, PathBuf};

pub(super) fn candidates_by_format(path: PathBuf) -> [PathBuf; 2] {
    if webp(&path) {
        [path.clone(), path.with_extension("png")]
    } else {
        [path.with_extension("webp"), path]
    }
}

fn webp(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("webp"))
}

fn read_webp(path: &Path, limit: usize) -> Option<(usize, usize, usize, Vec<u8>)> {
    const MAX_BYTES: u64 = 32 * 1024 * 1024;
    let file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len > MAX_BYTES {
        return None;
    }
    let mut buf = Vec::with_capacity(len as usize);
    file.take(MAX_BYTES + 1).read_to_end(&mut buf).ok()?;
    if buf.len() > MAX_BYTES as usize {
        return None;
    }
    let mut decoder = WebPDecoder::new(std::io::Cursor::new(buf)).ok()?;
    let (w, h) = decoder.dimensions();
    let (w, h) = (w as usize, h as usize);
    if decoder.is_animated() || w == 0 || h == 0 || w > limit || h > limit {
        return None;
    }
    decoder.set_memory_limit(64 * 1024 * 1024);
    let bpp = if decoder.has_alpha() { 4 } else { 3 };
    let size = decoder.output_buffer_size()?;
    if size != w * h * bpp {
        return None;
    }
    let mut rgb = vec![0; size];
    decoder.read_image(&mut rgb).ok()?;
    Some((w, h, bpp, rgb))
}

pub(super) fn decode_portrait(path: &Path, limit: usize) -> Option<(usize, usize, Vec<u32>)> {
    if !webp(path) {
        return load_png_native(path, limit);
    }
    let (w, h, bpp, buf) = read_webp(path, limit)?;
    let pixels = buf
        .chunks_exact(bpp)
        .map(|p| u32::from_be_bytes([255, p[0], p[1], p[2]]))
        .collect();
    Some((w, h, pixels))
}

pub(super) fn decode_thumbnail(path: &Path, width: usize, height: usize) -> Option<Vec<u32>> {
    if !webp(path) {
        return load_png_backdrop(path, width, height);
    }
    let (w, h, bpp, buf) = read_webp(path, super::CARD_MAX_DECODE_DIM)?;
    Some(scale_preview(&buf, w, h, bpp, width, height))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::previews::{
        PreviewCache, PreviewKind, PreviewSpec, ResolvedPreview, write_rgba_png,
    };
    use std::fs;
    fn webp_file(path: &Path) {
        let mut data = Vec::new();
        image_webp::WebPEncoder::new(&mut data)
            .encode(&[11, 22, 33].repeat(6), 2, 3, image_webp::ColorType::Rgb8)
            .unwrap();
        fs::write(path, data).unwrap();
    }

    #[test]
    fn compact_portraits_use_legacy_index_and_fall_back_to_png_in_one_call() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Cards/vehicles");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("index.txt"), "test_car=abc.png\n").unwrap();
        let image = dir.join("abc.webp");
        webp_file(&image);
        assert!(decode_portrait(&image, 2).is_none());
        let mut cache = PreviewCache::default();
        let spec = PreviewSpec {
            kind: PreviewKind::Vehicle,
            title: "Test car".into(),
            exact_slug: "test_car".into(),
            hash_hex: "0000000000001234".into(),
            badge: String::new(),
            category_slug: String::new(),
            subtitle: String::new(),
        };
        let actual = |cache: &mut PreviewCache| match cache.resolve_with_cards(tmp.path(), &spec) {
            Some(ResolvedPreview::PortraitCard { pixels, .. }) => pixels[0],
            _ => panic!("portrait expected"),
        };
        assert_eq!(actual(&mut cache), 0xff0b1621);
        write_rgba_png(&dir.join("abc.png"), 2, 3, &[255; 24]).unwrap();
        cache.clear();
        assert_eq!(actual(&mut cache), 0xff0b1621);
        fs::write(image, b"not an image").unwrap();
        cache.clear();
        assert_eq!(actual(&mut cache), 0xffffffff);
    }

    #[test]
    fn item_ids_and_shared_thumbnails_are_scoped_by_category() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Cards/weapons");
        let thumbs = tmp.path().join("Previews/weapons");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(&thumbs).unwrap();
        fs::write(
            dir.join("models.txt"),
            "0x00112233=art.webp\n00112234=-\n00112235=../bad.webp\n",
        )
        .unwrap();
        fs::write(thumbs.join("index.txt"), "00112234=shared.webp\n").unwrap();
        webp_file(&dir.join("art.webp"));
        webp_file(&thumbs.join("shared.webp"));
        let mut cache = PreviewCache::default();
        let mut spec = PreviewSpec {
            kind: PreviewKind::Weapon,
            title: "localized".into(),
            exact_slug: "localized".into(),
            hash_hex: "00112233".into(),
            badge: String::new(),
            category_slug: String::new(),
            subtitle: String::new(),
        };
        assert!(matches!(
            cache.resolve_with_cards(tmp.path(), &spec),
            Some(ResolvedPreview::PortraitCard { .. })
        ));
        assert_eq!(cache.cards.models[&PreviewKind::Weapon].len(), 2);
        spec.hash_hex = "00112234".into();
        let Some(ResolvedPreview::Landscape(px)) = cache.resolve_with_cards(tmp.path(), &spec)
        else {
            panic!("thumbnail expected")
        };
        assert_eq!(px.len(), 320 * 180);
        assert_eq!(px[0], 0xff0b1621);
        spec.kind = PreviewKind::Vehicle;
        assert!(cache.resolve_with_cards(tmp.path(), &spec).is_none());
    }
}
