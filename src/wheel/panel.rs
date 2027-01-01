//! Compact L1 candidate preview. Reuse the weapon menu's exact card lookup.
use super::*;

const FLASHER: u32 = 0xCECD_88AB;
const WIDTH: i32 = 648;
const HEIGHT: i32 = 112;
const ART_W: i32 = 164;
const ART_H: i32 = 92;
const GOLD: Rgba = Rgba::new(255, 213, 86, 255);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    Stock,
    Unique,
    Special,
}

impl Mark {
    fn for_card(named: bool, base: Option<&PreviewSpec>) -> Self {
        if named {
            Self::Unique
        } else if base
            .is_some_and(|spec| matches!(spec.category_slug.as_str(), "heavy" | "special"))
        {
            Self::Special
        } else {
            Self::Stock
        }
    }

    // The mark is meaningful even when an exact picture is unavailable.
    fn badge(self) -> Option<&'static str> {
        match self {
            Self::Unique => Some("Unique"),
            Self::Special => Some("Special"),
            Self::Stock => None,
        }
    }
}

// The first 16:9 region of every stock portrait is the photo. Keep the
// original row stride, without copying the lower English stat block.
fn photo(art: ResolvedPreview<'_>) -> Option<(usize, usize, &[u32])> {
    let (w, h, pixels) = match art {
        ResolvedPreview::PortraitCard {
            width,
            height,
            pixels,
        } => {
            let rows = if height > width {
                (width.checked_mul(9)? / 16).min(height)
            } else {
                height
            };
            (width, rows, pixels)
        }
        ResolvedPreview::Landscape(pixels) => (PREVIEW_W, PREVIEW_H, pixels),
    };
    if w == 0 || h == 0 {
        return None;
    }
    Some((w, h, pixels.get(..w.checked_mul(h)?)?))
}

// A named variant shares its model hash with the base gun. Leave its hash
// empty so a generic hash-named PNG cannot outrank the variant index entry.
fn variant_spec(title: &str) -> Option<PreviewSpec> {
    let title = title.trim();
    let exact_slug = crate::previews::slugify(title);
    if exact_slug.is_empty() {
        return None;
    }
    Some(PreviewSpec {
        kind: crate::previews::PreviewKind::Weapon,
        title: title.to_owned(),
        exact_slug,
        hash_hex: String::new(),
        subtitle: String::new(),
        badge: String::new(),
        category_slug: String::new(),
    })
}

impl MenyooRenderer {
    pub(super) fn draw_wheel_hud(
        &mut self,
        title: &str,
        detail: &str,
        hint: &str,
        tone: u8,
        bottom: i32,
    ) {
        // A fixed width keeps the plate still when cycling between short and long model names.
        let tint = match tone {
            1 => Rgba::new(255, 212, 126, 255),
            2 => Rgba::new(100, 237, 175, 255),
            3 => Rgba::new(255, 146, 131, 255),
            _ => Rgba::new(72, 231, 235, 255),
        };
        let center = self.canvas.logical_w() as i32 / 2;
        let width = 516;
        let height = if hint.is_empty() { 78 } else { 108 };
        let x = center - width / 2;
        let y = CANVAS_H as i32 - bottom - height;
        self.canvas
            .draw_soft_shadow(x, y, width, height, 14.0, 0, 3, 8.0, 115);
        self.canvas.fill_rounded_gradient(
            x,
            y,
            width,
            height,
            14.0,
            14.0,
            14.0,
            14.0,
            Rgba::new(10, 33, 41, 240),
            Rgba::new(5, 16, 24, 236),
            false,
        );
        self.canvas.stroke_rounded_rect(
            x,
            y,
            width,
            height,
            14.0,
            14.0,
            14.0,
            14.0,
            1.25,
            Rgba::new(tint.r, tint.g, tint.b, 160),
        );
        for (text, cy, mut size, min_size, bold, fg) in [
            (title, 21, 17, 14, true, tint),
            (detail, 51, 25, 18, true, Rgba::new(248, 253, 255, 255)),
            (hint, 85, 17, 14, false, Rgba::new(201, 220, 230, 255)),
        ] {
            if text.is_empty() {
                continue;
            }
            while size > min_size
                && self.text.measure(text, MenuFont::Arial, size, bold).0 > width - 44
            {
                size -= 1;
            }
            let line = fit_text_ellipsis(
                &mut self.text,
                text,
                MenuFont::Arial,
                size,
                bold,
                width - 44,
            );
            let (w, h) = self.text.measure(&line, MenuFont::Arial, size, bold);
            if cy == 21 {
                let rule = ((width - w) / 2 - 36).min(64);
                if rule > 0 {
                    let c = Rgba::new(tint.r, tint.g, tint.b, 110);
                    self.canvas
                        .fill_rect(center - w / 2 - 12 - rule, y + cy, rule, 1, c);
                    self.canvas
                        .fill_rect(center + w / 2 + 12, y + cy, rule, 1, c);
                }
            }
            self.text.draw(
                &mut self.canvas,
                &line,
                center - w / 2,
                y + cy - h / 2,
                MenuFont::Arial,
                size,
                bold,
                fg,
                None,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_locker_candidate(
        &mut self,
        stuff: &std::path::Path,
        hash: u32,
        variant: Option<&str>,
        title: &str,
        detail: &str,
        hint: &str,
        bottom: i32,
    ) {
        let named = variant.and_then(variant_spec);
        let base = crate::wheel_image::spec(hash);
        let mark = Mark::for_card(named.is_some(), base.as_ref());
        let choices = [named, base];
        for spec in choices.into_iter().flatten() {
            if let Some(art) = self
                .previews
                .resolve_with_cards(stuff, &spec)
                .and_then(photo)
            {
                draw_panel(
                    &mut self.canvas,
                    &mut self.text,
                    Artwork::Photo(art),
                    mark,
                    title,
                    detail,
                    hint,
                    bottom,
                );
                return;
            }
        }
        if hash == FLASHER || mark != Mark::Stock {
            draw_panel(
                &mut self.canvas,
                &mut self.text,
                if hash == FLASHER {
                    Artwork::Flare
                } else {
                    Artwork::Missing
                },
                mark,
                title,
                detail,
                hint,
                bottom,
            );
        } else {
            self.draw_wheel_hud(title, detail, hint, 0, bottom);
        }
    }
}

enum Artwork<'a> {
    Photo((usize, usize, &'a [u32])),
    Flare,
    Missing,
}

// Badge and header share one baseline. Return the badge's measured width
// including a safety gap so a longer slot label never runs under the badge.
fn draw_mark(
    canvas: &mut Canvas,
    text: &mut TextRasterizer,
    mark: Mark,
    right: i32,
    cy: i32,
) -> i32 {
    let Some(label) = mark.badge() else {
        return 0;
    };
    let (w, h) = text.measure(label, MenuFont::Arial, 14, true);
    let width = w + 33;
    let left = right - width;
    let ink = Rgba::new(44, 31, 11, 255);
    canvas.fill_rounded_rect(left, cy - 12, width, 24, 6.0, GOLD);
    let (cx, cy_f) = ((left + 13) as f32, cy as f32);
    let a = (cx - 5.0, cy_f);
    let b = (cx + 5.0, cy_f);
    canvas.fill_triangle(a, b, (cx, cy_f - 6.0), ink);
    canvas.fill_triangle(a, b, (cx, cy_f + 6.0), ink);
    if mark == Mark::Unique {
        canvas.fill_circle(cx, cy_f, 1.7, GOLD);
    }
    text.draw(
        canvas,
        label,
        left + 23,
        cy - h / 2,
        MenuFont::Arial,
        14,
        true,
        ink,
        None,
    );
    width + 12
}

#[allow(clippy::too_many_arguments)]
fn draw_panel(
    canvas: &mut Canvas,
    text: &mut TextRasterizer,
    art: Artwork<'_>,
    mark: Mark,
    title: &str,
    detail: &str,
    hint: &str,
    bottom: i32,
) {
    let x = (canvas.logical_w() as i32 - WIDTH) / 2;
    let y = CANVAS_H as i32 - bottom - HEIGHT;
    let highlighted = mark != Mark::Stock;
    let (upper, lower, edge, frame, caption, name) = if highlighted {
        (
            Rgba::new(40, 35, 24, 249),
            Rgba::new(15, 18, 22, 246),
            Rgba::new(255, 204, 75, 213),
            Rgba::new(255, 213, 102, 169),
            Rgba::new(255, 235, 182, 255),
            GOLD,
        )
    } else {
        (
            Rgba::new(10, 33, 41, 247),
            Rgba::new(5, 16, 24, 243),
            Rgba::new(72, 231, 235, 160),
            Rgba::new(103, 205, 213, 94),
            Rgba::new(72, 231, 235, 255),
            Rgba::new(248, 253, 255, 255),
        )
    };
    canvas.draw_soft_shadow(x, y, WIDTH, HEIGHT, 14.0, 0, 3, 8.0, 115);
    canvas.fill_rounded_gradient(
        x, y, WIDTH, HEIGHT, 14.0, 14.0, 14.0, 14.0, upper, lower, false,
    );
    canvas.stroke_rounded_rect(x, y, WIDTH, HEIGHT, 14.0, 14.0, 14.0, 14.0, 1.25, edge);
    let (ix, iy) = (x + 10, y + 10);
    let has_art = !matches!(art, Artwork::Missing);
    if has_art {
        canvas.fill_rounded_rect(ix, iy, ART_W, ART_H, 7.0, Rgba::new(2, 11, 16, 255));
    }
    if let Artwork::Photo((w, h, pixels)) = art {
        let scale = (ART_W as f32 / w as f32).min(ART_H as f32 / h as f32);
        let dw = (w as f32 * scale).round().max(1.0) as i32;
        let dh = (h as f32 * scale).round().max(1.0) as i32;
        canvas.blit_argb_rounded_scaled(
            ix + (ART_W - dw) / 2,
            iy + (ART_H - dh) / 2,
            dw,
            dh,
            7.0,
            w,
            h,
            pixels,
        );
    } else if let Artwork::Flare = art {
        // The original deck has no matching Flasher card.
        draw_flare_symbol(canvas, ix, iy);
        let (w, h) = text.measure("Illustration", MenuFont::Arial, 13, true);
        text.draw(
            canvas,
            "Illustration",
            ix + (ART_W - w) / 2,
            iy + 78 - h / 2,
            MenuFont::Arial,
            13,
            true,
            Rgba::new(255, 196, 135, 255),
            None,
        );
    }
    if has_art {
        canvas.stroke_rounded_rect(ix, iy, ART_W, ART_H, 7.0, 7.0, 7.0, 7.0, 1.0, frame);
    }
    let tx = if has_art { ix + ART_W + 18 } else { x + 20 };
    let room = x + WIDTH - tx - 16;
    let reserved = draw_mark(canvas, text, mark, tx + room, y + 23);
    for (value, cy, mut size, min_size, bold, color, available) in [
        (title, 23, 17, 14, true, caption, room - reserved),
        (detail, 55, 26, 18, true, name, room),
        (hint, 88, 17, 14, false, Rgba::new(201, 220, 230, 255), room),
    ] {
        if value.is_empty() {
            continue;
        }
        while size > min_size && text.measure(value, MenuFont::Arial, size, bold).0 > available {
            size -= 1;
        }
        let line = fit_text_ellipsis(text, value, MenuFont::Arial, size, bold, available);
        let (_, h) = text.measure(&line, MenuFont::Arial, size, bold);
        text.draw(
            canvas,
            &line,
            tx,
            y + cy - h / 2,
            MenuFont::Arial,
            size,
            bold,
            color,
            None,
        );
    }
}

fn draw_flare_symbol(canvas: &mut Canvas, x: i32, y: i32) {
    let orange = Rgba::new(251, 127, 47, 255);
    let edge = Rgba::new(255, 183, 101, 255);
    let grip = Rgba::new(63, 81, 90, 255);
    canvas.stroke_rounded_rect(x + 63, y + 28, 24, 21, 6.0, 6.0, 6.0, 6.0, 3.0, orange);
    canvas.draw_line(
        (x + 61) as f32,
        (y + 32) as f32,
        (x + 51) as f32,
        (y + 58) as f32,
        20.0,
        orange,
    );
    canvas.draw_line(
        (x + 60) as f32,
        (y + 37) as f32,
        (x + 52) as f32,
        (y + 57) as f32,
        12.0,
        grip,
    );
    canvas.fill_rounded_rect(x + 46, y + 18, 52, 18, 4.0, orange);
    canvas.fill_rounded_rect(x + 69, y + 12, 52, 18, 3.0, orange);
    canvas.fill_rounded_rect(x + 116, y + 10, 8, 22, 2.0, grip);
    canvas.fill_rect(x + 70, y + 14, 45, 3, edge);
    canvas.fill_circle((x + 76) as f32, (y + 28) as f32, 3.0, grip);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_hud_stays_below_native_wheel_and_clears() {
        let _guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut renderer = MenyooRenderer::new();
        let long_label = "Checking parts  ·  ".repeat(20);
        for (w, h, lw) in [(1920, 1080, 1920), (2560, 1440, 1920), (3440, 1440, 2580)] {
            renderer.set_surface_dims(w, h, lw);
            let mut full_height = 0;
            for (tone, title, detail, hint) in [
                (
                    0,
                    "Locker  2 / 12  ·  Long gun",
                    "FF-SR   →   KVGA-12",
                    "← → Choose weapon   ·   Release L1 to confirm",
                ),
                (1, "Swapping weapon", long_label.as_str(), ""),
                (2, "Weapon swapped", "KVGA-12  ·  6 parts retained", ""),
                (3, "Swap cancelled", "Weapon selection changed", ""),
            ] {
                renderer.canvas.clear();
                renderer.draw_wheel_hud(title, detail, hint, tone, 42);
                let r = renderer.canvas.dirty_rect.expect("wheel HUD bounds");
                assert!(r[0] < w / 2 && r[2] > w / 2 && r[2] - r[0] < w / 3);
                assert!(r[1] > h * 4 / 5 && r[3] < h);
                if hint.is_empty() {
                    assert!(r[3] - r[1] < full_height);
                } else {
                    full_height = r[3] - r[1];
                }
                let center = ((r[1] + r[3]) / 2) * w + w / 2;
                assert_ne!(renderer.canvas.pixels[center], 0);
                renderer.canvas.clear_rect(r);
                assert_eq!(renderer.canvas.pixels[center], 0);
            }
        }
        renderer.set_surface_dims(CANVAS_W, CANVAS_H, CANVAS_W);
    }

    #[test]
    fn wheel_mark_follows_verified_variant_or_special_category() {
        for hash in [
            0xD188_2243,
            0xF2FB_85F4,
            0x7115_D13A,
            0x1FEF_3CBD,
            0x9A60_5B86,
            0x9C77_67FE,
            FLASHER,
            0xF591_E1D5,
        ] {
            let spec = crate::wheel_image::spec(hash).unwrap();
            assert_eq!(Mark::for_card(false, Some(&spec)).badge(), Some("Special"));
            assert_eq!(Mark::for_card(true, Some(&spec)).badge(), Some("Unique"));
        }
        for hash in [0xF6F0_83A9, 0x6231_5124, 0xC24E_18BF, 0x29E4_8687] {
            let spec = crate::wheel_image::spec(hash).unwrap();
            assert_eq!(Mark::for_card(false, Some(&spec)), Mark::Stock);
        }
        assert_eq!(Mark::for_card(false, None).badge(), None);
        assert_eq!(Mark::for_card(true, None).badge(), Some("Unique"));
    }

    // Count pixels only in the text column. Yellow weapon art cannot make
    // the assertions pass when the separate badge or name is missing.
    fn gold_pixels(canvas: &Canvas, left: i32, top: i32, width: i32, height: i32) -> usize {
        let x = (canvas.logical_w() as i32 - WIDTH) / 2 + left;
        let y = CANVAS_H as i32 - 42 - HEIGHT + top;
        let mut count = 0;
        for row in canvas.sx(y)..canvas.sx(y + height) {
            let start = row as usize * canvas.phys_w;
            let slice = &canvas.pixels
                [start + canvas.sx(x) as usize..start + canvas.sx(x + width) as usize];
            count += slice
                .iter()
                .filter(|&&px| {
                    let [b, g, r, _] = px.to_le_bytes();
                    r >= 222 && g >= 175 && b <= 135
                })
                .count();
        }
        count
    }

    #[test]
    fn wheel_special_and_unique_badge_and_name_render_on_cards_and_fallback() {
        let _guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let supplied = tempfile::tempdir().unwrap();
        let cards = supplied.path().join("Cards").join("weapons");
        std::fs::create_dir_all(&cards).unwrap();
        for name in ["f6f083a9.png", "7115d13a.png"] {
            crate::previews::write_rgba_png(
                &cards.join(name),
                32,
                51,
                &[0u8, 255, 0, 255].repeat(32 * 51),
            )
            .unwrap();
        }
        let mut renderer = MenyooRenderer::new();
        renderer.set_surface_dims(2560, 1440, 1920);
        for dir in [tmp.path(), supplied.path()] {
            renderer.clear_preview_cache();
            for (label, hash, variant, title, detail, marked) in [
                (
                    "gold-stock",
                    0xF6F0_83A9,
                    None,
                    "9:00 · Sniper  1/44  ·  Auto · Swap first",
                    "FF-50",
                    false,
                ),
                (
                    "gold-unique",
                    0xF6F0_83A9,
                    Some("Island Poacher FF-50"),
                    "9:00 · Sniper  2/44  ·  Auto · Swap first",
                    "Island Poacher FF-50",
                    true,
                ),
                (
                    "gold-special",
                    0x7115_D13A,
                    None,
                    "6:00 · Long gun  14/44  ·  Fill",
                    "GLR40",
                    true,
                ),
                (
                    "gold-flasher",
                    FLASHER,
                    None,
                    "12:00 · Sidearm  12/22  ·  Swap",
                    "Flasher",
                    true,
                ),
                (
                    "stock-again",
                    0xF6F0_83A9,
                    None,
                    "9:00 · Sniper  1/44  ·  Swap",
                    "FF-50",
                    false,
                ),
            ] {
                renderer.canvas.clear();
                renderer.draw_locker_candidate(
                    dir,
                    hash,
                    variant,
                    title,
                    detail,
                    "← → Choose   ·   ↓ Fill   ·   Release L1   ·   ○ Cancel",
                    42,
                );
                let canvas = &renderer.canvas;
                let tx = if dir == tmp.path() && hash != FLASHER {
                    20
                } else {
                    192
                };
                assert_eq!(
                    gold_pixels(canvas, WIDTH - 108, 11, 92, 24) > 350,
                    marked,
                    "{label} badge"
                );
                assert_eq!(
                    gold_pixels(canvas, tx, 40, WIDTH - tx - 18, 30) > 15,
                    marked,
                    "{label} name"
                );
                assert_eq!(canvas.pixels[720 * 2560 + 1280], 0);
            }
        }
        renderer.set_surface_dims(CANVAS_W, CANVAS_H, CANVAS_W);
    }

    #[test]
    fn wheel_named_variant_precedes_the_base_hash_and_falls_back_without_stale_art() {
        let _guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let cards = tmp.path().join("Cards").join("weapons");
        std::fs::create_dir_all(&cards).unwrap();
        std::fs::write(
            cards.join("index.txt"),
            "50_ff_island_poacher=card_poacher.png\n",
        )
        .unwrap();
        for (name, pixel) in [
            ("f6f083a9.png", [0u8, 255, 0, 255]),
            ("card_poacher.png", [255, 0, 0, 255]),
        ] {
            crate::previews::write_rgba_png(&cards.join(name), 32, 51, &pixel.repeat(32 * 51))
                .unwrap();
        }
        let mut renderer = MenyooRenderer::new();
        renderer.set_surface_dims(CANVAS_W, CANVAS_H, CANVAS_W);
        let x = (CANVAS_W as i32 - WIDTH) / 2 + 10 + ART_W / 2;
        let y = CANVAS_H as i32 - 42 - HEIGHT + 10 + ART_H / 2;
        for (variant, expected) in [
            (None, 0x00ff00),
            (Some("Island Poacher FF-50"), 0xff0000),
            (Some("Missing variant"), 0x00ff00),
            (Some("Island Poacher FF-50"), 0xff0000),
            (None, 0x00ff00),
        ] {
            renderer.canvas.clear();
            renderer.draw_locker_candidate(
                tmp.path(),
                0xf6f0_83a9,
                variant,
                "Long gun",
                "FF-50",
                "Swap",
                42,
            );
            let sample = renderer.canvas.pixels[y as usize * CANVAS_W + x as usize];
            assert_eq!(sample & 0xffffff, expected, "{variant:?}");
        }
    }

    #[test]
    fn wheel_candidate_renders_the_chosen_card_at_1440p_and_never_reuses_it_for_missing_art() {
        let _guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let cards = tmp.path().join("Cards").join("weapons");
        std::fs::create_dir_all(&cards).unwrap();
        let mut pixels = [0u8, 255, 0, 255].repeat(32 * 18);
        pixels.extend([255u8, 0, 0, 255].repeat(32 * (51 - 18)));
        crate::previews::write_rgba_png(&cards.join("62315124.png"), 32, 51, &pixels).unwrap();
        let mut renderer = MenyooRenderer::new();
        renderer.set_surface_dims(2560, 1440, 1920);
        for hash in [0x6231_5124, 0, FLASHER, 0x6231_5124] {
            renderer.canvas.clear();
            renderer.draw_locker_candidate(
                tmp.path(),
                hash,
                None,
                "9:00 · Long gun  2 / 28 · Fill",
                "Test",
                "← → Choose   ·   ↓ Mode   ·   Release L1   ·   ○ Cancel",
                42,
            );
            let x = renderer.canvas.sx((1920 - WIDTH) / 2 + 10 + ART_W / 2) as usize;
            for offset in [20, 80] {
                let y = renderer.canvas.sx(CANVAS_H as i32 - 42 - HEIGHT + offset) as usize;
                let pixel = renderer.canvas.pixels[y * 2560 + x] & 0xffffff;
                assert_eq!(pixel == 0x00ff00, hash == 0x6231_5124);
                assert_ne!(pixel, 0xff0000);
            }
            assert_eq!(renderer.canvas.pixels[720 * 2560 + 1280], 0);
        }
        renderer.set_surface_dims(CANVAS_W, CANVAS_H, CANVAS_W);
    }

    #[test]
    fn wheel_photo_uses_only_the_top_of_an_exact_card() {
        let mut pixels = vec![0u32; 360 * 576];
        pixels[360 * 202..].fill(0xffffffff);
        let (w, h, image) = photo(ResolvedPreview::PortraitCard {
            width: 360,
            height: 576,
            pixels: &pixels,
        })
        .unwrap();
        assert_eq!((w, h), (360, 202));
        assert_eq!(image.as_ptr(), pixels.as_ptr());
        assert!(image.iter().all(|&p| p == 0));
        assert!(
            photo(ResolvedPreview::PortraitCard {
                width: 360,
                height: 576,
                pixels: &pixels[..30],
            })
            .is_none()
        );
        assert!(photo(ResolvedPreview::Landscape(&[])).is_none());
    }
}
