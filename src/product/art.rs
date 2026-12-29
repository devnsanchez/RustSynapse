//! Offline device illustrations. Local photographs are optional and never bundled.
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
        let (width, height) = match self {
            Self::Huntsman => (2048, 1203),
            Self::DeathStalker => (1600, 1600),
            Self::Mouse | Self::Dock => (500, 500),
            Self::Detail => (1200, 904),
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
                match self {
                    Self::Mouse => mouse(&p),
                    Self::Dock => dock(&p),
                    Self::Huntsman => keyboard(
                        &p,
                        Model::Huntsman,
                        Rect::from_min_max(pos2(0., 172.), pos2(2048., 812.)),
                    ),
                    Self::DeathStalker => keyboard(
                        &p,
                        Model::DeathStalker,
                        Rect::from_min_max(pos2(20., 492.), pos2(1584., 1016.)),
                    ),
                    Self::Detail => {
                        keyboard(
                            &p,
                            Model::Huntsman,
                            Rect::from_min_size(pos2(24., 92.), vec2(1152., 360.)),
                        );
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

fn keyboard(p: &Painter, model: Model, area: Rect) {
    let board = Board::fit(model, area);
    let unit = board.pitch;
    let huntsman = model == Model::Huntsman;
    p.rect(area, 16, BG, Stroke::new(3_f32, MUTED), StrokeKind::Inside);
    let keys = crate::studio_ui::keyboard(false);
    for k in keys {
        let key = board.key(&k);
        let face = Rect::from_min_max(key.min, key.max - vec2(0., unit * 0.075));
        p.rect_filled(key, 7, Color32::from_gray(6));
        p.rect(
            face,
            7,
            if huntsman { FIELD } else { LINE },
            Stroke::new(1.6_f32, MUTED),
            StrokeKind::Inside,
        );
        // Keep the French number row legible at editing scale.
        let label = match k.index {
            24..=33 => [
                "1 &", "2 é", "3 \"", "4 '", "5 (", "6 -", "7 è", "8 _", "9 ç", "0 à",
            ][k.index - 24],
            _ => k.label,
        };
        let font = (unit * 0.41).min(face.width() * 1.33 / label.chars().count() as f32);
        p.text(
            face.center() - vec2(0., unit * 0.043),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(font),
            if matches!(k.label, "Z" | "Q" | "S" | "D") {
                ACCENT
            } else {
                TEXT
            },
        );
    }
    if huntsman {
        for i in 0..4 {
            let dial = board.media(i);
            let radius = dial.width() * 0.44;
            p.circle(dial.center(), radius, LINE, Stroke::new(2_f32, MUTED));
            if i == 3 {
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
        p.rect(
            wrist,
            18,
            FIELD,
            Stroke::new(2_f32, MUTED),
            StrokeKind::Inside,
        );
        p.rect_stroke(
            wrist.shrink(unit * 0.19),
            13,
            Stroke::new(2_f32, LINE),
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

fn mouse(p: &Painter) {
    let body = Rect::from_min_max(pos2(113., 10.), pos2(368., 490.));
    p.rect(
        body,
        CornerRadius {
            nw: 65,
            ne: 91,
            sw: 112,
            se: 115,
        },
        BG,
        Stroke::new(3_f32, MUTED),
        StrokeKind::Inside,
    );
    p.rect_filled(body.shrink2(vec2(13., 8.)), 98, FIELD);
    p.rect_filled(
        Rect::from_min_max(pos2(142., 18.), pos2(337., 200.)),
        54,
        LINE,
    );
    p.line_segment([pos2(240., 14.), pos2(240., 212.)], Stroke::new(6_f32, BG));
    p.rect_filled(
        Rect::from_center_size(pos2(240., 98.), vec2(47., 108.)),
        20,
        BG,
    );
    p.rect_filled(
        Rect::from_center_size(pos2(240., 98.), vec2(31., 84.)),
        15,
        MUTED,
    );
    for i in -3..=3 {
        let y = 98. + i as f32 * 10.;
        p.line_segment([pos2(229., y), pos2(251., y)], Stroke::new(5_f32, LINE));
    }
    for (x, y) in [(129., 177.), (132., 248.)] {
        p.rect(
            Rect::from_center_size(pos2(x, y), vec2(23., 59.)),
            9,
            LINE,
            Stroke::new(2_f32, MUTED),
            StrokeKind::Inside,
        );
    }
    for y in [174., 199.] {
        p.rect_filled(
            Rect::from_center_size(pos2(240., y), vec2(27., 17.)),
            5,
            MUTED,
        );
    }
    for x in [218., 240., 262.] {
        p.line_segment(
            [pos2(x - 8., 372.), pos2(x + 8., 337.)],
            Stroke::new(7_f32, Color32::GREEN),
        );
    }
}

fn dock(p: &Painter) {
    let base = Rect::from_min_max(pos2(236., 331.), pos2(470., 437.));
    p.rect_filled(base, 28, Color32::GREEN);
    p.rect(
        base.translate(vec2(0., -13.)),
        28,
        BG,
        Stroke::new(3_f32, MUTED),
        StrokeKind::Inside,
    );
    p.rect_filled(
        Rect::from_min_max(pos2(291., 273.), pos2(415., 385.)),
        18,
        LINE,
    );
    p.rect(
        Rect::from_min_max(pos2(266., 245.), pos2(440., 322.)),
        18,
        FIELD,
        Stroke::new(3_f32, MUTED),
        StrokeKind::Inside,
    );
    for x in [333., 373.] {
        p.circle_filled(pos2(x, 282.), 8., crate::theme::GOLD);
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
