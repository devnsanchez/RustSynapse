use super::*;

pub(super) fn command(ui: &mut Ui, cmd: &mut Command, profiles: &[String], current: usize) {
    use Command::*;
    let menu = match cmd {
        NextProfile | PreviousProfile | Profile(_) => vec![
            (NextProfile, "Profil suivant"),
            (PreviousProfile, "Profil précédent"),
            (Profile(profiles[current].clone()), "Profil choisi"),
        ],
        Lights(_, _) | Microphone => vec![],
        Launch(_) | Site(_) => vec![
            (Launch(String::new()), "Application"),
            (Site("https://".into()), "Site web"),
        ],
        _ => vec![
            (DpiUp, "Palier suivant"),
            (DpiDown, "Palier précédent"),
            (Cycle, "Cycle des paliers"),
            (Adjust(50), "Variation"),
            (SetDpi(1600), "DPI fixes"),
            (Clutch(800), "DPI au maintien"),
        ],
    };
    if !menu.is_empty() {
        let same =
            |a: &Command, b: &Command| std::mem::discriminant(a) == std::mem::discriminant(b);
        let label = menu.iter().find(|(c, _)| same(c, cmd)).unwrap().1;
        ComboBox::from_id_salt("command_type")
            .selected_text(label)
            .width(167.)
            .show_ui(ui, |ui| {
                for (c, text) in menu {
                    if ui.selectable_label(same(&c, cmd), text).clicked() && !same(&c, cmd) {
                        *cmd = c;
                    }
                }
            });
    }
    match cmd {
        Profile(name) | Lights(name, _) => {
            ComboBox::from_id_salt("profile_target")
                .selected_text(name.as_str())
                .width(150.)
                .show_ui(ui, |ui| {
                    for p in profiles {
                        ui.selectable_value(name, p.clone(), p);
                    }
                });
            if let Lights(_, device) = cmd {
                for d in Device::ALL {
                    ui.selectable_value(
                        device,
                        d,
                        if d == Device::Keyboard {
                            "Clavier"
                        } else {
                            "Souris"
                        },
                    );
                }
                ui.label(hint("Envoie l’effet de ce profil par USB."));
            }
        }
        Launch(path) => {
            ui.add(
                TextEdit::singleline(path)
                    .desired_width(270.)
                    .hint_text("Chemin complet du programme .exe"),
            );
            if ui.button("Parcourir…").clicked() {
                match crate::transfer::application() {
                    Ok(Some(p)) => *path = p,
                    Err(e) => {
                        ui.colored_label(GOLD, e);
                    }
                    _ => {}
                }
            }
        }
        Site(url) => {
            ui.add(
                TextEdit::singleline(url)
                    .desired_width(350.)
                    .hint_text("https://…"),
            );
        }
        Adjust(n) => {
            ui.add(
                DragValue::new(n)
                    .speed(50.)
                    .range(-5000..=5000)
                    .suffix(" DPI"),
            );
            ui.label(hint("Pas de 50 DPI · compatible molette"));
        }
        SetDpi(n) | Clutch(n) => {
            ui.add(
                DragValue::new(n)
                    .speed(50.)
                    .range(100..=20000)
                    .suffix(" DPI"),
            );
            if cmd.is_hold() {
                ui.label(hint("Restauration au relâchement · 10 s maximum"));
            }
        }
        Microphone => {
            ui.label(hint(
                "Coupe ou réactive le microphone par défaut de Windows.",
            ));
        }
        _ => {}
    }
    if matches!(cmd, NextProfile | PreviousProfile | Profile(_)) {
        ui.label(hint("Change le profil local et les affectations actives."));
    }
    if let Err(e) = cmd.validate() {
        ui.colored_label(GOLD, e);
    }
}

pub(super) fn playback(
    ui: &mut Ui,
    mode: &mut Playback,
    expanded: Option<usize>,
    key: u16,
    shifted: bool,
    layer: Layer,
) {
    use Playback::*;
    let options = [
        (Once, "Une fois"),
        (Times(2), "Répéter"),
        (Held(100), "Turbo au maintien"),
        (Toggle(250), "Bascule"),
        (Sequence, "Pas à pas"),
        (Queue, "File d’attente"),
        (
            Phases {
                start: 1,
                end: 1,
                interval: 100,
            },
            "Trois phases",
        ),
    ];
    let same = |a: Playback, b: Playback| std::mem::discriminant(&a) == std::mem::discriminant(&b);
    ui.horizontal_wrapped(|ui| {
        ui.label(cap("LECTURE"));
        ComboBox::from_id_salt("binding_playback")
            .width(166.)
            .selected_text(options.iter().find(|(p, _)| same(*p, *mode)).unwrap().1)
            .show_ui(ui, |ui| {
                for (m, text) in options {
                    if matches!(m, Phases { .. }) && expanded.is_none() {
                        continue;
                    }
                    let uses_modifier = shifted && !matches!(layer, Layer::Side | Layer::Side5);
                    let blocked = match m {
                        Phases { .. } if expanded.unwrap_or_default() < 3 => {
                            Some("Trois étapes sont nécessaires.")
                        }
                        Held(_) | Phases { .. } if shortcuts::is_wheel(key) => {
                            Some("Le défilement ne peut pas être maintenu.")
                        }
                        Held(_) | Phases { .. } | Toggle(_) if uses_modifier => {
                            Some("Utilise un bouton latéral pour Hypershift.")
                        }
                        _ => None,
                    };
                    let option =
                        ui.add_enabled(blocked.is_none(), Button::selectable(same(*mode, m), text));
                    if let Some(why) = blocked {
                        option.on_disabled_hover_text(why);
                    } else if option.clicked() && !same(*mode, m) {
                        *mode = m
                    }
                }
            });
        match mode {
            Phases {
                start,
                end,
                interval,
            } => {
                let len = expanded.unwrap_or_default();
                ui.label(hint("Appui"));
                ui.add(DragValue::new(start).range(1..=8190).suffix(" ét."));
                ui.label(hint("Relâchement"));
                ui.add(DragValue::new(end).range(1..=8190).suffix(" ét."));
                let remaining = len.saturating_sub(usize::from(*start) + usize::from(*end));
                ui.label(hint(format!("Maintien · {remaining} étapes · pause")));
                ui.add(DragValue::new(interval).range(20..=2000).suffix(" ms"));
            }
            Times(n) => {
                ui.add(DragValue::new(n).range(1..=99).suffix(" fois"));
            }
            Held(ms) | Toggle(ms) => {
                ui.label(hint("Intervalle"));
                ui.add(DragValue::new(ms).range(20..=2000).suffix(" ms"));
                ui.label(hint(if matches!(mode, Toggle(_)) {
                    "Appuie de nouveau pour arrêter."
                } else {
                    "Relâche pour arrêter."
                }));
            }
            Sequence => {
                ui.label(hint("Une action par pression."));
            }
            Queue => {
                ui.label(hint(
                    "Chaque nouvel appui sur cette commande attend son tour.",
                ));
            }
            _ => {}
        }
    });
}
