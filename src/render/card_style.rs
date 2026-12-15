//! Match preview chrome to the current Menyoo theme. Only known InfoCard
//! templates have a baked UI layer. User artwork is displayed intact.
use super::*;
use crate::config::MenyooConfig;
use crate::previews::{PHOTO_H, PHOTO_W, PreviewKind};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Palette {
    ink: Rgba,
    paper: Rgba,
    accent: Rgba,
    selection: Rgba,
    selected_text: Rgba,
}

fn opaque(c: Rgba) -> Rgba {
    Rgba::new(c.r, c.g, c.b, 255)
}
fn packed(c: Rgba) -> u32 {
    u32::from_be_bytes([255, c.r, c.g, c.b])
}

impl Palette {
    fn from_cfg(cfg: &MenyooConfig) -> Self {
        let paper = mix_rgba(opaque(cfg.bg), Rgba::new(0, 1, 4, 255), 0.65, 255);
        let white = Rgba::new(255, 255, 255, 255);
        let ink = if color_luma(cfg.optiontext) < 125.0 {
            white
        } else {
            opaque(cfg.optiontext)
        };
        let accent = if color_luma(cfg.titlebox) < 80.0 {
            opaque(cfg.accent)
        } else {
            opaque(cfg.titlebox)
        };
        Self {
            ink,
            paper,
            accent,
            selection: opaque(cfg.selectionhi),
            selected_text: opaque(cfg.selectedtext),
        }
    }
}

#[derive(Default)]
pub(super) struct CardStyle {
    // The decoded source lives in PreviewCache. Retain just one prepared panel.
    key: Option<(usize, usize, usize, PreviewKind, Palette)>,
    panel: Vec<u32>,
}

fn blend(a: Rgba, b: Rgba, n: i32, d: i32) -> u32 {
    packed(mix_rgba(a, b, (n as f32 / d as f32).clamp(0., 1.), 255))
}

fn stock_layout(kind: PreviewKind, w: usize, h: usize, p: &[u32]) -> bool {
    let split = match (w, h, kind) {
        (360, 576, _) => 203,
        (720, 1152, PreviewKind::Vehicle) => 478,
        _ => return false,
    };
    p.len() == w * h
        && [8, w / 2, w - 9]
            .iter()
            .all(|&x| p[split * w + x] == 0xff201c19)
        && p[(split + 10) * w + w / 360] == 0xff51473e
}

// Translate the template's antialiased foreground and progress tracks, never
// the photo. The original label and number masks retain their exact coverage.
fn body(px: u32, x: usize, y: usize, pal: Palette, vehicle: bool) -> u32 {
    if px == 0xff201c19 {
        return packed(pal.paper);
    }
    let [_, r, g, _] = px.to_be_bytes();
    let r = i32::from(r);
    let g = i32::from(g);
    if vehicle && ((460..469).contains(&y) || ((514..523).contains(&y) && x < 178)) {
        let track = mix_rgba(pal.paper, pal.ink, 0.18, 255);
        if r < 58 {
            return blend(pal.paper, track, r - 32, 26);
        }
        return blend(track, pal.accent, r - 58, 80);
    }
    if vehicle && y >= 484 && x >= 190 {
        let plate = mix_rgba(pal.paper, pal.accent, 0.12, 255);
        if r < 51 {
            return blend(pal.paper, plate, r - 32, 19);
        }
        return blend(plate, pal.accent, r - 51, 137);
    }
    if !vehicle && ((276..317).contains(&y) || (353..370).contains(&y) || (431..447).contains(&y)) {
        return blend(pal.paper, pal.accent, r - 32, 148);
    }
    if vehicle && (440..456).contains(&y) && r <= 180 && g > 28 {
        return blend(pal.paper, pal.ink, r - 32, 181);
    }
    blend(
        pal.paper,
        pal.ink,
        r - 32,
        if vehicle && (366..410).contains(&y) {
            178
        } else {
            223
        },
    )
}

impl CardStyle {
    fn panel<'a>(
        &'a mut self,
        kind: PreviewKind,
        w: usize,
        h: usize,
        px: &'a [u32],
        pal: Palette,
    ) -> (usize, usize, &'a [u32]) {
        if !stock_layout(kind, w, h, px) {
            self.key = None;
            return (w, h, px);
        }
        let key = (px.as_ptr() as usize, w, h, kind, pal);
        let inset = if w == 720 { 6 } else { 3 };
        let width = w - inset * 2;
        if self.key == Some(key) {
            return (width, self.panel.len() / width, &self.panel);
        }
        self.panel.clear();
        let vehicle = kind == PreviewKind::Vehicle;
        let tall = w == 720;
        let photo_end = if tall { 478 } else { 203 };
        enum Strip {
            Photo,
            MakeAndClass,
            Details,
            LargePrint,
        }
        use Strip::*;
        let mut append = |start: usize, end: usize, mode: Strip| {
            for y in start..end {
                for x in inset..w - inset {
                    let pixel = px[y * w + x];
                    let r = ((pixel >> 16) & 255) as i32;
                    let value = match mode {
                        Photo => {
                            // Extend the studio backdrop into the old rounded corners.
                            let edge = if tall { 44 } else { 22 };
                            if !tall && y >= 12 && y < edge && x >= 349 {
                                px[y * w + 350]
                            } else if y < edge && (x < edge || (x >= w - edge && (tall || y < 12)))
                            {
                                px[y * w + x.clamp(edge, w - 1 - edge)]
                            } else if vehicle
                                && !tall
                                && (269..349).contains(&x)
                                && (12..48).contains(&y)
                                && pixel == 0xff5a5557
                            {
                                0xff202328
                            } else if vehicle
                                && !tall
                                && (14..157).contains(&x)
                                && (165..195).contains(&y)
                                && pixel == 0xff6f6234
                            {
                                packed(mix_rgba(pal.paper, pal.accent, 0.27, 255))
                            } else {
                                pixel
                            }
                        }
                        // The original make and class occupy separate lines. Their
                        // masks have disjoint x ranges in all 599 standard cards.
                        MakeAndClass => {
                            let row = y - start;
                            let tint =
                                mix_rgba(pal.selection, pal.paper, 0.04 + row as f32 * 0.008, 255);
                            let label = if (9..29).contains(&row) {
                                ((px[(row + 218) * w + x] >> 16) & 255) as i32
                            } else {
                                32
                            };
                            let class = if (4..32).contains(&row) {
                                ((px[(row + 250) * w + x] >> 16) & 255) as i32
                            } else {
                                32
                            };
                            if label > 32 {
                                blend(tint, pal.selected_text, label - 32, 223)
                            } else {
                                blend(tint, pal.selected_text, class - 46, 134)
                            }
                        }
                        Details => body(pixel, x, y, pal, vehicle),
                        LargePrint => blend(
                            pal.paper,
                            pal.ink,
                            r - 32,
                            if (610..666).contains(&y) { 223 } else { 170 },
                        ),
                    };
                    self.panel.push(value);
                }
            }
        };
        append(inset, photo_end, Photo);
        if tall {
            append(522, 748, LargePrint)
        } else if vehicle {
            append(0, 36, MakeAndClass);
            let has_text = |lo: usize, hi: usize| {
                px[lo * w..hi * w]
                    .chunks_exact(w)
                    .any(|line| line[10..w - 10].iter().any(|&v| v != 0xff201c19))
            };
            append(290, if has_text(336, 359) { 361 } else { 332 }, Details);
            if has_text(367, 405) {
                append(364, if has_text(387, 405) { 413 } else { 393 }, Details)
            }
            append(422, 546, Details)
        } else {
            append(
                203,
                if px[247 * w..268 * w]
                    .chunks_exact(w)
                    .any(|line| line[10..w - 10].iter().any(|&v| v != 0xff201c19))
                {
                    270
                } else {
                    246
                },
                Details,
            );
            append(272, 400, Details);
            append(417, 498, Details)
        }
        self.key = Some(key);
        (width, self.panel.len() / width, &self.panel)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw(
        &mut self,
        canvas: &mut Canvas,
        text: &mut TextRasterizer,
        cfg: &MenyooConfig,
        spec: &PreviewSpec,
        image: Option<ResolvedPreview<'_>>,
        menu: (i32, i32, i32),
        position: (usize, usize),
    ) {
        let pal = Palette::from_cfg(cfg);
        let mut studio = None;
        let mut badges = None;
        let (sw, sh, pixels, thumb) = match image {
            Some(ResolvedPreview::PortraitCard {
                width,
                height,
                pixels,
                photo,
            }) => {
                let (w, h, p) = self.panel(spec.kind, width, height, pixels, pal);
                if let Some(photo) =
                    photo.filter(|_| stock_layout(spec.kind, width, height, pixels))
                {
                    studio = Some(photo);
                    if width == 360 && spec.kind == PreviewKind::Vehicle {
                        badges = Some(pixels);
                    }
                    let rows = if width == 720 { 478 - 6 } else { 203 - 3 };
                    (w, h - rows, &p[rows * w..], false)
                } else {
                    (w, h, p, false)
                }
            }
            Some(ResolvedPreview::Landscape(p)) => {
                self.key = None;
                (PREVIEW_W, PREVIEW_H, p, true)
            }
            None => {
                self.key = None;
                (0, 0, &[][..], true)
            }
        };
        let scale = if cfg.menu_scale.is_finite() {
            cfg.menu_scale.clamp(0.80, 1.30)
        } else {
            1.0
        };
        let unit = |v: i32| (v as f32 * scale).round() as i32;
        let w = unit(354);
        let header = unit(66);
        let footer = unit(32);
        let factor = (w as f32 / sw.max(1) as f32).min(unit(580) as f32 / sh.max(1) as f32);
        let ih = (sh as f32 * factor).round() as i32;
        let iw = (sw as f32 * factor).round() as i32;
        let label = if thumb { unit(63) } else { 0 };
        let photo_h = if studio.is_some() {
            (w * PHOTO_H as i32 + PHOTO_W as i32 / 2) / PHOTO_W as i32
        } else {
            0
        };
        let height = header + photo_h + ih + footer + label;
        let (x, y) = compute_preview_card_rect_for_width(
            menu.0,
            menu.1,
            menu.2,
            w,
            height,
            cfg.show_instructional,
            canvas.logical_w(),
        );
        let fy = y + height - footer;
        canvas.draw_soft_shadow(x, y, w, height, 0., 0, 5, 10., 145);
        canvas.fill_rect(x, y, w, height, pal.paper);
        canvas.fill_gradient_nav(x, y, w, header, cfg.titlebox, cfg.gradients);
        if cfg.titlebox_globe {
            for row in 0..15 {
                for col in 0..24 {
                    let dx = col as f32 - 11.5;
                    let dy = row as f32 - 7.;
                    let power = (1. - (dx * dx + dy * dy) / 142.).max(0.);
                    if power > 0. {
                        canvas.fill_circle(
                            (x + w) as f32 - (3. + col as f32 * 4.2) * scale,
                            y as f32 + (4. + row as f32 * 4.1) * scale,
                            scale * (0.6 + power * 0.85),
                            Rgba::new(255, 255, 255, (108. * power) as u8),
                        );
                    }
                }
            }
        }
        let title = if spec.kind == PreviewKind::Vehicle {
            "Vehicle Info"
        } else {
            "Weapon Info"
        };
        let font = cfg.font_title;
        let mut size = unit(42);
        while size > unit(17) {
            let (tw, th) = text.measure(title, font, size, true);
            if tw <= w - unit(26) && th < header - unit(6) {
                break;
            }
            size -= 1;
        }
        let (tw, th) = text.measure(title, font, size, true);
        let outline = if color_luma(cfg.titletext) > 145. {
            Rgba::new(0, 0, 0, 250)
        } else {
            Rgba::new(255, 255, 255, 228)
        };
        text.draw(
            canvas,
            title,
            x + (w - tw) / 2,
            y + (header - th) / 2,
            font,
            size,
            true,
            cfg.titletext,
            Some((outline, unit(2))),
        );
        if let Some(p) = studio {
            canvas.blit_argb_rounded_scaled(x, y + header, w, photo_h, 0., PHOTO_W, PHOTO_H, p);
        }
        if ih > 0 {
            canvas.blit_argb_rounded_scaled(
                x + (w - iw) / 2,
                y + header + photo_h,
                iw,
                ih,
                0.,
                sw,
                sh,
                pixels,
            );
        }
        if thumb {
            let ty = y + header + ih;
            for (content, px, center, color) in [
                (&spec.title, unit(22), unit(19), pal.ink),
                (&spec.subtitle, unit(16), unit(45), pal.accent),
            ] {
                let label =
                    fit_text_ellipsis(text, content, cfg.font_options, px, true, w - unit(24));
                let (_, lh) = text.measure(&label, cfg.font_options, px, true);
                text.draw(
                    canvas,
                    &label,
                    x + unit(12),
                    ty + center - lh / 2,
                    cfg.font_options,
                    px,
                    true,
                    color,
                    None,
                );
            }
        }
        canvas.fill_gradient_nav(x, fy, w, footer, cfg.titlebox, cfg.gradients);
        if cfg.thin_line_over_footer {
            canvas.fill_rect(x, fy, w, 1, pal.ink)
        }
        // Match the menu's own contrast choice for both footer controls.
        let footer_ink = if cfg.modern_ui {
            derive_modern_palette(cfg).foot_text
        } else {
            cfg.optioncount
        };
        if let Some(card) = badges {
            draw_card_badges(
                canvas,
                card,
                x + unit(10),
                fy + footer / 2,
                scale,
                footer_ink,
            );
        }
        if position.1 > 1 {
            canvas.draw_scroll_arrows((x + w / 2) as f32, (fy + footer / 2) as f32, footer_ink)
        }
        let count = format!("{} / {}", position.0.min(position.1), position.1);
        let px = unit(16);
        let (cw, ch) = text.measure(&count, MenuFont::Arial, px, true);
        text.draw(
            canvas,
            &count,
            x + w - unit(10) - cw,
            fy + (footer - ch) / 2,
            MenuFont::Arial,
            px,
            true,
            footer_ink,
            None,
        );
    }
}

// Relocate the two label masks from the supplied v4.3.0 card template.
// Keeping them in the free left side of the footer leaves the full photo visible.
fn draw_card_badges(canvas: &mut Canvas, card: &[u32], mut x: i32, cy: i32, scale: f32, ink: Rgba) {
    for (sx, sy, bw, bh, fill) in [
        (277, 21, 64, 15, 0xff5a5557u32),
        (22, 173, 81, 14, 0xff6f6234u32),
    ] {
        if card[sy * 360 + sx] != fill || card[(sy + bh - 1) * 360 + sx + bw - 1] != fill {
            continue;
        }
        let base = (fill >> 16) & 255;
        let w = (bw as f32 * scale).round() as i32;
        let h = (bh as f32 * scale).round() as i32;
        // The footer background has already marked this rectangle as dirty.
        let (left, top, pw, ph) = canvas.scale_rect(x, cy - h / 2, w, h);
        for j in 0..ph {
            let dy = (top + j) as usize;
            if dy >= canvas.phys_h {
                continue;
            }
            let row = (sy + ((2 * j + 1) as usize * bh) / (2 * ph as usize)) * 360 + sx;
            for i in 0..pw {
                let dx = (left + i) as usize;
                if dx >= canvas.phys_w {
                    continue;
                }
                let v = (card[row + ((2 * i + 1) as usize * bw) / (2 * pw as usize)] >> 16) & 255;
                let a = v.saturating_sub(base) * 255 / (255 - base);
                let dst = &mut canvas.pixels[dy * canvas.phys_w + dx];
                *dst = blend_premul(*dst, ink.r, ink.g, ink.b, a as u8);
            }
        }
        x += w + (8. * scale).round() as i32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::previews::write_rgba_png;
    #[test]
    fn panel_preserves_photos_changes_theme_and_skips_custom_art() {
        let mut style = CardStyle::default();
        let cfg = MenyooConfig::default();
        let pal = Palette::from_cfg(&cfg);
        let mut raster = vec![0xff123456; 360 * 576];
        assert_eq!(
            style.panel(PreviewKind::Vehicle, 360, 576, &raster, pal).2,
            raster.as_slice()
        );
        raster[360 * 203..].fill(0xff201c19);
        raster[360 * 213 + 1] = 0xff51473e;
        raster[360 * 460 + 60] = 0xff8a5a44;
        let (w, h, first) = style.panel(PreviewKind::Vehicle, 360, 576, &raster, pal);
        assert_eq!(w, 354);
        assert_eq!(first[w * 99 + 90], 0xff123456);
        assert!(first.contains(&packed(pal.accent)));
        assert_eq!(first.len(), w * h);
        let alt = Palette {
            accent: Rgba::new(200, 50, 55, 255),
            ..pal
        };
        assert!(
            style
                .panel(PreviewKind::Vehicle, 360, 576, &raster, alt)
                .2
                .contains(&packed(alt.accent))
        );
        let (_, _, items) = style.panel(PreviewKind::Weapon, 360, 576, &raster, pal);
        assert_eq!(items[w * 99 + 90], 0xff123456);
        assert!(!items.contains(&0xff201c19));
    }

    #[test]
    #[ignore = "requires local preview pack and output folder"]
    fn export_card_sheet() {
        let mut state = MenyooState::new();
        state.stuff_dir = std::env::var_os("CARD_STUFF").unwrap().into();
        state.cfg = MenyooConfig::load(&state.stuff_dir);
        let out = std::path::PathBuf::from(std::env::var_os("CARD_OUTPUT").unwrap());
        let mut r = MenyooRenderer::new();
        let cases = [
            ("98616824b640027a", "Truffade Thrax", "Super"),
            ("7bc49229355a3150", "Declasse '64 Mamba GT", "Sports"),
            ("585d8e38d55ed8b4", "Maibatsu Iota", "Commercial"),
            ("036fe6fd0a3959a0", "Western Pulsebike", "Bikes & Cycles"),
            (
                "64784d26585b4c19",
                "Freight Container Freight Train",
                "Trains",
            ),
            ("6034e585c058fd02", "'95 Bison 900", "Off-Road"),
        ];
        for (page, group) in cases.chunks(3).enumerate() {
            r.canvas.pixels.fill(0xff101722);
            for (i, (hash, name, category)) in group.iter().enumerate() {
                let spec = PreviewSpec {
                    kind: PreviewKind::Vehicle,
                    title: name.to_string(),
                    subtitle: category.to_string(),
                    badge: category.to_string(),
                    exact_slug: crate::previews::slugify(name),
                    hash_hex: hash.to_string(),
                    category_slug: String::new(),
                };
                r.draw_preview_card(&state, &spec, (i * 380) as i32, 28, 40, (i * 5 + 5, 15));
            }
            let mut buf = Vec::new();
            for line in
                r.canvas
                    .pixels
                    .chunks_exact(CANVAS_W)
                    .take(if page == 0 { 585 } else { 502 })
            {
                for p in &line[34..1200] {
                    let [_, a, b, c] = p.to_be_bytes();
                    buf.extend_from_slice(&[a, b, c, 255]);
                }
            }
            write_rgba_png(
                &out.join(format!("cards-{page}.png")),
                1166,
                if page == 0 { 585 } else { 502 },
                &buf,
            )
            .unwrap();
        }
    }

    #[test]
    #[ignore = "requires a local v4.3.0 card pack"]
    fn check_all_preview_panels() {
        let stuff = std::path::PathBuf::from(std::env::var_os("CARD_STUFF").unwrap());
        let mut cache = PreviewCache::default();
        let mut style = CardStyle::default();
        let pal = Palette::from_cfg(&MenyooConfig::load(&stuff));
        for (kind, count) in [(PreviewKind::Vehicle, 600), (PreviewKind::Weapon, 207)] {
            let mut checked = 0;
            for file in std::fs::read_dir(stuff.join("Cards").join(kind.folder())).unwrap() {
                let path = file.unwrap().path();
                // A stock install uses PNG, while compact packs may replace it with WebP.
                match path.extension().and_then(|ext| ext.to_str()) {
                    Some("webp") => {}
                    Some("png") if !path.with_extension("webp").is_file() => {}
                    _ => continue,
                }
                let spec = PreviewSpec {
                    kind,
                    title: String::new(),
                    subtitle: String::new(),
                    badge: String::new(),
                    exact_slug: path.file_stem().unwrap().to_string_lossy().into_owned(),
                    hash_hex: String::new(),
                    category_slug: String::new(),
                };
                let Some(ResolvedPreview::PortraitCard {
                    width,
                    height,
                    pixels,
                    ..
                }) = cache.resolve_with_cards(&stuff, &spec)
                else {
                    panic!("failed decoding {path:?}")
                };
                assert!(stock_layout(kind, width, height, pixels), "{path:?}");
                let (w, h, out) = style.panel(kind, width, height, pixels, pal);
                assert_eq!(w * h, out.len());
                assert!((338..=530).contains(&(h * 354 / w)), "{path:?}: {w}x{h}");
                let margin = width / 120;
                assert_eq!(
                    out[90 * w + 160],
                    pixels[(90 + margin) * width + 160 + margin]
                );
                assert!(
                    out[(if width == 720 { 472 } else { 200 }) * w..].contains(&packed(pal.ink))
                );
                checked += 1;
            }
            assert_eq!(checked, count);
        }
    }
}
