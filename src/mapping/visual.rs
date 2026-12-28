//! Consistent controls shared by Windows assignments and firmware editing.
use super::*;

pub(crate) fn tab(ui: &mut Ui, label: &str, active: bool) -> Response {
    let response = ui
        .add(
            Button::new(RichText::new(label).font(bold(14.)).color(if active {
                ACCENT
            } else {
                MUTED
            }))
            .frame(false)
            .min_size(vec2(0., 31.)),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    if active || response.hovered() {
        let r = response.rect.shrink2(vec2(5., 0.));
        ui.painter().line_segment(
            [r.left_bottom(), r.right_bottom()],
            Stroke::new(2_f32, if active { ACCENT } else { LINE }),
        );
    }
    response
}

pub(crate) fn keyboard_photo(ui: &mut Ui, model: Model, max_width: f32) -> Board {
    let width = ui.available_width();
    // Leave room for the controls below both assignment views on a short screen.
    let max_height = (ui.clip_rect().height() - 208.).max(212.);
    let height = ((width - 12.).min(max_width) / model.aspect() + 12.).min(max_height);
    let (area, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let board = Board::fit(model, area.shrink(6.));
    ui.painter().rect_filled(area, 6, BG);
    board.paint(ui.painter(), &[], None);
    board
}

pub(crate) fn key_face(
    ui: &Ui,
    model: Model,
    r: Rect,
    label: &str,
    selected: bool,
    colors: (Color32, Color32),
) {
    let (bg, fg) = colors;
    let p = ui.painter();
    let unit = r.height().min(r.width());
    if model == Model::Huntsman {
        // Preserve the actual legends, including the second and third symbols.
        if selected || fg == ACCENT || bg == LINE {
            let width = if selected { 2_f32 } else { 1_f32 };
            p.rect_stroke(
                r.expand(1.),
                3,
                Stroke::new(width + 1.5, Color32::from_black_alpha(165)),
                StrokeKind::Inside,
            );
            p.rect_stroke(
                r,
                3,
                Stroke::new(
                    width,
                    if selected || fg == ACCENT {
                        ACCENT
                    } else {
                        TEXT
                    },
                ),
                StrokeKind::Inside,
            );
        }
        return;
    }
    // Only the DeathStalker image has printed US legends.
    let face = r.shrink(unit * 0.095).translate(vec2(0., -unit * 0.045));
    let bg = if bg == FIELD {
        Color32::from_gray(36)
    } else {
        bg
    };
    p.rect_filled(
        face,
        2,
        if selected {
            bg
        } else {
            Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), 207)
        },
    );
    if selected || fg == ACCENT {
        p.rect_stroke(
            r,
            3,
            Stroke::new(if selected { 2_f32 } else { 1. }, ACCENT),
            StrokeKind::Inside,
        );
    }
    let font_size = (unit * 0.42)
        .clamp(9., 15.)
        .min((face.width() - 1.) / (label.chars().count() as f32 * 0.58));
    p.text(
        face.center(),
        Align2::CENTER_CENTER,
        label,
        bold(font_size),
        fg,
    );
}

pub(crate) struct Source {
    pub label: String,
    pub detail: String,
    pub active: bool,
    pub enabled: bool,
}

struct Pin {
    label: Rect,
    hit: Rect,
    right: bool,
}

fn mouse_pins(area: Rect, photo: Rect) -> [Pin; 5] {
    // Positions on the original 500 × 500 DeathAdder photo, before cropping.
    // Button 5 is the front switch. The three wheel actions share one roller.
    let [x0, y0, x1, y1] = crate::product::MOUSE_UV;
    let uv_size = vec2(x1 - x0, y1 - y0);
    let gap = (area.width() * 0.07).clamp(16., 80.);
    let width = ((area.width() - photo.width()) * 0.5 - gap - 8.).clamp(1., 212.);
    [
        (false, 129., 177., 0.32),
        (false, 132., 248., 0.66),
        (true, 240., 74., 0.17),
        (true, 240., 98., 0.47),
        (true, 240., 122., 0.77),
    ]
    .map(|(right, x, y, row)| {
        let relative = (vec2(x, y) / 500. - vec2(x0, y0)) / uv_size;
        let mark = photo.lerp_inside(relative);
        let height = if right {
            // Leave no overlap between the three wheel hit targets.
            photo.height() * 23. / (500. * uv_size.y)
        } else {
            24.
        };
        let left = if right {
            photo.right() + gap
        } else {
            photo.left() - gap - width
        };
        let top = area.top() + area.height() * row - 25.;
        Pin {
            label: Rect::from_min_size(pos2(left, top), vec2(width, 50.)),
            hit: Rect::from_center_size(mark, vec2(20., height)),
            right,
        }
    })
}

/// Two side switches and the three logical wheel events. The labels and the
/// markers are both clickable. Firmware-specific controls stay in the list.
pub(crate) fn diagram(
    ui: &mut Ui,
    sources: [Source; 5],
    light: rustsynapse::Lighting,
) -> Option<usize> {
    let width = ui.available_width();
    let height = (width * 0.41).clamp(225., 248.);
    let (r, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let p = ui.painter().with_clip_rect(r);
    p.rect_filled(r, 6, BG);
    if light.brightness > 0 && light.effect != rustsynapse::Effect::Off {
        let mut glow = Mesh::default();
        glow.colored_vertex(r.center(), preview::lamp(light, 0.).gamma_multiply(0.33));
        for i in 0..32_u32 {
            let v = Vec2::angled(std::f32::consts::TAU * i as f32 / 32.);
            glow.colored_vertex(r.center() + v * height * 0.58, Color32::TRANSPARENT);
            glow.add_triangle(0, i + 1, (i + 1) % 32 + 1);
        }
        p.add(Shape::mesh(glow));
    }
    let photo = crate::product::illuminated(&p, r.shrink(8.), 0x7d, preview::led(light));
    let mut clicked = None;
    for (i, (source, pin)) in sources.iter().zip(mouse_pins(r, photo)).enumerate() {
        let rect = pin.label;
        let mark = pin.hit.center();
        let right = pin.right;
        let sense = if source.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let label = ui.interact(rect, ui.id().with(("mouse-label", i)), sense);
        let dot = ui.interact(pin.hit, ui.id().with(("mouse-dot", i)), sense);
        let focused = label.has_focus() || dot.has_focus();
        let response = label.union(dot);
        let hover = source.enabled && (response.hovered() || focused);
        if source.active || hover {
            p.rect_filled(rect, 5, if source.active { SELECTED } else { FIELD });
        }
        let ink = if source.active || hover {
            ACCENT
        } else if source.enabled {
            TEXT
        } else {
            MUTED
        };
        let edge = if source.active || hover {
            ACCENT
        } else if source.enabled {
            MUTED
        } else {
            Color32::from_gray(102)
        };
        let anchor = if right {
            rect.left_center()
        } else {
            rect.right_center()
        };
        let indent = vec2(if right { 10. } else { -10. }, 0.);
        p.add(Shape::line(
            vec![anchor, anchor - indent, mark + indent, mark],
            Stroke::new(if source.active || hover { 1.8_f32 } else { 1. }, edge),
        ));
        p.circle_filled(mark, 4.8, BG);
        p.circle_filled(mark, if source.active || hover { 3.6 } else { 2.8 }, edge);
        let edge_x = if right { rect.left() } else { rect.right() };
        p.line_segment(
            [
                pos2(edge_x, rect.top() + 5.),
                pos2(edge_x, rect.bottom() - 5.),
            ],
            Stroke::new(if source.active { 3_f32 } else { 1_f32 }, edge),
        );
        let text = p.with_clip_rect(rect.shrink(2.));
        let align = if right {
            Align2::LEFT_CENTER
        } else {
            Align2::RIGHT_CENTER
        };
        text.text(
            anchor + indent - vec2(0., if source.detail.is_empty() { 0. } else { 10. }),
            align,
            &source.label,
            bold(if rect.width() < 105. { 13. } else { 14.5 }),
            ink,
        );
        if !source.detail.is_empty() {
            let mut job = text::LayoutJob::simple_singleline(
                source.detail.clone(),
                FontId::proportional(13.),
                MUTED,
            );
            job.wrap = text::TextWrapping::truncate_at_width((rect.width() - 16.).max(1.));
            let galley = text.layout_job(job);
            let bounds = align.anchor_size(anchor + indent + vec2(0., 10.), galley.size());
            text.galley(bounds.min, galley, MUTED);
        }
        if source.enabled && response.clicked() {
            clicked = Some(i);
        }
        response
            .on_hover_cursor(if source.enabled {
                CursorIcon::PointingHand
            } else {
                CursorIcon::NotAllowed
            })
            .on_hover_text(if source.detail.is_empty() {
                source.label.clone()
            } else {
                format!("{} · {}", source.label, source.detail)
            });
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_labels_and_targets_stay_separate_in_both_layouts() {
        let [x0, y0, x1, y1] = crate::product::MOUSE_UV;
        for (width, height) in [(380., 225.), (430., 225.), (840., 248.), (1300., 248.)] {
            let area = Rect::from_min_size(pos2(100., 80.), vec2(width, height));
            let size = vec2((x1 - x0) / (y1 - y0), 1.) * (height - 16.);
            let photo = Rect::from_center_size(area.center(), size);
            let pins = mouse_pins(area, photo);
            for (i, pin) in pins.iter().enumerate() {
                assert!(area.contains_rect(pin.label));
                assert!(pin.label.width() >= 90.);
                assert!(!photo.intersects(pin.label));
                assert!(photo.contains_rect(pin.hit));
                for other in &pins[..i] {
                    assert!(!pin.hit.intersects(other.hit));
                    assert!(!pin.label.intersects(other.label));
                }
            }
            assert!(pins[0].hit.center().y < pins[1].hit.center().y);
            assert!(pins[2].hit.center().y < pins[3].hit.center().y);
            assert!(pins[3].hit.center().y < pins[4].hit.center().y);
        }
    }
}
