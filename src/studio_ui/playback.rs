//! The preview clock is local. Pausing and seeking never issue a USB command.
use super::*;

impl Editor {
    pub(super) fn choose_painted_layer(&mut self, scene: &Scene) {
        let usable = |l: &rustsynapse::studio::Layer| {
            l.visible && l.opacity > 0 && l.painted().contains(&true)
        };
        if !usable(&scene.layers[self.layer])
            && let Some(i) = scene.layers.iter().position(usable)
        {
            self.layer = i;
        }
    }

    pub(super) fn elapsed(&mut self, motion: Motion, streaming: bool, now: f64) -> f64 {
        match self.preview_start {
            Some((prior, live, t)) if prior == motion && live == streaming => {
                self.paused_at.unwrap_or_else(|| (now - t).max(0.))
            }
            _ => {
                self.paused_at = None;
                self.preview_start = Some((motion, streaming, now));
                0.
            }
        }
    }

    pub(super) fn transport(&mut self, ui: &mut Ui, motion: Motion) {
        let now = ui.input(|i| i.time);
        let elapsed = self.elapsed(motion, false, now);
        let layered = motion.effect == Movement::Layers;
        let span = if layered {
            20.
        } else {
            f64::from(motion.period_secs.max(2))
        };
        let cycle = (elapsed / span).floor() * span;
        let mut seconds = elapsed - cycle;
        ui.horizontal(|ui| {
            let paused = self.paused_at.is_some();
            if chip(ui, if paused { "Reprendre" } else { "Pause" }, paused)
                .on_hover_text("Lecture de l’aperçu local uniquement")
                .clicked()
            {
                self.paused_at = if paused {
                    self.preview_start = Some((motion, false, now - elapsed));
                    None
                } else {
                    Some(elapsed)
                };
            }
            if ui
                .button("Début")
                .on_hover_text("Revenir à la première image")
                .clicked()
            {
                self.preview_start = Some((motion, false, now));
                self.paused_at = paused.then_some(0.);
            }
            ui.label(cap(if layered { "TEMPS" } else { "CYCLE" }));
            ui.spacing_mut().slider_width = (ui.available_width() - 126.).max(96.);
            // Quantising the running clock would make egui report a change on
            // every frame. Only a deliberate seek should pause the preview.
            let seek = ui
                .add(Slider::new(&mut seconds, 0.0..=span).show_value(false))
                .on_hover_text(
                    "Faire glisser pour examiner une image et mettre l’aperçu en pause.",
                );
            if seek.changed() && (seek.dragged() || seek.clicked() || seek.has_focus()) {
                self.paused_at = Some(cycle + seconds);
                ui.ctx().request_repaint();
            }
            let value = if layered {
                format!("{elapsed:.2} s")
            } else {
                format!("{seconds:.2} / {span:.0} s")
            };
            ui.monospace(value);
        });
    }

    pub(super) fn animate_layers(&mut self, ui: &mut Ui, scene: &mut Scene, profile: usize) {
        self.history.begin(profile, scene);
        let original = scene.clone();
        let mut dragging = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(cap("CALQUE"));
            for (i, name) in workspace::NAMES.iter().enumerate() {
                if chip(ui, name, i == self.layer).clicked() {
                    self.layer = i;
                }
            }
            ui.separator();
            let layer = &mut scene.layers[self.layer];
            let mut motion = layer.motion.unwrap_or_default();
            ComboBox::from_id_salt("layer-motion")
                .selected_text(if motion.active() {
                    motion.label()
                } else {
                    "Fixe"
                })
                .width(135.)
                .height(360.)
                .show_ui(ui, |ui| {
                    for effect in Motion::EFFECTS {
                        if effect == Movement::VuMeter {
                            continue;
                        }
                        let label = if effect == Movement::Still {
                            "Fixe"
                        } else {
                            Motion { effect, ..motion }.label()
                        };
                        ui.selectable_value(&mut motion.effect, effect, label);
                    }
                });
            if motion.active() {
                ui.label(hint("Cycle"));
                ui.spacing_mut().slider_width = 93.;
                dragging = ui
                    .add(Slider::new(&mut motion.period_secs, Motion::PERIODS).suffix(" s"))
                    .dragged();
                if motion.effect != Movement::Breath {
                    ui.checkbox(&mut motion.reverse, "Inverser le sens");
                }
            }
            layer.motion = motion.active().then_some(motion);
        });
        let layer = &scene.layers[self.layer];
        if !layer.visible || layer.opacity == 0 {
            ui.colored_label(
                GOLD,
                "Ce calque est masqué. Rends-le visible dans la scène fixe pour voir son effet.",
            );
        } else if !layer.painted().contains(&true) {
            ui.colored_label(
                GOLD,
                "Ce calque est vide. Peins ses touches dans la scène fixe pour voir son effet.",
            );
        } else {
            let summary = std::array::from_fn::<_, 3, _>(|i| {
                let l = &scene.layers[i];
                let effect = if !l.visible || l.opacity == 0 {
                    "masqué".to_owned()
                } else if !l.painted().contains(&true) {
                    "vide".to_owned()
                } else if let Some(m) = l.motion {
                    format!("{} · {} s", m.label(), m.period_secs)
                } else {
                    "fixe".to_owned()
                };
                format!("{}   {effect}", workspace::NAMES[i])
            });
            ui.label(hint(summary.join("      /      ")));
        }
        self.history
            .finish(profile, scene, original, dragging, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paused_preview_does_not_freeze_a_stream_or_another_effect() {
        let mut editor = Editor::default();
        let mut motion = Motion {
            effect: Movement::Radar,
            ..Default::default()
        };
        assert_eq!(editor.elapsed(motion, false, 5.), 0.);
        editor.paused_at = Some(1.5);
        assert_eq!(editor.elapsed(motion, false, 33.), 1.5);
        assert_eq!(editor.elapsed(motion, true, 34.), 0.);
        assert_eq!(editor.elapsed(motion, true, 37.), 3.);
        motion.effect = Movement::Layers;
        assert_eq!(editor.elapsed(motion, false, 39.), 0.);
        assert!(editor.paused_at.is_none());
    }
}
