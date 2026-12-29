//! Product images are embedded once and selected from the current USB inventory.
//! No network, file paths or extra USB sessions are needed to draw a page.
use crate::Control;
use egui::*;
use rustsynapse::{Device, hardware::model_name};
pub(crate) mod keyboard;

pub(crate) const MOUSE_UV: [f32; 4] = [0.19, 0.01, 0.77, 0.99];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Product {
    DeathAdder,
    Huntsman,
    DeathStalker,
    Dock,
}
impl Product {
    fn from_pid(pid: u16) -> Option<Self> {
        Some(match pid {
            0x7c | 0x7d => Self::DeathAdder,
            0x290 | 0x292 => Self::DeathStalker,
            0x2a6 => Self::Huntsman,
            0x7e => Self::Dock,
            _ => return None,
        })
    }
    fn device(self) -> Option<Device> {
        match self {
            Self::DeathAdder => Some(Device::Mouse),
            Self::Huntsman | Self::DeathStalker => Some(Device::Keyboard),
            Self::Dock => None,
        }
    }
    fn data(self) -> (&'static [u8], [f32; 4]) {
        match self {
            Self::DeathAdder => (include_bytes!("../assets/deathadder.png"), MOUSE_UV),
            Self::DeathStalker => (
                include_bytes!("../assets/deathstalker.png"),
                [0.01, 0.3, 0.99, 0.64],
            ),
            Self::Huntsman => (
                include_bytes!("../assets/huntsman.png"),
                [0., 172. / 1203., 1., 1.],
            ),
            Self::Dock => (
                include_bytes!("../assets/dock.png"),
                [0.46, 0.475, 0.95, 0.89],
            ),
        }
    }
    fn uv(self) -> Rect {
        let (_, v) = self.data();
        Rect::from_min_max(pos2(v[0], v[1]), pos2(v[2], v[3]))
    }
    fn texture(self, p: &Painter) -> Option<TextureHandle> {
        texture(p, Id::new(("product", self as u8)), self.data().0)
    }
}

impl Control {
    /// Prefer the live device. A sleeping receiver may still be identifiable.
    /// Ambiguous or unknown products never borrow another model's photograph.
    pub(crate) fn photo_pid(&self, device: Option<Device>) -> Option<u16> {
        let snapshot = self.state.as_ref()?;
        let reading = match device {
            Some(d) => snapshot.get(d),
            None => snapshot.dock(),
        };
        if let Some(r) = reading {
            return (Product::from_pid(r.pid)?.device() == device).then_some(r.pid);
        }
        let mut candidates = snapshot.inventory.as_ref().ok()?.iter().filter_map(|item| {
            let product = Product::from_pid(item.pid)?;
            (product.device() == device).then_some((product, item.pid))
        });
        let (first, pid) = candidates.next()?;
        candidates.all(|(other, _)| other == first).then_some(pid)
    }
}

fn fit(area: Rect, pixels: Vec2, uv: Rect) -> Rect {
    let source = pixels * uv.size();
    let scale = (area.width() / source.x)
        .min(area.height() / source.y)
        .max(0.);
    Rect::from_center_size(area.center(), source * scale)
}

pub(crate) fn photo(p: &Painter, area: Rect, pid: u16) -> Rect {
    let Some(product) = Product::from_pid(pid) else {
        return Rect::NOTHING;
    };
    let Some(texture) = product.texture(p) else {
        return Rect::NOTHING;
    };
    let uv = product.uv();
    let rect = fit(area, texture.size_vec2(), uv);
    p.image(texture.id(), rect, uv, Color32::WHITE);
    rect
}

/// Only the green emitter on the actual logo or charging base changes colour.
/// The unlit shell and its shadow are rendered from the manufacturer image.
#[derive(Clone)]
struct LedPhoto {
    shell: TextureHandle,
    emitter: TextureHandle,
}
impl LedPhoto {
    fn load(ctx: &Context, product: Product) -> Option<Self> {
        let img = ::image::load_from_memory(product.data().0)
            .ok()?
            .into_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        let mut shell = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
        let mut emitter = ColorImage::filled(size, Color32::TRANSPARENT);
        for (i, pixel) in img.pixels().enumerate() {
            let [r, g, b, a] = pixel.0;
            let peak = r.max(b);
            let green = g.saturating_sub(peak);
            if green > 10 && a != 0 {
                shell.pixels[i] = Color32::from_rgba_unmultiplied(r, peak, b, a);
                emitter.pixels[i] =
                    Color32::from_white_alpha(((green as u16 * a as u16) / 255) as u8);
            }
        }
        let load = |name, image| ctx.load_texture(name, image, TextureOptions::LINEAR);
        Some(Self {
            shell: load("product/case", shell),
            emitter: load("product/led", emitter),
        })
    }
}
pub(crate) fn illuminated(p: &Painter, area: Rect, pid: u16, light: Color32) -> Rect {
    let Some(product @ (Product::DeathAdder | Product::Dock)) = Product::from_pid(pid) else {
        return photo(p, area, pid);
    };
    let id = Id::new(("product/lit", product as u8));
    let cached = p.ctx().data(|d| d.get_temp::<LedPhoto>(id));
    let Some(layers) = cached.or_else(|| {
        let value = LedPhoto::load(p.ctx(), product)?;
        p.ctx().data_mut(|d| d.insert_temp(id, value.clone()));
        Some(value)
    }) else {
        return photo(p, area, pid);
    };
    let uv = product.uv();
    let rect = fit(area, layers.shell.size_vec2(), uv);
    p.image(layers.shell.id(), rect, uv, Color32::WHITE);
    p.image(layers.emitter.id(), rect, uv, light);
    rect
}
pub(crate) fn thumbnail(ui: &mut Ui, pid: Option<u16>, size: Vec2) {
    let Some(pid) = pid else { return };
    if Product::from_pid(pid).is_none() {
        return;
    }
    let (area, response) = ui.allocate_exact_size(size, Sense::hover());
    photo(ui.painter(), area, pid);
    response.on_hover_ui(|ui| original(ui, pid));
}
pub(crate) fn original(ui: &mut Ui, pid: u16) {
    ui.label(crate::theme::title(model_name(pid), 16.));
    if matches!(pid, 0x290 | 0x292 | 0x2a6) {
        keyboard::Model::for_pid(Some(pid)).original(ui);
        return;
    }
    let size = if pid == 0x7e {
        vec2(236., 185.)
    } else {
        vec2(185., 294.)
    };
    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
    photo(ui.painter(), area, pid);
}

fn decode_photo(bytes: &[u8]) -> Option<ColorImage> {
    let img = ::image::load_from_memory(bytes).ok()?;
    let size = [img.width() as usize, img.height() as usize];
    // Both Huntsman photos are RGB. Avoid expanding the full image to a
    // temporary RGBA buffer before creating egui's own pixels.
    Some(if let Some(rgb) = img.as_rgb8() {
        ColorImage::from_rgb(size, rgb.as_raw())
    } else {
        ColorImage::from_rgba_unmultiplied(size, img.into_rgba8().as_raw())
    })
}

fn texture(p: &Painter, id: Id, bytes: &[u8]) -> Option<TextureHandle> {
    let ctx = p.ctx();
    if let Some(texture) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(texture);
    }
    let image = decode_photo(bytes)?;
    let texture = ctx.load_texture("product/photo", image, TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    Some(texture)
}

#[test]
fn product_photos_keep_their_exact_color_and_alpha() {
    for product in [
        Product::Huntsman,
        Product::DeathStalker,
        Product::DeathAdder,
        Product::Dock,
    ] {
        let bytes = product.data().0;
        let before = ::image::load_from_memory(bytes).unwrap().to_rgba8();
        let size = [before.width() as usize, before.height() as usize];
        assert!(
            decode_photo(bytes).unwrap()
                == ColorImage::from_rgba_unmultiplied(size, before.as_raw())
        );
    }
}

#[test]
fn crop_is_based_on_pixels_for_landscape_and_square_photos() {
    let area = Rect::from_min_size(pos2(24., 36.), vec2(500., 205.));
    let uv = Rect::from_min_max(pos2(0.1, 0.1), pos2(0.9, 0.9));
    assert!((fit(area, vec2(1500., 1000.), uv).aspect_ratio() - 1.5).abs() < 0.001);
    for pid in [0x7c, 0x7d, 0x290, 0x292, 0x2a6, 0x7e] {
        let product = Product::from_pid(pid).unwrap();
        let image = ::image::load_from_memory(product.data().0).unwrap();
        let uv = product.uv();
        let rect = fit(area, vec2(image.width() as f32, image.height() as f32), uv);
        assert!(area.expand(0.01).contains_rect(rect) && rect.is_positive());
    }
    assert!(Product::from_pid(0xffff).is_none());
}
