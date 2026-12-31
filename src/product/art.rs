//! Offline device illustrations. Local photographs are optional and never bundled.
mod shell;

use super::keyboard::{Board, Model};
use crate::theme::{ACCENT, BG, FIELD, LINE, MUTED, TEXT};
use ::image::{DynamicImage, RgbaImage};
use egui::*;
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use sha2::{Digest, Sha256};
use std::{io::Read, path::Path, sync::OnceLock};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Art {
    Mouse,
    Dock,
    Huntsman,
    DeathStalker,
    Detail,
}

impl Art {
    // Only the five calibrated revisions have matching hit regions.
    fn file(self) -> (&'static str, usize, &'static str) {
        match self {
            Self::Mouse => (
                "deathadder.png",
                152930,
                "d5c14790bfe942e4cc1f848cae35e5e17473a7c47b9f8fa3b6903ef33d8d643f",
            ),
            Self::Dock => (
                "dock.png",
                21064,
                "c21a18f10998983e420683a761413b31726620929df33389266485ce6709d82c",
            ),
            Self::Huntsman => (
                "huntsman.png",
                1105760,
                "f703f359a77a3ed4d3b2ed5b4257d1cdfa3af8d6fc4e00274eabbdb444a2dc20",
            ),
            Self::DeathStalker => (
                "deathstalker.png",
                119348,
                "d3b617598b9d072bef92161fc8b0e772e7571238a1d58346ed24b907e59c5bdb",
            ),
            Self::Detail => (
                "huntsman-top.jpg",
                122416,
                "1527b5a70e8d3e38ba481fd9ddc8bee0350221dc3a62f944be5eb6ab0323ed88",
            ),
        }
    }

    fn read(self, directory: &Path) -> Option<Vec<u8>> {
        let (name, len, digest) = self.file();
        let path = directory.join(name);
        let meta = path.symlink_metadata().ok()?;
        if !meta.is_file() || meta.len() != len as u64 {
            return None;
        }
        let mut bytes = vec![0; len];
        std::fs::File::open(path)
            .ok()?
            .read_exact(&mut bytes)
            .ok()?;
        (format!("{:x}", Sha256::digest(&bytes)) == digest).then_some(bytes)
    }

    pub(super) fn local(self) -> Option<&'static [u8]> {
        static PHOTOS: [OnceLock<Option<Vec<u8>>>; 5] = [const { OnceLock::new() }; 5];
        PHOTOS[self as usize]
            .get_or_init(|| {
                // Tests use an explicit isolated directory or no photos at all.
                let root = std::env::var_os("RUSTSYNAPSE_HOME")
                    .map(std::path::PathBuf::from)
                    .or_else(|| {
                        (!cfg!(test))
                            .then(dirs::data_local_dir)
                            .flatten()
                            .map(|d| d.join("RustSynapse"))
                    })?;
                self.read(&root.join("visuels"))
            })
            .as_deref()
    }

    pub(super) fn image(self) -> DynamicImage {
        if let Some(bytes) = self.local()
            && let Ok(image) = ::image::load_from_memory(bytes)
        {
            return image;
        }
        let (width, height, model, case) = match self {
            Self::Huntsman => (
                2048,
                1203,
                Model::Huntsman,
                Rect::from_min_max(pos2(0., 172.), pos2(2048., 812.)),
            ),
            Self::DeathStalker => (
                1600,
                1600,
                Model::DeathStalker,
                Rect::from_min_max(pos2(20., 492.), pos2(1584., 1016.)),
            ),
            Self::Mouse => return device_texture(shell::mouse),
            Self::Dock => return device_texture(shell::dock),
            Self::Detail => (
                1200,
                904,
                Model::Huntsman,
                Rect::from_min_size(pos2(24., 92.), vec2(1152., 360.)),
            ),
        };
        let ctx = Context::default();
        let area = Rect::from_min_size(Pos2::ZERO, vec2(width as f32, height as f32));
        let output = ctx.run_ui(
            RawInput {
                screen_rect: Some(area),
                ..Default::default()
            },
            |ui| {
                let p = ui.painter().with_clip_rect(area);
                keyboard(&p, model, case);
                if self == Self::Detail {
                    for (n, line) in ["AZERTY FR    /    ISO 105", "Huntsman V3 Pro"]
                        .iter()
                        .enumerate()
                    {
                        p.text(
                            pos2(600., 746. + n as f32 * 46.),
                            Align2::CENTER_CENTER,
                            line,
                            FontId::proportional(if n == 0 { 22. } else { 38. }),
                            if n == 0 { ACCENT } else { TEXT },
                        );
                    }
                }
            },
        );
        let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
        let mut image = RgbaImage::new(width, height);
        EguiSoftwareRender::new(ColorFieldOrder::Rgba)
            .with_caching(false)
            .render(
                &mut BufferMutRef::new(
                    bytemuck::cast_slice_mut(image.as_mut()),
                    width as usize,
                    height as usize,
                ),
                &jobs,
                &output.textures_delta,
                output.pixels_per_point,
            );
        DynamicImage::ImageRgba8(image)
    }
}

fn device_texture(pixel: impl Fn(f32, f32) -> [u8; 4]) -> DynamicImage {
    DynamicImage::ImageRgba8(RgbaImage::from_fn(500, 500, |x, y| {
        ::image::Rgba(pixel(x as f32, y as f32))
    }))
}

fn keyboard(p: &Painter, model: Model, area: Rect) {
    let board = Board::fit(model, area);
    let unit = board.pitch;
    let huntsman = model == Model::Huntsman;
    let rim = Color32::from_rgb(89, 100, 114);
    p.rect(area, 16, BG, Stroke::new(3_f32, rim), StrokeKind::Inside);
    p.rect_stroke(
        area.shrink(5.),
        12,
        Stroke::new(2_f32, LINE),
        StrokeKind::Inside,
    );
    let keys = crate::studio_ui::keyboard(false);
    for k in keys {
        let key = board.key(&k);
        let face = Rect::from_min_max(key.min, key.max - vec2(0., unit * 0.075));
        let movement = matches!(k.label, "Z" | "Q" | "S" | "D");
        p.rect_filled(key.expand(2.), 9, Color32::from_gray(6));
        p.rect_filled(
            key,
            7,
            if movement {
                ACCENT.gamma_multiply(0.58)
            } else {
                LINE
            },
        );
        p.rect(
            face,
            7,
            if movement {
                Color32::from_rgb(30, 50, 69)
            } else if huntsman {
                FIELD
            } else {
                LINE
            },
            Stroke::new(1.6_f32, if movement { ACCENT } else { rim }),
            StrokeKind::Inside,
        );
        p.line_segment(
            [
                face.left_top() + vec2(6., 1.),
                face.right_top() + vec2(-6., 1.),
            ],
            Stroke::new(2_f32, if movement { ACCENT } else { MUTED }),
        );
        // Keep the French number row legible at editing scale.
        let label = match k.index {
            24..=33 => [
                "1 &", "2 é", "3 \"", "4 '", "5 (", "6 -", "7 è", "8 _", "9 ç", "0 à",
            ][k.index - 24],
            _ => k.label,
        };
        // The texture is built with egui's bundled fonts. Some distributions
        // lack the arrows, so draw them directly in key coordinates.
        let center = face.center() - vec2(0., unit * 0.043);
        if let Some(direction) = match label {
            "↑" | "Pg↑" => Some(Vec2::UP),
            "↓" | "Pg↓" => Some(Vec2::DOWN),
            "←" => Some(Vec2::LEFT),
            "→" => Some(Vec2::RIGHT),
            "↖" => Some(vec2(-1., -1.).normalized()),
            _ => None,
        } {
            let page = label.starts_with("Pg");
            let origin = if page {
                p.text(
                    center - vec2(unit * 0.11, 0.),
                    Align2::CENTER_CENTER,
                    "Pg",
                    FontId::proportional(unit * 0.31),
                    TEXT,
                );
                center + vec2(unit * 0.21, 0.)
            } else {
                center
            };
            let length = unit * if page { 0.16 } else { 0.21 };
            let tip = origin + direction * length;
            let stroke = Stroke::new(unit * 0.044, TEXT);
            p.line_segment([origin - direction * length, tip], stroke);
            for side in [-1., 1.] {
                let wing = direction.rot90() * side - direction;
                p.line_segment([tip, tip + wing * length * 0.63], stroke);
            }
            continue;
        }
        let font = (unit * 0.41).min(face.width() * 1.33 / label.chars().count() as f32);
        p.text(
            center,
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(font),
            if movement { ACCENT } else { TEXT },
        );
    }
    if huntsman {
        for i in 0..4 {
            let dial = board.media(i);
            let radius = dial.width() * 0.44;
            p.circle(dial.center(), radius, FIELD, Stroke::new(2_f32, rim));
            if i == 3 {
                for step in 0..36 {
                    let tick = Vec2::angled(step as f32 * std::f32::consts::TAU / 36.) * radius;
                    p.line_segment(
                        [dial.center() + tick * 0.84, dial.center() + tick],
                        Stroke::new(2_f32, rim),
                    );
                }
                p.circle_stroke(dial.center(), radius * 0.75, Stroke::new(2_f32, ACCENT));
                p.line_segment(
                    [
                        dial.center() - vec2(0., radius * 0.9),
                        dial.center() - vec2(0., radius * 0.47),
                    ],
                    Stroke::new(3_f32, TEXT),
                );
            } else {
                p.text(
                    dial.center(),
                    Align2::CENTER_CENTER,
                    ["−", "II", "+"][i],
                    FontId::proportional(radius),
                    TEXT,
                );
            }
        }
        let wrist = Rect::from_min_size(
            area.left_bottom() + vec2(0., unit * 0.24),
            vec2(area.width(), unit * 4.05),
        );
        p.rect(wrist, 18, BG, Stroke::new(2_f32, rim), StrokeKind::Inside);
        p.rect(
            wrist.shrink(unit * 0.12),
            13,
            FIELD,
            Stroke::new(3_f32, LINE),
            StrokeKind::Inside,
        );
        for i in [-1., 0., 1.] {
            let c = wrist.center() + vec2(i * unit * 0.26, 0.);
            p.line_segment(
                [
                    c - vec2(unit * 0.12, -unit * 0.24),
                    c + vec2(unit * 0.12, -unit * 0.24),
                ],
                Stroke::new(unit * 0.075, MUTED),
            );
        }
    }
}

#[test]
fn all_local_photos_are_calibrated_when_testing_the_optional_set() {
    if std::env::var_os("RUSTSYNAPSE_TEST_PHOTOS").is_some() {
        for art in [
            Art::Mouse,
            Art::Huntsman,
            Art::DeathStalker,
            Art::Dock,
            Art::Detail,
        ] {
            assert!(art.local().is_some(), "{}", art.file().0);
        }
    }
}

#[test]
fn malformed_optional_file_never_reaches_the_decoder() {
    let root = std::env::temp_dir().join(format!("rustsynapse-art-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let art = Art::Dock;
    let (name, len, _) = art.file();
    assert!(art.read(&root).is_none());
    std::fs::write(root.join(name), vec![0u8; len]).unwrap();
    assert!(art.read(&root).is_none());
    std::fs::remove_file(root.join(name)).unwrap();
    std::fs::remove_dir(root).unwrap();
}
