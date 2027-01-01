//! A visual editor over the original comma-separated Rule format.
use crate::{
    Control, Question,
    assignments::Action,
    shortcuts::{self, MAX_RULES, MAX_STEPS, MEDIA, MOUSE_ACTIONS, Rule},
    theme::*,
};
use egui::*;
use rustsynapse::Device;

mod history;
mod recorder;
use recorder::record_zone;
pub use recorder::recording;
mod sequence;
use sequence::edit_sequence;

const STARTERS: [(&str, &str, &str); 8] = [
    (
        "Copier et coller",
        "Ctrl+C   →   150 ms   →   Ctrl+V",
        "Ctrl+C, 150 ms, Ctrl+V",
    ),
    (
        "Sélectionner une ligne",
        "Début   →   Maj+Fin",
        "Début, Maj+Fin",
    ),
    (
        "Saisir du texte",
        "Texte   →   Bonjour !",
        "Texte Bonjour%20!",
    ),
    (
        "Annuler deux fois",
        "Ctrl+Z   →   200 ms   ×   2",
        "Boucle 2, Ctrl+Z, 200 ms, Fin boucle",
    ),
    (
        "Sélectionner et copier",
        "Ctrl+A   →   Ctrl+C",
        "Ctrl+A, Ctrl+C",
    ),
    ("Coller sans mise en forme", "Ctrl+Maj+V", "Ctrl+Maj+V"),
    (
        "Double clic",
        "Deux clics gauches espacés de 40 ms",
        "Double clic",
    ),
    (
        "Lecture ou pause",
        "Contrôler le lecteur multimédia",
        "Lecture / pause",
    ),
];

mod library;

#[derive(Clone, Copy, PartialEq, Eq)]
enum EditAction {
    Duplicate,
    Remove,
    ExportXml,
    ExportJson,
    Assign,
    Hardware(Device),
    Test,
}

fn links(config: &crate::profiles::Config, old: &str) -> Vec<String> {
    let mut linked = Vec::new();
    for p in &config.profiles {
        for e in &p.assignments.entries {
            if matches!(&e.action, Action::Macro(name) if name == old) {
                let layer = if e.shifted { "Hypershift" } else { "Standard" };
                let source = if shortcuts::is_mouse(e.key) {
                    "Souris"
                } else {
                    "Clavier"
                };
                linked.push(format!(
                    "{} · {source} · {layer} · {}",
                    p.name,
                    crate::mapping::key_name(e.key)
                ));
            }
        }
    }
    for r in &config.rules {
        if r.name != old && crate::program::refers(&r.sequence, old) {
            linked.push(format!("Appelée par « {} »", r.name));
        }
    }
    linked
}

fn details(ui: &mut Ui, rule: &mut Rule, folder: &mut String, linked: &[String]) {
    let id = ui.id().with("details");
    let mut open = ui.data_mut(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().button_padding = vec2(4., 2.);
        let name = if rule.trigger.trim().is_empty() {
            "Raccourci global"
        } else {
            &rule.trigger
        };
        let glyph = if open { "−" } else { "+" };
        let text = if !folder.is_empty() {
            format!("{glyph}   {name}    /    {folder}")
        } else {
            format!("{glyph}   {name} et dossier")
        };
        let text = if folder.is_empty() && !rule.trigger.is_empty() {
            format!("{glyph}   {name}")
        } else {
            text
        };
        let toggle = ui
            .add(Button::new(hint(text)).frame(false))
            .on_hover_text("Raccourci global, dossier et affectations");
        if toggle.clicked() {
            open = !open;
        }
        if !linked.is_empty()
            && ui
                .link(format!(
                    "{} liaison{}",
                    linked.len(),
                    if linked.len() == 1 { "" } else { "s" }
                ))
                .clicked()
        {
            open = !open;
        }
    });
    ui.data_mut(|d| d.insert_temp(id, open));
    if open {
        let guidance = "Raccourci facultatif. Utilise Affecter pour une touche ou un bouton.";
        let help = "Ctrl ou Alt et une touche autre que F12, Suppr ou Retour.";
        Frame::new()
            .fill(RAIL)
            .inner_margin(Margin::symmetric(12, 9))
            .corner_radius(4)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(hint("Raccourci"));
                    ui.add(
                        TextEdit::singleline(&mut rule.trigger)
                            .id(id.with("trigger"))
                            .char_limit(64)
                            .desired_width(138.)
                            .hint_text("Ctrl+Maj+F8"),
                    )
                    .on_hover_text(help);
                    let button = ui.button("AZERTY");
                    crate::mapping::key_menu(ui, button, &mut rule.trigger, true);
                    ui.label(hint("Dossier"));
                    ui.add(
                        TextEdit::singleline(folder)
                            .id(id.with("folder"))
                            .char_limit(64)
                            .desired_width(138.)
                            .hint_text("Sans dossier"),
                    );
                });
                ui.label(hint(guidance));
                for entry in linked {
                    ui.label(hint(entry));
                }
            });
    }
}

struct Targets {
    huntsman: bool,
    deathadder: bool,
    compatible: [Result<(), String>; 2],
}

fn options(
    ui: &mut Ui,
    used: bool,
    ready: bool,
    can_add: bool,
    hardware: Option<Targets>,
    action: &mut Option<EditAction>,
) {
    let button = ui
        .add(Button::new("Options").frame(false))
        .on_hover_text("Dupliquer, exporter ou retirer cette macro");
    Popup::menu(&button).show(|ui| {
        ui.set_min_width(194.);
        if let Some(targets) = hardware {
            for (device, present, label) in [
                (Device::Keyboard, targets.huntsman, "Affecter au Huntsman…"),
                (
                    Device::Mouse,
                    targets.deathadder,
                    "Affecter à la DeathAdder…",
                ),
            ] {
                if !present {
                    continue;
                }
                let tip = "Vérifier la mémoire embarquée. Toute copie nécessite une confirmation.";
                if ui
                    .add_enabled(
                        ready && targets.compatible[device as usize].is_ok(),
                        Button::new(label),
                    )
                    .on_hover_text(tip)
                    .on_disabled_hover_text(
                        targets.compatible[device as usize]
                            .as_ref()
                            .err()
                            .map(String::as_str)
                            .unwrap_or("Complète d’abord la séquence."),
                    )
                    .clicked()
                {
                    *action = Some(EditAction::Hardware(device));
                    ui.close();
                }
            }
            ui.separator();
        }
        if ui
            .add_enabled(can_add, Button::new("Dupliquer"))
            .on_hover_text("Copier sans raccourci global")
            .clicked()
        {
            *action = Some(EditAction::Duplicate);
            ui.close();
        }
        ui.separator();
        for (command, label) in [
            (EditAction::ExportXml, "Exporter en XML Synapse 4"),
            (EditAction::ExportJson, "Exporter en JSON"),
        ] {
            if ui
                .add_enabled(ready, Button::new(label))
                .on_hover_text("Copie sans raccourci global")
                .clicked()
            {
                *action = Some(command);
                ui.close();
            }
        }
        ui.separator();
        if ui
            .add_enabled(
                !used,
                Button::new(RichText::new("Retirer la macro…").color(RED)),
            )
            .on_disabled_hover_text("Retire d’abord ses affectations et ses appels.")
            .clicked()
        {
            *action = Some(EditAction::Remove);
            ui.close();
        }
    });
}

impl Control {
    fn new_macro(&mut self, index: &mut usize, duplicate: Option<usize>) {
        let count = self.config.rules.len();
        if count >= MAX_RULES {
            return;
        }
        let mut n = count + 1;
        while self
            .config
            .rules
            .iter()
            .any(|r| r.name.trim().eq_ignore_ascii_case(&format!("Macro {n}")))
        {
            n += 1;
        }
        let mut rule = Rule {
            name: format!("Macro {n}"),
            ..Default::default()
        };
        if let Some(i) = duplicate {
            let from = &self.config.rules[i];
            rule.sequence.clone_from(&from.sequence);
            if let Some(folder) = self.config.folders.get(&from.name).cloned() {
                self.config.folders.insert(rule.name.clone(), folder);
            }
        }
        self.config.rules.push(rule);
        *index = count;
    }

    fn macro_session(&mut self, ui: &mut Ui) {
        let has_hotkey = self
            .config
            .rules
            .iter()
            .any(|r| !r.trigger.trim().is_empty());
        if self.armed || self.bindings.active() || has_hotkey {
            ui.horizontal_wrapped(|ui| {
                if self.bindings.active() || self.armed {
                    ui.colored_label(GOLD, "Lecture seule");
                    ui.label(hint(
                        "Pour modifier les macros, suspends les commandes actives.",
                    ));
                    if self.bindings.active() && ui.link("Suspendre les affectations").clicked() {
                        self.bindings.stop();
                        self.notice = Some(Ok("Affectations suspendues.".into()));
                    }
                    if self.armed && ui.link("Désactiver les raccourcis").clicked() {
                        let _ = self.shortcuts.configure(&[]);
                        self.armed = false;
                        self.notice = Some(Ok("Raccourcis désactivés.".into()));
                    }
                }
                if !self.armed && has_hotkey {
                    ui.label(hint("Raccourcis globaux désactivés"));
                    if ui
                        .add_enabled(
                            !recording(ui.ctx()),
                            Button::new(RichText::new("Activer les raccourcis").color(ACCENT))
                                .frame(false),
                        )
                        .clicked()
                    {
                        self.dialog = Some(Question::Activate);
                    }
                }
            });
        }
    }

    pub fn macros_page(&mut self, ui: &mut Ui) {
        self.macro_session(ui);
        let id = Id::new("macro_selected");
        let locked = self.armed || self.bindings.active();
        let gallery = Id::new("macro_gallery");
        if self.config.rules.is_empty()
            || ui
                .data_mut(|d| d.get_temp::<bool>(gallery))
                .unwrap_or_default()
        {
            self.macro_gallery(ui, locked);
            return;
        }
        let mut index = ui
            .data_mut(|d| d.get_temp::<usize>(id))
            .unwrap_or_default()
            .min(self.config.rules.len() - 1);
        let height = (ui.clip_rect().bottom() - ui.cursor().min.y - 8.).clamp(386., 840.);
        let width = (ui.available_width() * 0.247).clamp(224., 298.);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(width);
                panel()
                    .fill(RAIL)
                    .inner_margin(Margin::symmetric(14, 15))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_min_height(height - 32.);
                        ui.add_enabled_ui(!recording(ui.ctx()), |ui| {
                            self.macro_library(ui, &mut index, height, locked);
                        });
                    });
            });
            let rest = ui.available_width();
            ui.scope_builder(
                UiBuilder::new()
                    .id_salt(index)
                    .layout(Layout::top_down(Align::Min)),
                |ui| {
                    panel()
                        .inner_margin(Margin::symmetric(18, 14))
                        .show(ui, |ui| {
                            ui.set_width(rest - 38.);
                            ui.set_min_height(height - 30.);
                            ui.add_enabled_ui(!locked, |ui| {
                                self.macro_sheet(ui, &mut index, id);
                            });
                        });
                },
            );
        });
        ui.data_mut(|d| d.insert_temp(id, index));
    }

    fn macro_sheet(&mut self, ui: &mut Ui, index: &mut usize, id: Id) {
        let i = *index;
        let old = self.config.rules[i].name.clone();
        let linked = links(&self.config, &old);
        let mut folder = self.config.folders.get(&old).cloned().unwrap_or_default();
        let names = self
            .config
            .rules
            .iter()
            .filter(|r| !r.draft())
            .map(|r| r.name.clone())
            .collect::<Vec<_>>();
        let history_id = id.with("undo");
        let mut history = ui
            .data_mut(|d| d.remove_temp::<history::History>(history_id))
            .unwrap_or_default();
        history.begin(i, &self.config.rules[i]);
        let mut action = None;
        let ready = !self.config.rules[i].draft()
            && crate::program::expand(&self.config.rules[i].sequence, &self.config.rules)
                .and_then(|s| shortcuts::check_sequence(&s))
                .is_ok();
        let can_add = self.config.rules.len() < MAX_RULES;
        let armed = recording(ui.ctx());
        let enabled = ui.is_enabled();
        let huntsman = self
            .reading(Device::Keyboard)
            .is_some_and(|r| r.pid == 0x02a6);
        let deathadder = self.reading(Device::Mouse).is_some_and(|r| r.pid == 0x007d);
        let hardware = (huntsman || deathadder).then(|| Targets {
            huntsman,
            deathadder,
            compatible: Device::ALL.map(|device| {
                if self.waiting {
                    Err("Attends la fin de la lecture.".into())
                } else {
                    shortcuts::firmware::convert(&self.config.rules[i], &self.config.rules)
                        .and_then(|steps| {
                            rustsynapse::hardware::onboard::firmware::encode_for(device, &steps)
                                .map(drop)
                        })
                }
            }),
        });
        let rule = &mut self.config.rules[i];
        let title_id = ui.id().with(("macro_title", &old));
        let field_id = ui.id().with("macro_name_field");
        let mut title = ui
            .data_mut(|d| d.remove_temp::<String>(title_id))
            .filter(|_| ui.memory(|m| m.has_focus(field_id)))
            .unwrap_or_else(|| old.clone());
        let mut title_in_focus = false;
        let delete_id = ui.id().with("delete");
        let mut deleting =
            ui.data_mut(|d| d.get_temp::<String>(delete_id)).as_ref() == Some(&rule.name);
        let mut remove = false;
        ui.add_enabled_ui(!armed, |ui| {
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 294.).clamp(155., 550.);
                let name_field = ui
                    .add(
                        TextEdit::singleline(&mut title)
                            .id(field_id)
                            .font(bold(22.))
                            .frame(Frame::NONE)
                            .char_limit(64)
                            .desired_width(width)
                            .hint_text("Nom de la macro"),
                    )
                    .on_hover_text("Clique pour renommer");
                title_in_focus = name_field.has_focus();
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    options(
                        ui,
                        !linked.is_empty(),
                        ready,
                        can_add,
                        hardware,
                        &mut action,
                    );
                    if ui
                        .add_enabled_ui(ready, |ui| btn(ui, "Affecter", true))
                        .inner
                        .on_hover_text("Choisir une touche ou un bouton dans le profil actif")
                        .on_disabled_hover_text("Complète la séquence avant de l’associer.")
                        .clicked()
                    {
                        action = Some(EditAction::Assign);
                    }
                    if ui
                        .add_enabled(ready, Button::new("Tester").frame(false))
                        .on_hover_text("Ouvrir l’espace d’essai local")
                        .on_disabled_hover_text("Complète la séquence pour ouvrir l’essai local.")
                        .clicked()
                    {
                        action = Some(EditAction::Test);
                    }
                });
            });
            if action == Some(EditAction::Remove) {
                deleting = true;
                ui.data_mut(|d| d.insert_temp(delete_id, rule.name.clone()));
            }
            if deleting && linked.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(GOLD, "Retirer cette macro de la bibliothèque ?");
                    remove = ui.button("Retirer").clicked();
                    if remove || ui.link("Annuler").clicked() {
                        ui.data_mut(|d| d.remove::<String>(delete_id));
                    }
                });
            }
            details(ui, rule, &mut folder, &linked);
        });
        ui.separator();
        let capturing = record_zone(ui, rule, self.dialog.is_none(), |ui, rule| {
            sequence::toolbar(ui, rule, &mut history)
        })
        .unwrap_or_else(|why| {
            self.notice = Some(Err(format!("Capture arrêtée. {why}")));
            false
        });
        if !capturing {
            if let Err(message) = sequence::quick::bar(ui, rule, &mut history.selection) {
                self.notice = Some(Err(message.into()));
            }
            edit_sequence(ui, rule, &names, &mut history.selection);
        }
        if enabled {
            history.finish(&rule.sequence, capturing);
            if let Err(why) = rename_macro(&mut self.config, i, &title, folder) {
                if title_in_focus {
                    ui.data_mut(|d| d.insert_temp(title_id, title));
                    ui.colored_label(GOLD, why);
                } else {
                    self.notice = Some(Err(format!("{why} Le nom précédent est conservé.")));
                }
            } else if title != old {
                history.renamed(&title);
            }
        }
        let rules = &self.config.rules;
        let validation = shortcuts::validate(rules);
        if !capturing {
            if rules[i].draft() && !linked.is_empty() {
                ui.colored_label(GOLD, "Cette macro est utilisée. Complète la séquence ou retire ses liaisons pour pouvoir enregistrer.");
            } else if let Err(why) = &validation {
                ui.colored_label(GOLD, why);
            } else if !rules[i].draft() {
                sequence::preview(ui, &rules[i], rules);
            }
        }
        if remove {
            self.config.folders.remove(&rules[i].name);
            self.config.rules.remove(i);
            *index = i.min(self.config.rules.len().saturating_sub(1));
            return;
        }
        ui.data_mut(|d| d.insert_temp(history_id, history));
        match action {
            Some(EditAction::Duplicate) => {
                self.new_macro(index, Some(i));
                ui.data_mut(|d| {
                    d.insert_temp(id.with("filter"), String::new());
                    d.insert_temp(Id::new("macro_scroll"), *index);
                });
            }
            Some(EditAction::ExportXml | EditAction::ExportJson) => {
                let result = if action == Some(EditAction::ExportXml) {
                    crate::macro_import::export_xml(&rules[i], rules)
                } else {
                    crate::transfer::export_macro(&rules[i], rules)
                };
                match result {
                    Ok(true) => self.notice = Some(Ok("Macro exportée sans raccourci.".into())),
                    Ok(false) => {}
                    Err(e) => self.notice = Some(Err(e)),
                }
            }
            Some(EditAction::Hardware(device)) => {
                if let Err(e) = validation {
                    self.notice = Some(Err(e));
                } else {
                    self.map_ui.hardware();
                    let name = rules[i].name.clone();
                    let control = match device {
                        Device::Keyboard => {
                            self.onboard.prepare(name);
                            "une touche"
                        }
                        Device::Mouse => {
                            self.onboard.prepare_mouse(name);
                            "un bouton"
                        }
                    };
                    self.page = crate::Page::Assignments;
                    self.notice = Some(Ok(format!(
                        "Choisis {control} et clique sur Lire l’affectation pour préparer la copie."
                    )));
                }
            }
            Some(EditAction::Assign | EditAction::Test) => {
                if let Err(error) = validation {
                    self.notice = Some(Err(error));
                } else if action == Some(EditAction::Test) {
                    self.open_lab(Some(rules[i].name.clone()));
                } else {
                    self.map_ui.prepare_macro(rules[i].name.clone());
                    self.page = crate::Page::Assignments;
                    self.notice = Some(Ok(
                        "Choisis un bouton ou une touche puis confirme l’affectation.".into(),
                    ));
                }
            }
            _ => {}
        }
    }
}

fn rename_macro(
    config: &mut crate::profiles::Config,
    index: usize,
    name: &str,
    folder: String,
) -> Result<(), &'static str> {
    let old = config.rules[index].name.clone();
    if folder.is_empty() {
        config.folders.remove(&old);
    } else {
        config.folders.insert(old.clone(), folder);
    }
    if name == old {
        return Ok(());
    }
    // A temporary blank or duplicate name while typing must not become
    // the target of an unrelated, unfinished subroutine call.
    if name.trim().is_empty() || name.contains(char::is_control) {
        return Err("Indique un nom de macro.");
    }
    if config
        .rules
        .iter()
        .enumerate()
        .any(|(i, r)| i != index && r.name.trim().eq_ignore_ascii_case(name.trim()))
    {
        return Err("Ce nom de macro est déjà utilisé.");
    }
    name.clone_into(&mut config.rules[index].name);
    for profile in &mut config.profiles {
        for entry in &mut profile.assignments.entries {
            if let Action::Macro(target) = &mut entry.action
                && *target == old
            {
                name.clone_into(target);
            }
        }
    }
    if let Some(folder) = config.folders.remove(&old) {
        config.folders.insert(name.to_owned(), folder);
    }
    for r in &mut config.rules {
        crate::program::rename(&mut r.sequence, &old, name);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_keeps_assignments_calls_and_folders_while_typing() {
        let mut cfg = crate::profiles::Config {
            rules: vec![
                Rule {
                    name: "Essai".into(),
                    sequence: "Ctrl+C".into(),
                    ..Default::default()
                },
                Rule {
                    name: "Suite".into(),
                    sequence: "Macro Essai, Macro ".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        cfg.current_mut()
            .assignments
            .set(5, false, Action::Macro("Essai".into()));
        cfg.duplicate();
        for invalid in ["", " ", "suite", "SUITE "] {
            assert!(rename_macro(&mut cfg, 0, invalid, "Jeu".into()).is_err());
            assert_eq!(cfg.rules[0].name, "Essai");
            assert_eq!(cfg.rules[1].sequence, "Macro Essai, Macro ");
        }
        let name = "Édition, ×3";
        rename_macro(&mut cfg, 0, name, "Jeu".into()).unwrap();
        assert_eq!(cfg.folders[name], "Jeu");
        assert!(!cfg.folders.contains_key("Essai"));
        assert_eq!(cfg.rules[1].sequence, "Macro Édition%2C%20%D73, Macro");
        assert_eq!(links(&cfg, name).len(), 3);
        for profile in &cfg.profiles {
            assert_eq!(
                profile.assignments.get(5, false),
                Action::Macro(name.into())
            );
        }
    }

    #[test]
    fn drafts_survive_storage_but_cannot_be_triggered_called_or_assigned() {
        let mut cfg = crate::profiles::Config::default();
        let mut draft = Rule {
            name: "Vide".into(),
            ..Default::default()
        };
        cfg.rules.push(draft.clone());
        cfg.validate().unwrap();
        let data = serde_json::to_vec(&cfg).unwrap();
        let copy: crate::profiles::Config = serde_json::from_slice(&data).unwrap();
        copy.validate().unwrap();
        assert_eq!(copy.rules[0], draft);
        draft.trigger = "Ctrl+F8".into();
        assert!(shortcuts::validate(&[draft]).is_err());
        cfg.rules.push(Rule {
            name: "Autre".into(),
            sequence: "Macro Vide".into(),
            ..Default::default()
        });
        assert!(cfg.validate().is_err());
        cfg.rules.pop();
        cfg.current_mut()
            .assignments
            .set(5, false, Action::Macro("Vide".into()));
        assert!(cfg.validate().is_err());
    }
    #[test]
    fn starters_are_valid_and_have_no_shortcut() {
        let rules = STARTERS.map(|(name, _, body)| Rule {
            name: name.into(),
            sequence: body.into(),
            ..Default::default()
        });
        shortcuts::validate(&rules).unwrap();
        assert!(rules.iter().all(|rule| rule.trigger.is_empty()));
    }
}
