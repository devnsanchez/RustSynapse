//! Scene-level actions and the layer stack. The compact popover and the side
//! panel share the same controls and go through the editor's undo history.
use super::*;

pub(super) const NAMES: [&str; 3] = ["Fond", "Accents", "Détails"];

fn icon(ui: &mut Ui, glyph_id: &str, title: &str, enabled: bool) -> bool {
    ui.add_enabled(
        enabled,
        Button::new(RichText::new(glyph_id).font(glyph(15.))).min_size(vec2(35., 27.)),
    )
    .on_hover_text(title)
    .on_disabled_hover_text(title)
    .on_hover_cursor(CursorIcon::PointingHand)
    .clicked()
}

fn template(stops: [Rgb; 4], game: bool) -> Scene {
    let mut scene = Scene::default();
    scene.layers[0].paint(&[true; CELLS], Fill::Ramp(stops), [0; 3], [0; 3]);
    if game {
        scene.layers[1].paint(&group("Jeu", false), Fill::Solid, [57, 215, 230], [0; 3]);
        scene.layers[2].paint(&group("ZQSD", false), Fill::Solid, [206, 255, 86], [0; 3]);
    }
    scene
}

impl Editor {
    pub(super) fn scenes(&mut self, ui: &mut Ui, scene: &mut Scene) {
        ui.menu_button("Scènes", |ui| {
            ui.set_width(235.);
            ui.label(cap("MODÈLES"));
            for (name, stops, game) in [
                (
                    "Jeu · ZQSD",
                    [[14, 21, 45], [26, 38, 99], [58, 39, 109], [24, 18, 60]],
                    true,
                ),
                (
                    "Lagon",
                    [
                        [12, 43, 110],
                        [20, 120, 176],
                        [32, 232, 193],
                        [145, 255, 141],
                    ],
                    false,
                ),
                (
                    "Crépuscule",
                    [
                        [68, 31, 168],
                        [191, 63, 193],
                        [253, 97, 102],
                        [255, 186, 69],
                    ],
                    false,
                ),
                ("Blanc froid", [[211, 232, 255]; 4], false),
                ("Tout éteint", [[0; 3]; 4], false),
            ] {
                ui.horizontal(|ui| {
                    let swatch = tools::preset(ui, name, stops);
                    if ui
                        .selectable_label(false, name)
                        .on_hover_text("Remplacer les trois calques. Ctrl + Z pour annuler.")
                        .clicked()
                        || swatch.clicked()
                    {
                        *scene = template(stops, game);
                        self.layer = 1;
                        ui.close();
                    }
                });
            }
            if self.local_only {
                return;
            }
            ui.separator();
            ui.label(cap("FICHIER DE SCÈNE"));
            if ui
                .button("Importer…")
                .on_hover_text("Remplacer les trois calques du brouillon. Ctrl + Z pour annuler.")
                .clicked()
            {
                match crate::transfer::import_scene() {
                    Ok(Some(imported)) => {
                        *scene = imported;
                        self.file_notice = Some(Ok(
                            "Scène importée dans le brouillon. Ctrl + Z pour annuler.".into(),
                        ));
                    }
                    Ok(None) => {}
                    Err(e) => self.file_notice = Some(Err(e)),
                }
                ui.close();
            }
            if ui
                .button("Exporter…")
                .on_hover_text("Enregistrer uniquement les calques dans un fichier JSON.")
                .clicked()
            {
                match crate::transfer::export_scene(scene) {
                    Ok(true) => self.file_notice = Some(Ok("Scène exportée.".into())),
                    Ok(false) => {}
                    Err(e) => self.file_notice = Some(Err(e)),
                }
                ui.close();
            }
        })
        .response
        .on_hover_text(if self.local_only {
            "Modèles de couleurs"
        } else {
            "Modèles de couleurs, import et export de la scène"
        });
    }

    pub(super) fn layer_menu(&mut self, ui: &mut Ui, scene: &mut Scene) -> bool {
        let button = ui
            .add(Button::new(format!("Calque · {}  ▾", NAMES[self.layer])).frame(false))
            .on_hover_text("Calque actif, visibilité, opacité et ordre");
        Popup::menu(&button)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(225.);
                self.stack(ui, scene, true)
            })
            .is_some_and(|r| r.inner)
    }

    pub(super) fn stack(&mut self, ui: &mut Ui, scene: &mut Scene, compact: bool) -> bool {
        ui.spacing_mut().item_spacing = vec2(5., 4.);
        ui.label(cap("CALQUES"));
        let visible = group("Tout", self.raw);
        for (i, name) in NAMES.into_iter().enumerate().rev() {
            let layer = &mut scene.layers[i];
            let count = layer
                .painted()
                .iter()
                .zip(visible)
                .filter(|(on, vis)| **on && *vis)
                .count();
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    let eye = if layer.visible {
                        "\u{E890}"
                    } else {
                        "\u{ED1A}"
                    };
                    let tip = if layer.visible {
                        "Masquer le calque"
                    } else {
                        "Afficher le calque"
                    };
                    if icon(ui, eye, tip, true) {
                        layer.visible = !layer.visible;
                    }
                    let (r, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::click());
                    let p = ui.painter();
                    let active = self.layer == i;
                    p.rect_filled(
                        r,
                        4,
                        if active {
                            SELECTED
                        } else if response.hovered() {
                            LINE
                        } else {
                            FIELD
                        },
                    );
                    if active || response.has_focus() {
                        p.rect_stroke(r, 4, Stroke::new(1_f32, ACCENT), StrokeKind::Inside);
                    }
                    let ink = if !layer.visible {
                        MUTED
                    } else if active {
                        ACCENT
                    } else {
                        TEXT
                    };
                    p.text(
                        r.left_center() + vec2(9., 0.),
                        Align2::LEFT_CENTER,
                        name,
                        bold(14.),
                        ink,
                    );
                    p.text(
                        r.right_center() - vec2(9., 0.),
                        Align2::RIGHT_CENTER,
                        if count == 0 {
                            "Vide".to_owned()
                        } else {
                            format!("{count}  ·  {} %", layer.opacity)
                        },
                        FontId::proportional(12.),
                        MUTED,
                    );
                    if response
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(format!("{name} · {count} touches peintes dans cette vue"))
                        .clicked()
                    {
                        self.layer = i;
                    }
                });
            });
        }
        let layer = &mut scene.layers[self.layer];
        if compact {
            ui.checkbox(&mut layer.visible, "Visible");
        }
        let dragged = ui
            .horizontal(|ui| {
                ui.label(hint("Opacité"));
                ui.spacing_mut().slider_width = (ui.available_width() - 63.).clamp(72., 126.);
                ui.add(Slider::new(&mut layer.opacity, 0..=100).suffix(" %"))
                    .dragged()
            })
            .inner;
        ui.horizontal(|ui| {
            for (dir, code, name) in [
                (1, "\u{E74A}", "Monter le calque"),
                (-1, "\u{E74B}", "Descendre le calque"),
            ] {
                let next = self
                    .layer
                    .checked_add_signed(dir)
                    .filter(|n| *n < scene.layers.len());
                if icon(ui, code, name, next.is_some())
                    && let Some(next) = next
                {
                    scene.layers.swap(self.layer, next);
                    self.layer = next;
                }
            }
            let painted = scene.layers[self.layer].painted().contains(&true);
            let free = scene
                .layers
                .iter()
                .position(|l| !l.painted().contains(&true) && l.motion.is_none());
            let tip = if free.is_none() {
                "Aucun calque vide pour la copie"
            } else {
                "Dupliquer sur un calque vide"
            };
            if icon(ui, "\u{E8C8}", tip, painted && free.is_some())
                && let Some(next) = free
            {
                scene.layers[next] = scene.layers[self.layer].clone();
                self.layer = next;
            }
            if icon(
                ui,
                "\u{E74D}",
                "Vider les couleurs du calque · Ctrl + Z pour annuler",
                painted,
            ) {
                scene.layers[self.layer].paint(&[true; CELLS], Fill::Erase, [0; 3], [0; 3]);
            }
        });
        if compact || ui.min_rect().height() >= 251. {
            ui.add_space(4.);
            if ui
                .add_sized(
                    vec2(ui.available_width(), 30.),
                    Button::new("Animer les calques"),
                )
                .on_hover_text("Choisir un effet et une vitesse pour chaque calque.")
                .clicked()
            {
                self.open_layers = true;
                if compact {
                    ui.close();
                }
            }
        }
        dragged
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn game_template_preserves_independent_accents_and_undo() {
        let stops = [[3, 7, 9]; 4];
        let mut scene = template(stops, true);
        let mut history = History::default();
        history.save(Scene::default());
        let index = 2 * COLS + 3;
        assert_eq!(scene.frame().unwrap()[index], [206, 255, 86]);
        scene.layers[2].visible = false;
        assert_eq!(scene.frame().unwrap()[index], [57, 215, 230]);
        scene.layers[1].visible = false;
        assert_eq!(scene.frame().unwrap(), [stops[0]; CELLS]);
        history.restore(&mut scene, false);
        assert_eq!(scene, Scene::default());
    }
}
