//! Reuse an identical frame in softbuffer, or the unchanged background
//! behind animated overlays. Keep the direct BGRA renderer for pixel parity.
use egui::{ClippedPrimitive, TextureId, TexturesDelta, epaint::Primitive};
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};

pub(crate) struct Painter {
    renderer: EguiSoftwareRender,
    previous: Vec<ClippedPrimitive>,
    size: [usize; 2],
    scale: f32,
    background: Option<Background>,
}

struct Background {
    count: usize,
    pixels: Vec<u32>,
}

fn same(a: &ClippedPrimitive, b: &ClippedPrimitive) -> bool {
    a.clip_rect == b.clip_rect
        && matches!((&a.primitive, &b.primitive), (Primitive::Mesh(a), Primitive::Mesh(b)) if a == b)
}

impl Default for Painter {
    fn default() -> Self {
        Self {
            renderer: EguiSoftwareRender::new(ColorFieldOrder::Bgra).with_caching(false),
            previous: Vec::new(),
            size: [0; 2],
            scale: 0.,
            background: None,
        }
    }
}

impl Painter {
    pub(crate) fn suspend(&mut self, textures: &TexturesDelta, scale: f32) {
        self.background = None;
        self.previous = Vec::new();
        self.size = [0; 2];
        if !textures.is_empty() {
            self.renderer.render_to_canvas(1, 1, &[], textures, scale);
        }
    }

    pub(crate) fn paint(
        &mut self,
        pixels: &mut [u32],
        size: [usize; 2],
        age: u8,
        jobs: Vec<ClippedPrimitive>,
        textures: &TexturesDelta,
        scale: f32,
    ) {
        let compatible = textures.is_empty() && self.scale == scale && self.size == size;
        let common = if compatible {
            self.previous
                .iter()
                .zip(&jobs)
                .take_while(|(a, b)| same(a, b))
                .count()
        } else {
            0
        };

        // Age 1 guarantees these are the last presented pixels. The caller
        // still presents the entire buffer, including on native expose events.
        if compatible && age == 1 && common == jobs.len() && common == self.previous.len() {
            return;
        }

        let [w, h] = size;
        let mut draw = |pixels: &mut [u32], range: &[ClippedPrimitive]| {
            self.renderer.render(
                &mut BufferMutRef::new(bytemuck::cast_slice_mut(pixels), w, h),
                range,
                textures,
                scale,
            );
        };
        // A second bitmap only pays off for changing content over a large
        // unchanged photo. Bound it to 16 MiB and release it on invalidation.
        let cacheable = common > 0
            && common < jobs.len()
            && pixels.len() <= 4 * 1024 * 1024
            && jobs[..common].iter().any(|job| {
                matches!(&job.primitive,
                Primitive::Mesh(m) if m.texture_id != TextureId::default()
                    && m.vertices.len() == 4 && m.calc_bounds().area() >= 8192.)
            });
        let offset = if let Some(bg) = &self.background
            && bg.count <= common
        {
            pixels.copy_from_slice(&bg.pixels);
            bg.count
        } else {
            self.background = None;
            pixels.fill(0);
            if cacheable {
                draw(pixels, &jobs[..common]);
                self.background = Some(Background {
                    count: common,
                    pixels: pixels.to_vec(),
                });
                common
            } else {
                0
            }
        };
        draw(pixels, &jobs[offset..]);
        // A freed texture is valid for this frame only.
        self.previous = jobs;
        self.size = if textures.free.is_empty() {
            size
        } else {
            [0; 2]
        };
        self.scale = scale;
    }
}
