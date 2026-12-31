//! Liquid metal, from Rune's effects. It flows only for a moment, when something happens or the
//! mouse comes over it: at rest nothing is drawn and the graphics card sleeps.
use rune::compose::{Compositor, DeviceKey, Frame};
use rune::render::{EffectPhase, EffectSite, KIND_EFFECT};
use rune::El;
use rune_fx::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MARK: u32 = 1;

/// Frames per second of what is always on the screen, while nobody is moving the mouse over it. Without a limit it is
/// as many as the monitor shows, and at 144 the metal of the docks and of the window in use took a good part of a core
/// each time the focus changed. This is for what also has things that glide
pub const GLIDE: f32 = 60.0;
/// Where only the metal flows, slowly
pub const SHINE: f32 = 30.0;

/// A piece of metal. `border` leaves only a tube of that width around it, 0 fills it
pub fn metal(border: f32) -> El {
    rippled(border, 70.0)
}

/// The same with ripples of another size: long thin pieces need them wide, or they look like noise
pub fn rippled(border: f32, scale: f32) -> El {
    rune::effect(MARK).effect_data([border, scale, 0.0, 0.0])
}

/// The same, but it never gets as dark as what is behind it: for an edge that has to be seen whole
pub fn bright(border: f32, scale: f32) -> El {
    rune::effect(MARK).effect_data([border, scale, 1.0, 0.0])
}

/// Makes the metal of one window flow
#[derive(Clone, Default)]
pub struct Flow {
    until: Arc<AtomicU64>, // Milliseconds since 1970
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

impl Flow {
    pub fn stir(&self) {
        self.until.store(now() + 1600, Ordering::Relaxed);
    }
    /// When the mouse comes, longer. Not for as long as it stays: a mouse left there would never
    /// let the graphics card sleep
    pub fn hold(&self, on: bool) {
        self.until.store(now() + if on { 4000 } else { 1600 }, Ordering::Relaxed);
    }
    /// 1 while it flows, then slower until it stops
    fn speed(&self) -> f32 {
        if !crate::settings::now().flow {
            return 0.0;
        }
        (self.until.load(Ordering::Relaxed).saturating_sub(now()) as f32 / 900.0).min(1.0)
    }
}

struct Cache {
    device: DeviceKey,
    format: rune_gpu::TextureFormat,
    fx: FxRenderer,
}

pub struct Metal {
    flow: Flow,
    phase: f32,
    last: Instant,
    cache: Option<Cache>,
}

impl Metal {
    pub fn new(flow: Flow) -> Self {
        Metal { flow, phase: 3.0, last: Instant::now(), cache: None }
    }

    fn params(&self, scale: f32) -> LiquidMetalParams {
        LiquidMetalParams { tint: rgb(crate::settings::now().accent), scale, flow: 0.9, speed: 1.0, bevel: 5.0, contrast: 1.15, iridescence: 0.25, ..LiquidMetalParams::chrome() }
    }
}

impl<S: 'static> Compositor<S> for Metal {
    fn animating(&self) -> bool {
        !rune::is_headless() && self.flow.speed() > 0.0
    }

    fn release_gpu(&mut self) {
        self.cache = None;
    }

    fn render(&mut self, f: &mut Frame<'_, S>) {
        let (device, queue, size) = (f.device, f.queue, f.size);
        // Time passes only while it flows, so it never jumps when it starts again
        let step = self.last.elapsed().min(Duration::from_millis(50)).as_secs_f32();
        self.last = Instant::now();
        if !rune::is_headless() {
            self.phase += step * self.flow.speed() * 0.6;
        }
        let (mut at, mut layers, mut slots) = (vec![], vec![], vec![]);
        {
            let paint = f.rt.paint_buffers_mut();
            for (n, i) in paint.instances.iter().enumerate() {
                if i.params[1] != KIND_EFFECT || paint.marks.get(n).copied().unwrap_or(0) & 0xff != MARK {
                    continue;
                }
                let k = i.params[3];
                let [x, y, w, h] = i.rect.map(|v| v / k);
                let radius = i.radii.iter().fold(0.0f32, |a, r| a.max(r.abs())) / k;
                let mut p = self.params(i.uv[1]);
                if i.uv[2] > 0.0 {
                    (p.contrast, p.bevel, p.dome, p.flow) = (0.5, 2.0, 0.3, 1.2);
                }
                let fx = if i.uv[0] > 0.0 { Fx::fill(p.border(i.uv[0])) } else { Fx::fill(p) };
                at.push(n as u32);
                layers.push(fx.on(Shape::rounded(x, y, w, h, radius)).at(self.phase));
                slots.push(FxSlot::default().scale(k).clip(i.clip, i.fade));
            }
        }
        let key = f.device_key();
        if self.cache.as_ref().is_none_or(|c| c.device != key || c.format != f.format) {
            let fx = FxRenderer::with_pipeline_cache(device, f.format, FxOptions { dither: true }, f.pipeline_cache().as_ref());
            self.cache = Some(Cache { device: key, format: f.format, fx });
        }
        let fx = &mut self.cache.as_mut().unwrap().fx;
        fx.add_format(device, f.ui.layer_format());
        fx.set_srgb_blend(f.srgb_blend());
        let frame = FxFrame { viewport: [size.0, size.1], scale: 1.0, layers: &layers, backdrop: None, sources: &[] };
        fx.prepare_with_encoder(device, queue, f.encoder, &frame, &slots);
        let clear = f.rt.clear_color();
        f.prepare_ui();
        f.ui.draw_with_backdrop(f.encoder, f.target, clear, &mut |phase, s: &EffectSite<'_>| {
            if let (Ok(k), EffectPhase::Draw(pass)) = (at.binary_search(&s.index), phase) {
                fx.draw_layer_in(pass, s.format, s.origin, k);
            }
        });
    }
}
