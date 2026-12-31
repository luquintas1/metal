//! What the screen shows, for `record.rs`, without it ever leaving the graphics card: Windows hands
//! over its own picture of a monitor (the duplication of DXGI) and tells what has changed in it, the
//! part that matters is copied, the mouse is drawn over it, and the video processor of the card
//! makes of it what the encoder wants.
//!
//! Windows.Graphics.Capture would draw the mouse by itself, but in Windows 10 it also draws a yellow
//! line around the screen that can't be turned off.
use crate::still;
use std::mem::ManuallyDrop;
use windows::Win32::Foundation::{E_FAIL, HMODULE, RECT};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, PCSTR, Result, s};

/// The encoders of the graphics cards go no further with H.264
const MOST: i32 = 4096;
/// And some take nothing smaller
const LEAST: i32 = 160;

/// What can be recorded of what was asked: on one monitor, the one with most of it, and with even
/// sides, as the video needs
pub fn fit(area: &RECT, screens: &[RECT]) -> Option<RECT> {
    let room = |r: &RECT| if still::empty(r) { 0 } else { let (w, h) = still::size(r); w as i64 * h as i64 };
    let screen = screens.iter().max_by_key(|s| room(&still::common(area, s)))?;
    let part = still::common(area, screen);
    if still::empty(&part) {
        return None;
    }
    let side = |from: i32, to: i32, first: i32, last: i32| {
        let long = (to - from).max(LEAST).min(last - first) & !1;
        let from = from.min(last - long);
        (from, from + long)
    };
    let (left, right) = side(part.left, part.right, screen.left, screen.right);
    let (top, bottom) = side(part.top, part.bottom, screen.top, screen.bottom);
    Some(RECT { left, top, right, bottom })
}

/// Of the video. The same as the area, but for the biggest monitors
pub fn video_size(area: &RECT) -> (u32, u32) {
    let (wide, tall) = still::size(area);
    let by = (MOST as f64 / wide.max(tall) as f64).min(1.0);
    let side = |n: i32| ((n as f64 * by).round() as u32 & !1).max(2);
    (side(wide), side(tall))
}

/// Where the pixel of the monitor at `x`, `y` is in the picture that Windows gives, which is never
/// turned: its place, and how it moves with each step to the right and down
fn turned(how: DXGI_MODE_ROTATION, (x, y): (f32, f32), (wide, tall): (f32, f32)) -> [f32; 6] {
    match how {
        DXGI_MODE_ROTATION_ROTATE90 => [y, tall - x, 0.0, -1.0, 1.0, 0.0],
        DXGI_MODE_ROTATION_ROTATE180 => [wide - x, tall - y, -1.0, 0.0, 0.0, -1.0],
        DXGI_MODE_ROTATION_ROTATE270 => [wide - y, x, 0.0, 1.0, -1.0, 0.0],
        _ => [x, y, 1.0, 0.0, 0.0, 1.0],
    }
}

// ---- The mouse ----

/// How the mouse looks: what is painted over the screen, with the colors already multiplied by
/// alpha, and where the screen is inverted, if anywhere
#[derive(Debug, PartialEq)]
struct Shape {
    wide: u32,
    tall: u32,
    paint: Vec<u8>,
    invert: Option<Vec<u8>>,
}

fn shape(about: &DXGI_OUTDUPL_POINTER_SHAPE_INFO, bytes: &[u8]) -> Option<Shape> {
    let (wide, pitch) = (about.Width as usize, about.Pitch as usize);
    let single = about.Type == DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MONOCHROME.0 as u32;
    // Its two masks are one over the other
    let tall = about.Height as usize / if single { 2 } else { 1 };
    if wide == 0 || tall == 0 || bytes.len() < pitch * about.Height as usize || pitch < if single { wide.div_ceil(8) } else { wide * 4 } {
        return None;
    }
    let (mut paint, mut invert) = (vec![0u8; wide * tall * 4], vec![0u8; wide * tall * 4]);
    for i in 0..wide * tall {
        let (x, y) = (i % wide, i / wide);
        let (paint, invert) = (&mut paint[i * 4..i * 4 + 4], &mut invert[i * 4..i * 4 + 4]);
        if single {
            let bit = |line: usize| bytes[line * pitch + x / 8] >> (7 - x % 8) & 1 == 1;
            match (bit(y), bit(y + tall)) {
                (false, white) => paint.copy_from_slice(&[if white { 255 } else { 0 }, if white { 255 } else { 0 }, if white { 255 } else { 0 }, 255]),
                (true, true) => invert.fill(255),
                (true, false) => {}
            }
            continue;
        }
        let p = &bytes[y * pitch + x * 4..][..4];
        if about.Type == DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MASKED_COLOR.0 as u32 {
            if p[3] == 0 {
                paint.copy_from_slice(&[p[0], p[1], p[2], 255]);
            } else {
                invert.copy_from_slice(p);
            }
        } else {
            let by = |c: u8| (c as u32 * p[3] as u32 / 255) as u8;
            paint.copy_from_slice(&[by(p[0]), by(p[1]), by(p[2]), p[3]]);
        }
    }
    let inverts = invert.chunks_exact(4).any(|p| p[..3] != [0, 0, 0]);
    Some(Shape { wide: wide as u32, tall: tall as u32, paint, invert: inverts.then_some(invert) })
}

#[derive(Default)]
struct Mouse {
    shown: bool,
    /// Its corner, on the monitor
    at: (i32, i32),
    size: (i32, i32),
    paint: Option<ID3D11ShaderResourceView>,
    invert: Option<ID3D11ShaderResourceView>,
}

impl Mouse {
    /// Where it covers something of the area. Both on the monitor
    fn over(&self, area: &RECT) -> Option<RECT> {
        let r = RECT { left: self.at.0, top: self.at.1, right: self.at.0 + self.size.0, bottom: self.at.1 + self.size.1 };
        (self.shown && self.paint.is_some() && !still::empty(&still::common(&r, area))).then_some(r)
    }
}

// ---- The graphics card ----

/// One triangle over the whole viewport. Each pixel is taken as it is, from the place `turned` says
const SHADER: &str = "
cbuffer About : register(b0) { float2 corner; float2 from; float2 right; float2 down; };
Texture2D<float4> picture : register(t0);
float4 vertex(uint n : SV_VertexID) : SV_Position { return float4(n == 1 ? 3 : -1, n == 2 ? -3 : 1, 0, 1); }
float4 pixel(float4 at : SV_Position) : SV_Target {
    float2 p = at.xy - corner;
    return picture.Load(int3(floor(from + p.x * right + p.y * down), 0));
}";

fn compile(entry: PCSTR, target: PCSTR) -> Result<Vec<u8>> {
    let mut code: Option<ID3DBlob> = None;
    unsafe {
        D3DCompile(SHADER.as_ptr() as _, SHADER.len(), None, None, None, entry, target, 0, 0, &mut code, None)?;
        let code = code.ok_or(E_FAIL)?;
        Ok(std::slice::from_raw_parts(code.GetBufferPointer() as *const u8, code.GetBufferSize()).to_vec())
    }
}

/// For the functions that give what they make by a pointer
fn made<T>(make: impl FnOnce(&mut Option<T>) -> Result<()>) -> Result<T> {
    let mut out = None;
    make(&mut out)?;
    out.ok_or(E_FAIL.into())
}

/// A picture that is drawn on, and that the video processor reads
struct Canvas {
    texture: ID3D11Texture2D,
    target: ID3D11RenderTargetView,
    input: ID3D11VideoProcessorInputView,
}

struct Pen {
    vertex: ID3D11VertexShader,
    pixel: ID3D11PixelShader,
    about: ID3D11Buffer,
    /// Over what is there: as it is, painted, and inverted
    copy: ID3D11BlendState,
    paint: ID3D11BlendState,
    invert: ID3D11BlendState,
}

impl Pen {
    fn new(device: &ID3D11Device) -> Result<Pen> {
        let blend = |on: bool, from: D3D11_BLEND, to: D3D11_BLEND| {
            let mut about = D3D11_BLEND_DESC::default();
            about.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: on.into(), SrcBlend: from, DestBlend: to, BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE, DestBlendAlpha: D3D11_BLEND_ZERO, BlendOpAlpha: D3D11_BLEND_OP_ADD,
                // The alpha stays the one it was cleared with: nothing of the video is transparent
                RenderTargetWriteMask: (D3D11_COLOR_WRITE_ENABLE_RED.0 | D3D11_COLOR_WRITE_ENABLE_GREEN.0 | D3D11_COLOR_WRITE_ENABLE_BLUE.0) as u8,
            };
            made(|out| unsafe { device.CreateBlendState(&about, Some(out)) })
        };
        let about = D3D11_BUFFER_DESC { ByteWidth: 32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() };
        let (vertex, pixel) = (compile(s!("vertex"), s!("vs_4_0"))?, compile(s!("pixel"), s!("ps_4_0"))?);
        Ok(Pen {
            vertex: made(|out| unsafe { device.CreateVertexShader(&vertex, None, Some(out)) })?,
            pixel: made(|out| unsafe { device.CreatePixelShader(&pixel, None, Some(out)) })?,
            about: made(|out| unsafe { device.CreateBuffer(&about, None, Some(out)) })?,
            copy: blend(false, D3D11_BLEND_ONE, D3D11_BLEND_ZERO)?,
            paint: blend(true, D3D11_BLEND_ONE, D3D11_BLEND_INV_SRC_ALPHA)?,
            invert: blend(true, D3D11_BLEND_INV_DEST_COLOR, D3D11_BLEND_INV_SRC_COLOR)?,
        })
    }

    /// Draws `from` on this part of `to`
    fn draw(&self, context: &ID3D11DeviceContext, to: &Canvas, (x, y, wide, tall): (i32, i32, i32, i32), from: &ID3D11ShaderResourceView, place: [f32; 6], how: &ID3D11BlendState) {
        let about = [x as f32, y as f32, place[0], place[1], place[2], place[3], place[4], place[5]];
        let view = D3D11_VIEWPORT { TopLeftX: x as f32, TopLeftY: y as f32, Width: wide as f32, Height: tall as f32, MinDepth: 0.0, MaxDepth: 1.0 };
        unsafe {
            context.UpdateSubresource(&self.about, 0, None, about.as_ptr() as _, 0, 0);
            context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetShader(&self.vertex, None);
            context.PSSetShader(&self.pixel, None);
            context.PSSetConstantBuffers(0, Some(&[Some(self.about.clone())]));
            context.PSSetShaderResources(0, Some(&[Some(from.clone())]));
            context.OMSetRenderTargets(Some(&[Some(to.target.clone())]), None);
            context.OMSetBlendState(how, None, u32::MAX);
            context.RSSetViewports(Some(&[view]));
            context.Draw(3, 0);
            // It is read next, and can't be both
            context.OMSetRenderTargets(Some(&[None]), None);
            context.PSSetShaderResources(0, Some(&[None]));
        }
    }
}

pub struct Grab {
    pub device: ID3D11Device,
    context: ID3D11DeviceContext,
    output: IDXGIOutput1,
    /// `None` while Windows does not let it: a screen with a password, or another resolution
    copy: Option<IDXGIOutputDuplication>,
    turned: DXGI_MODE_ROTATION,
    /// A picture of Windows is with us. It is only given back right before the next one, or Windows
    /// would go on copying to it everything that changes in between
    holding: bool,
    /// The next picture is the first since `copy` opened, with everything that is on the screen
    first: bool,
    /// On the desktop
    area: RECT,
    screen: RECT,
    pen: Pen,
    mouse: Mouse,
    /// The area without the mouse, and with it
    clean: Canvas,
    canvas: Canvas,
    video: ID3D11VideoDevice,
    video_context: ID3D11VideoContext,
    maker: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
}

/// The monitor with this area, and the card it is connected to
fn find(area: &RECT) -> Result<(IDXGIAdapter1, IDXGIOutput1, RECT)> {
    unsafe {
        let all: IDXGIFactory1 = CreateDXGIFactory1()?;
        for card in (0..).map_while(|n| all.EnumAdapters1(n).ok()) {
            for output in (0..).map_while(|n| card.EnumOutputs(n).ok()) {
                let about = output.GetDesc()?;
                if about.AttachedToDesktop.as_bool() && still::common(area, &about.DesktopCoordinates) == *area {
                    return Ok((card, output.cast()?, about.DesktopCoordinates));
                }
            }
        }
    }
    Err(DXGI_ERROR_NOT_FOUND.into())
}

impl Grab {
    /// `area` comes from `fit`
    pub fn new(area: RECT, rate: u32) -> Result<Grab> {
        let (card, output, screen) = find(&area)?;
        let (wide, tall) = still::size(&area);
        let (wide, tall) = (wide as u32, tall as u32);
        let (video_wide, video_tall) = video_size(&area);
        unsafe {
            let (mut device, mut context) = (None, None);
            let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
            D3D11CreateDevice(&card, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
            let (device, context): (ID3D11Device, ID3D11DeviceContext) = (device.ok_or(E_FAIL)?, context.ok_or(E_FAIL)?);
            // The encoder uses it from its own threads
            let _ = device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
            // Its work is small, and a game would leave it for the end. It may not be allowed
            let _ = device.cast::<IDXGIDevice>()?.SetGPUThreadPriority(7);

            let video: ID3D11VideoDevice = device.cast()?;
            let video_context: ID3D11VideoContext = context.cast()?;
            let rate = DXGI_RATIONAL { Numerator: rate, Denominator: 1 };
            let maker = video.CreateVideoProcessorEnumerator(&D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, InputFrameRate: rate, InputWidth: wide, InputHeight: tall,
                OutputFrameRate: rate, OutputWidth: video_wide, OutputHeight: video_tall, Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
            })?;
            let processor = video.CreateVideoProcessor(&maker, 0)?;
            // Or the card "improves" the picture
            video_context.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            video_context.VideoProcessorSetStreamFrameFormat(&processor, 0, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE);
            // The colors that the file says it has (`record.rs`)
            let colors: ID3D11VideoContext1 = context.cast()?;
            colors.VideoProcessorSetStreamColorSpace1(&processor, 0, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709);
            colors.VideoProcessorSetOutputColorSpace1(&processor, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709);

            let canvas = || -> Result<Canvas> {
                let about = D3D11_TEXTURE2D_DESC {
                    Width: wide, Height: tall, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32, ..Default::default()
                };
                let texture: ID3D11Texture2D = made(|out| device.CreateTexture2D(&about, None, Some(out)))?;
                let target = made(|out| device.CreateRenderTargetView(&texture, None, Some(out)))?;
                let about = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC { ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D, ..Default::default() };
                let input = made(|out| video.CreateVideoProcessorInputView(&texture, &maker, &about, Some(out)))?;
                context.ClearRenderTargetView(&target, &[0.0, 0.0, 0.0, 1.0]);
                Ok(Canvas { texture, target, input })
            };
            let (clean, canvas) = (canvas()?, canvas()?);
            let mut out = Grab {
                pen: Pen::new(&device)?, device, context, output, copy: None, turned: DXGI_MODE_ROTATION_IDENTITY, holding: false, first: true, area, screen,
                mouse: Mouse::default(), clean, canvas, video, video_context, maker, processor,
            };
            out.open()?;
            Ok(out)
        }
    }

    fn open(&mut self) -> Result<()> {
        unsafe {
            let copy = self.output.DuplicateOutput(&self.device)?;
            self.turned = copy.GetDesc().Rotation;
            (self.copy, self.holding, self.first) = (Some(copy), false, true);
        }
        Ok(())
    }

    fn give_back(&mut self) {
        if std::mem::take(&mut self.holding) && let Some(copy) = &self.copy {
            let _ = unsafe { copy.ReleaseFrame() };
        }
    }

    /// The area on the monitor
    fn part(&self) -> RECT {
        let (s, a) = (&self.screen, &self.area);
        RECT { left: a.left - s.left, top: a.top - s.top, right: a.right - s.left, bottom: a.bottom - s.top }
    }

    /// Waits for something to change, up to this long, and tells whether it was in the area. An
    /// error is the end: the monitor is not there any more, or is another one
    pub fn look(&mut self, wait: u32) -> Result<bool> {
        self.give_back();
        if self.copy.is_none() && self.open().is_err() {
            let (_, output, screen) = find(&self.area)?;
            (self.output, self.screen) = (output, screen);
            // Later it may work
            unsafe { windows::Win32::System::Threading::Sleep(wait) };
            return Ok(false);
        }
        let Some(copy) = self.copy.clone() else { return Ok(false) };
        let (mut about, mut picture) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
        match unsafe { copy.AcquireNextFrame(wait, &mut about, &mut picture) } {
            Ok(()) => self.holding = true,
            Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(false),
            Err(e) if e.code() == DXGI_ERROR_DEVICE_REMOVED || e.code() == DXGI_ERROR_DEVICE_RESET => return Err(e),
            Err(_) => {
                self.copy = None;
                return Ok(false);
            }
        }
        let part = self.part();
        let before = self.mouse.over(&part);
        let mut changed = false;
        if about.PointerShapeBufferSize > 0 {
            self.dress(&copy, about.PointerShapeBufferSize)?;
            changed = before.is_some();
        }
        if about.LastMouseUpdateTime != 0 {
            self.mouse.shown = about.PointerPosition.Visible.as_bool();
            self.mouse.at = (about.PointerPosition.Position.x, about.PointerPosition.Position.y);
        }
        changed |= before != self.mouse.over(&part);
        // Without a time only the mouse has moved
        let first = std::mem::take(&mut self.first);
        if (first || about.LastPresentTime != 0) && let Some(picture) = picture && (first || self.touched(&copy, about.TotalMetadataBufferSize)) {
            let texture: ID3D11Texture2D = picture.cast()?;
            let (mut size, (wide, tall)) = (D3D11_TEXTURE2D_DESC::default(), still::size(&self.area));
            unsafe { texture.GetDesc(&mut size) };
            let view = made(|out| unsafe { self.device.CreateShaderResourceView(&texture, None, Some(out)) })?;
            let place = turned(self.turned, (part.left as f32, part.top as f32), (size.Width as f32, size.Height as f32));
            self.pen.draw(&self.context, &self.clean, (0, 0, wide, tall), &view, place, &self.pen.copy);
            changed = true;
        }
        Ok(changed)
    }

    /// Whether what changed on the monitor is in the area. When in doubt, it is
    fn touched(&self, copy: &IDXGIOutputDuplication, about: u32) -> bool {
        let straight = self.turned == DXGI_MODE_ROTATION_IDENTITY || self.turned == DXGI_MODE_ROTATION_UNSPECIFIED;
        if about == 0 || !straight || self.area == self.screen {
            return true;
        }
        let part = self.part();
        let inside = |r: &RECT| !still::empty(&still::common(r, &part));
        let (mut bytes, one) = (0u32, size_of::<DXGI_OUTDUPL_MOVE_RECT>());
        let mut moved = vec![DXGI_OUTDUPL_MOVE_RECT::default(); about as usize / one + 1];
        if unsafe { copy.GetFrameMoveRects((moved.len() * one) as u32, moved.as_mut_ptr(), &mut bytes) }.is_err() {
            return true;
        }
        if moved[..bytes as usize / one].iter().any(|m| inside(&m.DestinationRect)) {
            return true;
        }
        let one = size_of::<RECT>();
        let mut dirty = vec![RECT::default(); about as usize / one + 1];
        if unsafe { copy.GetFrameDirtyRects((dirty.len() * one) as u32, dirty.as_mut_ptr(), &mut bytes) }.is_err() {
            return true;
        }
        dirty[..bytes as usize / one].iter().any(inside)
    }

    /// The mouse looks different
    fn dress(&mut self, copy: &IDXGIOutputDuplication, size: u32) -> Result<()> {
        let (mut bytes, mut about, mut used) = (vec![0u8; size as usize], DXGI_OUTDUPL_POINTER_SHAPE_INFO::default(), 0);
        unsafe { copy.GetFramePointerShape(size, bytes.as_mut_ptr() as _, &mut used, &mut about)? };
        let Some(shape) = shape(&about, &bytes) else { return Ok(()) };
        let texture = |px: &Vec<u8>| -> Result<ID3D11ShaderResourceView> {
            let about = D3D11_TEXTURE2D_DESC {
                Width: shape.wide, Height: shape.tall, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_IMMUTABLE, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, ..Default::default()
            };
            let px = D3D11_SUBRESOURCE_DATA { pSysMem: px.as_ptr() as _, SysMemPitch: shape.wide * 4, SysMemSlicePitch: 0 };
            let texture: ID3D11Texture2D = made(|out| unsafe { self.device.CreateTexture2D(&about, Some(&px), Some(out)) })?;
            made(|out| unsafe { self.device.CreateShaderResourceView(&texture, None, Some(out)) })
        };
        let (paint, invert) = (texture(&shape.paint)?, shape.invert.as_ref().map(texture).transpose()?);
        self.mouse.size = (shape.wide as i32, shape.tall as i32);
        (self.mouse.paint, self.mouse.invert) = (Some(paint), invert);
        Ok(())
    }

    /// Puts how the area looks now in a picture of the encoder
    pub fn give(&self, to: &ID3D11Texture2D, slice: u32) -> Result<()> {
        let part = self.part();
        let mut from = &self.clean;
        if let Some(r) = self.mouse.over(&part) {
            unsafe { self.context.CopyResource(&self.canvas.texture, &self.clean.texture) };
            let at = (r.left - part.left, r.top - part.top, r.right - r.left, r.bottom - r.top);
            let straight = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0];
            for (what, how) in [(&self.mouse.paint, &self.pen.paint), (&self.mouse.invert, &self.pen.invert)] {
                if let Some(what) = what {
                    self.pen.draw(&self.context, &self.canvas, at, what, straight, how);
                }
            }
            from = &self.canvas;
        }
        let about = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
            ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2DARRAY,
            Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 { Texture2DArray: D3D11_TEX2D_ARRAY_VPOV { MipSlice: 0, FirstArraySlice: slice, ArraySize: 1 } },
        };
        unsafe {
            let view = made(|out| self.video.CreateVideoProcessorOutputView(to, &self.maker, &about, Some(out)))?;
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM { Enable: true.into(), pInputSurface: ManuallyDrop::new(Some(from.input.clone())), ..Default::default() };
            let done = self.video_context.VideoProcessorBlt(&self.processor, &view, 0, std::slice::from_ref(&stream));
            ManuallyDrop::drop(&mut stream.pInputSurface);
            done
        }
    }
}

impl Drop for Grab {
    fn drop(&mut self) {
        self.give_back();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: RECT = RECT { left: -1600, top: -200, right: 0, bottom: 700 };
    const MAIN: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };

    #[test]
    fn an_area_is_on_one_monitor_and_even() {
        let fit = |l, t, r, b| fit(&RECT { left: l, top: t, right: r, bottom: b }, &[MAIN, LEFT]).map(|r| (r.left, r.top, r.right, r.bottom));
        assert_eq!(fit(0, 0, 1920, 1080), Some((0, 0, 1920, 1080)));
        assert_eq!(fit(101, 50, 702, 451), Some((101, 50, 701, 450)));
        // Most of it is at the right
        assert_eq!(fit(-100, 100, 800, 500), Some((0, 100, 800, 500)));
        assert_eq!(fit(-900, 100, 80, 500), Some((-900, 100, 0, 500)));
        // Too small for the encoder, in a corner
        assert_eq!(fit(1900, 1070, 1910, 1078), Some((1760, 920, 1920, 1080)));
        assert_eq!(fit(5000, 0, 5100, 100), None);
    }

    #[test]
    fn only_the_biggest_monitors_shrink() {
        assert_eq!(video_size(&MAIN), (1920, 1080));
        assert_eq!(video_size(&RECT { left: 0, top: 0, right: 5120, bottom: 1440 }), (4096, 1152));
        assert_eq!(video_size(&RECT { left: 0, top: 0, right: 2160, bottom: 5120 }), (1728, 4096));
    }

    /// The first and the last pixel of a monitor are always a corner of the picture
    #[test]
    fn a_turned_monitor_is_read_inside_of_its_picture() {
        for how in [DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_ROTATE90, DXGI_MODE_ROTATION_ROTATE180, DXGI_MODE_ROTATION_ROTATE270] {
            let on_its_side = how == DXGI_MODE_ROTATION_ROTATE90 || how == DXGI_MODE_ROTATION_ROTATE270;
            let (wide, tall) = (1920.0, 1080.0);
            let (w, h) = if on_its_side { (tall, wide) } else { (wide, tall) };
            let t = turned(how, (0.0, 0.0), (wide, tall));
            let mut found = vec![];
            for (x, y) in [(0.5, 0.5), (w - 0.5, 0.5), (0.5, h - 0.5), (w - 0.5, h - 0.5)] {
                let at = ((t[0] + x * t[2] + y * t[4]).floor(), (t[1] + x * t[3] + y * t[5]).floor());
                assert!([0.0, 1919.0].contains(&at.0) && [0.0, 1079.0].contains(&at.1), "{how:?} {at:?}");
                found.push(at);
            }
            found.sort_by(|a, b| a.partial_cmp(b).unwrap());
            found.dedup();
            assert_eq!(found.len(), 4);
            // An area is a piece of the whole
            let part = turned(how, (30.0, 40.0), (wide, tall));
            assert_eq!((part[0], part[1]), (t[0] + 30.0 * t[2] + 40.0 * t[4], t[1] + 30.0 * t[3] + 40.0 * t[5]));
        }
    }

    #[test]
    fn every_kind_of_mouse() {
        let about = |kind: DXGI_OUTDUPL_POINTER_SHAPE_TYPE, wide, tall, pitch| DXGI_OUTDUPL_POINTER_SHAPE_INFO { Type: kind.0 as u32, Width: wide, Height: tall, Pitch: pitch, ..Default::default() };
        // Black, white, nothing and inverted
        let one = shape(&about(DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MONOCHROME, 4, 2, 1), &[0b0011_0000, 0b0101_0000]).unwrap();
        assert_eq!((one.wide, one.tall), (4, 1));
        assert_eq!(one.paint, [0, 0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(one.invert.unwrap()[12..], [255; 4]);
        let color = shape(&about(DXGI_OUTDUPL_POINTER_SHAPE_TYPE_COLOR, 1, 1, 4), &[200, 100, 50, 51]).unwrap();
        assert_eq!((color.paint, color.invert), (vec![40, 20, 10, 51], None));
        let masked = shape(&about(DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MASKED_COLOR, 2, 1, 8), &[1, 2, 3, 0, 255, 255, 255, 255]).unwrap();
        assert_eq!((masked.paint, masked.invert.unwrap()), (vec![1, 2, 3, 255, 0, 0, 0, 0], vec![0, 0, 0, 0, 255, 255, 255, 255]));
        // Less than it says
        assert_eq!(shape(&about(DXGI_OUTDUPL_POINTER_SHAPE_TYPE_COLOR, 2, 2, 8), &[0; 8]), None);
    }
}
