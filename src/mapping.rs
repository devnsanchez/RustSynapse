//! Profile editor for Windows assignments. Editing never installs a binding.
use crate::{
    Control, Page, Question,
    assignments::{Action, Bindings, Entry, Layer, Playback, allowed},
    commands::Command,
    preview,
    product::keyboard::{Board, Model},
    shortcuts,
    studio_ui::{Keycap, keyboard},
    theme::*,
};
use egui::*;
use rustsynapse::Device;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

pub struct Editor {
    onboard: bool,
    mouse: bool,
    shifted: bool,
    key: u16,
    pending_macro: Option<String>,
    clipboard: Option<Entry>,
    transfer_error: Option<String>,
    detector: Option<detection::Detector>,
}
impl Default for Editor {
    fn default() -> Self {
        Self {
            onboard: false,
            mouse: true,
            shifted: false,
            key: VK_XBUTTON1,
            pending_macro: None,
            clipboard: None,
            transfer_error: None,
            detector: None,
        }
    }
}

impl Editor {
    pub(crate) fn hardware(&mut self) {
        self.stop_detection();
        self.onboard = true;
        self.pending_macro = None;
    }
    pub(crate) fn select_device(&mut self, device: Device) {
        self.stop_detection();
        self.onboard = false;
        self.pending_macro = None;
        self.transfer_error = None;
        self.mouse = device == Device::Mouse;
        self.key = if self.mouse { VK_XBUTTON1 } else { VK_F1 };
        self.shifted = false;
    }

    pub(crate) fn prepare_macro(&mut self, name: String) {
        self.stop_detection();
        self.onboard = false;
        self.transfer_error = None;
        self.pending_macro = Some(name);
    }
}

pub(crate) fn layer_name(layer: Layer) -> &'static str {
    match layer {
        Layer::Shift => "Maj",
        Layer::Ctrl => "Ctrl",
        Layer::Alt => "Alt",
        Layer::Side => "Bouton 4",
        Layer::Side5 => "Bouton 5",
    }
}
pub(crate) fn key_name(k: u16) -> String {
    match k {
        VK_XBUTTON1 => "Bouton 4",
        VK_XBUTTON2 => "Bouton 5",
        VK_MBUTTON => "Clic molette",
        shortcuts::WHEEL_UP => "Molette haut",
        shortcuts::WHEEL_DOWN => "Molette bas",
        shortcuts::WHEEL_LEFT => "Molette gauche",
        shortcuts::WHEEL_RIGHT => "Molette droite",
        VK_F1..=VK_F24 => return format!("F{}", k - VK_F1 + 1),
        VK_NUMPAD0..=VK_NUMPAD9 => return format!("Pavé {}", k - VK_NUMPAD0),
        VK_A..=VK_Z | VK_0..=VK_9 => return (k as u8 as char).to_string(),
        VK_SCROLL => "Arrêt défil.",
        VK_PAUSE => "Pause",
        VK_SPACE => "Espace",
        VK_PRIOR => "Page préc.",
        VK_NEXT => "Page suiv.",
        VK_HOME => "Début",
        VK_END => "Fin",
        VK_UP => "Haut",
        VK_DOWN => "Bas",
        VK_LEFT => "Gauche",
        VK_RIGHT => "Droite",
        VK_INSERT => "Insertion",
        VK_MULTIPLY => "Pavé ×",
        VK_ADD => "Pavé +",
        VK_DIVIDE => "Pavé /",
        VK_SUBTRACT => "Pavé −",
        VK_DECIMAL => "Pavé .",
        VK_VOLUME_MUTE => "Muet",
        VK_VOLUME_UP => "Volume +",
        VK_VOLUME_DOWN => "Volume −",
        VK_MEDIA_STOP => "Arrêt",
        VK_MEDIA_NEXT_TRACK => "Suivante",
        VK_MEDIA_PREV_TRACK => "Précédente",
        VK_MEDIA_PLAY_PAUSE => "Lecture / pause",
        _ => shortcuts::azerty::punctuation(k)
            .or_else(|| shortcuts::azerty::browser_key(k))
            .unwrap_or("Touche réservée"),
    }
    .to_string()
}

fn keycode(k: &Keycap) -> u16 {
    let col = k.index % 22;
    match k.label {
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_digit() && col >= 18 => {
            VK_NUMPAD0 + u16::from(s.as_bytes()[0] - b'0')
        }
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => s.as_bytes()[0] as u16,
        "Arr" => VK_SCROLL,
        "Pse" => VK_PAUSE,
        "Espace" => VK_SPACE,
        "Ins" => VK_INSERT,
        "↖" => VK_HOME,
        "Fin" => VK_END,
        "Pg↑" => VK_PRIOR,
        "Pg↓" => VK_NEXT,
        "←" if col >= 15 => VK_LEFT,
        "→" => VK_RIGHT,
        "↑" => VK_UP,
        "↓" => VK_DOWN,
        "×" => VK_MULTIPLY,
        "+" => VK_ADD,
        "−" => VK_SUBTRACT,
        "/" => VK_DIVIDE,
        "." => VK_DECIMAL,
        s => s
            .strip_prefix('F')
            .and_then(|a| a.parse::<u16>().ok())
            .filter(|v| (1..=24).contains(v))
            .map_or_else(
                || {
                    shortcuts::azerty::PUNCTUATION
                        .iter()
                        .find(|p| p.2 == s)
                        .map_or(0, |p| p.1)
                },
                |v| VK_F1 + v - 1,
            ),
    }
}

pub(crate) fn describe(a: &Action) -> String {
    match a {
        Action::Default => "Par défaut".into(),
        Action::Disabled => "Désactivé".into(),
        Action::Media(s) | Action::Shortcut(s) => s.clone(),
        Action::Macro(s) => format!("Macro · {s}"),
        Action::Text(s) => format!("Texte · {s}"),
        Action::Command(c) => c.label(),
    }
}

fn can_suggest(b: &Bindings, key: u16, layer: Layer) -> bool {
    allowed(key, true, layer)
        && b.entries
            .iter()
            .all(|e| (!e.shifted || layer == b.layer) && allowed(e.key, e.shifted, layer))
}

// This strip selects logical Windows commands. The physical dial can also
// control firmware settings, which never arrive as Windows hotkeys.
fn media_strip(ui: &mut Ui, board: &Board, ed: &mut Editor, b: &Bindings) {
    if board.model != Model::Huntsman {
        return;
    }
    let volume = [VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP];
    for (i, key) in [
        VK_MEDIA_PREV_TRACK,
        VK_MEDIA_PLAY_PAUSE,
        VK_MEDIA_NEXT_TRACK,
        VK_VOLUME_MUTE,
    ]
    .into_iter()
    .enumerate()
    {
        let r = board.media(i);
        let knob = key == VK_VOLUME_MUTE;
        let active = if knob {
            volume.contains(&ed.key)
        } else {
            key == ed.key
        };
        let mapped = if knob {
            volume
                .iter()
                .any(|&v| b.get(v, ed.shifted) != Action::Default)
        } else {
            b.get(key, ed.shifted) != Action::Default
        };
        let response = ui
            .interact(r, ui.id().with(("media", key)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if active || mapped || response.hovered() {
            ui.painter().circle_stroke(
                r.center(),
                r.width() * 0.48,
                Stroke::new(
                    if active { 2.5_f32 } else { 1.5_f32 },
                    if active || mapped { ACCENT } else { MUTED },
                ),
            );
        }
        if knob {
            let response = response.on_hover_text("Choisir une commande de volume Windows");
            Popup::menu(&response).show(|ui| {
                for k in volume {
                    if ui
                        .selectable_label(ed.key == k, key_name(k))
                        .on_hover_text(describe(&b.get(k, ed.shifted)))
                        .clicked()
                    {
                        ed.key = k;
                        ui.close();
                    }
                }
            });
        } else if response
            .on_hover_text(format!(
                "{}    /    {}",
                key_name(key),
                describe(&b.get(key, ed.shifted))
            ))
            .clicked()
        {
            ed.key = key;
        }
    }
}

fn keyboard_map(ui: &mut Ui, ed: &mut Editor, b: &mut Bindings, model: Model) {
    let board = visual::keyboard_photo(ui, model, 1100.);
    media_strip(ui, &board, ed, b);
    for k in keyboard(false) {
        let key = keycode(&k);
        let r = board.key(&k);
        let ok = allowed(key, ed.shifted, b.layer);
        let suggest = !ok && allowed(key, true, Layer::Side);
        let response = ui.interact(
            r,
            ui.id().with(("map", k.index)),
            if ok || suggest {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        let action = b.get(key, ed.shifted);
        let selected = ed.key == key && ok;
        let (bg, fg) = if selected {
            (ACCENT, ON_ACCENT)
        } else if suggest && response.hovered() {
            (LINE, TEXT)
        } else if !ok {
            (
                BG,
                if suggest {
                    Color32::from_gray(154)
                } else {
                    Color32::from_gray(111)
                },
            )
        } else if action != Action::Default {
            (SELECTED, ACCENT)
        } else if response.hovered() {
            (LINE, TEXT)
        } else {
            (FIELD, TEXT)
        };
        visual::key_face(ui, model, r, k.label, selected, (bg, fg));
        let p = ui.painter();
        if b.get(key, !ed.shifted) != Action::Default {
            p.circle_filled(
                r.center_bottom() - vec2(0., 4.),
                1.8,
                if selected { BG } else { ACCENT },
            );
        }
        if ok {
            if response.clicked() {
                ed.key = key;
            }
            response
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(format!("{}    /    {}", key_name(key), describe(&action)));
        } else if suggest {
            let response = response.on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text("Clique pour choisir une combinaison Hypershift. La touche seule reste disponible.");
            Popup::menu(&response).show(|ui| {
                ui.set_max_width(285.);
                ui.label(cap("HYPERSHIFT"));
                let mut available = false;
                for layer in [Layer::Ctrl, Layer::Alt, Layer::Side, Layer::Side5] {
                    if !can_suggest(b, key, layer) {
                        continue;
                    }
                    available = true;
                    if ui.button(format!("{} + {}", layer_name(layer), key_name(key))).clicked() {
                        ed.key = key;
                        ed.shifted = true;
                        b.layer = layer;
                        ui.close();
                    }
                }
                if !available {
                    ui.label(hint("Modifie le bouton à maintenir dans Hypershift ou retire son affectation standard."));
                } else {
                    ui.label(hint("Un bouton latéral choisi pour Hypershift est réservé à cet usage."));
                }
            });
        } else {
            response.on_hover_text("Commande protégée dans Windows.");
        }
    }
    ui.horizontal_wrapped(|ui| {
        model.photo_button(ui);
        ui.label(hint("AZERTY   ·   Clique sur une lettre pour Hypershift."));
        ComboBox::from_id_salt("others")
            .width(153.)
            .selected_text("Autres touches")
            .show_ui(ui, |ui| {
                for k in (VK_F13..=VK_F24).chain(VK_BROWSER_BACK..=VK_MEDIA_PLAY_PAUSE) {
                    ui.selectable_value(&mut ed.key, k, key_name(k));
                }
            });
        ui.label(RichText::new("• Autre couche").color(ACCENT).size(13.))
            .on_hover_text("Un point vert indique une action sur l’autre couche.");
    });
}

const MOUSE_KEYS: [u16; 7] = [
    VK_XBUTTON2,
    VK_XBUTTON1,
    shortcuts::WHEEL_UP,
    VK_MBUTTON,
    shortcuts::WHEEL_DOWN,
    shortcuts::WHEEL_LEFT,
    shortcuts::WHEEL_RIGHT,
];

fn mouse_map(ui: &mut Ui, ed: &mut Editor, b: &Bindings, light: rustsynapse::Lighting) {
    let source = |key| {
        let enabled = allowed(key, ed.shifted, b.layer);
        visual::Source {
            label: key_name(key),
            detail: if enabled {
                describe(&b.get(key, ed.shifted))
            } else {
                "Maintien Hypershift".into()
            },
            active: key == ed.key && enabled,
            enabled,
        }
    };
    let sources = std::array::from_fn(|i| source(MOUSE_KEYS[i]));
    if let Some(i) = visual::diagram(ui, sources, light) {
        ed.key = MOUSE_KEYS[i];
        ed.transfer_error = None;
    }
    ui.horizontal_wrapped(|ui| {
        ComboBox::from_id_salt("wheel-horizontal")
            .selected_text(if MOUSE_KEYS[5..].contains(&ed.key) {
                key_name(ed.key)
            } else {
                "Toutes les commandes".into()
            })
            .width(185.)
            .show_ui(ui, |ui| {
                for key in MOUSE_KEYS {
                    if key == shortcuts::WHEEL_LEFT {
                        ui.separator();
                        ui.label(cap("MOLETTE INCLINABLE"));
                    }
                    ui.add_enabled_ui(allowed(key, ed.shifted, b.layer), |ui| {
                        if ui
                            .selectable_value(&mut ed.key, key, key_name(key))
                            .clicked()
                        {
                            ed.transfer_error = None;
                        }
                    });
                }
            })
            .response
            .on_hover_text("Le défilement horizontal nécessite une molette compatible.");
        ui.label(hint("Clique sur le schéma pour choisir."));
    });
}

mod controls;
mod detection;
mod picker;
pub(crate) mod visual;
pub(crate) use detection::{key_code as detected_key, wheel_key};
pub(crate) use picker::{key_menu, pick_key};

fn paste(
    b: &mut Bindings,
    ed: &Editor,
    entry: &Entry,
    rules: &[shortcuts::Rule],
    profiles: &[String],
) -> Result<(), String> {
    let mut next = b.clone();
    if let Action::Command(Command::Profile(name) | Command::Lights(name, _)) = &entry.action
        && !profiles.contains(name)
    {
        return Err("Le profil copié n’existe plus.".into());
    }
    next.entries
        .retain(|e| (e.key, e.shifted) != (ed.key, ed.shifted));
    next.entries.push(Entry {
        key: ed.key,
        shifted: ed.shifted,
        ..entry.clone()
    });
    next.validate_with_rules(rules)?;
    *b = next;
    Ok(())
}

fn action_editor(
    ui: &mut Ui,
    ed: &mut Editor,
    b: &mut Bindings,
    rules: &[shortcuts::Rule],
    profiles: &[String],
    current: usize,
) -> bool {
    let mut go = false;
    let key = ed.key;
    let trigger = if ed.shifted {
        format!("{} + {}", layer_name(b.layer), key_name(key))
    } else {
        key_name(key)
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(title(&trigger, 19.));
        if ed.pending_macro.is_none() {
            let item = b
                .entries
                .iter()
                .find(|e| (e.key, e.shifted) == (ed.key, ed.shifted))
                .cloned();
            if item.is_some() || ed.clipboard.is_some() {
                ui.menu_button("•••", |ui| {
                    if let Some(item) = item
                        && ui
                            .button("Copier l’action")
                            .on_hover_text("La lecture est copiée avec l’action.")
                            .clicked()
                    {
                        ed.clipboard = Some(item.clone());
                        ed.transfer_error = None;
                        ui.close();
                    }
                    if let Some(item) = &ed.clipboard {
                        let tip = format!("{} · {}", key_name(item.key), describe(&item.action));
                        if ui.button("Coller l’action").on_hover_text(tip).clicked() {
                            ed.transfer_error = paste(b, ed, item, rules, profiles).err();
                            ui.close();
                        }
                        if ui.button("Vider la copie").clicked() {
                            ed.clipboard = None;
                            ed.transfer_error = None;
                            ui.close();
                        }
                    }
                    if b.get(key, ed.shifted) != Action::Default
                        && ui.button("Remettre par défaut").clicked()
                    {
                        b.set(key, ed.shifted, Action::Default);
                        ed.transfer_error = None;
                        ui.close();
                    }
                })
                .response
                .on_hover_text("Copier, coller ou réinitialiser cette action");
            }
        }
    });
    if let Some(name) = ed.pending_macro.as_deref() {
        let old = b.get(key, ed.shifted);
        let verb = if old == Action::Default {
            "Affecter"
        } else {
            "Remplacer par"
        };
        let label = format!("{verb} « {} »", name.chars().take(32).collect::<String>());
        let entry = Entry {
            key,
            shifted: ed.shifted,
            playback: Playback::Once,
            action: Action::Macro(name.into()),
        };
        ui.label(hint(
            "Utilise Détecter ou le schéma pour choisir une commande, puis confirme la macro.",
        ));
        if btn(ui, &label, true).on_hover_text(name).clicked() {
            ed.transfer_error = paste(b, ed, &entry, rules, profiles).err();
            if ed.transfer_error.is_none() {
                ed.pending_macro = None;
            }
        } else if ui.link("Annuler").clicked() {
            ed.transfer_error = None;
            ed.pending_macro = None;
        }
        if ed.pending_macro.is_some() {
            if let Some(why) = &ed.transfer_error {
                ui.colored_label(GOLD, why);
            }
            if old != Action::Default {
                ui.label(hint(format!("Action actuelle    {}", describe(&old))));
            }
            return false;
        }
    }
    if let Some(why) = &ed.transfer_error {
        ui.colored_label(GOLD, why);
    }
    let mut a = b.get(key, ed.shifted);
    let active = match a {
        Action::Default => 0,
        Action::Shortcut(ref s) if shortcuts::MOUSE_ACTIONS.contains(&s.as_str()) => 5,
        Action::Shortcut(_) => 1,
        Action::Media(_) => 2,
        Action::Macro(_) => 3,
        Action::Disabled => 4,
        Action::Text(_) => 6,
        Action::Command(Command::Profile(_) | Command::NextProfile | Command::PreviousProfile) => 8,
        Action::Command(Command::Lights(_, _)) => 9,
        Action::Command(Command::Launch(_) | Command::Site(_)) => 10,
        Action::Command(Command::Microphone) => 11,
        Action::Command(_) => 7,
    };
    let labels = [
        "Par défaut",
        "Raccourci",
        "Multimédia",
        "Macro",
        "Désactiver",
        "Clic / roue",
        "Texte",
        "DPI",
        "Profil",
        "Éclairage",
        "Ouvrir",
        "Micro",
    ];
    let mut choice = active;
    let selected = if active == 0 {
        "Choisir une action"
    } else {
        labels[active]
    };
    ComboBox::from_id_salt("mapping-action")
        .selected_text(selected)
        .width(277.)
        .height(288.)
        .show_ui(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.;
            ui.spacing_mut().button_padding = vec2(5., 4.);
            ui.columns(2, |cols| {
                for (col, heading, ids) in [
                    (0, "COMMANDES", [1, 5, 3, 6, 2, 10]),
                    (1, "PÉRIPHÉRIQUES", [7, 8, 9, 11, 4, 0]),
                ] {
                    let ui = &mut cols[col];
                    ui.label(cap(heading));
                    for i in ids {
                        let response = ui.selectable_value(&mut choice, i, labels[i]);
                        if i == 10 {
                            response.on_hover_text("Ouvrir un programme ou un site web");
                        }
                    }
                }
            });
        });
    if choice != active {
        ed.pending_macro = None;
        ed.transfer_error = None;
        a = match choice {
            1 => Action::Shortcut("Ctrl+C".into()),
            2 => Action::Media(shortcuts::MEDIA[0].into()),
            3 => {
                if let Some(r) = rules.iter().find(|r| !r.draft()) {
                    Action::Macro(r.name.clone())
                } else {
                    go = true;
                    a.clone()
                }
            }
            4 => Action::Disabled,
            5 => Action::Shortcut(shortcuts::MOUSE_ACTIONS[0].into()),
            6 => Action::Text(String::new()),
            7 => Action::Command(Command::DpiUp),
            8 => Action::Command(Command::NextProfile),
            9 => Action::Command(Command::Lights(
                profiles[current].clone(),
                if ed.mouse {
                    Device::Keyboard
                } else {
                    Device::Mouse
                },
            )),
            10 => Action::Command(Command::Launch(String::new())),
            11 => Action::Command(Command::Microphone),
            _ => Action::Default,
        };
    }
    ui.horizontal_wrapped(|ui| match &mut a {
        Action::Shortcut(code) if shortcuts::MOUSE_ACTIONS.contains(&code.as_str()) => {
            ComboBox::from_id_salt("mouse_output")
                .selected_text(code.as_str())
                .width(150.)
                .show_ui(ui, |ui| {
                    for action in shortcuts::MOUSE_ACTIONS {
                        ui.selectable_value(code, action.to_owned(), action);
                    }
                });
            ui.label(hint("Au pointeur, seulement dans la fenêtre active."));
        }
        Action::Shortcut(code) => {
            ui.add(
                TextEdit::singleline(code)
                    .desired_width(140.)
                    .hint_text("Ctrl+Maj+K")
                    .char_limit(80),
            );
            pick_key(ui, code, false);
            ui.menu_button("Courants", |ui| {
                for (name, value) in [
                    ("Copier", "Ctrl+C"),
                    ("Coller", "Ctrl+V"),
                    ("Annuler", "Ctrl+Z"),
                    ("Enregistrer", "Ctrl+S"),
                    ("Muet", "Muet"),
                ] {
                    if ui.button(name).clicked() {
                        *code = value.to_owned();
                        ui.close();
                    }
                }
            });
            if let Err(e) = shortcuts::check_shortcut(code) {
                ui.colored_label(GOLD, e);
            }
        }
        Action::Macro(s) => {
            ComboBox::from_id_salt("macro")
                .selected_text(s.as_str())
                .width(202.)
                .show_ui(ui, |ui| {
                    for r in rules.iter().filter(|r| !r.draft()) {
                        ui.selectable_value(s, r.name.clone(), &r.name);
                    }
                });
            if let Some(rule) = rules.iter().find(|r| r.name == *s) {
                ui.add(Label::new(hint(&rule.sequence)).truncate())
                    .on_hover_text(&rule.sequence);
            }
            if ui.link("Modifier la macro").clicked() {
                if let Some(index) = rules.iter().position(|r| r.name == *s) {
                    ui.data_mut(|d| d.insert_temp(Id::new("macro_selected"), index));
                }
                go = true;
            }
        }
        Action::Media(s) => {
            ComboBox::from_id_salt("mapped-media")
                .selected_text(s.as_str())
                .width(202.)
                .show_ui(ui, |ui| {
                    for name in shortcuts::MEDIA {
                        ui.selectable_value(s, name.to_owned(), name);
                    }
                });
        }
        Action::Text(s) => {
            ui.add(
                TextEdit::singleline(s)
                    .desired_width(ui.available_width().min(355.))
                    .char_limit(1024)
                    .hint_text("Texte à insérer"),
            );
            ui.label(hint(format!("{}/1 024", s.chars().count())));
        }
        Action::Command(c) => controls::command(ui, c, profiles, current),
        Action::Default => {
            ui.label(hint(
                "La commande d’origine reste active tant que tu ne choisis pas d’action.",
            ));
        }
        Action::Disabled => {
            ui.label(hint(
                "Cette commande sera neutralisée tant que les affectations seront actives.",
            ));
        }
    });
    if a != b.get(key, ed.shifted) {
        b.set(key, ed.shifted, a);
    }
    if let Some(entry) = b
        .entries
        .iter_mut()
        .find(|e| e.key == key && e.shifted == ed.shifted)
        && !matches!(entry.action, Action::Command(_) | Action::Disabled)
    {
        let expanded = if let Action::Macro(name) = &entry.action {
            rules
                .iter()
                .find(|r| &r.name == name)
                .and_then(|r| crate::program::expand(&r.sequence, rules).ok())
                .map(|s| {
                    let (base, n) = shortcuts::split_repeat(&s);
                    base.split(',').count() * usize::from(n)
                })
        } else {
            None
        };
        controls::playback(
            ui,
            &mut entry.playback,
            expanded,
            entry.key,
            entry.shifted,
            b.layer,
        );
    }
    let action = b.get(key, ed.shifted);
    if action != Action::Default {
        ui.separator();
        let summary = format!("{trigger}   →   {}", describe(&action));
        ui.add(Label::new(RichText::new(&summary).color(ACCENT).font(bold(14.))).truncate())
            .on_hover_text(summary);
    }
    go
}

impl Control {
    pub fn assignments_page(&mut self, ui: &mut Ui) {
        let mut test = false;
        ui.horizontal_wrapped(|ui| {
            if visual::tab(ui, "Sous Windows", !self.map_ui.onboard).clicked() {
                self.map_ui.onboard = false;
            }
            if visual::tab(ui, "Mémoire embarquée", self.map_ui.onboard).clicked() {
                self.map_ui.onboard = true;
            }
            if !self.map_ui.onboard {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let active = self.bindings.active();
                    let b = &self.config.current().assignments;
                    let count = b.entries.len();
                    let can_activate = active
                        || self
                            .config
                            .profiles
                            .iter()
                            .any(|p| !p.assignments.is_empty());
                    if ui
                        .add_enabled_ui(can_activate, |ui| {
                            btn(
                                ui,
                                if active {
                                    "Désactiver"
                                } else {
                                    "Activer pour cette session"
                                },
                                can_activate && !active,
                            )
                        })
                        .inner
                        .clicked()
                    {
                        if active {
                            self.bindings.stop();
                            self.notice = Some(Ok("Affectations désactivées.".into()));
                        } else {
                            self.dialog = Some(Question::Bindings);
                        }
                    }
                    test = ui
                        .link("Tester")
                        .on_hover_text("Essayer les commandes dans l’espace de test")
                        .clicked();
                    ui.label(hint(format!(
                        "{count} affectation{}",
                        if count > 1 { "s" } else { "" }
                    )));
                });
            }
        });
        if test {
            self.map_ui.stop_detection();
            self.open_lab(None);
            return;
        }
        ui.add_space(3.);
        if self.map_ui.onboard {
            self.map_ui.stop_detection();
            self.onboard_page(ui);
            return;
        }
        ui.label(hint("Sous Windows, les affectations concernent tous les claviers et souris de la session, y compris les autres marques."));
        let names = Device::ALL.map(|d| self.device_name(d));
        let model = Model::for_pid(self.photo_pid(Some(Device::Keyboard)));
        let can_detect = !self.armed
            && !self.shortcuts.active()
            && !self.bindings.active()
            && !self.bindings.listening()
            && !crate::macros::recording(ui.ctx())
            && self.dialog.is_none();
        let ed = &mut self.map_ui;
        if ed.pending_macro.as_ref().is_some_and(|name| {
            !self
                .config
                .rules
                .iter()
                .any(|r| !r.draft() && r.name == *name)
        }) {
            ed.pending_macro = None;
        }
        let light = self.config.current().settings(Device::Mouse).lighting;
        let profiles = self
            .config
            .profiles
            .iter()
            .map(|p| p.name.clone())
            .collect::<Vec<_>>();
        let b = &mut self.config.profiles[self.config.selected].assignments;
        let mut jump = false;
        let mut create = false;
        let pending = ed.pending_macro.clone();
        ui.horizontal_wrapped(|ui| {
            for (mouse, text, name) in [(true, "Souris", names[0]), (false, "Clavier", names[1])] {
                if visual::tab(ui, text, ed.mouse == mouse)
                    .on_hover_text(name)
                    .clicked()
                    && ed.mouse != mouse
                {
                    ed.mouse = mouse;
                    ed.key = if mouse { VK_XBUTTON1 } else { VK_F1 };
                    ed.transfer_error = None;
                }
            }
            ui.separator();
            for (shift, text) in [(false, "Standard"), (true, "Hypershift")] {
                if visual::tab(ui, text, ed.shifted == shift)
                    .on_hover_text(if shift {
                        "Une deuxième action en maintenant une autre touche ou un bouton."
                    } else {
                        "Commande sans modificateur."
                    })
                    .clicked()
                {
                    ed.shifted = shift;
                    ed.transfer_error = None;
                }
            }
            if ed.shifted {
                ui.label(hint("Maintenir"));
                let mut layer = b.layer;
                ComboBox::from_id_salt("layer")
                    .selected_text(layer_name(layer))
                    .width(106.)
                    .show_ui(ui, |ui| {
                        for l in [
                            Layer::Shift,
                            Layer::Side,
                            Layer::Side5,
                            Layer::Ctrl,
                            Layer::Alt,
                        ] {
                            ui.selectable_value(&mut layer, l, layer_name(l));
                        }
                    });
                if layer != b.layer {
                    if let Some(old) = b.entries.iter().find(|e| !allowed(e.key, e.shifted, layer))
                    {
                        self.notice = Some(Err(format!(
                            "Remets d’abord « {} » par défaut sur la couche {}.",
                            key_name(old.key),
                            if old.shifted {
                                "Hypershift"
                            } else {
                                "standard"
                            }
                        )));
                    } else {
                        b.layer = layer;
                    }
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ed.detect_button(ui, can_detect, self.config.selected);
            });
        });
        ed.detector_dialog(ui.ctx(), can_detect, self.config.selected, b);
        if !allowed(ed.key, ed.shifted, b.layer) {
            ed.key = if ed.mouse {
                if b.layer == Layer::Side5 {
                    VK_XBUTTON1
                } else {
                    VK_XBUTTON2
                }
            } else {
                VK_F1
            };
        }
        let source = |ui: &mut Ui, ed: &mut Editor, b: &mut Bindings| {
            panel()
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(cap("01   COMMANDE"));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(hint(if ed.mouse { names[0] } else { names[1] }));
                        });
                    });
                    if ed.mouse {
                        mouse_map(ui, ed, b, light);
                    } else {
                        keyboard_map(ui, ed, b, model);
                    }
                    if ed.shifted {
                        ui.label(hint(if matches!(b.layer, Layer::Side | Layer::Side5) {
                            "Maintiens le bouton latéral et relâche-le sous 8 secondes."
                        } else {
                            "Relâche la combinaison en moins de 2 secondes."
                        }));
                    }
                })
                .response
                .rect
                .height()
        };
        let mut action = |ui: &mut Ui, ed: &mut Editor, b: &mut Bindings, height: f32| {
            panel().inner_margin(Margin::same(16)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height((height - 34.).max(0.));
                ui.spacing_mut().button_padding = vec2(8., 5.);
                ui.spacing_mut().item_spacing = vec2(7., 8.);
                ui.label(cap("02   ACTION"));
                jump = action_editor(
                    ui,
                    ed,
                    b,
                    &self.config.rules,
                    &profiles,
                    self.config.selected,
                );
                if let Err(e) = b.validate_with_rules(&self.config.rules) {
                    ui.colored_label(GOLD, e);
                }
                if ed.pending_macro.is_none() && b.get(ed.key, ed.shifted) == Action::Default {
                    ui.add_space(6.);
                    if ui.link("Créer une macro").clicked() {
                        create = true;
                    }
                }
            });
        };
        let width = ui.available_width();
        if width >= if ed.mouse { 836. } else { 1070. } {
            let first = if ed.mouse {
                width * 0.55
            } else {
                (width * 0.65).min(width - 343.)
            }
            .floor();
            ui.horizontal_top(|ui| {
                let height = ui
                    .allocate_ui_with_layout(vec2(first, 0.), Layout::top_down(Align::Min), |ui| {
                        source(ui, ed, b)
                    })
                    .inner;
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 0.),
                    Layout::top_down(Align::Min),
                    |ui| action(ui, ed, b, height),
                );
            });
        } else {
            source(ui, ed, b);
            action(ui, ed, b, 0.);
        }
        ui.add_space(4.);
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(
                &mut b.gaming,
                "Bloquer F1 et les boutons latéraux non attribués",
            )
            .on_hover_text("Les boutons ayant une action standard restent disponibles.");
            if b.get(ed.key, ed.shifted) != Action::Default && ui.link("Créer une macro").clicked()
            {
                create = true;
            }
        });
        if !b.entries.is_empty() {
            ui.add_space(5.);
            ui.collapsing("Toutes les affectations du profil", |ui| {
                let mut remove = None;
                for (i, item) in b.entries.iter().enumerate() {
                    ui.push_id(i, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(title(key_name(item.key), 15.));
                            ui.label(hint(if item.shifted {
                                layer_name(b.layer)
                            } else {
                                "Standard"
                            }));
                            ui.label(describe(&item.action));
                            if ui.link("Modifier").clicked() {
                                ed.shifted = item.shifted;
                                ed.mouse = shortcuts::is_mouse(item.key);
                                ed.key = item.key;
                            }
                            if ui.button("Retirer").clicked() {
                                remove = Some(i);
                            }
                        })
                    });
                }
                if let Some(i) = remove {
                    b.entries.remove(i);
                }
            });
        }
        if let Some(name) = pending
            && ed.pending_macro.is_none()
        {
            if b.get(ed.key, ed.shifted) == Action::Macro(name.clone()) {
                self.notice = Some(Ok(format!(
                    "{}   →   {name}     ·     Enregistre ou active les affectations pour utiliser cette commande.",
                    key_name(ed.key)
                )));
            } else if matches!(self.notice, Some(Ok(_))) {
                self.notice = None;
            }
        }
        if create || jump {
            ed.stop_detection();
            if create || self.config.rules.is_empty() {
                self.open_macro_gallery(ui.ctx());
            } else {
                ui.data_mut(|d| {
                    d.remove::<bool>(Id::new("macro_gallery"));
                    d.remove::<String>(Id::new("macro_selected").with("filter"));
                });
                self.page = Page::Macros;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layout_distinguishes_navigation_and_numpad() {
        let map = keyboard(false);
        let keys = map.iter().map(keycode).collect::<Vec<_>>();
        for code in [VK_A, VK_1, VK_NUMPAD1, VK_LEFT, VK_F9, VK_INSERT] {
            assert_eq!(keys.iter().filter(|&&k| k == code).count(), 1);
        }
        assert!(!allowed(0, false, Layer::Shift));
    }

    #[test]
    fn azerty_french_symbols_need_a_side_button_and_never_steal_typing() {
        let map = keyboard(false);
        for (_, code, label, _) in shortcuts::azerty::PUNCTUATION {
            let key = map.iter().find(|k| k.label == label).unwrap();
            assert_eq!(keycode(key), code);
            assert!(allowed(code, true, Layer::Side5));
            for layer in [
                Layer::Shift,
                Layer::Ctrl,
                Layer::Alt,
                Layer::Side,
                Layer::Side5,
            ] {
                assert!(!allowed(code, false, layer));
                assert_eq!(
                    allowed(code, true, layer),
                    matches!(layer, Layer::Side | Layer::Side5)
                );
            }
        }
        let mut b = Bindings::default();
        assert!(can_suggest(&b, VK_A, Layer::Ctrl));
        assert!(!can_suggest(&b, VK_SPACE, Layer::Alt));
        b.set(VK_XBUTTON1, false, Action::Disabled);
        assert!(!can_suggest(&b, VK_SPACE, Layer::Side));
        b.set(VK_F5, true, Action::Disabled);
        assert!(!can_suggest(&b, VK_A, Layer::Ctrl));
    }

    #[test]
    fn copying_preserves_playback_and_failures_leave_the_destination_intact() {
        let mut b = Bindings::default();
        let mut ed = Editor::default();
        ed.select_device(Device::Keyboard);
        let entry = Entry {
            key: VK_XBUTTON2,
            shifted: false,
            action: Action::Shortcut("Ctrl+S".into()),
            playback: Playback::Held(100),
        };
        paste(&mut b, &ed, &entry, &[], &[]).unwrap();
        assert_eq!(b.entries[0].key, VK_F1);
        assert_eq!(b.entries[0].playback, entry.playback);
        let before = b.clone();
        ed.key = shortcuts::WHEEL_LEFT;
        assert!(paste(&mut b, &ed, &entry, &[], &[]).is_err());
        ed.key = VK_F1;
        let missing = Entry {
            action: Action::Macro("absente".into()),
            playback: Playback::Once,
            ..entry
        };
        assert!(paste(&mut b, &ed, &missing, &[], &[]).is_err());
        assert_eq!(b, before);
    }

    #[test]
    fn azerty_popup_chooses_layer_then_confirms_the_specific_macro_locally() {
        let ctx = Context::default();
        setup(&ctx);
        let mut ed = Editor::default();
        ed.select_device(Device::Keyboard);
        ed.prepare_macro("Test".into());
        let rules = [shortcuts::Rule {
            name: "Test".into(),
            sequence: "F8".into(),
            ..Default::default()
        }];
        let mut bindings = Bindings::default();
        let mut frame = |events| {
            ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(920., 680.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    keyboard_map(ui, &mut ed, &mut bindings, Model::Huntsman);
                    action_editor(ui, &mut ed, &mut bindings, &rules, &["Bureau".into()], 0);
                },
            )
        };
        for label in ["A", "Ctrl + A", "Affecter « Test »"] {
            frame(vec![]);
            let output = frame(vec![]);
            let pos = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    // Pixel centre of the printed A in the original French product image.
                    Shape::Mesh(mesh)
                        if label == "A"
                            && mesh.texture_id != TextureId::default()
                            && mesh.calc_bounds().height() > 150. =>
                    {
                        let r = mesh.calc_bounds();
                        Some(r.min + vec2(205. / 2048., (462. - 172.) / 640.) * r.size())
                    }
                    Shape::Text(t) if label != "A" && t.galley.text() == label => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Libellé absent {label}"));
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
        assert_eq!(bindings.layer, Layer::Ctrl);
        assert_eq!(bindings.get(VK_A, false), Action::Default);
        assert_eq!(bindings.get(VK_A, true), Action::Macro("Test".into()));
        assert!(ed.pending_macro.is_none());
    }
}
