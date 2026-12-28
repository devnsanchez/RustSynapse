//! Profile lighting on the actual product photographs. The preview has no HID access.
use crate::product::{
    self,
    keyboard::{Board, Model},
};
use egui::{epaint::Hsva, *};
use rustsynapse::{
    Effect, Lighting,
    studio::{CELLS, COLS},
};

pub(crate) fn lamp(l: Lighting, offset: f32) -> Color32 {
    let c = match l.effect {
        Effect::Off => Color32::from_gray(60),
        Effect::Spectrum | Effect::WaveRight | Effect::WaveLeft => {
            let phase = if l.effect == Effect::WaveLeft {
                -offset
            } else {
                offset
            };
            Color32::from(Hsva::new((0.27 + phase).rem_euclid(1.), 0.66, 1., 1.))
        }
        _ => Color32::from_rgb(l.rgb[0], l.rgb[1], l.rgb[2]),
    };
    c.gamma_multiply(if l.effect == Effect::Off {
        1.
    } else {
        0.17 + 0.83 * l.brightness as f32 / 100.
    })
}

fn keyboard_frame(light: Lighting) -> [[u8; 3]; CELLS] {
    std::array::from_fn(|i| {
        let seed = (i % COLS * 113 + i / COLS * 79) % 17;
        let mut key = light;
        match light.effect {
            Effect::Off => return [0; 3],
            Effect::Starlight { secondary, .. } => {
                if seed > 6 {
                    return [0; 3];
                }
                if seed % 2 == 1 {
                    key.rgb = secondary;
                }
            }
            Effect::Reactive(_) if seed > 2 => return [0; 3],
            _ => {}
        }
        if key.brightness == 0 {
            return [0; 3];
        }
        let c = lamp(key, (i % COLS) as f32 / COLS as f32);
        [c.r(), c.g(), c.b()]
    })
}
pub(crate) fn led(light: Lighting) -> Color32 {
    if light.brightness == 0 || light.effect == Effect::Off {
        Color32::BLACK
    } else {
        let c = lamp(light, 0.);
        Color32::from_rgb(c.r(), c.g(), c.b())
    }
}

pub(crate) fn render(ui: &Ui, r: Rect, pid: u16, light: Lighting) {
    if !r.is_positive() {
        return;
    }
    let p = ui.painter().with_clip_rect(r);
    let lamp = led(light);
    let mut glow = Mesh::default();
    glow.colored_vertex(r.center(), lamp.gamma_multiply(0.30));
    for i in 0..40u32 {
        let dir = Vec2::angled(std::f32::consts::TAU * i as f32 / 40.);
        glow.colored_vertex(r.center() + dir * r.size() * 0.5, Color32::TRANSPARENT);
        glow.add_triangle(0, i + 1, (i + 1) % 40 + 1);
    }
    p.add(Shape::mesh(glow));
    let area = r.shrink2(vec2(8., 6.));
    let rect = match pid {
        0x290 | 0x292 | 0x2a6 => {
            let board = Board::fit(Model::for_pid(Some(pid)), area);
            board.paint(
                &p,
                &crate::studio_ui::keyboard(false),
                Some(&keyboard_frame(light)),
            );
            board.case
        }
        0x7c..=0x7e => product::illuminated(&p, area, pid, lamp),
        _ => return,
    };
    ui.interact(rect, ui.id().with(("original-photo", pid)), Sense::hover())
        .on_hover_ui(|ui| product::original(ui, pid));
}
