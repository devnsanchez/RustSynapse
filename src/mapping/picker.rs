//! Build key combinations locally. Opening the picker never records keystrokes.
use super::*;
use crate::shortcuts::azerty;

#[derive(Clone, Copy, Default)]
struct Choice {
    modifiers: [bool; 3],
    group: u8,
}

impl Choice {
    fn chord(&self, name: &str, trigger: bool) -> Option<String> {
        let mut code = String::new();
        for (down, prefix) in self.modifiers.into_iter().zip(["Ctrl+", "Alt+", "Maj+"]) {
            if down {
                code.push_str(prefix);
            }
        }
        code.push_str(name);
        if trigger {
            shortcuts::check_trigger(&code).ok()?;
        } else {
            shortcuts::check_shortcut(&code).ok()?;
        }
        Some(code)
    }

    fn initial(current: &str, trigger: bool) -> Self {
        let mut selection = Self::default();
        for token in current.to_uppercase().split('+').map(str::trim) {
            match token {
                "CTRL" | "CONTROL" => selection.modifiers[0] = true,
                "ALT" => selection.modifiers[1] = true,
                "MAJ" | "SHIFT" => selection.modifiers[2] = true,
                _ => {}
            }
        }
        if trigger && !selection.modifiers[1] {
            selection.modifiers[0] = true;
        }
        selection
    }
}

fn groups(group: u8) -> Vec<Vec<String>> {
    let strings = |labels: &[&str]| labels.iter().map(|s| (*s).into()).collect::<Vec<_>>();
    match group {
        0 => {
            let mut rows = ["1234567890", "AZERTYUIOP", "QSDFGHJKLM", "WXCVBN"]
                .map(|s| s.chars().map(|c| c.to_string()).collect::<Vec<_>>())
                .to_vec();
            for row in azerty::PUNCTUATION.chunks(6) {
                rows.push(row.iter().map(|p| p.3.into()).collect());
            }
            rows
        }
        1 => (0..4)
            .map(|row| (1..=6).map(|col| format!("F{}", row * 6 + col)).collect())
            .collect(),
        2 => vec![
            strings(&["Num7", "Num8", "Num9", "Num/"]),
            strings(&["Num4", "Num5", "Num6", "Num*"]),
            strings(&["Num1", "Num2", "Num3", "Num-"]),
            strings(&["Num0", "Num.", "NumPlus"]),
        ],
        3 => vec![
            strings(&["Haut", "Bas", "Gauche", "Droite"]),
            strings(&["Début", "Fin", "PgUp", "PgDn", "Inser"]),
            strings(&["Espace", "Entrée", "Tab", "Échap"]),
            strings(&["Retour", "Suppr"]),
        ],
        _ => azerty::BROWSER
            .chunks(2)
            .map(|row| row.iter().map(|k| k.1.into()).collect())
            .collect(),
    }
}

pub(crate) fn pick_key(ui: &mut Ui, current: &mut String, trigger: bool) {
    let button = ui.button("…").on_hover_text("Composer une combinaison");
    key_menu(ui, button, current, trigger);
}

pub(crate) fn key_menu(ui: &Ui, button: Response, current: &mut String, trigger: bool) {
    let id = button.id.with("picker");
    if button.clicked() {
        ui.data_mut(|d| d.insert_temp(id, Choice::initial(current, trigger)));
    }
    Popup::menu(&button)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let mut choice = ui
                .data_mut(|d| d.get_temp::<Choice>(id))
                .unwrap_or_default();
            ui.set_width(385.);
            ui.spacing_mut().button_padding = vec2(7., 4.);
            ui.spacing_mut().item_spacing = vec2(4., 4.);
            if !trigger {
                ui.horizontal_wrapped(|ui| {
                    for (label, chord) in [
                        ("Copier", "Ctrl+C"),
                        ("Coller", "Ctrl+V"),
                        ("Couper", "Ctrl+X"),
                        ("Tout sélectionner", "Ctrl+A"),
                    ] {
                        if ui.button(label).on_hover_text(chord).clicked() {
                            chord.clone_into(current);
                            ui.close();
                        }
                    }
                });
                ui.separator();
            }
            ui.horizontal(|ui| {
                for (value, label) in choice.modifiers.iter_mut().zip(["Ctrl", "Alt", "Maj"]) {
                    ui.toggle_value(value, label);
                }
                ui.label(hint(if trigger {
                    "Ctrl ou Alt requis"
                } else {
                    "Modificateurs facultatifs"
                }));
            });
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                for (group, label) in ["AZERTY", "F1–F24", "Pavé", "Navigation", "Web"]
                    .into_iter()
                    .enumerate()
                {
                    ui.selectable_value(&mut choice.group, group as u8, label);
                }
            });
            for (row, keys) in groups(choice.group).into_iter().enumerate() {
                ui.push_id(row, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for name in keys {
                            let code = choice.chord(&name, trigger);
                            let item = Button::new(&name).min_size(vec2(32., 26.));
                            if let Some(code) = code {
                                if ui.add(item).on_hover_text(&code).clicked() {
                                    *current = code;
                                    ui.close();
                                }
                            } else {
                                ui.add_enabled(false, item)
                                    .on_disabled_hover_text("Combinaison protégée ou incomplète.");
                            }
                        }
                    })
                });
            }
            ui.data_mut(|d| d.insert_temp(id, choice));
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_validates_all_groups_and_protects_system_shortcuts() {
        let plain = Choice::default();
        for group in 0..5 {
            for name in groups(group).into_iter().flatten() {
                assert_eq!(plain.chord(&name, false).as_ref(), Some(&name));
                assert!(plain.chord(&name, true).is_none());
            }
        }
        let global = Choice::initial("", true);
        assert_eq!(global.chord("A", true).as_deref(), Some("Ctrl+A"));
        assert!(global.chord("F12", true).is_none());
        assert!(Choice::initial("Alt+Z", false).chord("F4", false).is_none());
    }
}
