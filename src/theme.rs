use egui::*;

// The interface accent is independent of the RGB values sent to devices.
pub const BG: Color32 = Color32::from_gray(20);
pub const RAIL: Color32 = BG;
pub const PANEL: Color32 = Color32::from_gray(29);
pub const FIELD: Color32 = Color32::from_gray(42);
pub const LINE: Color32 = Color32::from_gray(55);
pub const BORDER: Color32 = Color32::from_gray(149);
pub const FOCUS: Color32 = Color32::from_gray(229);
pub const TEXT: Color32 = Color32::from_gray(245);
pub const MUTED: Color32 = Color32::from_gray(181);
pub const GREEN: Color32 = Color32::from_rgb(101, 223, 136);
pub const GREEN_BG: Color32 = Color32::from_rgb(34, 52, 47);
pub const GOLD: Color32 = Color32::from_rgb(255, 209, 128);
pub const RED: Color32 = Color32::from_rgb(255, 157, 159);

pub fn setup(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let dir = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:\\Windows".into())
        .join("Fonts");
    for (name, file) in [
        ("ui", "segoeui.ttf"),
        ("bold", "seguisb.ttf"),
        ("glyph", "segmdl2.ttf"),
    ] {
        let family = FontFamily::Name(name.into());
        let mut fallback = fonts.families[&FontFamily::Proportional].clone();
        if let Ok(bytes) = std::fs::read(dir.join(file)) {
            fonts
                .font_data
                .insert(name.into(), FontData::from_owned(bytes).into());
            fallback.insert(0, name.into());
        }
        fonts.families.insert(
            if name == "ui" {
                FontFamily::Proportional
            } else {
                family
            },
            fallback,
        );
    }
    ctx.set_fonts(fonts);
    let mut v = Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.window_stroke = Stroke::new(1_f32, LINE);
    v.extreme_bg_color = BG;
    v.override_text_color = Some(TEXT);
    v.text_cursor.stroke.color = FOCUS;
    v.selection.bg_fill = Color32::from_rgb(36, 105, 54);
    v.selection.stroke = Stroke::new(1_f32, GREEN);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, LINE);
    v.widgets.inactive.weak_bg_fill = FIELD;
    v.widgets.inactive.bg_fill = FIELD;
    v.widgets.inactive.bg_stroke = Stroke::new(1_f32, BORDER);
    v.widgets.hovered.weak_bg_fill = LINE;
    v.widgets.hovered.bg_stroke = Stroke::new(1_f32, MUTED);
    v.widgets.hovered.bg_fill = LINE;
    v.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, GREEN);
    v.widgets.active.weak_bg_fill = GREEN_BG;
    v.widgets.active.bg_fill = GREEN_BG;
    v.widgets.active.bg_stroke = Stroke::new(1_f32, GREEN);
    v.hyperlink_color = GREEN;
    v.widgets.active.fg_stroke = Stroke::new(1.5_f32, GREEN);
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = vec2(8., 7.);
        s.spacing.interact_size.y = 28.;
        s.spacing.button_padding = vec2(14., 7.);
        s.spacing.combo_height = 260.;
        s.spacing.text_edit_width = 180.;
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(14.));
        s.text_styles.insert(TextStyle::Button, bold(14.));
        s.text_styles.insert(TextStyle::Heading, bold(24.));
    });
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn glyph(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("glyph".into()))
}
pub fn title(s: impl Into<String>, size: f32) -> RichText {
    RichText::new(s).font(bold(size)).color(TEXT)
}
pub fn hint(s: impl Into<String>) -> RichText {
    RichText::new(s).size(14.).color(MUTED)
}
pub fn cap(s: &str) -> RichText {
    RichText::new(s)
        .font(bold(12.))
        .extra_letter_spacing(0.35)
        .color(MUTED)
}
pub fn panel() -> Frame {
    Frame::new()
        .fill(PANEL)
        .corner_radius(10)
        .inner_margin(Margin::symmetric(20, 16))
}
pub fn focus_ring(ui: &Ui, response: &Response) {
    focus_ring_on(ui, response, false);
}

fn focus_ring_on(ui: &Ui, response: &Response, bright: bool) {
    if response.has_focus() && !ui.input(|i| i.pointer.any_down()) {
        ui.painter().rect_stroke(
            // Leave the active tab / row marker visible when it also has focus.
            response.rect.shrink(3.),
            6,
            Stroke::new(2_f32, if bright { BG } else { FOCUS }),
            StrokeKind::Inside,
        );
    }
}

pub fn selection(ui: &Ui, response: &Response, active: bool, horizontal: bool) {
    let r = response.rect;
    if active || response.hovered() {
        ui.painter()
            .rect_filled(r, 6, if active { GREEN_BG } else { FIELD });
    }
    if active {
        let mark = if horizontal {
            Rect::from_center_size(r.center_bottom() - vec2(0., 1.), vec2(14., 2.))
        } else {
            Rect::from_center_size(r.left_center() + vec2(1., 0.), vec2(2., 14.))
        };
        ui.painter().rect_filled(mark, 1, GREEN);
    }
    focus_ring(ui, response);
}
pub fn btn(ui: &mut Ui, label: &str, primary: bool) -> Response {
    let c = if primary { BG } else { TEXT };
    let response = ui.add(
        Button::new(RichText::new(label).font(bold(14.)).color(c))
            .min_size(vec2(0., 36.))
            .fill(if primary { GREEN } else { FIELD })
            .stroke(Stroke::NONE)
            .corner_radius(6),
    );
    focus_ring_on(ui, &response, primary);
    response.on_hover_cursor(CursorIcon::PointingHand)
}
#[cfg(test)]
#[test]
fn window_surfaces_and_focus_are_neutral() {
    let ctx = Context::default();
    setup(&ctx);
    let v = &ctx.global_style().visuals;
    for color in [
        v.panel_fill,
        v.window_fill,
        v.window_stroke.color,
        v.widgets.inactive.bg_fill,
        v.widgets.inactive.bg_stroke.color,
        v.text_cursor.stroke.color,
        FOCUS,
        TEXT,
        MUTED,
    ] {
        assert_eq!(color, Color32::from_gray(color.g()));
    }
}

#[cfg(test)]
#[test]
fn navigation_and_primary_button_have_distinct_readable_focus() {
    fn contrast(a: Color32, b: Color32) -> f32 {
        let luminance = |color: Color32| {
            let c = Rgba::from(color);
            c.r() * 0.2126 + c.g() * 0.7152 + c.b() * 0.0722
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    for surface in [BG, PANEL, FIELD, LINE, GREEN_BG] {
        assert!(contrast(FOCUS, surface) >= 3.);
        assert!(contrast(GREEN, surface) >= 4.5);
        assert!(contrast(MUTED, surface) >= 4.5);
    }
    assert!(contrast(BG, GREEN) >= 3.);
    assert_ne!(FOCUS, GREEN);
}
pub fn choice(ui: &mut Ui, label: &str, selected: bool, width: f32) -> Response {
    let c = if selected { GREEN } else { TEXT };
    let response = ui.add_sized(
        vec2(width, 36.),
        Button::new(RichText::new(label).color(c).font(bold(14.)))
            .fill(if selected { GREEN_BG } else { FIELD })
            .corner_radius(6)
            .stroke(Stroke::new(1_f32, if selected { GREEN } else { BORDER })),
    );
    focus_ring(ui, &response);
    response.on_hover_cursor(CursorIcon::PointingHand)
}
pub fn logo(p: &Painter, r: Rect) {
    let ctx = p.ctx();
    let pixels = (r.width() * ctx.pixels_per_point()).round() as u32;
    let size = [32_u32, 40, 48, 64, 96, 128]
        .into_iter()
        .min_by_key(|s| s.abs_diff(pixels))
        .unwrap();
    let id = Id::new(("rustsynapse-logo", size));
    let texture = ctx
        .data(|d| d.get_temp::<TextureHandle>(id))
        .unwrap_or_else(|| {
            let icon = crate::icon::data(size);
            let image = ColorImage::from_rgba_unmultiplied([size as usize; 2], &icon.rgba);
            let texture = ctx.load_texture("RustSynapse", image, TextureOptions::LINEAR);
            ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
            texture
        });
    let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
    p.image(texture.id(), r, uv, Color32::WHITE);
}
