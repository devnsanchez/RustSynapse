//! Local editing tools. No USB, file access or system-wide key listeners.
use super::*;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Tool {
    Select,
    Brush,
    Eraser,
}

pub(super) enum Gesture {
    Area { start: Pos2, base: Mask },
    Stroke { last: Pos2, mask: Mask },
}

const PRESETS: [(&str, [Rgb; 4]); 6] = [
    (
        "Aurore",
        [[21, 64, 255], [6, 224, 222], [51, 255, 108], [206, 253, 71]],
    ),
    (
        "Corail",
        [
            [105, 26, 201],
            [248, 54, 152],
            [254, 100, 79],
            [255, 191, 48],
        ],
    ),
    (
        "Glacier",
        [
            [21, 42, 155],
            [23, 138, 250],
            [64, 227, 255],
            [220, 247, 255],
        ],
    ),
    (
        "Braise",
        [[122, 8, 24], [242, 25, 16], [254, 105, 6], [253, 220, 75]],
    ),
    (
        "Iris",
        [
            [249, 137, 222],
            [220, 84, 252],
            [111, 58, 239],
            [52, 126, 223],
        ],
    ),
    (
        "Spectre",
        [
            [255, 54, 60],
            [236, 255, 44],
            [28, 245, 204],
            [129, 38, 255],
        ],
    ),
];

pub(super) fn hex([r, g, b]: Rgb) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

pub(super) fn parse_hex(text: &str) -> Option<Rgb> {
    let s = text.strip_prefix('#').unwrap_or(text);
    if s.len() != 6 || !s.bytes().all(|v| v.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(s, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

/// Check the finite pointer segment between two frames. A quick sweep must
/// neither skip keys nor colour cells beyond the stroke's endpoints.
pub(super) fn crosses(bounds: Rect, a: Pos2, b: Pos2) -> bool {
    if bounds.contains(a) || bounds.contains(b) {
        return true;
    }
    if !bounds.intersects(Rect::from_two_pos(a, b)) || a == b {
        return false;
    }
    let dir = (b - a).normalized();
    bounds.intersects_ray(a, dir) && bounds.intersects_ray(b, -dir)
}

pub(super) fn preset(ui: &mut Ui, name: &str, stops: [Rgb; 4]) -> Response {
    let (slot, response) = ui.allocate_exact_size(vec2(58., 27.), Sense::click());
    let rect = slot.shrink2(vec2(3., 5.));
    if response.hovered() || response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.),
            3,
            Stroke::new(1_f32, TEXT),
            StrokeKind::Outside,
        );
    }
    let mut mesh = Mesh::default();
    for (i, stop) in stops.into_iter().enumerate() {
        let x = rect.left() + rect.width() * i as f32 / 3.;
        let y = rect.bottom();
        mesh.colored_vertex(pos2(x, rect.top()), color(stop));
        mesh.colored_vertex(pos2(x, y), color(stop));
        if i > 0 {
            let a = 2 * (i as u32 - 1);
            mesh.add_triangle(a, a + 1, a + 2);
            mesh.add_triangle(a + 1, a + 2, a + 3);
        }
    }
    ui.painter().add(Shape::mesh(mesh));
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(format!("{name} · Choisir cette palette"))
}

impl Editor {
    pub(super) fn editable(&self, scene: &Scene) -> bool {
        let layer = &scene.layers[self.layer];
        layer.visible && layer.opacity > 0
    }

    pub(super) fn set_color(&mut self, rgb: Rgb) {
        self.colors[self.stop] = rgb;
        self.hex = hex(rgb);
    }

    pub(super) fn apply_brush(&self, scene: &mut Scene, mask: &Mask) {
        let fill = match self.tool {
            Tool::Select => return,
            Tool::Brush => Fill::Solid,
            Tool::Eraser => Fill::Erase,
        };
        scene.layers[self.layer].paint(mask, fill, self.colors[self.stop], [0; 3]);
    }

    pub(super) fn select_color(&mut self, frame: &[Rgb; CELLS], target: Rgb) {
        let visible = group("Tout", self.raw);
        self.selected = std::array::from_fn(|i| visible[i] && frame[i] == target);
        self.tool = Tool::Select;
    }

    fn select_group(&mut self, name: &str, add: bool) {
        let keys = group(name, self.raw);
        let old = self.selected;
        self.selected = std::array::from_fn(|i| keys[i] || (add && name != "Aucune" && old[i]));
        self.tool = Tool::Select;
    }

    pub(super) fn groups(&mut self, ui: &mut Ui, scene: &Scene) {
        let add = ui.input(|i| i.modifiers.ctrl || i.modifiers.shift);
        const GROUPS: [&str; 10] = [
            "Tout",
            "ZQSD",
            "Flèches",
            "Lettres",
            "Jeu",
            "Aucune",
            "Chiffres",
            "Navigation",
            "F1–F12",
            "Pavé num.",
        ];
        let current = GROUPS
            .into_iter()
            .find(|name| self.selected == group(name, self.raw));
        ComboBox::from_id_salt("studio-selection")
            .width(134.)
            .height(320.)
            .selected_text(current.unwrap_or("Personnalisée"))
            .show_ui(ui, |ui| {
                ui.set_min_width(247.);
                ui.columns(2, |cols| {
                    for (i, name) in GROUPS.into_iter().enumerate() {
                        if cols[i / 5]
                            .selectable_label(current == Some(name), name)
                            .clicked()
                        {
                            self.select_group(name, add);
                        }
                    }
                });
                ui.separator();
                if ui
                    .selectable_label(false, "Inverser la sélection")
                    .clicked()
                {
                    let visible = group("Tout", self.raw);
                    let prev = self.selected;
                    self.selected = std::array::from_fn(|i| visible[i] && !prev[i]);
                    self.tool = Tool::Select;
                }
                if ui
                    .selectable_label(false, "Touches peintes du calque")
                    .clicked()
                {
                    let visible = group("Tout", self.raw);
                    let painted = scene.layers[self.layer].painted();
                    self.selected = std::array::from_fn(|i| visible[i] && painted[i]);
                    self.tool = Tool::Select;
                }
                if ui
                    .selectable_label(false, "Même couleur que le nuancier")
                    .clicked()
                    && let Ok(frame) = scene.frame()
                {
                    self.select_color(&frame, self.colors[self.stop]);
                }
            })
            .response
            .on_hover_text("Choisis un groupe. Ctrl + clic l’ajoute à la sélection.");
        let count = self.selected.iter().filter(|v| **v).count();
        ui.label(hint(format!(
            "{count} / {}",
            if self.raw { CELLS } else { 105 }
        )));
    }

    pub(super) fn selection_hint(&self, ui: &mut Ui) {
        ui.label(hint(match self.tool {
            Tool::Select => "Glisser pour sélectionner   ·   Ctrl pour ajouter   ·   Alt pour isoler une couleur   ·   Clic droit pour la prélever",
            Tool::Brush => "Clique ou glisse pour peindre. Clic droit pour prélever une couleur.",
            Tool::Eraser => "Clique ou glisse pour effacer sur le calque actif et révéler les couleurs du dessous.",
        }));
    }

    fn fill_picker(&mut self, ui: &mut Ui) {
        const MODES: [(Fill, &str); 7] = [
            (Fill::Solid, "Couleur unie"),
            (Fill::Across, "Horizontal"),
            (Fill::Down, "Vertical"),
            (Fill::Diagonal, "Diagonal"),
            (Fill::Mirror, "Miroir"),
            (Fill::Radial, "Radial"),
            (Fill::Erase, "Effacer"),
        ];
        let label = MODES
            .iter()
            .find(|(f, _)| *f == self.fill)
            .map(|p| p.1)
            .or_else(|| {
                PRESETS
                    .iter()
                    .find(|(_, ramp)| self.fill == Fill::Ramp(*ramp))
                    .map(|p| p.0)
            })
            .unwrap_or("Personnalisée");
        ComboBox::from_id_salt("studio-fill")
            .width(151.)
            .height(420.)
            .selected_text(label)
            .show_ui(ui, |ui| {
                ui.set_min_width(182.);
                for (i, (fill, name)) in MODES.into_iter().enumerate() {
                    if i == 1 {
                        ui.separator();
                        ui.label(cap("DÉGRADÉS  A → B"));
                    }
                    if fill == Fill::Erase {
                        ui.separator();
                    }
                    ui.selectable_value(&mut self.fill, fill, name);
                }
                ui.separator();
                ui.label(cap("PALETTES"));
                for (name, stops) in PRESETS {
                    ui.horizontal(|ui| {
                        if preset(ui, name, stops).clicked()
                            || ui
                                .selectable_label(self.fill == Fill::Ramp(stops), name)
                                .clicked()
                        {
                            self.fill = Fill::Ramp(stops);
                            ui.close();
                        }
                    });
                }
            })
            .response
            .on_hover_text("Couleur unie, dégradé, palette ou effacement");
    }

    pub(super) fn fills(&mut self, ui: &mut Ui, scene: &mut Scene) {
        if !self.editable(scene) {
            ui.colored_label(
                GOLD,
                "Affiche le calque actif ou augmente son opacité pour le modifier.",
            );
            return;
        }
        if self.tool == Tool::Eraser {
            return;
        }
        let draw = self.tool == Tool::Select;
        let enabled = self.selected.contains(&true);
        panel()
            .inner_margin(Margin::symmetric(14, 11))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    if draw {
                        self.fill_picker(ui);
                        ui.separator();
                    }
                    let fill = if draw { self.fill } else { Fill::Solid };
                    match fill {
                        Fill::Erase => {
                            ui.label(hint("Rendre la sélection transparente sur ce calque."));
                        }
                        Fill::Ramp(mut stops) => {
                            ui.label(hint("Étapes"));
                            for (i, step) in stops.iter_mut().enumerate() {
                                ui.color_edit_button_srgb(step).on_hover_text(format!(
                                    "Couleur {} · {}",
                                    i + 1,
                                    hex(*step)
                                ));
                            }
                            if ui.button("Inverser").clicked() {
                                stops.reverse();
                            }
                            self.fill = Fill::Ramp(stops);
                            preset(ui, "Dégradé personnalisé", stops)
                                .on_hover_text("Aperçu du dégradé");
                        }
                        _ => self.palette(ui, fill != Fill::Solid),
                    }
                    if draw {
                        ui.add_space(6.);
                        let caption = if self.fill == Fill::Erase {
                            "Effacer la sélection"
                        } else {
                            "Remplir"
                        };
                        let response = ui
                            .add_enabled(
                                enabled,
                                Button::new(RichText::new(caption).font(bold(14.)).color(ACCENT))
                                    .fill(SELECTED)
                                    .min_size(vec2(88., 32.)),
                            )
                            .on_hover_text("Modifier la sélection dans la scène locale")
                            .on_disabled_hover_text("Sélectionne les touches à modifier.");
                        if response.clicked() {
                            let first = if self.fill == Fill::Solid {
                                self.colors[self.stop]
                            } else {
                                self.colors[0]
                            };
                            scene.layers[self.layer].paint(
                                &self.selected,
                                self.fill,
                                first,
                                self.colors[1],
                            );
                        }
                    }
                });
            });
    }
}
