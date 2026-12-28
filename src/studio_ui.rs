//! Per-key lighting editor and local animation preview. The full-size SDK coordinates
//! are a layout aid. Raw 6 × 22 access remains available for firmware variants.
//! https://assets.razerzone.com/dev_portal/REST/html/_rz_chroma_s_d_k_types_8h_source.html
//! OpenRazer's RazerHuntsmanV3Pro (02A6) also defines a 6 × 22 matrix.
//! https://github.com/openrazer/openrazer/blob/master/daemon/openrazer_daemon/hardware/keyboards.py
use crate::{
    Control, Device, Question, Scope,
    product::keyboard::{Board, Model},
    theme::*,
};
use egui::*;
use rustsynapse::studio::{Animation, CELLS, COLS, Fill, Mask, Motion, Movement, ROWS, Rgb, Scene};
use std::collections::VecDeque;
use std::time::Duration;

pub(crate) mod keyboard_preview;
mod playback;
mod tools;
mod workspace;
use tools::{Gesture, Tool, hex, parse_hex};

const WIDTH: f32 = 22.6;
const COLORS: [Rgb; 11] = [
    [255, 93, 112],
    [255, 157, 63],
    [255, 219, 80],
    [156, 248, 99],
    [49, 221, 166],
    [64, 202, 255],
    [89, 122, 255],
    [171, 114, 255],
    [251, 99, 191],
    [255, 255, 255],
    [0, 0, 0],
];

pub(crate) struct Keycap {
    pub(crate) index: usize,
    pub(crate) label: &'static str,
    pub(crate) bounds: Rect,
}
pub(crate) fn keyboard(raw: bool) -> Vec<Keycap> {
    let mut keys = Vec::with_capacity(CELLS);
    let mut key = |row: usize, col: usize, x: f32, w: f32, h: f32, name: &'static str| {
        let y = row as f32 + if row == 0 { 0. } else { 0.32 };
        keys.push(Keycap {
            index: row * COLS + col,
            label: name,
            bounds: Rect::from_min_size(pos2(x, y), vec2(w, h)),
        });
    };
    if raw {
        let numbers = [
            "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16",
            "17", "18", "19", "20", "21", "22",
        ];
        for r in 0..ROWS {
            for (c, n) in numbers.iter().enumerate() {
                key(r, c, c as f32 * WIDTH / 22., WIDTH / 22., 1., n);
            }
        }
        return keys;
    }
    key(0, 1, 0., 1., 1., "Éch");
    for (i, n) in [
        "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
    ]
    .into_iter()
    .enumerate()
    {
        key(0, 3 + i, 2. + i as f32 + (i / 4) as f32 * 0.5, 1., 1., n);
    }
    for (i, n) in [
        "²", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", ")", "=",
    ]
    .into_iter()
    .enumerate()
    {
        key(1, 1 + i, i as f32, 1., 1., n);
    }
    key(1, 14, 13., 2., 1., "←");
    key(2, 1, 0., 1.5, 1., "Tab");
    key(3, 1, 0., 1.75, 1., "Verr.");
    key(4, 1, 0., 1.25, 1., "Maj");
    for (i, n) in ["A", "Z", "E", "R", "T", "Y", "U", "I", "O", "P", "^", "$"]
        .into_iter()
        .enumerate()
    {
        key(2, 2 + i, 1.5 + i as f32, 1., 1., n);
    }
    for (i, n) in ["Q", "S", "D", "F", "G", "H", "J", "K", "L", "M", "ù", "*"]
        .into_iter()
        .enumerate()
    {
        key(3, 2 + i, 1.75 + i as f32, 1., 1., n);
    }
    key(3, 14, 13.75, 1.25, 2., "Ent");
    for (i, n) in ["<", "W", "X", "C", "V", "B", "N", ",", ";", ":", "!"]
        .into_iter()
        .enumerate()
    {
        key(4, 2 + i, 1.25 + i as f32, 1., 1., n);
    }
    key(4, 14, 12.25, 2.75, 1., "Maj");
    for (col, x, w, n) in [
        (1, 0., 1.25, "Ctrl"),
        (2, 1.25, 1.25, "Win"),
        (3, 2.5, 1.25, "Alt"),
        (7, 3.75, 6.25, "Espace"),
        (11, 10., 1.25, "AltGr"),
        (12, 11.25, 1.25, "Fn"),
        (13, 12.5, 1.25, "Menu"),
        (14, 13.75, 1.25, "Ctrl"),
    ] {
        key(5, col, x, w, 1., n);
    }
    for (r, labels) in [
        (0, ["Imp", "Arr", "Pse"]),
        (1, ["Ins", "↖", "Pg↑"]),
        (2, ["Sup", "Fin", "Pg↓"]),
        (5, ["←", "↓", "→"]),
    ] {
        for (i, n) in labels.into_iter().enumerate() {
            key(r, 15 + i, 15.3 + i as f32, 1., 1., n);
        }
    }
    key(4, 16, 16.3, 1., 1., "↑");
    for (r, labels) in [
        (1, ["Num", "/", "×", "−"]),
        (2, ["7", "8", "9", "+"]),
        (3, ["4", "5", "6", ""]),
        (4, ["1", "2", "3", "Ent"]),
    ] {
        for (i, n) in labels.into_iter().enumerate() {
            if !n.is_empty() {
                key(
                    r,
                    18 + i,
                    18.6 + i as f32,
                    1.,
                    if i == 3 && r > 1 { 2. } else { 1. },
                    n,
                );
            }
        }
    }
    key(5, 19, 18.6, 2., 1., "0");
    key(5, 20, 20.6, 1., 1., ".");
    // ISO Return starts on row 2 but is addressed by its lower switch.
    for cap in &mut keys {
        if cap.index == 3 * COLS + 14 {
            cap.bounds = cap.bounds.translate(vec2(0., -1.));
        }
    }
    keys
}

#[derive(Default)]
struct History {
    last: Option<(usize, Scene)>,
    undo: VecDeque<Scene>,
    redo: Vec<Scene>,
    moving_slider: bool,
}

impl History {
    fn begin(&mut self, profile: usize, scene: &Scene) -> bool {
        if self
            .last
            .as_ref()
            .is_some_and(|(i, before)| *i != profile || before != scene)
        {
            self.undo.clear();
            self.redo.clear();
            self.moving_slider = false;
            return true;
        }
        false
    }
    fn finish(
        &mut self,
        profile: usize,
        scene: &Scene,
        before: Scene,
        dragging: bool,
        restoring: bool,
    ) {
        if !restoring && *scene != before && !self.moving_slider {
            self.save(before);
            self.moving_slider = dragging;
        }
        if !dragging {
            self.moving_slider = false;
        }
        self.last = Some((profile, scene.clone()));
    }
    fn save(&mut self, before: Scene) {
        if self.undo.len() >= 32 {
            self.undo.pop_front();
        }
        self.undo.push_back(before);
        self.redo.clear();
    }
    fn restore(&mut self, scene: &mut Scene, redo: bool) {
        if redo {
            if let Some(next) = self.redo.pop() {
                self.undo.push_back(std::mem::replace(scene, next));
            }
        } else if let Some(previous) = self.undo.pop_back() {
            self.redo.push(std::mem::replace(scene, previous));
        }
    }
}

pub struct Editor {
    local_only: bool,
    selected: Mask,
    raw: bool,
    model: Model,
    layer: usize,
    colors: [Rgb; 2],
    stop: usize,
    history: History,
    drag: Option<Gesture>,
    tool: Tool,
    fill: Fill,
    hex: String,
    preview_start: Option<(Motion, bool, f64)>,
    paused_at: Option<f64>,
    file_notice: Option<Result<String, String>>,
    open_layers: bool,
}

fn group(name: &str, raw: bool) -> Mask {
    let mut mask = [false; CELLS];
    for key in keyboard(raw && name == "Tout") {
        let (row, col) = (key.index / COLS, key.index % COLS);
        mask[key.index] = match name {
            "Tout" => true,
            "ZQSD" => matches!(key.label, "Z" | "Q" | "S" | "D"),
            "Lettres" => key.label.len() == 1 && key.label.as_bytes()[0].is_ascii_uppercase(),
            "Chiffres" => row == 1 && (2..=11).contains(&col),
            "Navigation" => matches!(row, 1..=2) && (15..=17).contains(&col),
            "Jeu" => {
                matches!(
                    key.label,
                    "Z" | "Q" | "S" | "D" | "A" | "E" | "R" | "F" | "Espace"
                ) || matches!((row, col), (4 | 5, 1) | (1, 2..=6))
            }
            "F1–F12" => row == 0 && (3..=14).contains(&col),
            "Flèches" => matches!((row, col), (4, 16) | (5, 15..=17)),
            "Pavé num." => col >= 18,
            _ => false,
        };
    }
    mask
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            local_only: false,
            selected: group("ZQSD", false),
            raw: false,
            model: Model::default(),
            layer: 1,
            colors: [COLORS[3], COLORS[5]],
            stop: 0,
            history: History::default(),
            drag: None,
            tool: Tool::Select,
            fill: Fill::Solid,
            hex: hex(COLORS[3]),
            preview_start: None,
            paused_at: None,
            file_notice: None,
            open_layers: false,
        }
    }
}

fn chip(ui: &mut Ui, label: &str, active: bool) -> Response {
    let fg = if active { GREEN } else { TEXT };
    ui.add(
        Button::new(RichText::new(label).color(fg).font(bold(13.)))
            .min_size(vec2(0., 29.))
            .corner_radius(4)
            .fill(if active { GREEN_BG } else { FIELD })
            .stroke(Stroke::new(1_f32, if active { GREEN } else { LINE })),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

fn color([r, g, b]: Rgb) -> Color32 {
    Color32::from_rgb(r, g, b)
}

impl Editor {
    fn board(&mut self, ui: &mut Ui, scene: &mut Scene, preview: bool) {
        let Ok(mut frame) = scene.frame() else {
            ui.colored_label(RED, "Impossible de lire la scène du profil.");
            return;
        };
        let w = ui.available_width();
        let controls = if preview { 229. } else { 190. };
        let max_height = (ui.clip_rect().height() - controls).clamp(234., 409.);
        let aspect = if self.raw {
            WIDTH / 6.32
        } else {
            self.model.aspect()
        };
        let height = ((w - 24.) / aspect + 20.).min(max_height);
        let sense = if preview {
            Sense::hover()
        } else {
            Sense::click_and_drag()
        };
        let (outer, response) = ui.allocate_exact_size(vec2(w, height), sense);
        let board = Board::fit(self.model, outer.shrink2(vec2(12., 10.)));
        let pitch = if self.raw {
            ((w - 24.) / WIDTH).min((height - 20.) / 6.32)
        } else {
            board.pitch
        };
        let origin = outer.center() - vec2(WIDTH, 6.32) * pitch * 0.5;
        let p = ui.painter();
        p.rect_filled(outer, 7, Color32::from_gray(17));
        p.rect_stroke(outer, 7, Stroke::new(1_f32, LINE), StrokeKind::Inside);
        let raw_layout = self.raw;
        let caps = keyboard(raw_layout);
        let rect = |k: &Keycap| {
            if raw_layout {
                Rect::from_min_size(
                    origin + k.bounds.min.to_vec2() * pitch,
                    k.bounds.size() * pitch,
                )
                .shrink(1.65)
            } else {
                board.key(k)
            }
        };
        let point = response
            .interact_pointer_pos()
            .or_else(|| response.hover_pos());
        let hovered = point.and_then(|pt| caps.iter().find(|k| rect(k).contains(pt)));
        let modifiers = ui.input(|i| i.modifiers);
        let multi = modifiers.ctrl || modifiers.shift;
        let base = if multi { self.selected } else { [false; CELLS] };
        let can_paint = self.editable(scene);
        if response.secondary_clicked()
            && let Some(k) = hovered
        {
            self.set_color(frame[k.index]);
        } else if response.clicked() {
            if modifiers.alt
                && let Some(k) = hovered
            {
                self.select_color(&frame, frame[k.index]);
            } else if self.tool == Tool::Select {
                self.selected = base;
                if let Some(k) = hovered {
                    self.selected[k.index] = !self.selected[k.index];
                }
            } else if can_paint && let Some(k) = hovered {
                let mut mask = [false; CELLS];
                mask[k.index] = true;
                self.apply_brush(scene, &mask);
                frame = scene.frame().unwrap_or(frame);
            }
        }
        if response.drag_started_by(PointerButton::Primary)
            && let Some(start) = ui.input(|i| i.pointer.press_origin())
        {
            self.drag = match self.tool {
                Tool::Select => Some(Gesture::Area { start, base }),
                _ if can_paint => Some(Gesture::Stroke {
                    last: start,
                    mask: [false; CELLS],
                }),
                _ => None,
            };
        }
        let released = response.drag_stopped_by(PointerButton::Primary);
        let mut band = None;
        if (response.dragged_by(PointerButton::Primary) || released)
            && let Some(pt) = point
            && let Some(drag) = &mut self.drag
        {
            match drag {
                Gesture::Area { start, base } => {
                    let r = Rect::from_two_pos(*start, pt).intersect(outer);
                    self.selected = *base;
                    for k in &caps {
                        if r.intersects(rect(k)) {
                            self.selected[k.index] = true;
                        }
                    }
                    band = Some(r);
                }
                Gesture::Stroke { last, mask } if can_paint => {
                    for k in &caps {
                        mask[k.index] |= tools::crosses(rect(k), *last, pt);
                    }
                    *last = pt;
                    let mask = *mask;
                    // A brush stroke is a single undo step. Only the preview changes
                    // until the user lets go of the mouse button.
                    let mut preview = scene.clone();
                    self.apply_brush(&mut preview, &mask);
                    frame = preview.frame().unwrap_or(frame);
                    if released {
                        *scene = preview;
                    }
                }
                _ => {}
            }
        }
        if !response.dragged() {
            self.drag = None;
        }

        if !self.raw {
            board.paint(p, &caps, Some(&frame));
        }
        for k in &caps {
            let bounds = rect(k);
            let selected = !preview && self.tool == Tool::Select && self.selected[k.index];
            let hot = hovered.is_some_and(|h| h.index == k.index);
            let tint = color(frame[k.index]);
            if !self.raw && self.model == Model::Huntsman {
                // The board already contains the real French legends and per-key lighting.
                if selected || hot {
                    p.rect_stroke(
                        bounds.expand(1.),
                        3,
                        Stroke::new(3_f32, Color32::from_black_alpha(160)),
                        StrokeKind::Inside,
                    );
                    p.rect_stroke(
                        bounds,
                        3,
                        Stroke::new(if selected { 2_f32 } else { 1_f32 }, TEXT),
                        StrokeKind::Inside,
                    );
                }
                continue;
            }
            let ink = if frame[k.index].iter().all(|v| *v < 80) {
                MUTED
            } else {
                tint.lerp_to_gamma(TEXT, 0.36)
            };
            let face = if self.raw {
                bounds
            } else {
                // Keep the photographic key bevels visible around each translated legend.
                bounds
                    .shrink(pitch * 0.085)
                    .translate(vec2(0., -pitch * 0.04))
            };
            let strength = if selected {
                0.36
            } else if hot {
                0.26
            } else if self.raw {
                0.38
            } else if preview {
                0.19
            } else {
                0.12
            };
            let background = Color32::from_gray(24).lerp_to_gamma(tint, strength);
            let surface = if self.raw {
                background
            } else {
                Color32::from_rgba_unmultiplied(
                    background.r(),
                    background.g(),
                    background.b(),
                    if preview { 173 } else { 208 },
                )
            };
            p.rect_filled(face, 3, surface);
            if selected || hot || self.raw {
                p.rect_stroke(
                    bounds,
                    4,
                    Stroke::new(
                        if selected { 2_f32 } else { 1_f32 },
                        if selected || hot {
                            TEXT
                        } else {
                            tint.gamma_multiply(0.55)
                        },
                    ),
                    StrokeKind::Inside,
                );
            }
            let size = (pitch * 0.38)
                .clamp(9., 15.)
                .min((face.width() - 1.) / (k.label.chars().count() as f32 * 0.59));
            p.text(
                face.center(),
                Align2::CENTER_CENTER,
                k.label,
                bold(size),
                if selected || hot { TEXT } else { ink },
            );
            p.line_segment(
                [
                    bounds.left_bottom() + vec2(4., -3.),
                    bounds.right_bottom() - vec2(4., 3.),
                ],
                Stroke::new(1.6_f32, tint),
            );
        }
        if let Some(b) = band {
            p.rect_filled(b, 2, Color32::from_white_alpha(18));
            p.rect_stroke(b, 2, Stroke::new(1_f32, GREEN), StrokeKind::Inside);
        }
        if let Some(k) = hovered {
            let [r, g, b] = frame[k.index];
            response
                .on_hover_cursor(if preview {
                    CursorIcon::Default
                } else if self.tool == Tool::Select {
                    CursorIcon::PointingHand
                } else if can_paint {
                    CursorIcon::Crosshair
                } else {
                    CursorIcon::NotAllowed
                })
                .on_hover_text(format!(
                    "{}    ·    Ligne {} · colonne {}    #{r:02X}{g:02X}{b:02X}",
                    k.label,
                    k.index / COLS + 1,
                    k.index % COLS + 1
                ));
        }
    }

    fn palette(&mut self, ui: &mut Ui, gradient: bool) {
        if gradient {
            for (i, name) in ["A", "B"].into_iter().enumerate() {
                if chip(ui, name, self.stop == i)
                    .on_hover_text("Choisir la couleur à modifier avec le nuancier")
                    .clicked()
                {
                    self.stop = i;
                    self.hex = hex(self.colors[i]);
                }
                let response = ui.color_edit_button_srgb(&mut self.colors[i]);
                if response.clicked() || response.changed() {
                    self.stop = i;
                    self.hex = hex(self.colors[i]);
                }
            }
            if ui
                .add(
                    Button::new(RichText::new("\u{E8AB}").font(glyph(14.)))
                        .frame(false)
                        .min_size(Vec2::splat(24.)),
                )
                .on_hover_text("Inverser A et B")
                .clicked()
            {
                self.colors.swap(0, 1);
                self.hex = hex(self.colors[self.stop]);
            }
        } else {
            let response = ui.color_edit_button_srgb(&mut self.colors[self.stop]);
            if response.changed() {
                self.hex = hex(self.colors[self.stop]);
            }
        }
        ui.add_space(6.);
        for swatch in COLORS {
            let (r, resp) = ui.allocate_exact_size(vec2(21., 28.), Sense::click());
            let selected = self.colors[self.stop] == swatch;
            if selected || resp.hovered() {
                ui.painter()
                    .circle_stroke(r.center(), 11.5, Stroke::new(1.5_f32, TEXT));
            }
            ui.painter().circle_filled(r.center(), 9., color(swatch));
            let [r, g, b] = swatch;
            if resp
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(format!("#{r:02X}{g:02X}{b:02X}"))
                .clicked()
            {
                self.set_color(swatch);
            }
        }
        let edit = ui
            .add(
                TextEdit::singleline(&mut self.hex)
                    .desired_width(80.)
                    .char_limit(7)
                    .font(TextStyle::Monospace),
            )
            .on_hover_text("Couleur RVB hexadécimale, par exemple #46E66A");
        if let Some(rgb) = parse_hex(&self.hex) {
            self.colors[self.stop] = rgb;
        } else if edit.has_focus() {
            ui.painter()
                .rect_stroke(edit.rect, 3, Stroke::new(1_f32, GOLD), StrokeKind::Outside);
        }
        if edit.lost_focus() {
            self.hex = hex(self.colors[self.stop]);
        }
    }

    /// Only a sampled copy reaches the interactive board. The saved Scene,
    /// history and active selection stay untouched while previewing.
    fn preview(&mut self, ui: &mut Ui, scene: &Scene, motion: Motion, streaming: bool) {
        self.drag = None;
        let now = ui.input(|i| i.time);
        let elapsed = Duration::from_secs_f64(self.elapsed(motion, streaming, now));
        match motion.frame(scene, elapsed) {
            Ok(mut frame) => {
                self.board(ui, &mut frame, true);
                if self.paused_at.is_none()
                    && !ui.input(|i| i.viewport().minimized.unwrap_or(false))
                {
                    ui.ctx()
                        .request_repaint_after(Duration::from_millis(if streaming {
                            166
                        } else {
                            83
                        }));
                }
            }
            Err(error) => {
                ui.colored_label(RED, error);
            }
        }
    }

    fn draw(&mut self, ui: &mut Ui, scene: &mut Scene, profile: usize) {
        self.preview_start = None;
        if self.history.begin(profile, scene) {
            self.drag = None;
        }
        let mut history_action = false;
        let before = scene.clone();
        ui.spacing_mut().button_padding = vec2(8., 4.);
        ui.spacing_mut().item_spacing = vec2(5., 6.);
        let shortcuts = self.drag.is_none()
            && ui.is_enabled()
            && !ui.ctx().egui_wants_keyboard_input()
            && !Popup::is_any_open(ui.ctx());
        if shortcuts && ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::A)) {
            self.selected = group("Tout", self.raw);
            self.tool = Tool::Select;
        }
        let mut slider_dragged = false;
        let wide = ui.available_width() >= 1050.;
        ui.horizontal_wrapped(|ui| {
            self.scenes(ui, scene);
            ui.separator();
            for (tool, name) in [
                (Tool::Select, "Sélection"),
                (Tool::Brush, "Pinceau"),
                (Tool::Eraser, "Gomme"),
            ] {
                if chip(ui, name, self.tool == tool).clicked() {
                    self.tool = tool;
                    self.drag = None;
                }
            }
            if self.tool == Tool::Select {
                self.groups(ui, scene);
            }
            ui.separator();
            if !wide {
                slider_dragged = self.layer_menu(ui, scene);
            }
            if self.raw {
                ui.label(hint("Matrice 6 × 22"));
            }
            ui.add_space(6.);
            for (redo, icon, available, key, tip) in [
                (
                    false,
                    "\u{E7A7}",
                    !self.history.undo.is_empty(),
                    Key::Z,
                    "Annuler   Ctrl + Z",
                ),
                (
                    true,
                    "\u{E7A6}",
                    !self.history.redo.is_empty(),
                    Key::Y,
                    "Rétablir   Ctrl + Y",
                ),
            ] {
                let button = ui
                    .add_enabled(
                        available,
                        Button::new(RichText::new(icon).font(glyph(16.))).frame(false),
                    )
                    .on_hover_text(tip)
                    .on_disabled_hover_text(tip);
                if button.clicked()
                    || (available
                        && shortcuts
                        && ui.input_mut(|i| i.consume_key(Modifiers::CTRL, key)))
                {
                    self.history.restore(scene, redo);
                    history_action = true;
                }
            }
        });
        if wide {
            let width = ui.available_width() - 255.;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.;
                let height = ui
                    .allocate_ui_with_layout(vec2(width, 0.), Layout::top_down(Align::Min), |ui| {
                        self.board(ui, scene, false);
                    })
                    .response
                    .rect
                    .height();
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 0.),
                    Layout::top_down(Align::Min),
                    |ui| {
                        panel()
                            .inner_margin(Margin::symmetric(12, 9))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.set_min_height((height - 20.).max(0.));
                                slider_dragged = self.stack(ui, scene, false);
                            });
                    },
                );
            });
        } else {
            self.board(ui, scene, false);
        }
        self.selection_hint(ui);
        self.fills(ui, scene);
        self.history
            .finish(profile, scene, before, slider_dragged, history_action);
    }
}

fn choose_motion(ui: &mut Ui, motion: &mut Motion) {
    if ui.available_width() > 735. {
        ui.label(cap("ANIMATION"));
    }
    ComboBox::from_id_salt("studio-motion")
        .width(148.)
        .height(440.)
        .selected_text(motion.label())
        .show_ui(ui, |ui| {
            for effect in Motion::EFFECTS.into_iter().chain([Movement::Layers]) {
                if matches!(
                    effect,
                    Movement::Drift | Movement::VuMeter | Movement::Layers
                ) {
                    ui.separator();
                }
                let choice = Motion { effect, ..*motion };
                ui.selectable_value(&mut motion.effect, effect, choice.label());
            }
        });
}

fn motion_controls(ui: &mut Ui, motion: &mut Motion) {
    ui.horizontal_wrapped(|ui| {
        if !motion.uses_output_level() {
            ui.label(hint("Durée d’un cycle"));
            ui.add(Slider::new(&mut motion.period_secs, Motion::PERIODS).suffix(" s"));
        }
        if !matches!(motion.effect, Movement::Breath) {
            ui.checkbox(&mut motion.reverse, "Inverser le sens");
        }
        ui.separator();
        ui.label(hint(match motion.effect {
            Movement::Still | Movement::Layers => "",
            Movement::Drift => "Les couleurs défilent d’un bord à l’autre.",
            Movement::Wave => "Une vague de lumière parcourt le clavier.",
            Movement::Ripple => "Des cercles de lumière se propagent depuis le centre.",
            Movement::Breath => "La luminosité de toutes les touches varie en douceur.",
            Movement::Twinkle => "Chaque touche s’illumine à un moment différent.",
            Movement::Rainbow => "Un spectre coloré traverse les touches éclairées.",
            Movement::Vertical => "Une vague de lumière parcourt les rangées de haut en bas.",
            Movement::Radar => "Un faisceau tourne autour du centre du clavier.",
            Movement::Comet => "Un point lumineux se déplace en laissant une traînée.",
            Movement::Cycle => "Les canaux rouge, vert et bleu se relaient sur chaque touche.",
            Movement::VuMeter => {
                "Le clavier suit le niveau sonore de la sortie Windows par défaut."
            }
        }));
    });
}

impl Control {
    /// Restore the selected profile into the local preview. Only a separate,
    /// confirmed Stream action can start output on a physical keyboard.
    pub(crate) fn recall_animation(&mut self) {
        let preset = self.config.current().animation;
        self.motion = preset.map(|a| a.motion).unwrap_or_default();
        self.stream_seconds = preset.map_or(Animation::DEFAULT_SECONDS, |a| a.stream_seconds);
        self.editor.preview_start = None;
    }

    fn draft_animation(&self) -> Animation {
        Animation {
            motion: self.motion,
            stream_seconds: self.stream_seconds,
        }
    }

    fn remember_animation(&mut self) {
        let draft = self.draft_animation();
        self.notice = Some(draft.validate().map(|()| {
            self.config.current_mut().animation = Some(draft);
            "Animation associée au profil. Enregistre pour la retrouver à l’ouverture.".into()
        }));
    }

    fn studio_options(&mut self, ui: &mut Ui) {
        ui.menu_button("Options", |ui| {
            ui.set_width(267.);
            ui.label(cap("VUE DU CLAVIER"));
            for (raw,name) in [(false,"AZERTY"), (true,"Matrice 6 × 22")] {
                if ui.selectable_value(&mut self.editor.raw,raw,name).changed() {
                    self.editor.drag=None;
                    if !raw {
                        for (v,key) in self.editor.selected.iter_mut().zip(group("Tout",false)){
                            *v &= key;
                        }
                    }
                    ui.close();
                }
            }
            ui.separator();
            ui.label(cap("PROFIL"));
            ui.checkbox(&mut self.config.current_mut().use_studio,"Utiliser dans ce profil")
                .on_hover_text("Envoyer la scène fixe avec le profil si le clavier est coché dans Profils. L’animation se lance séparément.");
            let preset=self.config.current().animation;
            let draft=self.draft_animation();
            if self.motion.active() || preset.is_some(){
                ui.separator();
                ui.label(cap("ANIMATION DU PROFIL"));
            }
            if self.motion.active() && preset!=Some(draft)
                && ui.button("Mémoriser").on_hover_text("Associer ce mouvement et sa durée au profil.").clicked()
            {
                self.remember_animation();
                ui.close();
            }
            if let Some(saved)=preset {
                let duration = saved.duration_label().unwrap_or_default();
                if saved.motion.uses_output_level() || saved.motion.effect==Movement::Layers {
                    ui.label(hint(format!("{}   ·   {duration}",saved.motion.label())));
                } else {
                    ui.label(hint(format!("{}   ·   {} s/cycle   ·   {duration}",saved.motion.label(),saved.motion.period_secs)));
                }
                if draft!=saved && ui.button("Rappeler").clicked() {
                    self.recall_animation();
                    ui.close();
                }
                if ui.button("Retirer l’animation")
                    .on_hover_text("Revenir à la scène fixe et conserver tous ses calques.").clicked()
                {
                    self.config.current_mut().animation=None;
                    self.recall_animation();
                    self.notice=Some(Ok("Animation retirée. La scène fixe est conservée.".into()));
                    ui.close();
                }
            }
        });
    }

    fn animation_bar(&mut self, ui: &mut Ui) {
        panel()
            .inner_margin(Margin::symmetric(14, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(hint("Diffusion"));
                    let draft = self.draft_animation();
                    ComboBox::from_id_salt("studio-duration")
                        .width(125.)
                        .selected_text(draft.duration_label().unwrap_or("Choisir…"))
                        .show_ui(ui, |ui| {
                            for (seconds, label) in Animation::DURATIONS {
                                ui.selectable_value(&mut self.stream_seconds, seconds, label);
                            }
                        })
                        .response
                        .on_hover_text(
                            "Durée totale sur le clavier, modifiable aussi avant le lancement.",
                        );
                    if self.motion.effect != Movement::Layers {
                        ui.separator();
                        motion_controls(ui, &mut self.motion);
                    } else {
                        ui.label(hint(
                            "Chaque calque conserve son effet, sa durée et son sens dans la scène.",
                        ));
                    }
                });
            });
    }

    fn studio_header(&mut self, ui: &mut Ui, enabled: bool) {
        let name = if self.reading(Device::Keyboard).is_none() {
            "Clavier ISO"
        } else {
            self.device_name(Device::Keyboard)
        };
        ui.label(title(name, 17.));
        self.editor.model.photo_button(ui);
        ui.separator();
        let prior = self.motion.effect;
        choose_motion(ui, &mut self.motion);
        if prior != Movement::Layers && self.motion.effect == Movement::Layers {
            self.editor
                .choose_painted_layer(&self.config.current().scene);
        }
        if self.motion.active() && btn(ui, "Modifier la scène fixe", false).clicked() {
            self.motion.effect = Movement::Still;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (label, tip, question) = if self.motion.active() {
                (
                    "Lancer sur le clavier",
                    "Diffuser le mouvement temporairement après confirmation.",
                    Question::Stream,
                )
            } else {
                (
                    "Appliquer la scène",
                    "Envoyer une fois les couleurs. La luminosité reste inchangée.",
                    Question::Write(Scope::Studio),
                )
            };
            if ui
                .add_enabled_ui(enabled, |ui| btn(ui, label, true).on_hover_text(tip))
                .inner
                .clicked()
            {
                self.dialog = Some(question);
            }
            self.studio_options(ui);
        });
    }

    pub fn studio_page(&mut self, ui: &mut Ui) {
        let profile = self.config.selected;
        self.editor.model = Model::for_pid(self.photo_pid(Some(Device::Keyboard)));
        let locked = self.streaming || self.dialog.is_some();
        let layers = self.motion.effect == Movement::Layers;
        if layers && self.editor.preview_start.is_none() {
            self.editor
                .choose_painted_layer(&self.config.current().scene);
        }
        let disabled = if self.streaming {
            Some(
                "Animation en cours. Arrête la diffusion en bas de la fenêtre pour modifier la scène.",
            )
        } else if layers && !self.config.current().scene.has_motion() {
            Some("Choisis un mouvement sur un calque visible avec des touches peintes.")
        } else if self.waiting {
            Some("Actualisation en cours…")
        } else if self.synapse() {
            Some("Quitte Razer Synapse puis actualise avant l’envoi.")
        } else if self.reading(Device::Keyboard).is_none() {
            Some("Clavier hors ligne. Tu peux modifier et enregistrer la scène.")
        } else {
            None
        };
        ui.add_enabled_ui(!locked, |ui| {
            ui.spacing_mut().button_padding = vec2(10., 5.);
            ui.horizontal_wrapped(|ui| self.studio_header(ui, disabled.is_none()));
        });
        if let Some(why) = disabled {
            ui.label(hint(why));
        } else if !self.motion.active()
            && self.config.current().use_studio
            && !self.config.current().included[1]
        {
            ui.label(hint("Le clavier est exclu des envois de ce profil. Tu peux toujours appliquer la scène ici."));
        }
        if self.motion.active() {
            self.editor.preview(
                ui,
                &self.config.current().scene,
                self.motion,
                self.streaming,
            );
            ui.add_enabled_ui(!locked, |ui| {
                ui.spacing_mut().button_padding = vec2(8., 4.);
                ui.spacing_mut().item_spacing = vec2(6., 5.);
                if !self.streaming {
                    self.editor.transport(ui, self.motion);
                }
                if self.motion.effect == Movement::Layers {
                    self.editor
                        .animate_layers(ui, &mut self.config.current_mut().scene, profile);
                }
                self.animation_bar(ui)
            });
            ui.horizontal_wrapped(|ui| {
                let meter = self.motion.uses_output_level();
                ui.label(cap(if meter {
                    "APERÇU SIMULÉ"
                } else if self.streaming {
                    "DIFFUSION"
                } else {
                    "APERÇU LOCAL"
                }));
                if !self.streaming && !locked {
                    if self.config.current().animation==Some(self.draft_animation()) {
                        ui.colored_label(GREEN, "Associé au profil");
                    } else if ui.link("Associer au profil").on_hover_text("Mémoriser l’animation et sa durée. Enregistre ensuite le profil.").clicked(){
                        self.remember_animation();
                    }
                }
                ui.label(hint(if meter && self.streaming {
                    "Le niveau réel pilote uniquement le clavier. Aucun son enregistré."
                } else if meter {
                    "La mesure démarre après confirmation. Aucun accès au micro ni enregistrement."
                } else if self.streaming {
                    "À l’arrêt, le clavier retrouve son effet précédent si celui-ci est lisible, sinon la scène fixe."
                } else {
                    "L’envoi au clavier demande confirmation."
                }));
            });
        } else {
            ui.add_enabled_ui(!locked, |ui| {
                self.editor
                    .draw(ui, &mut self.config.current_mut().scene, profile)
            });
            if std::mem::take(&mut self.editor.open_layers) {
                self.motion.effect = Movement::Layers;
            }
            if let Some(result) = self.editor.file_notice.take() {
                self.notice = Some(result);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn picker_switches_from_still_to_reversed_wave_without_a_device() {
        let ctx = Context::default();
        crate::theme::setup(&ctx);
        let mut motion = Motion::default();
        let mut frame = |events| {
            ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1080., 640.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.horizontal_wrapped(|ui| choose_motion(ui, &mut motion));
                    if motion.active() {
                        motion_controls(ui, &mut motion);
                    }
                },
            )
        };
        for label in ["Scène fixe", "Vague", "Inverser le sens"] {
            frame(vec![]);
            let pos = frame(vec![])
                .shapes
                .iter()
                .rev()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == label => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing motion control {label}"));
            for pressed in [true, false] {
                frame(vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ]);
            }
        }
        assert_eq!(motion.effect, Movement::Wave);
        assert!(motion.active() && motion.reverse);
    }

    #[test]
    fn preview_tints_change_at_runtime_and_leave_the_editor_intact() {
        let ctx = Context::default();
        crate::theme::setup(&ctx);
        let mut editor = Editor::default();
        let scene = Scene::default();
        let mut sample = |time| {
            let motion = Motion {
                effect: Movement::Wave,
                ..Motion::default()
            };
            let output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1160., 590.))),
                    time: Some(time),
                    ..Default::default()
                },
                |ui| editor.preview(ui, &scene, motion, false),
            );
            crate::product::keyboard::assert_native_legends(&output);
            // The photographed backlight is one textured quad per physical key.
            output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Mesh(mesh)
                        if mesh.texture_id != TextureId::default()
                            && mesh.vertices.len() == 105 * 4 =>
                    {
                        Some(
                            mesh.vertices
                                .as_chunks::<4>()
                                .0
                                .iter()
                                .map(|quad| {
                                    assert!(quad.iter().all(|v| v.color == quad[0].color));
                                    quad[0].color
                                })
                                .collect::<Vec<_>>(),
                        )
                    }
                    _ => None,
                })
                .expect("éclairage des 105 touches")
        };
        let first = sample(10.);
        assert_eq!(first.len(), 105);
        assert_ne!(sample(11.5), first);
        assert_eq!(sample(16.), first);
        assert_eq!(scene, Scene::default());
        assert_eq!(editor.selected, group("ZQSD", false));
        assert!(editor.history.undo.is_empty() && editor.history.redo.is_empty());
    }

    #[test]
    fn iso_layout_has_distinct_positions_and_non_overlapping_keys() {
        let caps = keyboard(false);
        assert_eq!(caps.len(), 105);
        for (i, k) in caps.iter().enumerate() {
            assert!(k.index < CELLS);
            for other in &caps[..i] {
                assert_ne!(other.index, k.index);
                assert!(
                    !other.bounds.shrink(0.01).intersects(k.bounds),
                    "{}, {}",
                    other.label,
                    k.label
                );
            }
        }
        assert_eq!(keyboard(true).len(), CELLS);
        assert!(group("Tout", true).iter().all(|v| *v));
        assert_eq!(
            group("Lettres", false).into_iter().filter(|v| *v).count(),
            26
        );
        assert_eq!(
            group("Pavé num.", false).into_iter().filter(|v| *v).count(),
            17
        );
        let wasd = group("ZQSD", false);
        assert_eq!(wasd.iter().filter(|v| **v).count(), 4);
        for (r, c) in [(2, 3), (3, 2), (3, 3), (3, 4)] {
            assert!(wasd[r * COLS + c]);
        }
    }

    #[test]
    fn undo_redo_cannot_cross_profiles() {
        let mut h = History::default();
        let mut s = Scene::default();
        h.save(s.clone());
        s.layers[0].visible = false;
        h.restore(&mut s, false);
        assert!(s.layers[0].visible);
        h.restore(&mut s, true);
        assert!(!s.layers[0].visible);
        h.last = Some((1, s.clone()));
        h.begin(0, &s);
        assert!(h.undo.is_empty() && h.redo.is_empty());
    }

    struct Canvas {
        ctx: Context,
        editor: Editor,
        scene: Scene,
    }

    impl Canvas {
        fn new() -> Self {
            let ctx = Context::default();
            crate::theme::setup(&ctx);
            let mut canvas = Self {
                ctx,
                editor: Editor::default(),
                scene: Scene::default(),
            };
            canvas.frame(vec![]);
            canvas
        }

        fn frame(&mut self, events: Vec<Event>) -> FullOutput {
            self.ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(760., 620.))),
                    events,
                    ..Default::default()
                },
                |ui| self.editor.draw(ui, &mut self.scene, 0),
            )
        }

        fn position(&mut self, name: &str) -> Pos2 {
            let frame = self.frame(vec![]);
            // Measured positions in the French source, independent of the hit map.
            if let Some(x) = match name {
                "E" => Some(380.),
                "P" => Some(992.),
                _ => None,
            } {
                let r = crate::product::keyboard::assert_native_legends(&frame);
                return r.min + vec2(x / 2048., (462. - 172.) / 640.) * r.size();
            }
            frame
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == name => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing editor control {name}"))
        }

        fn primary(&mut self, pos: Pos2, pressed: bool) {
            self.frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }
        fn click(&mut self, name: &str) {
            let pos = self.position(name);
            for pressed in [true, false] {
                self.primary(pos, pressed);
            }
        }
    }

    #[test]
    fn simulated_editor_clicks_affect_only_the_selected_letter() {
        let mut canvas = Canvas::new();
        let original = canvas.scene.frame().unwrap();
        for name in ["P", "Remplir", "\u{E7A7}", "\u{E7A6}"] {
            canvas.click(name);
        }
        let mut expected = original;
        expected[2 * COLS + 11] = COLORS[3];
        assert_eq!(canvas.scene.frame().unwrap(), expected);
    }

    #[test]
    fn fast_brush_stroke_interpolates_and_undoes_in_one_step() {
        let mut canvas = Canvas::new();
        canvas.click("Sélection");
        canvas.click("Pinceau");
        let start = canvas.position("E");
        let end = canvas.position("P");
        let original = canvas.scene.clone();
        canvas.primary(start, true);
        canvas.frame(vec![Event::PointerMoved(end)]);
        assert_eq!(canvas.scene, original);
        canvas.primary(end, false);
        let mut expected = original.frame().unwrap();
        expected[2 * COLS + 4..=2 * COLS + 11].fill(COLORS[3]);
        assert_eq!(canvas.scene.frame().unwrap(), expected);
        assert_eq!(canvas.editor.history.undo.len(), 1);
        canvas.click("Pinceau");
        canvas.click("Gomme");
        canvas.click("P");
        assert_eq!(
            canvas.scene.frame().unwrap()[2 * COLS + 11],
            original.frame().unwrap()[2 * COLS + 11]
        );
        canvas.click("\u{E7A7}");
        assert_eq!(canvas.scene.frame().unwrap(), expected);
        canvas.click("\u{E7A7}");
        assert_eq!(canvas.scene, original);
    }

    #[test]
    fn presets_and_hidden_layers_obey_the_selection() {
        let mut canvas = Canvas::new();
        canvas.click("ZQSD");
        canvas.click("Flèches");
        canvas.click("Couleur unie");
        canvas.click("Aurore");
        assert_eq!(canvas.scene, Scene::default());
        canvas.click("Remplir");
        let painted = canvas.scene.clone();
        assert_eq!(painted.layers[1].painted(), group("Flèches", false));
        let frame = painted.frame().unwrap();
        assert_eq!(frame[5 * COLS + 15], [21, 64, 255]);
        assert_eq!(frame[5 * COLS + 17], [206, 253, 71]);
        canvas.click("Calque · Accents  ▾");
        canvas.click("Visible");
        canvas.click("Calque · Accents  ▾");
        assert!(!canvas.scene.layers[1].visible);
        canvas.click("Sélection");
        canvas.click("Pinceau");
        canvas.click("P");
        assert_eq!(canvas.scene.layers[1].painted(), group("Flèches", false));
        canvas.click("\u{E7A7}");
        assert_eq!(canvas.scene, painted);
    }

    #[test]
    fn exact_colour_and_hex_input_respect_visibility_and_invalid_values() {
        let mut editor = Editor::default();
        let mut frame = [[0; 3]; CELLS];
        frame[0] = [12, 0, 0];
        frame[1] = [12, 0, 0];
        editor.select_color(&frame, [12, 0, 0]);
        assert!(editor.selected[1] && !editor.selected[0]);
        editor.raw = true;
        editor.select_color(&frame, [12, 0, 0]);
        assert!(editor.selected[1] && editor.selected[0]);
        assert_eq!(parse_hex("#46e66A"), Some([70, 230, 106]));
        assert_eq!(parse_hex("Aa0001"), Some([170, 0, 1]));
        for raw in ["#abc", "#ffggff", "é0012", "+e0000", "1234567"] {
            assert_eq!(parse_hex(raw), None);
        }
        for c in COLORS {
            assert_eq!(parse_hex(&hex(c)), Some(c));
        }
    }
}
