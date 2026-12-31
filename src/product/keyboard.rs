//! Project the French ISO layout onto the switch centres in the product photos.
//! The lighting matrix, physical key IDs and Windows shortcuts stay independent.
use crate::studio_ui::Keycap;
use egui::*;
use rustsynapse::studio::{CELLS, Rgb};

use super::Art;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) enum Model {
    #[default]
    Huntsman,
    DeathStalker,
}

impl Model {
    pub(crate) fn for_pid(pid: Option<u16>) -> Self {
        match pid {
            Some(0x290 | 0x292) => Self::DeathStalker,
            _ => Self::Huntsman,
        }
    }

    fn art(self) -> Art {
        match self {
            Self::Huntsman => Art::Huntsman,
            Self::DeathStalker => Art::DeathStalker,
        }
    }

    pub(crate) fn native_legends(self) -> bool {
        self == Self::Huntsman || self.art().local().is_none()
    }

    pub(crate) fn detail_photo(self) -> bool {
        match self {
            Self::Huntsman => Art::Detail.local().is_some(),
            Self::DeathStalker => Art::DeathStalker.local().is_some(),
        }
    }

    fn cropped(self) -> Option<::image::RgbaImage> {
        let crop = self.calibration().0;
        let scale = if self == Self::DeathStalker && self.native_legends() {
            4
        } else {
            1
        };
        Some(
            self.art()
                .image()
                .crop_imm(
                    crop.min.x as u32 * scale,
                    crop.min.y as u32 * scale,
                    crop.width() as u32 * scale,
                    crop.height() as u32 * scale,
                )
                .into_rgba8(),
        )
    }

    fn photo(self, ctx: &Context, width: f32) -> Option<TextureHandle> {
        // The software renderer samples one texel. Filter small illustrations
        // once per size tier instead of losing thin legends or caching every resize.
        let pixels = width * ctx.pixels_per_point();
        let tier = if self.art().local().is_some() || pixels > 1280. {
            0
        } else if pixels > 640. {
            1024
        } else {
            512
        };
        let id = Id::new(("keybed/photo", self as u8, tier));
        if let Some(texture) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
            return Some(texture);
        }
        let img = self.cropped()?;
        let img = if tier == 0 {
            img
        } else {
            let height = (tier as f32 / self.aspect()).round() as u32;
            ::image::imageops::thumbnail(&img, tier, height)
        };
        let size = [img.width() as usize, img.height() as usize];
        let photo = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
        let texture = ctx.load_texture("keyboard/photo", photo, TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
        Some(texture)
    }

    // Visible case, origin of Escape, distance between key centres, in photo pixels.
    fn calibration(self) -> (Rect, Pos2, f32) {
        match self {
            Self::Huntsman => (
                Rect::from_min_max(pos2(0., 172.), pos2(2048., 812.)),
                pos2(30.3, 216.2),
                87.37,
            ),
            Self::DeathStalker => (
                Rect::from_min_max(pos2(5., 123.), pos2(396., 254.)),
                pos2(13.5, 135.),
                16.6,
            ),
        }
    }

    pub(crate) fn aspect(self) -> f32 {
        self.calibration().0.aspect_ratio()
    }

    /// Full original photograph, including the wrist rest and source credit.
    pub(crate) fn original(self, ui: &mut Ui) {
        let (source, uv, caption) = match self {
            Self::Huntsman => (
                Art::Detail,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                if self.detail_photo() {
                    "Huntsman V3 Pro   ·   AZERTY FR   ·   Photo PhonAndroid"
                } else {
                    "Huntsman V3 Pro   ·   AZERTY FR   ·   Schéma"
                },
            ),
            Self::DeathStalker => (
                Art::DeathStalker,
                Rect::from_min_max(pos2(0., 0.17), pos2(1., 0.65)),
                if self.detail_photo() {
                    "DeathStalker V2 Pro   ·   Photo QWERTY, repères français dans l’éditeur"
                } else {
                    "DeathStalker V2 Pro   ·   AZERTY FR   ·   Schéma"
                },
            ),
        };
        if let Some(texture) =
            super::texture(ui.painter(), Id::new(("original", self as u8)), source)
        {
            let display = ui.ctx().content_rect().size();
            let pixels = uv.size() * texture.size_vec2();
            let scale =
                ((display.x * 0.68).min(940.) / pixels.x).min((display.y * 0.71) / pixels.y);
            let size = pixels * scale;
            ui.set_width(size.x);
            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().image(texture.id(), r, uv, Color32::WHITE);
            ui.label(crate::theme::hint(caption));
        }
    }

    pub(crate) fn photo_button(self, ui: &mut Ui) {
        let response = ui
            .add(
                Button::new(RichText::new("\u{E722}").font(crate::theme::glyph(16.)))
                    .frame(false)
                    .min_size(Vec2::splat(28.)),
            )
            .on_hover_text(if self.detail_photo() {
                "Voir la photo d’origine du clavier"
            } else {
                "Voir le clavier en détail"
            });
        Popup::menu(&response).show(|ui| self.original(ui));
    }
}

pub(crate) struct Board {
    pub model: Model,
    pub case: Rect,
    pub pitch: f32,
    start: Pos2,
}

impl Board {
    pub(crate) fn fit(model: Model, area: Rect) -> Self {
        let (crop, origin, step) = model.calibration();
        let scale = (area.width() / crop.width()).min(area.height() / crop.height());
        let case = Rect::from_center_size(area.center(), crop.size() * scale);
        Self {
            model,
            case,
            pitch: step * scale,
            start: case.min + (origin - crop.min) * scale,
        }
    }

    pub(crate) fn key(&self, k: &Keycap) -> Rect {
        // The gaps on both sides of the arrow cluster are just over 1/3 of a key.
        let mut offset = k.bounds.min.to_vec2();
        let (nav_gap, keypad_gap) = match self.model {
            Model::Huntsman => (0.015, 0.02),
            Model::DeathStalker => (0.06, 0.10),
        };
        if offset.x >= 18.6 {
            offset.x += keypad_gap;
        } else if offset.x >= 15.3 {
            offset.x += nav_gap;
        }
        Rect::from_min_size(
            self.start + offset * self.pitch,
            k.bounds.size() * self.pitch,
        )
        .shrink(self.pitch * 0.046)
    }

    pub(crate) fn media(&self, index: usize) -> Rect {
        let (x, diameter) = [(1701., 60.), (1788., 60.), (1876., 60.), (1988., 117.)][index];
        let scale = self.case.width() / 2048.;
        Rect::from_center_size(
            self.case.min + vec2(x, 260. - 172.) * scale,
            Vec2::splat(diameter * scale),
        )
    }

    /// Separate the plate and the backlight once per model. The same texture
    /// coordinates are used for static editing, animated frames and assignments.
    pub(crate) fn paint(&self, p: &Painter, keys: &[Keycap], lights: Option<&[Rgb; CELLS]>) {
        let unit = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
        // The unlit editors only need the photo. The Studio only needs the
        // two LED layers. Keep each mode lazy even on the first visit.
        let Some(lights) = lights else {
            if let Some(photo) = self.model.photo(p.ctx(), self.case.width()) {
                p.image(photo.id(), self.case, unit, Color32::WHITE);
            }
            return;
        };
        // The illustration already includes neutral keycaps and legends.
        // Share the editing texture and only tint a small strip on each key.
        if self.model.art().local().is_none() {
            if let Some(plate) = self.model.photo(p.ctx(), self.case.width()) {
                p.image(plate.id(), self.case, unit, Color32::WHITE);
                let mut leds = Mesh::default();
                leds.reserve_vertices(keys.len() * 4);
                leds.reserve_triangles(keys.len() * 2);
                for k in keys {
                    let r = self
                        .key(k)
                        .shrink2(vec2(self.pitch * 0.085, self.pitch * 0.025));
                    let strip = Rect::from_min_max(
                        r.left_bottom() - vec2(0., self.pitch * 0.135),
                        r.right_bottom(),
                    );
                    let [red, green, blue] = lights[k.index];
                    leds.add_colored_rect(strip, Color32::from_rgb(red, green, blue));
                }
                p.add(Shape::mesh(leds));
            }
            return;
        }
        let id = Id::new(("keybed", self.model as u8));
        let cached = p.ctx().data(|d| d.get_temp::<Textures>(id));
        let Some(textures) = cached.or_else(|| {
            let textures = Textures::load(p.ctx(), self.model)?;
            p.ctx().data_mut(|d| d.insert_temp(id, textures.clone()));
            Some(textures)
        }) else {
            return;
        };
        p.image(textures.plate.id(), self.case, unit, Color32::WHITE);
        let mut glow = Mesh::with_texture(textures.light.id());
        glow.reserve_vertices(keys.len() * 4);
        glow.reserve_triangles(keys.len() * 2);
        let uv = emath::RectTransform::from_to(self.case, unit);
        for key in keys {
            let r = self
                .key(key)
                .expand(self.pitch * 0.095)
                .intersect(self.case);
            let [r8, g8, b8] = lights[key.index];
            glow.add_rect_with_uv(r, uv.transform_rect(r), Color32::from_rgb(r8, g8, b8));
        }
        p.add(Shape::mesh(glow));
    }
}

#[derive(Clone)]
struct Textures {
    plate: TextureHandle,
    light: TextureHandle,
}

impl Textures {
    fn load(ctx: &Context, model: Model) -> Option<Self> {
        let img = model.cropped()?;
        let size = [img.width() as usize, img.height() as usize];
        let mut plate = ColorImage::filled(size, Color32::TRANSPARENT);
        let mut light = ColorImage::filled(size, Color32::TRANSPARENT);
        for (i, px) in img.pixels().enumerate() {
            let [r, g, b, a] = px.0;
            let peak = r.max(g).max(b);
            let low = r.min(g).min(b);
            // Retain the texture of the brushed metal and shadows when LEDs are off.
            let neutral = match model {
                Model::Huntsman => low.saturating_add((peak - low) / 3).min(105),
                Model::DeathStalker => low.saturating_add((peak - low) / 6).min(78),
            };
            plate.pixels[i] = Color32::from_rgba_unmultiplied(neutral, neutral, neutral, a);
            let alpha = peak
                .saturating_sub(52)
                .saturating_add((peak - low) / 4)
                .min(a);
            light.pixels[i] = Color32::from_white_alpha(alpha);
        }
        let load = |name, img| ctx.load_texture(name, img, TextureOptions::LINEAR);
        Some(Self {
            plate: load("keyboard/plate", plate),
            light: load("keyboard/backlight", light),
        })
    }
}

#[cfg(test)]
pub(crate) fn assert_native_legends(frame: &FullOutput) -> Rect {
    let case = frame
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Mesh(m)
                if m.texture_id != TextureId::default()
                    && m.calc_bounds().height() > 100.
                    && (m.calc_bounds().aspect_ratio() - Model::Huntsman.aspect()).abs() < 0.01 =>
            {
                Some(m.calc_bounds())
            }
            _ => None,
        })
        .expect("photo AZERTY du Huntsman");
    let keys = crate::studio_ui::keyboard(false);
    for shape in &frame.shapes {
        if let Shape::Text(t) = &shape.shape
            && case.contains(t.visual_bounding_rect().center())
        {
            assert!(
                !keys.iter().any(|k| k.label == t.galley.text()),
                "Légende ajoutée sur la photo : {}",
                t.galley.text()
            );
        }
    }
    case
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio_ui::keyboard;

    #[test]
    fn only_load_the_needed_keyboard_textures_once() {
        let keys = keyboard(false);
        let model = Model::Huntsman;
        let board = Board::fit(model, model.calibration().0);
        let lights = [[80, 60, 200]; CELLS];
        for start_lit in [true, false] {
            let ctx = Context::default();
            let paint = |lit: bool| {
                let out = ctx.run_ui(RawInput::default(), |ui| {
                    board.paint(ui.painter(), &keys, lit.then_some(&lights));
                });
                out.textures_delta
                    .set
                    .iter()
                    .filter(|(id, delta)| {
                        *id != TextureId::default() && delta.image.size() == [2048, 640]
                    })
                    .count()
            };
            let photos = model.art().local().is_some();
            assert_eq!(paint(start_lit), if start_lit && photos { 2 } else { 1 });
            assert_eq!(paint(start_lit), 0);
            assert_eq!(
                paint(!start_lit),
                if !photos {
                    0
                } else if start_lit {
                    1
                } else {
                    2
                }
            );
            assert_eq!(paint(start_lit), 0);
        }
    }

    #[test]
    fn huntsman_detail_and_layout_keep_the_original_geometry() {
        for (src, size) in [(Art::Huntsman, (2048, 1203)), (Art::Detail, (1200, 904))] {
            let img = src.image();
            assert_eq!((img.width(), img.height()), size);
            assert!(
                img.into_rgba8()
                    .pixels()
                    .any(|pixel| pixel[3] == 255 && pixel[0] > 170)
            );
        }
    }

    #[test]
    fn huntsman_original_shows_the_whole_physical_keyboard_and_wrist_rest() {
        let ctx = Context::default();
        crate::theme::setup(&ctx);
        for screen in [vec2(960., 635.), vec2(1600., 950.)] {
            let frame = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)),
                    ..Default::default()
                },
                |ui| super::super::original(ui, 0x2a6),
            );
            let (r, uv) = frame
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Mesh(m) if m.texture_id != TextureId::default() => {
                        let mut uv = Rect::NOTHING;
                        for v in &m.vertices {
                            uv.extend_with(v.uv);
                        }
                        Some((m.calc_bounds(), uv))
                    }
                    _ => None,
                })
                .expect("photo du clavier physique");
            assert_eq!(uv, Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)));
            assert!((r.aspect_ratio() - 1200. / 904.).abs() < 0.001);
            assert!(Rect::from_min_size(Pos2::ZERO, screen).contains_rect(r));
            assert!(frame.shapes.iter().any(|s|matches!(&s.shape,Shape::Text(t) if t.galley.text().contains("AZERTY FR") && t.galley.text().contains(if Model::Huntsman.detail_photo() {"PhonAndroid"} else {"Schéma"}))));
        }
    }

    #[test]
    fn photos_and_iso_targets_share_the_same_geometry() {
        let keys = keyboard(false);
        for model in [Model::Huntsman, Model::DeathStalker] {
            let img = model.art().image();
            let crop = model.calibration().0;
            assert!(img.width() as f32 >= crop.max.x && img.height() as f32 >= crop.max.y);
            for w in [380., 560., 902., 1180., 1480.] {
                let area = Rect::from_min_size(pos2(88., 153.), vec2(w, 338.));
                let board = Board::fit(model, area);
                assert!(area.expand(0.01).contains_rect(board.case));
                for (i, k) in keys.iter().enumerate() {
                    let r = board.key(k);
                    assert!(board.case.contains_rect(r), "{} {r:?}", k.label);
                    assert!(
                        keys[..i]
                            .iter()
                            .all(|other| !r.intersects(board.key(other)))
                    );
                }
            }
        }
        let crop = Model::Huntsman.calibration().0;
        let board = Board::fit(Model::Huntsman, crop);
        for (index, x, y) in [
            (1, 74., 260.),     // Escape
            (3, 249., 260.),    // F1
            (46, 205., 462.),   // A
            (47, 292., 462.),   // Z
            (48, 380., 462.),   // E
            (49, 467., 462.),   // R
            (50, 555., 462.),   // T
            (51, 642., 462.),   // Y
            (68, 227., 550.),   // Q
            (69, 314., 550.),   // S
            (70, 402., 550.),   // D
            (79, 1189., 550.),  // *
            (90, 183., 638.),   // < >
            (91, 270., 638.),   // W
            (117, 631., 725.),  // Space
            (104, 1500., 638.), // Up
            (41, 1788., 375.),  // /
            (130, 1876., 725.), // keypad period
        ] {
            let k = keys.iter().find(|k| k.index == index).unwrap();
            assert!(
                board.key(k).center().distance(pos2(x, y)) < 3.,
                "{}",
                k.label
            );
        }
        for i in 0..4 {
            assert!(board.case.contains_rect(board.media(i)));
            assert!(
                keys.iter()
                    .all(|k| !board.media(i).intersects(board.key(k)))
            );
        }
    }
}
