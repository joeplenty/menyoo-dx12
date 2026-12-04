//! D3D12 swapchain overlay uploader for Menyoo DX12 — Universal DirectX 12 Overlay,
//! plus a standalone interactive Win32 preview window (`menyoo-preview`).

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_TYPELESS, DXGI_FORMAT_B8G8R8A8_UNORM,
    DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, DXGI_FORMAT_R8G8B8A8_TYPELESS, DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, DXGI_FORMAT_R10G10B10A2_TYPELESS,
    DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT,
    DXGI_FORMAT_R16G16B16A16_TYPELESS, DXGI_SAMPLE_DESC,
};

use super::menu::BRIDGE;
use super::render::{CANVAS_H, CANVAS_W};

struct InflightSnap {
    buffer: ID3D12Resource,
    footprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
    path: PathBuf,
    ready_at_frame: u64,
    crop_preview: bool,
    frame: Option<SnapFrame>,
}

/// Where a preview snapshot's subject is, as the camera sees it: the box it fills in camera
/// tangents (`right / forward` and `up / forward` of its corners) and the tangent of half the
/// vertical field of view. The crop is that box with a margin, widened to the card's 16:9.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapFrame {
    pub tx: (f32, f32),
    pub ty: (f32, f32),
    pub tan_half_v: f32,
}

impl SnapFrame {
    /// The crop in pixels of a `w` x `h` picture as `(x0, y0, crop_w, crop_h)`, 16:9 and inside
    /// the picture: the subject's box plus `margin` (a fraction of its height) on every side.
    pub fn crop(&self, w: usize, h: usize, margin: f32) -> Option<(usize, usize, usize, usize)> {
        if w < 16 || h < 16 || !(self.tan_half_v.is_finite() && self.tan_half_v > 0.01) {
            return None;
        }
        let scale = h as f32 * 0.5 / self.tan_half_v;
        let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
        let x0 = cx + self.tx.0.min(self.tx.1) * scale;
        let x1 = cx + self.tx.0.max(self.tx.1) * scale;
        let y0 = cy - self.ty.0.max(self.ty.1) * scale;
        let y1 = cy - self.ty.0.min(self.ty.1) * scale;
        if ![x0, x1, y0, y1].iter().all(|v| v.is_finite()) || x1 <= x0 || y1 <= y0 {
            return None;
        }
        let pad = (y1 - y0) * margin;
        let (mut bw, mut bh) = (x1 - x0 + 2.0 * pad, y1 - y0 + 2.0 * pad);
        let aspect = super::previews::PREVIEW_W as f32 / super::previews::PREVIEW_H as f32;
        if bw / bh < aspect {
            bw = bh * aspect;
        } else {
            bh = bw / aspect;
        }
        // Never larger than the picture, keeping 16:9. (Runs on the present path: no panics,
        // so every bound is kept in order even when rounding puts the box a hair past the edge.)
        let fit = (w as f32 / bw).min(h as f32 / bh).min(1.0);
        let (bw, bh) = ((bw * fit).min(w as f32), (bh * fit).min(h as f32));
        let (mx, my) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
        let left = (mx - bw * 0.5).min(w as f32 - bw).max(0.0);
        let top = (my - bh * 0.5).min(h as f32 - bh).max(0.0);
        let (cw, ch) = ((bw.round() as usize).min(w), (bh.round() as usize).min(h));
        if cw < 16 || ch < 9 {
            return None;
        }
        Some(((left as usize).min(w - cw), (top as usize).min(h - ch), cw, ch))
    }
}

// SAFETY: accessed solely under `SNAP_STATE` mutex on the present path.
unsafe impl Send for InflightSnap {}

struct SnapState {
    requested: Option<(PathBuf, bool, Option<SnapFrame>)>,
    inflight: Option<InflightSnap>,
}

static SNAP_ACTIVE: AtomicBool = AtomicBool::new(false);
static PREVIEW_CACHE_STALE: AtomicBool = AtomicBool::new(false);
static SNAP_STATE: Mutex<SnapState> = Mutex::new(SnapState {
    requested: None,
    inflight: None,
});

/// Queues a one-shot GPU readback of the fully composited swapchain backbuffer
/// (3D title + Post-FX + Menyoo overlay) saved to `path` as a full-resolution PNG.
pub fn request_composited_png(path: PathBuf) {
    let mut g = SNAP_STATE.lock().unwrap_or_else(|e| e.into_inner());
    g.requested = Some((path, false, None));
    SNAP_ACTIVE.store(true, Ordering::Release);
}

/// Queues a one-shot cropped `320x180` live in-game preview PNG snapshot saved into
/// `menyooStuff/Previews/.../*.png`, then invalidates `PreviewCache` immediately!
pub(crate) fn request_preview_snap(path: PathBuf) {
    let mut g = SNAP_STATE.lock().unwrap_or_else(|e| e.into_inner());
    g.requested = Some((path, true, None));
    SNAP_ACTIVE.store(true, Ordering::Release);
}

/// Like `request_preview_snap`, cropped around a subject the camera sees in `frame`.
pub(crate) fn request_preview_snap_framed(path: PathBuf, frame: SnapFrame) {
    let mut g = SNAP_STATE.lock().unwrap_or_else(|e| e.into_inner());
    g.requested = Some((path, true, Some(frame)));
    SNAP_ACTIVE.store(true, Ordering::Release);
}

pub(crate) fn take_preview_cache_stale() -> bool {
    PREVIEW_CACHE_STALE.swap(false, Ordering::AcqRel)
}

pub fn composited_png_pending() -> bool {
    SNAP_ACTIVE.load(Ordering::Acquire)
}

/// Runs only the backbuffer readback state machine (when the menu/HUD itself is hidden).
pub(crate) fn step_composited_snapshot_only(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
) {
    step_composited_snapshot(device, list, back);
}

fn png_chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    png.extend((data.len() as u32).to_be_bytes());
    let start = png.len();
    png.extend(kind);
    png.extend(data);
    let mut crc = !0u32;
    for &b in &png[start..] {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
    }
    png.extend((!crc).to_be_bytes());
}

fn f16_to_srgb_u8(h: u16) -> u8 {
    let sign = (h >> 15) & 1;
    let exp = (h >> 10) & 0x1F;
    let frac = h & 0x3FF;
    let val = if exp == 0 {
        (frac as f32) * (1.0 / 16_777_216.0)
    } else if exp == 31 {
        if frac == 0 { f32::INFINITY } else { 0.0 }
    } else {
        let bits = ((exp as u32 + 112) << 23) | ((frac as u32) << 13);
        f32::from_bits(bits)
    };
    let lin = if sign != 0 || !val.is_finite() {
        0.0
    } else {
        val.clamp(0.0, 1.0)
    };
    let srgb = if lin <= 0.003_130_8 {
        lin * 12.92
    } else {
        1.055 * lin.powf(1.0 / 2.4) - 0.055
    };
    (srgb.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn save_inflight_png(snap: &InflightSnap) {
    let fp = snap.footprint.Footprint;
    let (w, h, pitch) = (fp.Width as usize, fp.Height as usize, fp.RowPitch as usize);
    let mut data = std::ptr::null_mut();
    // SAFETY: `ready_at_frame` waited >=4 presents so the GPU copy is retired.
    unsafe {
        if snap.buffer.Map(0, None, Some(&mut data)).is_err() {
            tracing::warn!(path = %snap.path.display(), "Menyoo composited PNG Map failed");
            return;
        }
        let rows = std::slice::from_raw_parts(data.cast::<u8>(), pitch * h);
        if snap.crop_preview {
            // Crop clean 16:9 center-right 3D viewport (clear of left menu panel) -> 320x180 RGBA PNG!
            let dst_w = super::previews::PREVIEW_W;
            let dst_h = super::previews::PREVIEW_H;
            let (x0, y0, crop_w, crop_h) = match snap.frame.and_then(|f| f.crop(w, h, 0.10)) {
                Some(rect) => rect,
                None => {
                    let crop_w = ((w * 66) / 100).max(16).min(w);
                    let crop_h = ((crop_w * dst_h) / dst_w).max(16).min(h);
                    let crop_w = ((crop_h * dst_w) / dst_h).max(16).min(w);
                    let x0 = ((w * 30) / 100).min(w.saturating_sub(crop_w));
                    let y0 = (h.saturating_sub(crop_h)) / 2;
                    (x0, y0, crop_w, crop_h)
                }
            };
            let mut rgba = vec![0u8; dst_w * dst_h * 4];
            let read_rgb = |sx: usize, sy: usize| -> Option<[u8; 3]> {
                let row = &rows[sy * pitch..];
                match fp.Format {
                    DXGI_FORMAT_B8G8R8A8_UNORM
                    | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB
                    | DXGI_FORMAT_B8G8R8A8_TYPELESS => {
                        let p = &row[sx * 4..sx * 4 + 3];
                        Some([p[2], p[1], p[0]])
                    }
                    DXGI_FORMAT_R8G8B8A8_UNORM
                    | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB
                    | DXGI_FORMAT_R8G8B8A8_TYPELESS => {
                        let p = &row[sx * 4..sx * 4 + 3];
                        Some([p[0], p[1], p[2]])
                    }
                    DXGI_FORMAT_R10G10B10A2_UNORM | DXGI_FORMAT_R10G10B10A2_TYPELESS => {
                        let px = u32::from_le_bytes([
                            row[sx * 4],
                            row[sx * 4 + 1],
                            row[sx * 4 + 2],
                            row[sx * 4 + 3],
                        ]);
                        Some([
                            (((px & 0x3FF) * 255 + 511) / 1023) as u8,
                            ((((px >> 10) & 0x3FF) * 255 + 511) / 1023) as u8,
                            ((((px >> 20) & 0x3FF) * 255 + 511) / 1023) as u8,
                        ])
                    }
                    DXGI_FORMAT_R16G16B16A16_FLOAT | DXGI_FORMAT_R16G16B16A16_TYPELESS => {
                        let o = sx * 8;
                        let r = u16::from_le_bytes([row[o], row[o + 1]]);
                        let g = u16::from_le_bytes([row[o + 2], row[o + 3]]);
                        let b = u16::from_le_bytes([row[o + 4], row[o + 5]]);
                        Some([f16_to_srgb_u8(r), f16_to_srgb_u8(g), f16_to_srgb_u8(b)])
                    }
                    _ => None,
                }
            };
            let mut ok = true;
            // Each destination pixel is the mean of up to 4x4 samples spread over its source
            // block, so a large crop shrinks to the card without aliasing.
            let span = |d: usize, n: usize, len: usize, start: usize| {
                let a = start + (d * len) / n;
                let b = (start + ((d + 1) * len) / n).max(a + 1);
                (a, b)
            };
            'rows: for dy in 0..dst_h {
                let (sy0, sy1) = span(dy, dst_h, crop_h, y0);
                for dx in 0..dst_w {
                    let (sx0, sx1) = span(dx, dst_w, crop_w, x0);
                    let (nx, ny) = ((sx1 - sx0).min(4), (sy1 - sy0).min(4));
                    let mut acc = [0u32; 3];
                    for j in 0..ny {
                        let sy = (sy0 + (j * (sy1 - sy0)) / ny).min(h - 1);
                        for i in 0..nx {
                            let sx = (sx0 + (i * (sx1 - sx0)) / nx).min(w - 1);
                            let Some(px) = read_rgb(sx, sy) else {
                                ok = false;
                                break 'rows;
                            };
                            for c in 0..3 {
                                acc[c] += u32::from(px[c]);
                            }
                        }
                    }
                    let n = (nx * ny) as u32;
                    let idx = (dy * dst_w + dx) * 4;
                    for c in 0..3 {
                        rgba[idx + c] = ((acc[c] + n / 2) / n) as u8;
                    }
                    rgba[idx + 3] = 255;
                }
            }
            snap.buffer.Unmap(0, None);
            if ok {
                if let Err(e) = super::previews::write_rgba_png(
                    &snap.path,
                    dst_w as u32,
                    dst_h as u32,
                    &rgba,
                ) {
                    tracing::warn!(error = %e, path = %snap.path.display(), "Menyoo live preview PNG write failed");
                } else {
                    PREVIEW_CACHE_STALE.store(true, Ordering::Release);
                }
            }
            return;
        }
        let mut raw = Vec::with_capacity((w * 3 + 1) * h);
        for y in 0..h {
            raw.push(0); // PNG filter byte: None
            let row = &rows[y * pitch..];
            match fp.Format {
                DXGI_FORMAT_B8G8R8A8_UNORM
                | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB
                | DXGI_FORMAT_B8G8R8A8_TYPELESS => {
                    for x in 0..w {
                        let p = &row[x * 4..x * 4 + 3];
                        raw.extend_from_slice(&[p[2], p[1], p[0]]);
                    }
                }
                DXGI_FORMAT_R8G8B8A8_UNORM
                | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB
                | DXGI_FORMAT_R8G8B8A8_TYPELESS => {
                    for x in 0..w {
                        raw.extend_from_slice(&row[x * 4..x * 4 + 3]);
                    }
                }
                DXGI_FORMAT_R10G10B10A2_UNORM | DXGI_FORMAT_R10G10B10A2_TYPELESS => {
                    for x in 0..w {
                        let px = u32::from_le_bytes([
                            row[x * 4],
                            row[x * 4 + 1],
                            row[x * 4 + 2],
                            row[x * 4 + 3],
                        ]);
                        let r = (((px & 0x3FF) * 255 + 511) / 1023) as u8;
                        let g = ((((px >> 10) & 0x3FF) * 255 + 511) / 1023) as u8;
                        let b = ((((px >> 20) & 0x3FF) * 255 + 511) / 1023) as u8;
                        raw.extend_from_slice(&[r, g, b]);
                    }
                }
                DXGI_FORMAT_R16G16B16A16_FLOAT | DXGI_FORMAT_R16G16B16A16_TYPELESS => {
                    for x in 0..w {
                        let o = x * 8;
                        let r = u16::from_le_bytes([row[o], row[o + 1]]);
                        let g = u16::from_le_bytes([row[o + 2], row[o + 3]]);
                        let b = u16::from_le_bytes([row[o + 4], row[o + 5]]);
                        raw.extend_from_slice(&[
                            f16_to_srgb_u8(r),
                            f16_to_srgb_u8(g),
                            f16_to_srgb_u8(b),
                        ]);
                    }
                }
                other => {
                    tracing::warn!(format = other.0, "Menyoo composited PNG unsupported format");
                    snap.buffer.Unmap(0, None);
                    return;
                }
            }
        }
        snap.buffer.Unmap(0, None);

        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut hdr = Vec::with_capacity(13);
        hdr.extend((w as u32).to_be_bytes());
        hdr.extend((h as u32).to_be_bytes());
        hdr.extend([8, 2, 0, 0, 0]);
        png_chunk(&mut png, b"IHDR", &hdr);
        let mut comp = vec![0u8; zlib_rs::compress_bound(raw.len())];
        let (idat, _rc) = zlib_rs::compress_slice(&mut comp, &raw, zlib_rs::DeflateConfig::new(1));
        png_chunk(&mut png, b"IDAT", idat);
        png_chunk(&mut png, b"IEND", &[]);
        if let Some(parent) = snap.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(e) = std::fs::write(&snap.path, png) {
            tracing::warn!(error = %e, path = %snap.path.display(), "Menyoo composited PNG write failed");
        }
    }
}

fn step_composited_snapshot(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
) {
    if !SNAP_ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let cur_frame = BRIDGE.frame_count.load(Ordering::Relaxed);
    let mut g = SNAP_STATE.lock().unwrap_or_else(|e| e.into_inner());

    // 1. Finish any retired readback (4+ frames later -> GPU copy guaranteed complete).
    if g.inflight
        .as_ref()
        .is_some_and(|s| cur_frame >= s.ready_at_frame)
    {
        if let Some(done) = g.inflight.take() {
            save_inflight_png(&done);
        }
    }

    // 2. Kick off a newly requested backbuffer readback while `back` is in RENDER_TARGET state!
    if g.inflight.is_none()
        && let Some((path, crop_preview, frame)) = g.requested.take()
    {
        let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
        let mut total = 0u64;
        // SAFETY: `back` is a live swapchain backbuffer in `RENDER_TARGET` state.
        unsafe {
            let desc = back.GetDesc();
            device.GetCopyableFootprints(
                &desc,
                0,
                1,
                0,
                Some(&mut footprint),
                None,
                None,
                Some(&mut total),
            );
            let heap = D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_READBACK,
                ..Default::default()
            };
            let rb_desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: total,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                ..Default::default()
            };
            let mut rb: Option<ID3D12Resource> = None;
            if device
                .CreateCommittedResource(
                    &heap,
                    D3D12_HEAP_FLAG_NONE,
                    &rb_desc,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    None,
                    &mut rb,
                )
                .is_ok()
                && let Some(buffer) = rb
            {
                let mut to_src = barrier(
                    back,
                    D3D12_RESOURCE_STATE_RENDER_TARGET,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                );
                list.ResourceBarrier(std::slice::from_ref(&to_src));
                std::mem::ManuallyDrop::drop(&mut (*to_src.Anonymous.Transition).pResource);

                let mut dst = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::ManuallyDrop::new(Some(buffer.clone())),
                    Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        PlacedFootprint: footprint,
                    },
                };
                let mut src = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::ManuallyDrop::new(Some(back.clone())),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
                };
                list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
                std::mem::ManuallyDrop::drop(&mut dst.pResource);
                std::mem::ManuallyDrop::drop(&mut src.pResource);

                let mut to_rt = barrier(
                    back,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                    D3D12_RESOURCE_STATE_RENDER_TARGET,
                );
                list.ResourceBarrier(std::slice::from_ref(&to_rt));
                std::mem::ManuallyDrop::drop(&mut (*to_rt.Anonymous.Transition).pResource);

                g.inflight = Some(InflightSnap {
                    buffer,
                    footprint,
                    path,
                    ready_at_frame: cur_frame.saturating_add(4),
                    crop_preview,
                    frame,
                });
            }
        }
    }

    if g.requested.is_none() && g.inflight.is_none() {
        SNAP_ACTIVE.store(false, Ordering::Release);
    }
}

#[allow(dead_code)]
fn _keep_path_import(_: &Path) {}

struct GpuSurface {
    device_ptr: usize,
    texture: ID3D12Resource,
    upload: ID3D12Resource,
    mapped: *mut u8,
    row_pitch: u32,
}

// SAFETY: D3D12 resources and persistently mapped upload buffer are accessed only
// under `SURFACE`'s mutex on the present path.
unsafe impl Send for GpuSurface {}

static SURFACE: Mutex<Option<GpuSurface>> = Mutex::new(None);

/// Returns `true` if `GpuSurface` has not yet been created for `device` (e.g. first frame
/// or after a game recreated its DX12 device) so the caller forces a fresh texture upload.
pub(crate) fn surface_needs_upload(device: &ID3D12Device) -> bool {
    let dev_ptr = windows::core::Interface::as_raw(device) as usize;
    let guard = SURFACE.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_ref().is_none_or(|s| s.device_ptr != dev_ptr)
}

impl GpuSurface {
    fn create(device: &ID3D12Device) -> windows::core::Result<Self> {
        let device_ptr = windows::core::Interface::as_raw(device) as usize;
        let row_pitch = ((CANVAS_W as u32 * 4).div_ceil(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT))
            * D3D12_TEXTURE_DATA_PITCH_ALIGNMENT;
        let upload_bytes = u64::from(row_pitch) * CANVAS_H as u64;

        let default_heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            ..Default::default()
        };
        let upload_heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_UPLOAD,
            ..Default::default()
        };
        let tex_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: CANVAS_W as u64,
            Height: CANVAS_H as u32,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_NONE,
            ..Default::default()
        };
        let buf_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: upload_bytes,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_UNKNOWN,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            Flags: D3D12_RESOURCE_FLAG_NONE,
            ..Default::default()
        };

        let mut texture: Option<ID3D12Resource> = None;
        let mut upload: Option<ID3D12Resource> = None;
        let mut mapped: *mut std::ffi::c_void = std::ptr::null_mut();

        // SAFETY: valid D3D12 committed resource creations and persistent upload Map.
        unsafe {
            device.CreateCommittedResource(
                &default_heap,
                D3D12_HEAP_FLAG_NONE,
                &tex_desc,
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                None,
                &mut texture,
            )?;
            device.CreateCommittedResource(
                &upload_heap,
                D3D12_HEAP_FLAG_NONE,
                &buf_desc,
                D3D12_RESOURCE_STATE_GENERIC_READ,
                None,
                &mut upload,
            )?;
            let upload = upload.ok_or_else(windows::core::Error::empty)?;
            let range = D3D12_RANGE { Begin: 0, End: 0 };
            upload.Map(0, Some(&range), Some(&mut mapped))?;
            Ok(Self {
                device_ptr,
                texture: texture.ok_or_else(windows::core::Error::empty)?,
                upload,
                mapped: mapped.cast::<u8>(),
                row_pitch,
            })
        }
    }
}

fn barrier(
    resource: &ID3D12Resource,
    before: D3D12_RESOURCE_STATES,
    after: D3D12_RESOURCE_STATES,
) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                pResource: std::mem::ManuallyDrop::new(Some(resource.clone())),
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: before,
                StateAfter: after,
            }),
        },
    }
}

/// Uploads the Menyoo overlay texture (only when `dirty_pixels` is `Some`) and
/// alpha-blends it over `back` (which MUST already be in `RENDER_TARGET` state)
/// using `crate::d3d12_quad::record_fullscreen_quad`.
pub(crate) fn record_overlay(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    format: DXGI_FORMAT,
    size: (u32, u32),
    dirty_pixels: Option<&[u32]>,
) -> bool {
    let dev_ptr = windows::core::Interface::as_raw(device) as usize;
    let mut guard = SURFACE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.as_ref().is_none_or(|s| s.device_ptr != dev_ptr) {
        *guard = match GpuSurface::create(device) {
            Ok(s) => Some(s),
            Err(e) => {
                static ONCE: std::sync::Once = std::sync::Once::new();
                ONCE.call_once(|| {
                    tracing::warn!(error = %e, "Menyoo GPU overlay surface creation failed");
                });
                return false;
            }
        };
    }
    let Some(s) = guard.as_mut() else {
        return false;
    };

    if let Some(pixels) = dirty_pixels {
        let src_row_bytes = CANVAS_W * 4;
        let dst_pitch = s.row_pitch as usize;
        // SAFETY: persistently mapped upload buffer sized for `row_pitch * CANVAS_H`.
        unsafe {
            let src_bytes = std::slice::from_raw_parts(pixels.as_ptr().cast::<u8>(), pixels.len() * 4);
            for y in 0..CANVAS_H {
                std::ptr::copy_nonoverlapping(
                    src_bytes.as_ptr().add(y * src_row_bytes),
                    s.mapped.add(y * dst_pitch),
                    src_row_bytes,
                );
            }

            let mut to_copy = barrier(
                &s.texture,
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                D3D12_RESOURCE_STATE_COPY_DEST,
            );
            list.ResourceBarrier(std::slice::from_ref(&to_copy));
            std::mem::ManuallyDrop::drop(&mut (*to_copy.Anonymous.Transition).pResource);

            let dst = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::ManuallyDrop::new(Some(s.texture.clone())),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let src = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::ManuallyDrop::new(Some(s.upload.clone())),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            Width: CANVAS_W as u32,
                            Height: CANVAS_H as u32,
                            Depth: 1,
                            RowPitch: s.row_pitch,
                        },
                    },
                },
            };
            list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
            let mut dst = dst;
            let mut src = src;
            std::mem::ManuallyDrop::drop(&mut dst.pResource);
            std::mem::ManuallyDrop::drop(&mut src.pResource);

            let mut to_srv = barrier(
                &s.texture,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            );
            list.ResourceBarrier(std::slice::from_ref(&to_srv));
            std::mem::ManuallyDrop::drop(&mut (*to_srv.Anonymous.Transition).pResource);
        }
    }

    let _ = (format, size);
    let drawn = crate::d3d12_quad::record_fullscreen_quad(
        device,
        list,
        back,
        &s.texture,
        DXGI_FORMAT_B8G8R8A8_UNORM,
    );
    step_composited_snapshot(device, list, back);
    drawn
}

/// Interactive standalone preview window (`menyoo-preview`) to test
/// Menyoo DX12 — Universal DirectX 12 Overlay UI, sounds, themes & controls in 1 second!
pub fn run_interactive_preview() {
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, DIB_RGB_COLORS, EndPaint,
        PAINTSTRUCT, SRCCOPY, StretchDIBits,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, PeekMessageW,
        PostQuitMessage, RegisterClassW, ShowWindow, TranslateMessage, CW_USEDEFAULT, MSG,
        PM_REMOVE, SW_SHOW, WM_DESTROY, WM_MOUSEWHEEL, WM_PAINT, WNDCLASSW, WS_EX_APPWINDOW,
        WS_OVERLAPPEDWINDOW,
    };
    use windows::core::PCWSTR;

    static PREVIEW_BUF: Mutex<Vec<u32>> = Mutex::new(Vec::new());

    unsafe extern "system" fn proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_DESTROY {
            unsafe { PostQuitMessage(0) };
            return LRESULT(0);
        }
        if msg == WM_MOUSEWHEEL {
            let delta = ((wparam.0 >> 16) as u16) as i16;
            super::push_mouse_wheel(i32::from(delta));
            return LRESULT(0);
        }
        if msg == WM_PAINT {
            let mut ps = PAINTSTRUCT::default();
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            if !hdc.is_invalid() {
                let mut rc = RECT::default();
                let _ = unsafe { GetClientRect(hwnd, &mut rc) };
                let buf = PREVIEW_BUF.lock().unwrap_or_else(|e| e.into_inner());
                if buf.len() == CANVAS_W * CANVAS_H {
                    let bmi = BITMAPINFO {
                        bmiHeader: BITMAPINFOHEADER {
                            biSize: size_of::<BITMAPINFOHEADER>() as u32,
                            biWidth: CANVAS_W as i32,
                            biHeight: -(CANVAS_H as i32),
                            biPlanes: 1,
                            biBitCount: 32,
                            biCompression: BI_RGB.0,
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    unsafe {
                        StretchDIBits(
                            hdc,
                            0,
                            0,
                            rc.right - rc.left,
                            rc.bottom - rc.top,
                            0,
                            0,
                            CANVAS_W as i32,
                            CANVAS_H as i32,
                            Some(buf.as_ptr().cast()),
                            &bmi,
                            DIB_RGB_COLORS,
                            SRCCOPY,
                        );
                    }
                }
                let _ = unsafe { EndPaint(hwnd, &ps) };
            }
            return LRESULT(0);
        }
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    super::force_enable_for_preview();
    let class: Vec<u16> = "MenyooDX12Preview\0".encode_utf16().collect();
    let title: Vec<u16> =
        "Menyoo DX12 — Universal DirectX 12 Overlay [Live UI & Sound Preview | F7 = Toggle | Arrows/Enter/Bksp]\0"
            .encode_utf16()
            .collect();

    let hwnd = unsafe {
        let hinst = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_APPWINDOW,
            PCWSTR(class.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1280,
            720,
            None,
            None,
            Some(hinst.into()),
            None,
        ) else {
            return;
        };
        let _ = ShowWindow(hwnd, SW_SHOW);
        hwnd
    };

    let mut msg = MSG::default();
    let mut running = true;
    while running {
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_QUIT {
                    running = false;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if let Some(comp) = super::render_preview_frame() {
            *PREVIEW_BUF.lock().unwrap_or_else(|e| e.into_inner()) = comp;
            unsafe {
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(hwnd), None, false);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
}

#[cfg(test)]
mod snap_frame_tests {
    use super::SnapFrame;

    #[test]
    fn crop_is_16_by_9_around_the_subject_and_inside_the_picture() {
        // A subject in the middle of a 2560x1440 picture, 0.3 of the half-height tall.
        let f = SnapFrame { tx: (-0.05, 0.05), ty: (-0.15, 0.15), tan_half_v: 0.5 };
        let (x, y, w, h) = f.crop(2560, 1440, 0.10).unwrap();
        assert!((w as f32 / h as f32 - 16.0 / 9.0).abs() < 0.02, "{w}x{h}");
        assert!(x + w <= 2560 && y + h <= 1440);
        let (cx, cy) = (x + w / 2, y + h / 2);
        assert!((cx as i32 - 1280).abs() <= 2 && (cy as i32 - 720).abs() <= 2, "{cx},{cy}");
        // Box 432 px tall plus 10% on each side.
        assert!((h as i32 - 518).abs() <= 3, "{h}");

        // Near the edge it is moved inside, not cut.
        let edge = SnapFrame { tx: (0.85, 0.95), ty: (0.2, 0.4), tan_half_v: 0.5 };
        let (x, y, w, h) = edge.crop(2560, 1440, 0.10).unwrap();
        assert!(x + w <= 2560 && y + h <= 1440);

        // Larger than the picture: the whole picture.
        let big = SnapFrame { tx: (-3.0, 3.0), ty: (-2.0, 2.0), tan_half_v: 0.5 };
        assert_eq!(big.crop(2560, 1440, 0.10), Some((0, 0, 2560, 1440)));
        // A box whose fitted size rounds a hair past the picture (it took the game down once).
        for k in 0..2000 {
            let t = 0.9 + k as f32 * 0.0007;
            let f = SnapFrame { tx: (-t * 1.9, t * 1.9), ty: (-t, t), tan_half_v: 0.5 };
            if let Some((x, y, w, h)) = f.crop(2560, 1440, 0.10) {
                assert!(x + w <= 2560 && y + h <= 1440);
            }
        }
        // Nothing to frame.
        assert_eq!(SnapFrame { tx: (0.1, 0.1), ty: (0.0, 0.2), tan_half_v: 0.5 }.crop(2560, 1440, 0.1), None);
    }
}
