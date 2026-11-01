//! DXGI Desktop Duplication source (display capture without Windows 10's yellow
//! capture border, or when the user prefers it).
//!
//! Desktop Duplication hands over the desktop without the mouse cursor; with
//! `draw_cursor` the pointer it reports is blended into each frame here. The
//! output must belong to the adapter the D3D11 device was created on.

#![allow(unsafe_code)]

use windows::core::Interface;
use windows::Win32::Foundation::E_ACCESSDENIED;
use windows::Win32::Graphics::Direct3D11::{
    ID3D11Texture2D, D3D11_BIND_FLAG, D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE,
    D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CPU_ACCESS_WRITE, D3D11_MAPPED_SUBRESOURCE,
    D3D11_MAP_READ_WRITE, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput1, IDXGIOutput5, IDXGIOutputDuplication,
    IDXGIResource, DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_NOT_CURRENTLY_AVAILABLE,
    DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO, DXGI_OUTDUPL_POINTER_SHAPE_INFO,
    DXGI_OUTDUPL_POINTER_SHAPE_TYPE_COLOR, DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MASKED_COLOR,
    DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MONOCHROME,
};
use windows::Win32::Graphics::Gdi::HMONITOR;

use super::d3d::{texture_desc, Gpu};
use super::{FrameSource, Poll};
use crate::error::{AppError, AppResult, ErrorCode};

pub struct DdaSource {
    output: IDXGIOutput1,
    dup: Option<IDXGIOutputDuplication>,
    /// The frame handed to the encoder (with the cursor when it is drawn).
    latest: Option<ID3D11Texture2D>,
    size: (u32, u32),
    consecutive_errors: u32,
    /// Set when the cursor is drawn into frames.
    cursor: Option<Cursor>,
}

/// The pointer as Desktop Duplication last reported it, plus the clean desktop
/// it is drawn onto (the cursor moves without the desktop changing).
#[derive(Default)]
struct Cursor {
    visible: bool,
    /// Top-left corner of the shape, in output pixels.
    pos: (i32, i32),
    shape: Option<Shape>,
    desk: Option<ID3D11Texture2D>,
    /// CPU-readable copy of the area under the cursor, reused while its size fits.
    staging: Option<(ID3D11Texture2D, (u32, u32))>,
}

/// A pointer shape from `GetFramePointerShape`.
struct Shape {
    kind: Kind,
    width: u32,
    /// Drawn height (a monochrome shape stores two masks, so its buffer is twice this).
    height: u32,
    pitch: usize,
    data: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// 1 bpp AND mask over 1 bpp XOR mask.
    Monochrome,
    /// 32 bpp BGRA, alpha-blended.
    Color,
    /// 32 bpp BGR plus a mask in the alpha byte: 0 replaces, 0xFF XORs.
    MaskedColor,
}

impl DdaSource {
    /// `draw_cursor`: blend the mouse pointer into frames (Desktop Duplication
    /// leaves it out).
    pub fn for_monitor(gpu: &Gpu, monitor: HMONITOR, draw_cursor: bool) -> AppResult<Self> {
        let output = unsafe { find_output(monitor)? };
        let desc = unsafe { output.GetDesc()? };
        let r = desc.DesktopCoordinates;
        let mut s = Self {
            output,
            dup: None,
            latest: None,
            size: (
                (r.right - r.left).max(0) as u32,
                (r.bottom - r.top).max(0) as u32,
            ),
            consecutive_errors: 0,
            cursor: draw_cursor.then(Cursor::default),
        };
        s.duplicate(gpu)?;
        Ok(s)
    }

    pub fn initial_size(&self) -> (u32, u32) {
        self.size
    }

    fn duplicate(&mut self, gpu: &Gpu) -> AppResult<()> {
        let dup = unsafe {
            match self.output.cast::<IDXGIOutput5>() {
                Ok(o5) => o5
                    .DuplicateOutput1(&gpu.device, 0, &[DXGI_FORMAT_B8G8R8A8_UNORM])
                    .or_else(|_| self.output.DuplicateOutput(&gpu.device)),
                Err(_) => self.output.DuplicateOutput(&gpu.device),
            }
        };
        match dup {
            Ok(d) => {
                self.dup = Some(d);
                Ok(())
            }
            Err(e)
                if e.code() == E_ACCESSDENIED || e.code() == DXGI_ERROR_NOT_CURRENTLY_AVAILABLE =>
            {
                // Secure desktop (UAC/lock screen) or too many duplications: retry later.
                self.dup = None;
                Ok(())
            }
            Err(e) => Err(AppError::new(
                ErrorCode::Capture,
                format!("Desktop Duplication failed: {}", e.message()),
            )),
        }
    }
}

unsafe fn find_output(monitor: HMONITOR) -> AppResult<IDXGIOutput1> {
    let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
    let mut i = 0;
    while let Ok(adapter) = factory.EnumAdapters1(i) {
        let mut j = 0;
        while let Ok(output) = adapter.EnumOutputs(j) {
            if output
                .GetDesc()
                .map(|d| d.Monitor == monitor)
                .unwrap_or(false)
            {
                return Ok(output.cast()?);
            }
            j += 1;
        }
        i += 1;
    }
    Err(AppError::new(
        ErrorCode::Capture,
        "display output not found",
    ))
}

/// A texture in `slot` with `like`'s size and format, (re)created when it differs.
fn matching_texture<'a>(
    gpu: &Gpu,
    slot: &'a mut Option<ID3D11Texture2D>,
    like: &ID3D11Texture2D,
) -> AppResult<&'a ID3D11Texture2D> {
    let d = texture_desc(like);
    let fits = slot.as_ref().is_some_and(|t| {
        let td = texture_desc(t);
        td.Width == d.Width && td.Height == d.Height && td.Format == d.Format
    });
    if !fits {
        *slot = Some(gpu.texture(
            d.Width,
            d.Height,
            d.Format,
            D3D11_USAGE_DEFAULT,
            D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE,
            Default::default(),
        )?);
    }
    Ok(slot.as_ref().expect("just set"))
}

/// Copies the acquired desktop into `dst`; returns its size.
fn copy_frame(
    gpu: &Gpu,
    res: &IDXGIResource,
    dst: &mut Option<ID3D11Texture2D>,
) -> AppResult<(u32, u32)> {
    let tex: ID3D11Texture2D = res.cast()?;
    let target = matching_texture(gpu, dst, &tex)?;
    unsafe { gpu.context.CopyResource(target, &tex) };
    let d = texture_desc(&tex);
    Ok((d.Width, d.Height))
}

impl Cursor {
    /// Takes the pointer position and shape from this frame's info; true when
    /// either changed. Must run before `ReleaseFrame`.
    fn update(&mut self, dup: &IDXGIOutputDuplication, info: &DXGI_OUTDUPL_FRAME_INFO) -> bool {
        let mut changed = false;
        if info.LastMouseUpdateTime != 0 {
            let p = info.PointerPosition;
            let visible = p.Visible.as_bool();
            let pos = (p.Position.x, p.Position.y);
            changed = visible != self.visible || (visible && pos != self.pos);
            self.visible = visible;
            self.pos = pos;
        }
        if info.PointerShapeBufferSize > 0 {
            match read_shape(dup, info.PointerShapeBufferSize) {
                Ok(s) => {
                    self.shape = s;
                    changed = true;
                }
                Err(e) => tracing::debug!("pointer shape unavailable: {}", e.message),
            }
        }
        changed
    }

    /// Blends the pointer into `frame` (B8G8R8A8): the area under it is copied
    /// to a small CPU texture, blended there and copied back.
    fn draw(&mut self, gpu: &Gpu, frame: &ID3D11Texture2D) -> AppResult<()> {
        let Some(shape) = self.shape.as_ref().filter(|_| self.visible) else {
            return Ok(());
        };
        let fd = texture_desc(frame);
        if fd.Format != DXGI_FORMAT_B8G8R8A8_UNORM {
            return Ok(());
        }
        let Some(area) = clip(self.pos, (shape.width, shape.height), (fd.Width, fd.Height)) else {
            return Ok(());
        };
        let (w, h) = (area.w, area.h);
        let fits = self
            .staging
            .as_ref()
            .is_some_and(|(_, (sw, sh))| *sw >= w && *sh >= h);
        if !fits {
            // Room for the whole shape, so moving along an edge doesn't re-create it.
            let (sw, sh) = (w.max(shape.width), h.max(shape.height));
            let tex = gpu.texture(
                sw,
                sh,
                DXGI_FORMAT_B8G8R8A8_UNORM,
                D3D11_USAGE_STAGING,
                D3D11_BIND_FLAG(0),
                D3D11_CPU_ACCESS_READ | D3D11_CPU_ACCESS_WRITE,
            )?;
            self.staging = Some((tex, (sw, sh)));
        }
        let staging = &self.staging.as_ref().expect("just set").0;
        let under = D3D11_BOX {
            left: area.x,
            top: area.y,
            front: 0,
            right: area.x + w,
            bottom: area.y + h,
            back: 1,
        };
        let back = D3D11_BOX {
            left: 0,
            top: 0,
            front: 0,
            right: w,
            bottom: h,
            back: 1,
        };
        unsafe {
            let ctx = &gpu.context;
            ctx.CopySubresourceRegion(staging, 0, 0, 0, 0, frame, 0, Some(&under));
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            ctx.Map(staging, 0, D3D11_MAP_READ_WRITE, 0, Some(&mut map))?;
            let pitch = map.RowPitch as usize;
            // SAFETY: the mapped staging texture holds at least `h` rows of `pitch` bytes.
            let pixels = std::slice::from_raw_parts_mut(map.pData.cast::<u8>(), pitch * h as usize);
            blend(shape, (area.sx, area.sy), pixels, pitch, (w, h));
            ctx.Unmap(staging, 0);
            ctx.CopySubresourceRegion(frame, 0, area.x, area.y, 0, staging, 0, Some(&back));
        }
        Ok(())
    }
}

fn read_shape(dup: &IDXGIOutputDuplication, size: u32) -> AppResult<Option<Shape>> {
    let mut data = vec![0u8; size as usize];
    let mut needed = 0u32;
    let mut info = DXGI_OUTDUPL_POINTER_SHAPE_INFO::default();
    unsafe {
        dup.GetFramePointerShape(size, data.as_mut_ptr().cast(), &mut needed, &mut info)?;
    }
    data.truncate(needed as usize);
    let kind = match info.Type as i32 {
        t if t == DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MONOCHROME.0 => Kind::Monochrome,
        t if t == DXGI_OUTDUPL_POINTER_SHAPE_TYPE_COLOR.0 => Kind::Color,
        t if t == DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MASKED_COLOR.0 => Kind::MaskedColor,
        _ => return Ok(None),
    };
    let height = if kind == Kind::Monochrome {
        info.Height / 2
    } else {
        info.Height
    };
    let shape = Shape {
        kind,
        width: info.Width,
        height,
        pitch: info.Pitch as usize,
        data,
    };
    Ok(shape.is_complete().then_some(shape))
}

impl Shape {
    /// Whether `data` holds every row the size and pitch promise.
    fn is_complete(&self) -> bool {
        let rows = if self.kind == Kind::Monochrome {
            self.height * 2
        } else {
            self.height
        };
        let row_bytes = match self.kind {
            Kind::Monochrome => (self.width as usize).div_ceil(8),
            _ => self.width as usize * 4,
        };
        self.width > 0
            && self.height > 0
            && self.pitch >= row_bytes
            && self.data.len() >= self.pitch * rows as usize
    }
}

/// The visible part of a shape at `pos`: where it lands in the frame (`x`, `y`),
/// its size, and the shape pixel it starts at (`sx`, `sy`).
#[derive(Debug, PartialEq, Eq)]
struct Area {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    sx: u32,
    sy: u32,
}

fn clip(pos: (i32, i32), shape: (u32, u32), frame: (u32, u32)) -> Option<Area> {
    let span = |p: i32, len: u32, max: u32| -> Option<(u32, u32, u32)> {
        let start = i64::from(p).max(0);
        let end = (i64::from(p) + i64::from(len)).min(i64::from(max));
        (end > start).then(|| {
            (
                start as u32,
                (end - start) as u32,
                (start - i64::from(p)) as u32,
            )
        })
    };
    let (x, w, sx) = span(pos.0, shape.0, frame.0)?;
    let (y, h, sy) = span(pos.1, shape.1, frame.1)?;
    Some(Area { x, y, w, h, sx, sy })
}

/// Draws `shape` (from shape pixel `from`) over `size` BGRA pixels, rows `pitch`
/// bytes apart, the way Windows draws each pointer type.
fn blend(shape: &Shape, from: (u32, u32), dst: &mut [u8], pitch: usize, size: (u32, u32)) {
    for row in 0..size.1 as usize {
        let sy = from.1 as usize + row;
        for col in 0..size.0 as usize {
            let sx = from.0 as usize + col;
            let d = &mut dst[row * pitch + col * 4..][..4];
            match shape.kind {
                Kind::Monochrome => {
                    let bit =
                        |y: usize| shape.data[y * shape.pitch + sx / 8] & (0x80 >> (sx % 8)) != 0;
                    let and = bit(sy);
                    let xor = bit(sy + shape.height as usize);
                    for c in &mut d[..3] {
                        *c = if and { *c } else { 0 } ^ if xor { 0xFF } else { 0 };
                    }
                }
                Kind::Color => {
                    let s = &shape.data[sy * shape.pitch + sx * 4..][..4];
                    let a = u16::from(s[3]);
                    for i in 0..3 {
                        d[i] =
                            ((u16::from(s[i]) * a + u16::from(d[i]) * (255 - a) + 127) / 255) as u8;
                    }
                }
                Kind::MaskedColor => {
                    let s = &shape.data[sy * shape.pitch + sx * 4..][..4];
                    for i in 0..3 {
                        d[i] = if s[3] == 0 { s[i] } else { d[i] ^ s[i] };
                    }
                }
            }
            d[3] = 0xFF;
        }
    }
}

impl FrameSource for DdaSource {
    fn poll(&mut self, gpu: &Gpu) -> AppResult<Poll> {
        if self.dup.is_none() {
            self.duplicate(gpu)?;
            if self.dup.is_none() {
                return Ok(Poll::Same);
            }
        }
        let dup = self.dup.as_ref().expect("checked");
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut res: Option<IDXGIResource> = None;
        match unsafe { dup.AcquireNextFrame(0, &mut info, &mut res) } {
            Ok(()) => {
                self.consecutive_errors = 0;
                // Pointer moves and shape changes (read before the frame is released).
                let pointer_changed = match self.cursor.as_mut() {
                    Some(c) => c.update(dup, &info),
                    None => false,
                };
                let mut new_frame = false;
                let mut copied = Ok(());
                if info.LastPresentTime != 0 {
                    if let Some(res) = res {
                        // With a cursor, the clean desktop is kept apart from the frame.
                        let dst = match self.cursor.as_mut() {
                            Some(c) => &mut c.desk,
                            None => &mut self.latest,
                        };
                        copied = copy_frame(gpu, &res, dst).map(|size| {
                            self.size = size;
                            new_frame = true;
                        });
                    }
                }
                unsafe {
                    let _ = dup.ReleaseFrame();
                }
                copied?;
                if let Some(c) = self.cursor.as_mut() {
                    if new_frame || pointer_changed {
                        if let Some(desk) = c.desk.as_ref() {
                            let latest = matching_texture(gpu, &mut self.latest, desk)?;
                            unsafe { gpu.context.CopyResource(latest, desk) };
                            if let Err(e) = c.draw(gpu, latest) {
                                tracing::debug!("cursor not drawn: {}", e.message);
                            }
                            return Ok(Poll::New);
                        }
                    }
                    return Ok(Poll::Same);
                }
                Ok(if new_frame { Poll::New } else { Poll::Same })
            }
            Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => Ok(Poll::Same),
            Err(e) if e.code() == DXGI_ERROR_ACCESS_LOST => {
                // Mode change, fullscreen switch or secure desktop: re-create next poll.
                self.dup = None;
                Ok(Poll::Same)
            }
            Err(e) => {
                self.dup = None;
                self.consecutive_errors += 1;
                if self.consecutive_errors > 120 {
                    Ok(Poll::Lost(format!(
                        "Desktop Duplication stopped: {}",
                        e.message()
                    )))
                } else {
                    Ok(Poll::Same)
                }
            }
        }
    }

    fn texture(&self) -> Option<&ID3D11Texture2D> {
        self.latest.as_ref()
    }

    fn content_size(&self) -> (u32, u32) {
        self.size
    }

    fn api(&self) -> &'static str {
        "DXGI Desktop Duplication"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bgra(px: [u8; 4], n: usize) -> Vec<u8> {
        px.repeat(n)
    }

    #[test]
    fn clip_keeps_the_part_inside_the_frame() {
        let a = clip((10, 20), (32, 32), (1920, 1080)).unwrap();
        assert_eq!(
            a,
            Area {
                x: 10,
                y: 20,
                w: 32,
                h: 32,
                sx: 0,
                sy: 0
            }
        );
        // Past the top-left corner: starts inside the shape.
        let a = clip((-5, -8), (32, 32), (1920, 1080)).unwrap();
        assert_eq!(
            a,
            Area {
                x: 0,
                y: 0,
                w: 27,
                h: 24,
                sx: 5,
                sy: 8
            }
        );
        // Past the bottom-right corner.
        let a = clip((1910, 1070), (32, 32), (1920, 1080)).unwrap();
        assert_eq!((a.w, a.h, a.sx, a.sy), (10, 10, 0, 0));
        assert!(clip((1920, 0), (32, 32), (1920, 1080)).is_none());
        assert!(clip((-32, 0), (32, 32), (1920, 1080)).is_none());
    }

    #[test]
    fn color_pointer_is_alpha_blended() {
        // 2x1: opaque red, then transparent.
        let shape = Shape {
            kind: Kind::Color,
            width: 2,
            height: 1,
            pitch: 8,
            data: vec![0, 0, 255, 255, 0, 255, 0, 0],
        };
        let mut dst = bgra([200, 100, 50, 0], 2);
        blend(&shape, (0, 0), &mut dst, 8, (2, 1));
        assert_eq!(dst, vec![0, 0, 255, 255, 200, 100, 50, 255]);
    }

    #[test]
    fn masked_pointer_replaces_or_inverts() {
        // Mask 0 replaces with the shape color; mask 0xFF XORs it (white inverts).
        let shape = Shape {
            kind: Kind::MaskedColor,
            width: 2,
            height: 1,
            pitch: 8,
            data: vec![1, 2, 3, 0, 255, 255, 255, 255],
        };
        let mut dst = bgra([10, 20, 30, 255], 2);
        blend(&shape, (0, 0), &mut dst, 8, (2, 1));
        assert_eq!(dst, vec![1, 2, 3, 255, 245, 235, 225, 255]);
    }

    #[test]
    fn monochrome_pointer_uses_and_then_xor_mask() {
        // 4x1 pixels; AND row then XOR row, one byte each (pitch 1).
        // px0: AND 0 XOR 0 -> black; px1: AND 0 XOR 1 -> white;
        // px2: AND 1 XOR 0 -> unchanged; px3: AND 1 XOR 1 -> inverted.
        let shape = Shape {
            kind: Kind::Monochrome,
            width: 4,
            height: 1,
            pitch: 1,
            data: vec![0b0011_0000, 0b0101_0000],
        };
        assert!(shape.is_complete());
        let mut dst = bgra([10, 20, 30, 255], 4);
        blend(&shape, (0, 0), &mut dst, 16, (4, 1));
        assert_eq!(
            dst,
            vec![0, 0, 0, 255, 255, 255, 255, 255, 10, 20, 30, 255, 245, 235, 225, 255]
        );
    }

    #[test]
    fn blend_starts_inside_a_clipped_shape_and_respects_pitch() {
        // 2x2 color shape, drawn from shape pixel (1, 1) into a 1x1 area whose
        // rows are padded to 16 bytes.
        let shape = Shape {
            kind: Kind::Color,
            width: 2,
            height: 2,
            pitch: 8,
            data: vec![0; 12].into_iter().chain([9, 8, 7, 255]).collect(),
        };
        let mut dst = vec![1u8; 16];
        blend(&shape, (1, 1), &mut dst, 16, (1, 1));
        assert_eq!(&dst[..4], &[9, 8, 7, 255]);
        assert_eq!(&dst[4..], &[1; 12]);
    }

    #[test]
    fn truncated_shape_is_rejected() {
        let shape = Shape {
            kind: Kind::Color,
            width: 32,
            height: 32,
            pitch: 128,
            data: vec![0; 100],
        };
        assert!(!shape.is_complete());
    }
}
