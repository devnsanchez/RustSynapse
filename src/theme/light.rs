//! Light behind a product, drawn without extra textures or a continuous animation.
use egui::*;

pub fn halo(p: &Painter, area: Rect, tint: Color32) {
    const SIDES: u32 = 40;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(area.center(), tint);
    for i in 0..SIDES {
        let dir = Vec2::angled(std::f32::consts::TAU * i as f32 / SIDES as f32);
        mesh.colored_vertex(
            area.center() + dir * area.size() * 0.5,
            Color32::TRANSPARENT,
        );
        mesh.add_triangle(0, i + 1, (i + 1) % SIDES + 1);
    }
    p.add(Shape::mesh(mesh));
}

/// Keep the pattern anchored to the product as the viewport scrolls.
pub fn stage(p: &Painter, area: Rect, tint: Color32, emphasis: f32) {
    if !area.is_positive() || !p.clip_rect().intersects(area) {
        return;
    }
    let p = p.with_clip_rect(area);
    halo(&p, area, tint.gamma_multiply(0.26 + 0.11 * emphasis));
    // Fine, crossing ribbons flank the device. Both edges fade into its surface.
    let mut mesh = Mesh::default();
    const STEPS: u32 = 40;
    for strand in 0..13 {
        let offset = strand as f32 / 12.;
        let start = mesh.vertices.len() as u32;
        for i in 0..=STEPS {
            let x = i as f32 / STEPS as f32;
            let y =
                0.53 + 0.18 * (6.2 * x + 1.7 * offset).sin() + (offset - 0.5) * (0.32 - x * 0.22);
            let at = area.lerp_inside(vec2(x, y));
            let fade = (x.min(1. - x) * 5.).min(1.);
            let light = (0.09 + 0.17 * offset + emphasis * 0.18) * fade;
            for dy in [-1., 0., 1.] {
                mesh.colored_vertex(
                    at + vec2(0., dy),
                    if dy == 0. {
                        tint.gamma_multiply(light)
                    } else {
                        Color32::TRANSPARENT
                    },
                );
            }
            if i > 0 {
                for j in 0..2 {
                    let a = start + (i - 1) * 3 + j;
                    mesh.add_triangle(a, a + 1, a + 3);
                    mesh.add_triangle(a + 1, a + 4, a + 3);
                }
            }
        }
    }
    p.add(Shape::mesh(mesh));
}
