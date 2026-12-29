//! Profile-local scene and optional animation settings. The layer stack is
//! composited before any HID I/O.
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const ROWS: usize = 6;
pub const COLS: usize = 22;
pub const CELLS: usize = ROWS * COLS;
pub type Rgb = [u8; 3];
pub type Mask = [bool; CELLS];

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub layers: [Layer; 3],
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub visible: bool,
    pub opacity: u8,
    // None reveals the layer beneath. Opaque black switches a key off.
    pixels: Vec<Option<Rgb>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<Motion>,
}

/// The editor previews a copy. A profile stores these parameters only when
/// explicitly requested, separately from the editable three-layer composition.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Motion {
    pub effect: Movement,
    pub period_secs: u8,
    pub reverse: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Movement {
    Still,
    Drift,
    Wave,
    Ripple,
    Breath,
    Twinkle,
    Cycle,
    VuMeter,
    Rainbow,
    Vertical,
    Radar,
    Comet,
    Layers,
}

/// A saved animation is a local preset. It has no playback/auto-start flag.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Animation {
    pub motion: Motion,
    pub stream_seconds: u32,
}

impl Animation {
    pub const DEFAULT_SECONDS: u32 = 300;
    pub const DURATIONS: [(u32, &'static str); 4] = [
        (30, "30 s"),
        (Self::DEFAULT_SECONDS, "5 min"),
        (1800, "30 min"),
        (0, "Jusqu’à l’arrêt"),
    ];

    pub fn duration_label(self) -> Option<&'static str> {
        Self::DURATIONS
            .into_iter()
            .find_map(|(seconds, label)| (self.stream_seconds == seconds).then_some(label))
    }

    pub fn validate(self) -> Result<(), String> {
        if !self.motion.active() {
            return Err("Choisis un mouvement pour mémoriser une animation.".into());
        }
        if !Motion::PERIODS.contains(&self.motion.period_secs) {
            return Err("La durée du cycle doit être comprise entre 2 et 20 secondes.".into());
        }
        if self.duration_label().is_none() {
            return Err("Durée de diffusion non prise en charge.".into());
        }
        Ok(())
    }
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            effect: Movement::Still,
            period_secs: 6,
            reverse: false,
        }
    }
}

impl Motion {
    pub const PERIODS: std::ops::RangeInclusive<u8> = 2..=20;
    pub const EFFECTS: [Movement; 12] = [
        Movement::Still,
        Movement::Drift,
        Movement::Wave,
        Movement::Vertical,
        Movement::Ripple,
        Movement::Radar,
        Movement::Comet,
        Movement::Breath,
        Movement::Twinkle,
        Movement::Cycle,
        Movement::Rainbow,
        Movement::VuMeter,
    ];

    pub fn active(self) -> bool {
        self.effect != Movement::Still
    }

    pub fn label(self) -> &'static str {
        match self.effect {
            Movement::Still => "Scène fixe",
            Movement::Drift => "Défilement",
            Movement::Wave => "Vague",
            Movement::Ripple => "Ondulation",
            Movement::Breath => "Respiration",
            Movement::Twinkle => "Scintillement",
            Movement::Cycle => "Rotation RVB",
            Movement::Rainbow => "Spectre",
            Movement::Vertical => "Cascade",
            Movement::Radar => "Radar",
            Movement::Comet => "Comète",
            Movement::VuMeter => "VU-mètre audio",
            Movement::Layers => "Par calque",
        }
    }

    pub fn uses_output_level(self) -> bool {
        self.effect == Movement::VuMeter
    }

    fn valid_for_layer(self) -> bool {
        !matches!(
            self.effect,
            Movement::Still | Movement::Layers | Movement::VuMeter
        ) && Self::PERIODS.contains(&self.period_secs)
    }

    /// The editor always renders a deterministic example, even while the
    /// keyboard is streaming. Only the worker provides a real playback peak.
    pub fn frame(self, scene: &Scene, elapsed: Duration) -> Result<Scene, String> {
        self.render(scene, elapsed, None)
    }

    pub fn meter_frame(self, scene: &Scene, peak: f32) -> Result<Scene, String> {
        if !self.uses_output_level() || !peak.is_finite() {
            return Err("Niveau du VU-mètre invalide.".into());
        }
        // Map -40 to 0 dBFS across 22 columns. Clamp silence before log10.
        let level = 1. + 0.5 * peak.clamp(0.01, 1.).log10();
        self.render(scene, Duration::ZERO, Some(level.clamp(0., 1.)))
    }

    fn render(self, scene: &Scene, elapsed: Duration, level: Option<f32>) -> Result<Scene, String> {
        if self.effect == Movement::Layers {
            scene.validate()?;
            let mut result = scene.clone();
            for layer in &mut result.layers {
                if let Some(motion) = layer.active_motion() {
                    // Animate the original RGB values, then let Scene::frame
                    // composite once using the untouched mask and opacity.
                    motion.animate(&mut layer.pixels, elapsed, None);
                }
            }
            return Ok(result);
        }
        if !self.active() {
            scene.validate()?;
            return Ok(scene.clone());
        }
        let pixels = scene.frame()?;
        let mut result = scene.clone();
        // The source has already been composited. Apply opacity only once.
        result.layers[1].visible = false;
        result.layers[2].visible = false;
        let base = &mut result.layers[0];
        base.visible = true;
        base.opacity = 100;
        for (dst, src) in base.pixels.iter_mut().zip(pixels) {
            *dst = Some(src);
        }
        self.animate(&mut base.pixels, elapsed, level);
        Ok(result)
    }

    fn animate(self, pixels: &mut [Option<Rgb>], elapsed: Duration, level: Option<f32>) {
        let period = u128::from(self.period_secs.clamp(2, 20)) * 1_000_000_000;
        let t = (elapsed.as_nanos() % period) as f32 / period as f32;
        let phase = if self.reverse { -t } else { t };
        if self.effect == Movement::Drift {
            drift(pixels, phase);
            return;
        }
        let pulse = |x: f32| 0.5 + 0.5 * (x * std::f32::consts::TAU).cos();
        let span = level.unwrap_or_else(|| 1. - pulse(t)) * COLS as f32;
        for (i, pixel) in pixels.iter_mut().enumerate() {
            let Some(dst) = pixel else { continue };
            let col = i % COLS;
            let row = i / COLS;
            let src = *dst;
            let light = |level| mix([0; 3], src, 0.14 + 0.86 * level);
            *dst = match self.effect {
                Movement::Still | Movement::Layers | Movement::Drift => src,
                Movement::VuMeter => {
                    let distance = if self.reverse { COLS - 1 - col } else { col };
                    mix([0; 3], src, span - distance as f32)
                }
                Movement::Wave => light(pulse(col as f32 / COLS as f32 - phase)),
                Movement::Vertical => light(pulse(row as f32 / ROWS as f32 - phase.rem_euclid(1.))),
                Movement::Ripple | Movement::Radar => {
                    let dx = col as f32 - (COLS - 1) as f32 * 0.5;
                    let dy = row as f32 - (ROWS - 1) as f32 * 0.5;
                    if self.effect == Movement::Radar {
                        // Scale each axis to the board so the beam sweeps all four
                        // edges at a similar speed, including on the long sides.
                        let angle = (dy / ROWS as f32).atan2(dx / COLS as f32);
                        light(pulse(angle / std::f32::consts::TAU - phase.rem_euclid(1.)).powi(10))
                    } else {
                        light(pulse(dx.hypot(dy) / 7. - phase))
                    }
                }
                Movement::Comet => {
                    // Mirror the entire trail, not just the head's velocity.
                    let x = if self.reverse { COLS - 1 - col } else { col };
                    let width = COLS as f32;
                    let delta = t * width - (x as f32 + 0.5);
                    let lag = (delta + width * 0.5).rem_euclid(width) - width * 0.5;
                    let reach = if lag < 0. { 1.5 } else { 7. };
                    let glow = pulse(0.5 * (lag / reach).clamp(-1., 1.));
                    let y = (row as f32 - (ROWS - 1) as f32 * 0.5).abs() - 0.5;
                    light(glow / (1. + y * y))
                }
                Movement::Breath => light(pulse(phase)),
                Movement::Twinkle => {
                    // A fixed phase per key avoids abrupt random flashes.
                    let local = ((i * 89 + row * 17) % 137) as f32 / 137.;
                    light(pulse(local + phase).powi(3))
                }
                Movement::Cycle => {
                    let [r, g, b] = src;
                    let rotation = [src, [b, r, g], [g, b, r], src];
                    ramp(rotation, phase.rem_euclid(1.))
                }
                Movement::Rainbow => {
                    let [r, g, b] = src;
                    let v = r.max(g).max(b);
                    let wheel = [
                        [v, 0, 0],
                        [v, v, 0],
                        [0, v, 0],
                        [0, v, v],
                        [0, 0, v],
                        [v, 0, v],
                        [v, 0, 0],
                    ];
                    let hue = (col as f32 / COLS as f32 - phase.rem_euclid(1.)).rem_euclid(1.) * 6.;
                    let sector = hue as usize % 6;
                    mix(wheel[sector], wheel[sector + 1], hue.fract())
                }
            };
        }
    }
}

/// Each row wraps across painted keys only, including black. A global effect
/// receives a fully composited grid, so it still spans all 22 columns.
fn drift(pixels: &mut [Option<Rgb>], phase: f32) {
    let mut colors = [[0; 3]; COLS];
    for row in pixels.as_chunks_mut::<COLS>().0 {
        let mut count = 0;
        for &color in row.iter().flatten() {
            colors[count] = color;
            count += 1;
        }
        if count < 2 {
            continue;
        }
        let width = count as f32;
        for (col, dst) in row.iter_mut().flatten().enumerate() {
            let offset = (col as f32 - phase * width).rem_euclid(width);
            let left = offset as usize % count;
            let right = (left + 1) % count;
            *dst = mix(colors[left], colors[right], offset.fract());
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    Solid,
    Across,
    Down,
    Diagonal,
    Mirror,
    Ramp([Rgb; 4]),
    Radial,
    Erase,
}

fn mix(a: Rgb, b: Rgb, weight: f32) -> Rgb {
    std::array::from_fn(|i| {
        let v = f32::from(a[i]);
        (v + (f32::from(b[i]) - v) * weight.clamp(0., 1.)).round() as u8
    })
}

/// Interpolate evenly spaced stops, including the last stop exactly.
fn ramp(stops: [Rgb; 4], position: f32) -> Rgb {
    let t = position.clamp(0., 1.) * 3.;
    let i = (t as usize).min(2);
    mix(stops[i], stops[i + 1], t - i as f32)
}

impl Default for Scene {
    fn default() -> Self {
        let mut scene = Self {
            layers: std::array::from_fn(|_| Layer {
                visible: true,
                opacity: 100,
                pixels: vec![None; CELLS],
                motion: None,
            }),
        };
        let base = &mut scene.layers[0];
        for (i, pixel) in base.pixels.iter_mut().enumerate() {
            let t = ((i % COLS) as f32 + (i / COLS) as f32 * 0.65) / 24.;
            *pixel = Some(if t < 0.52 {
                mix([43, 227, 233], [103, 102, 255], t / 0.52)
            } else {
                mix([103, 102, 255], [252, 103, 179], (t - 0.52) / 0.48)
            });
        }
        scene
    }
}

impl Scene {
    pub fn validate(&self) -> Result<(), String> {
        if self
            .layers
            .iter()
            .any(|l| l.opacity > 100 || l.pixels.len() != CELLS)
        {
            return Err("Scène Studio invalide. Chaque calque doit contenir 132 cellules et une opacité de 0 à 100 %.".into());
        }
        for (i, layer) in self.layers.iter().enumerate() {
            if layer.motion.is_some_and(|motion| !motion.valid_for_layer()) {
                return Err(format!(
                    "Animation invalide sur le calque {}. Choisis un effet simple sans audio et une durée de 2 à 20 secondes.",
                    i + 1
                ));
            }
        }
        Ok(())
    }

    pub fn has_motion(&self) -> bool {
        self.layers
            .iter()
            .any(|layer| layer.active_motion().is_some())
    }

    pub fn frame(&self) -> Result<[Rgb; CELLS], String> {
        self.validate()?;
        let mut rgb = [[0; 3]; CELLS];
        for layer in self.layers.iter().filter(|l| l.visible && l.opacity != 0) {
            let weight = f32::from(layer.opacity) / 100.;
            for (dst, src) in rgb.iter_mut().zip(&layer.pixels) {
                if let Some(color) = src {
                    *dst = if layer.opacity == 100 {
                        *color
                    } else {
                        mix(*dst, *color, weight)
                    };
                }
            }
        }
        Ok(rgb)
    }
}

impl Layer {
    fn active_motion(&self) -> Option<Motion> {
        self.motion.filter(|motion| {
            self.visible
                && self.opacity > 0
                && motion.valid_for_layer()
                && self.pixels.iter().any(Option::is_some)
        })
    }

    pub fn painted(&self) -> Mask {
        std::array::from_fn(|i| self.pixels.get(i).is_some_and(Option::is_some))
    }

    /// Gradients span the bounding box of the selected cells, not the whole board.
    pub fn paint(&mut self, mask: &Mask, fill: Fill, from: Rgb, to: Rgb) {
        let (mut left, mut top, mut right, mut bottom) = (COLS, ROWS, 0, 0);
        for (i, &marked) in mask.iter().enumerate() {
            if marked {
                left = left.min(i % COLS);
                right = right.max(i % COLS);
                top = top.min(i / COLS);
                bottom = bottom.max(i / COLS);
            }
        }
        for (i, pixel) in self.pixels.iter_mut().take(CELLS).enumerate() {
            if !mask[i] {
                continue;
            }
            let x = (i % COLS - left) as f32 / (right - left).max(1) as f32;
            let y = (i / COLS - top) as f32 / (bottom - top).max(1) as f32;
            // A vertical row of keys still spans the entire multicolour ramp.
            let axis = if left == right { y } else { x };
            *pixel = match fill {
                Fill::Erase => None,
                Fill::Solid => Some(from),
                Fill::Across => Some(mix(from, to, x)),
                Fill::Down => Some(mix(from, to, y)),
                Fill::Diagonal => {
                    let t = if left == right || top == bottom {
                        axis
                    } else {
                        (x + y) * 0.5
                    };
                    Some(mix(from, to, t))
                }
                Fill::Mirror => {
                    let t = if left == right && top == bottom {
                        0.
                    } else {
                        (axis * 2. - 1.).abs()
                    };
                    Some(mix(from, to, t))
                }
                Fill::Ramp(stops) => Some(ramp(stops, axis)),
                Fill::Radial => {
                    let dx = if right > left { 2. * x - 1. } else { 0. };
                    let dy = if bottom > top { 2. * y - 1. } else { 0. };
                    Some(mix(from, to, dx.hypot(dy)))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PER_LAYER: Motion = Motion {
        effect: Movement::Layers,
        period_secs: 7,
        reverse: true,
    };

    // Warm up for one batch, then report percentiles of 41 batch means in ns/frame.
    // No device I/O, egui or screen presentation is included.
    #[test]
    #[ignore = "release microbenchmark"]
    fn bench_studio_composite() {
        use std::{hint::black_box, time::Instant};

        let base = Scene::default();
        let mut layered = base.clone();
        layered.layers[1].pixels.fill(Some([141, 147, 23]));
        layered.layers[2].pixels.fill(Some([237, 61, 93]));
        let mut mixed = layered.clone();
        mixed.layers[1].opacity = 52;
        mixed.layers[2].opacity = 78;
        let mut zero = layered.clone();
        zero.layers[1].opacity = 0;
        zero.layers[2].opacity = 0;
        let mut per_layer = mixed.clone();
        for (i, layer) in per_layer.layers.iter_mut().enumerate() {
            layer.motion = Some(Motion {
                effect: [Movement::Radar, Movement::Wave, Movement::Vertical][i],
                ..Motion::default()
            });
        }
        for (name, scene, effect) in [
            ("default", &base, Movement::Still),
            ("opaque", &layered, Movement::Still),
            ("mixed", &mixed, Movement::Still),
            ("zero", &zero, Movement::Still),
            ("wave", &base, Movement::Wave),
            ("radar", &base, Movement::Radar),
            ("layers", &per_layer, Movement::Layers),
        ] {
            let motion = Motion {
                effect,
                ..Motion::default()
            };
            let mut timings = Vec::new();
            for run in 0..=41 {
                let t = Instant::now();
                for n in 0..1000 {
                    let scene = black_box(scene);
                    let rgb = if effect == Movement::Still {
                        scene.frame().unwrap()
                    } else {
                        motion
                            .frame(scene, Duration::from_millis(n * 7))
                            .unwrap()
                            .frame()
                            .unwrap()
                    };
                    black_box(rgb);
                }
                if run > 0 {
                    timings.push(t.elapsed().as_nanos() / 1000);
                }
            }
            timings.sort_unstable();
            eprintln!(
                "{name} ns p50={} p95={} p99={}",
                timings[20], timings[38], timings[40]
            );
        }
    }

    #[test]
    fn layer_motion_is_opt_in_and_old_scenes_keep_their_encoding() {
        let mut scene = Scene::default();
        let old = serde_json::to_string(&scene).unwrap();
        assert!(!old.contains("\"motion\""));
        let decoded: Scene = serde_json::from_str(&old).unwrap();
        assert_eq!(serde_json::to_string(&decoded).unwrap(), old);
        assert_eq!(PER_LAYER.frame(&scene, Duration::MAX).unwrap(), scene);
        assert!(!scene.has_motion());
        let still = scene.frame().unwrap();
        scene.layers[0].motion = Some(Motion {
            effect: Movement::Wave,
            ..Motion::default()
        });
        assert!(scene.has_motion());
        assert_eq!(scene.frame().unwrap(), still);
        let bytes = serde_json::to_vec(&scene).unwrap();
        assert_eq!(serde_json::from_slice::<Scene>(&bytes).unwrap(), scene);
        assert_eq!(
            Motion::default().frame(&scene, Duration::MAX).unwrap(),
            scene
        );
        assert_ne!(
            PER_LAYER
                .frame(&scene, Duration::ZERO)
                .unwrap()
                .frame()
                .unwrap(),
            still
        );
        scene.layers[0].visible = false;
        assert!(!scene.has_motion());
        scene.layers[0].visible = true;
        scene.layers[0].opacity = 0;
        assert!(!scene.has_motion());
        scene.layers[0].opacity = 30;
        scene.layers[0].pixels.fill(None);
        assert!(!scene.has_motion());
        assert_eq!(PER_LAYER.frame(&scene, Duration::MAX).unwrap(), scene);
    }

    #[test]
    fn invalid_layer_effects_are_rejected_even_when_hidden() {
        let mut scene = Scene::default();
        scene.layers[1].visible = false;
        for (effect, period_secs) in [
            (Movement::Layers, 6),
            (Movement::Still, 6),
            (Movement::VuMeter, 6),
            (Movement::Drift, 1),
            (Movement::Rainbow, 21),
        ] {
            scene.layers[1].motion = Some(Motion {
                effect,
                period_secs,
                reverse: false,
            });
            assert!(scene.validate().is_err());
            assert!(PER_LAYER.frame(&scene, Duration::ZERO).is_err());
        }
        assert!(PER_LAYER.meter_frame(&Scene::default(), 0.1).is_err());
    }

    #[test]
    fn independent_layer_clocks_animate_only_painted_keys_before_composition() {
        let mut scene = Scene::default();
        scene.layers[0].pixels.fill(Some([20, 40, 60]));
        let middle = &mut scene.layers[1];
        middle.opacity = 50;
        middle.motion = Some(Motion {
            effect: Movement::Drift,
            period_secs: 4,
            reverse: false,
        });
        middle.pixels[1] = Some([200, 0, 0]);
        middle.pixels[4] = Some([0, 200, 0]);
        middle.pixels[6] = Some([0, 0, 200]);
        middle.pixels[9] = Some([0; 3]);
        middle.pixels[COLS + 2] = Some([64; 3]);
        let top = &mut scene.layers[2];
        top.motion = Some(Motion {
            effect: Movement::Cycle,
            period_secs: 3,
            reverse: true,
        });
        top.opacity = 50;
        top.pixels[4] = Some([180, 0, 0]);
        let original = scene.clone();
        let sample = |ms| PER_LAYER.frame(&scene, Duration::from_millis(ms)).unwrap();
        let frame = sample(1000);
        for (layer, source) in frame.layers.iter().zip(&scene.layers) {
            assert_eq!(layer.painted(), source.painted());
            assert_eq!(layer.opacity, source.opacity);
        }
        let rgb = frame.frame().unwrap();
        assert_eq!(rgb[1], [10, 20, 30]); // Opaque black at 50%.
        assert_eq!(rgb[2], [20, 40, 60]); // A hole in both animated layers.
        assert_eq!(rgb[4], [55, 10, 105]); // Red drifting right, blue above.
        assert_eq!(rgb[6], [10, 120, 30]);
        assert_eq!(rgb[9], [10, 20, 130]);
        assert_eq!(rgb[COLS + 2], [42, 52, 62]); // One painted key on this row.
        assert_eq!(sample(500).layers[1].pixels[4], Some([100, 100, 0]));
        assert_eq!(sample(4000).layers[1], original.layers[1]);
        assert_eq!(sample(3000).layers[2], original.layers[2]);
        assert_eq!(sample(12000), original);
        assert_eq!(scene, original);
    }

    #[test]
    fn animation_presets_cover_all_effects_directions_and_duration_choices() {
        for (stream_seconds, label) in Animation::DURATIONS {
            for effect in Motion::EFFECTS {
                for (period_secs, reverse) in [(2, false), (20, true)] {
                    let animation = Animation {
                        motion: Motion {
                            effect,
                            period_secs,
                            reverse,
                        },
                        stream_seconds,
                    };
                    assert_eq!(animation.duration_label(), Some(label));
                    assert_eq!(animation.validate().is_ok(), effect != Movement::Still);
                    let encoded = serde_json::to_string(&animation).unwrap();
                    assert_eq!(
                        serde_json::from_str::<Animation>(&encoded).unwrap(),
                        animation
                    );
                }
            }
        }
    }

    #[test]
    fn motion_is_periodic_non_destructive_and_rejects_bad_geometry() {
        let mut scene = Scene::default();
        scene.layers[1].paint(&[true; CELLS], Fill::Solid, [25, 82, 47], [0; 3]);
        scene.layers[1].opacity = 53;
        let original = scene.clone();
        let mut invalid = scene.clone();
        invalid.layers[1].pixels.clear();
        for effect in Motion::EFFECTS {
            let m = Motion {
                effect,
                ..Motion::default()
            };
            let sample = |millis| {
                m.frame(&scene, Duration::from_millis(millis))
                    .unwrap()
                    .frame()
                    .unwrap()
            };
            assert!(m.frame(&invalid, Duration::ZERO).is_err());
            assert_eq!(sample(0), sample(6000));
            assert_eq!(sample(1500), sample(7500));
            if m.active() {
                assert_ne!(sample(0), sample(1500), "{effect:?}");
                let reverse = Motion { reverse: true, ..m };
                let backwards = |millis| {
                    reverse
                        .frame(&scene, Duration::from_millis(millis))
                        .unwrap()
                        .frame()
                        .unwrap()
                };
                assert_eq!(backwards(1500), backwards(7500));
                // The comet's tail changes sides even at the cycle midpoint.
                if effect != Movement::Comet {
                    assert_eq!(backwards(3000), sample(3000));
                }
            } else {
                assert_eq!(m.frame(&scene, Duration::MAX).unwrap(), original);
            }
        }
        assert_eq!(scene, original);
    }

    #[test]
    fn new_effects_follow_direction_and_respect_unlit_keys() {
        let mut scene = Scene::default();
        scene.layers[0].paint(&[true; CELLS], Fill::Solid, [80, 200, 150], [0; 3]);
        scene.layers[0].opacity = 50;
        scene.layers[0].pixels[CELLS - 1] = None;
        let base = scene.frame().unwrap();
        let sample = |effect, reverse, millis| {
            let m = Motion {
                effect,
                reverse,
                ..Motion::default()
            };
            let colors = m
                .frame(&scene, Duration::from_millis(millis))
                .unwrap()
                .frame()
                .unwrap();
            assert_eq!(colors[CELLS - 1], [0; 3]);
            colors
        };
        assert_eq!(sample(Movement::Rainbow, false, 0)[0], [100, 0, 0]);
        assert_eq!(sample(Movement::Rainbow, false, 2000)[0], [0, 0, 100]);
        assert_eq!(sample(Movement::Rainbow, true, 2000)[0], [0, 100, 0]);

        for reverse in [false, true] {
            let cascade = sample(Movement::Vertical, reverse, 2000);
            let top = if reverse { 4 } else { 2 } * COLS;
            assert_eq!(cascade[top], base[top]);
            assert!(cascade[top][1] > cascade[0][1]);
            let radar = sample(Movement::Radar, reverse, 1500);
            let north = COLS / 2;
            let south = (ROWS - 1) * COLS + north;
            assert_eq!(radar[north][1] > radar[south][1], reverse);
        }

        let right = sample(Movement::Comet, false, 1500);
        let left = sample(Movement::Comet, true, 1500);
        let center = ROWS / 2 * COLS;
        let head = center + 5;
        assert_eq!(right[head], base[head]);
        assert!(right[head - 2][1] > right[head + 2][1]);
        for col in 0..COLS {
            assert_eq!(right[center + col], left[center + COLS - 1 - col]);
        }
    }

    #[test]
    fn output_meter_uses_scene_colors_and_clamps_the_logarithmic_scale() {
        let motion = Motion {
            effect: Movement::VuMeter,
            ..Default::default()
        };
        let mut scene = Scene::default();
        scene.layers[0].opacity = 72;
        let original = scene.clone();
        let base = scene.frame().unwrap();
        let sample = |m: Motion, p| m.meter_frame(&scene, p).unwrap().frame().unwrap();
        for p in [-1., 0., 0.001, 0.01] {
            assert_eq!(sample(motion, p), [[0; 3]; CELLS]);
        }
        for p in [1., 2.] {
            assert_eq!(sample(motion, p), base);
        }
        for p in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(motion.meter_frame(&scene, p).is_err());
        }
        assert!(Motion::default().meter_frame(&scene, 0.5).is_err());
        let left = sample(motion, 0.1);
        let right = sample(
            Motion {
                reverse: true,
                ..motion
            },
            0.1,
        );
        for i in 0..CELLS {
            let first_half = i % COLS < COLS / 2;
            assert_eq!(left[i], if first_half { base[i] } else { [0; 3] });
            assert_eq!(right[i], if first_half { [0; 3] } else { base[i] });
        }
        assert_eq!(scene, original);
        scene.layers[2].pixels.clear();
        assert!(motion.meter_frame(&scene, 1.).is_err());
    }

    #[test]
    fn scrolling_interpolates_in_each_row_and_preserves_layer_opacity() {
        let mut scene = Scene::default();
        scene.layers[0].visible = false;
        scene.layers[1].opacity = 50;
        let mut single = [false; CELLS];
        single[COLS - 1] = true;
        scene.layers[1].paint(&single, Fill::Solid, [240, 12, 0], [0; 3]);
        let motion = Motion {
            effect: Movement::Drift,
            period_secs: 11,
            reverse: false,
        };
        let sample = |ms| {
            motion
                .frame(&scene, Duration::from_millis(ms))
                .unwrap()
                .frame()
                .unwrap()
        };
        assert_eq!(sample(0), scene.frame().unwrap());
        assert_eq!(sample(250)[COLS - 1], [60, 3, 0]);
        assert_eq!(sample(250)[0], [60, 3, 0]);
        assert_eq!(sample(500)[0], [120, 6, 0]);
        assert_eq!(sample(500)[COLS], [0; 3]);
    }

    #[test]
    fn new_fills_preserve_unselected_keys_and_reach_both_ends() {
        let mut scene = Scene::default();
        let base = scene.frame().unwrap();
        let stops = [[2, 4, 6], [60, 82, 31], [52, 140, 212], [246, 94, 148]];
        let mut mask = [false; CELLS];
        for i in [3, 5, 7, 9] {
            mask[i] = true;
        }
        scene.layers[1].paint(&mask, Fill::Ramp(stops), [0; 3], [0; 3]);
        let frame = scene.frame().unwrap();
        assert_eq!([frame[3], frame[5], frame[7], frame[9]], stops);
        assert_eq!(frame[6], base[6]);
        assert_eq!(scene.layers[1].painted(), mask);
        scene.layers[1].paint(&mask, Fill::Erase, [0; 3], [0; 3]);
        assert_eq!(scene.layers[1].painted(), [false; CELLS]);

        mask.fill(false);
        for i in [0, COLS, 2 * COLS] {
            mask[i] = true;
        }
        scene.layers[2].paint(&mask, Fill::Mirror, stops[0], stops[3]);
        let f = scene.frame().unwrap();
        assert_eq!([f[0], f[COLS], f[2 * COLS]], [stops[3], stops[0], stops[3]]);
        scene.layers[2].paint(&mask, Fill::Ramp(stops), [0; 3], [0; 3]);
        let f = scene.frame().unwrap();
        assert_eq!([f[0], f[2 * COLS]], [stops[0], stops[3]]);
        mask[2 * COLS + 2] = true;
        mask[COLS + 1] = true;
        scene.layers[2].paint(&mask, Fill::Diagonal, [0; 3], [255; 3]);
        let f = scene.frame().unwrap();
        assert_eq!(
            [f[0], f[COLS + 1], f[2 * COLS + 2]],
            [[0; 3], [128; 3], [255; 3]]
        );
    }

    #[test]
    fn composition_matches_interpolation_for_every_opacity() {
        let mut scene = Scene::default();
        for (i, pixel) in scene.layers[1].pixels.iter_mut().enumerate() {
            *pixel = match i % 3 {
                0 => None,
                1 => Some([0; 3]),
                _ => Some([255, i as u8, 128]),
            };
        }
        scene.layers[2].pixels.fill(Some([0, 0, 255]));
        scene.layers[2].visible = false;
        for opacity in 0..=100 {
            scene.layers[1].opacity = opacity;
            let expected = std::array::from_fn(|i| {
                let base = scene.layers[0].pixels[i].unwrap();
                scene.layers[1].pixels[i]
                    .map_or(base, |color| mix(base, color, f32::from(opacity) / 100.))
            });
            assert_eq!(scene.frame().unwrap(), expected, "opacity={opacity}");
        }
    }

    #[test]
    fn rejects_wrong_geometry_and_invalid_opacity() {
        let mut scene = Scene::default();
        scene.layers[2].opacity = 101;
        assert!(scene.frame().is_err());
        scene.layers[2].opacity = 100;
        scene.layers[1].pixels.pop();
        assert!(scene.validate().is_err());
    }
    #[test]
    fn masks_gradients_and_layer_composition_survive_round_trip() {
        let mut scene = Scene::default();
        let base = scene.frame().unwrap();
        let mut sel = [false; CELLS];
        sel[24..=26].fill(true);
        scene.layers[1].paint(&sel, Fill::Across, [255, 0, 0], [0, 0, 255]);
        let frame = scene.frame().unwrap();
        assert_eq!(&frame[24..27], &[[255, 0, 0], [128, 0, 128], [0, 0, 255]]);
        assert_eq!(frame[23], base[23]);
        scene.layers[2].paint(&sel, Fill::Solid, [0, 0, 0], [0, 0, 0]);
        scene.layers[2].opacity = 50;
        assert_eq!(scene.frame().unwrap()[24], [128, 0, 0]);
        scene.layers[2].visible = false;
        assert_eq!(scene.frame().unwrap(), frame);
        scene.layers[1].paint(&sel, Fill::Erase, [0; 3], [0; 3]);
        assert_eq!(scene.frame().unwrap(), base);
        let saved = serde_json::to_string(&scene).unwrap();
        assert_eq!(serde_json::from_str::<Scene>(&saved).unwrap(), scene);
    }
    #[test]
    fn no_selection_and_single_cell_are_safe() {
        let mut s = Scene::default();
        let mut mask = [false; CELLS];
        s.layers[1].paint(&mask, Fill::Solid, [1, 2, 3], [0; 3]);
        assert_eq!(s, Scene::default());
        mask[131] = true;
        for fill in [
            Fill::Radial,
            Fill::Down,
            Fill::Across,
            Fill::Mirror,
            Fill::Diagonal,
        ] {
            s.layers[1].paint(&mask, fill, [1, 2, 3], [4, 5, 6]);
            assert_eq!(s.frame().unwrap()[131], [1, 2, 3]);
        }
    }
}
