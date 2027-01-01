//! A row for each unexpanded step. The text format is shared with the
//! recorder and the program expander. Unknown input remains editable.
use super::*;
use crate::program;

pub(super) mod quick;
mod selection;
use selection::{DelayEdit, Edit};
pub(super) use selection::{Selection, shortcuts_available};

const TYPES: [&str; 13] = [
    "Combinaison",
    "Délai",
    "Multimédia",
    "Clic / roue",
    "Maintien",
    "Texte",
    "Déplacer",
    "Délai aléatoire",
    "Boucle",
    "Fin de boucle",
    "Appeler une macro",
    "Application",
    "Site web",
];

#[derive(Clone, Debug, Eq, PartialEq)]
enum Item {
    Keys(String),
    Wait(u32),
    Media(String),
    Mouse(String),
    Hold(u32, String),
    Text(String),
    Move(i32, i32),
    Random(u32, u32),
    Loop(u8),
    End,
    Macro(String),
    App(String),
    Site(String),
}

impl Item {
    fn parse(token: &str) -> Self {
        let s = token.trim();
        let (kind, rest) = s.split_once(' ').unwrap_or((s, ""));
        let decoded = || program::decode(rest).ok();
        let numbers = || rest.split_once(' ');
        let known = match kind {
            "Texte" => decoded().map(Self::Text),
            "Macro" => decoded().map(Self::Macro),
            "Lancer" => decoded().map(Self::App),
            "Site" => decoded().map(Self::Site),
            "Maintien" => {
                let (ms, action) = numbers().unwrap_or((rest, ""));
                ms.parse().ok().map(|n| Self::Hold(n, action.into()))
            }
            "Déplacer" => {
                numbers().and_then(|(x, y)| Some(Self::Move(x.parse().ok()?, y.parse().ok()?)))
            }
            "Aléatoire" => numbers()
                .and_then(|(lo, hi)| Some(Self::Random(lo.parse().ok()?, hi.parse().ok()?))),
            "Boucle" => rest.parse().ok().map(Self::Loop),
            "Fin" if rest == "boucle" => Some(Self::End),
            _ if MEDIA.contains(&s) => Some(Self::Media(s.into())),
            _ if MOUSE_ACTIONS.contains(&s) => Some(Self::Mouse(s.into())),
            _ => shortcuts::delay(s).map(Self::Wait),
        };
        known.unwrap_or_else(|| Self::Keys(s.into()))
    }

    fn kind(&self) -> usize {
        match self {
            Self::Keys(_) => 0,
            Self::Wait(_) => 1,
            Self::Media(_) => 2,
            Self::Mouse(_) => 3,
            Self::Hold(..) => 4,
            Self::Text(_) => 5,
            Self::Move(..) => 6,
            Self::Random(..) => 7,
            Self::Loop(_) => 8,
            Self::End => 9,
            Self::Macro(_) => 10,
            Self::App(_) => 11,
            Self::Site(_) => 12,
        }
    }

    fn new(index: usize) -> Self {
        match index {
            1 => Self::Wait(150),
            2 => Self::Media(MEDIA[0].into()),
            3 => Self::Mouse(MOUSE_ACTIONS[0].into()),
            4 => Self::Hold(150, String::new()),
            5 => Self::Text(String::new()),
            6 => Self::Move(20, 0),
            7 => Self::Random(50, 150),
            8 => Self::Loop(2),
            9 => Self::End,
            10 => Self::Macro(String::new()),
            11 => Self::App(String::new()),
            12 => Self::Site("https://".into()),
            _ => Self::Keys(String::new()),
        }
    }

    fn encode(&self) -> String {
        match self {
            Self::Keys(s) | Self::Media(s) | Self::Mouse(s) => s.clone(),
            Self::Wait(ms) => format!("{ms} ms"),
            Self::Hold(ms, s) => format!("Maintien {ms} {s}"),
            Self::Text(s) => format!("Texte {}", program::encode(s)),
            Self::Move(x, y) => format!("Déplacer {x} {y}"),
            Self::Random(lo, hi) => format!("Aléatoire {lo} {hi}"),
            Self::Loop(n) => format!("Boucle {n}"),
            Self::End => "Fin boucle".into(),
            Self::Macro(s) => format!("Macro {}", program::encode(s)),
            Self::App(s) => format!("Lancer {}", program::encode(s)),
            Self::Site(s) => format!("Site {}", program::encode(s)),
        }
    }

    fn editor(&mut self, ui: &mut Ui, names: &[String], owner: &str) {
        let kind = self.kind();
        let mut selected = kind;
        ComboBox::from_id_salt("type")
            .width(151.)
            .selected_text(TYPES[kind])
            .show_ui(ui, |ui| {
                for (i, label) in TYPES.into_iter().enumerate() {
                    ui.selectable_value(&mut selected, i, label);
                }
            });
        if selected != kind {
            *self = Self::new(selected);
        }
        let width = (ui.available_width() - 73.).max(142.);
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.horizontal_wrapped(|ui| {
                let ms = |ui: &mut Ui, n: &mut u32| {
                    ui.add(
                        DragValue::new(n)
                            .range(1..=60000)
                            .clamp_existing_to_range(false)
                            .speed(2.)
                            .suffix(" ms"),
                    );
                };
                match self {
                    Self::Keys(text) => key_field(ui, text, width.min(220.)),
                    Self::Wait(n) => {
                        ms(ui, n);
                        ui.label(hint("1 ms à 60 s"));
                    }
                    Self::Mouse(key) => choices(ui, key, &MOUSE_ACTIONS),
                    Self::Media(key) => choices(ui, key, &MEDIA),
                    Self::Hold(n, text) => {
                        ms(ui, n);
                        key_field(ui, text, (width - 210.).clamp(92., 180.));
                        ui.menu_button("Souris", |ui| {
                            for label in &MOUSE_ACTIONS[..5] {
                                if ui.button(*label).clicked() {
                                    *text = (*label).into();
                                    ui.close();
                                }
                            }
                        })
                        .response
                        .on_hover_text("Maintenir un bouton de la souris");
                    }
                    Self::Text(text) => {
                        ui.add(
                            TextEdit::singleline(text)
                                .desired_width(width - 5.)
                                .char_limit(1024)
                                .hint_text("Texte à saisir dans la fenêtre active"),
                        );
                    }
                    Self::Site(url) => {
                        ui.add(
                            TextEdit::singleline(url)
                                .desired_width(width - 5.)
                                .char_limit(2048)
                                .hint_text("https://…"),
                        )
                        .on_hover_text("Ouverture unique en fin de macro");
                    }
                    Self::App(path) => {
                        let id = ui.id().with("application-error");
                        if ui
                            .button("Choisir…")
                            .on_hover_text("Programme Windows, sans argument")
                            .clicked()
                        {
                            ui.data_mut(|d| d.remove::<String>(id));
                            match crate::transfer::application() {
                                Ok(Some(p)) => *path = p,
                                Ok(None) => {}
                                Err(e) => {
                                    ui.data_mut(|d| d.insert_temp(id, e));
                                }
                            }
                        }
                        if let Some(error) = ui.data_mut(|d| d.get_temp::<String>(id)) {
                            ui.colored_label(GOLD, "!").on_hover_text(error);
                        }
                        let title = std::path::Path::new(path.as_str())
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("Aucun programme");
                        ui.add(Label::new(hint(title)).truncate())
                            .on_hover_text(path.as_str());
                    }
                    Self::Random(lo, hi) => {
                        ms(ui, lo);
                        ui.label(hint("à"));
                        ms(ui, hi);
                        if *lo > *hi {
                            ui.colored_label(GOLD, "!")
                                .on_hover_text("Le minimum dépasse le maximum.");
                        }
                    }
                    Self::Move(x, y) => {
                        for (v, label) in [(x, "X  "), (y, "Y  ")] {
                            ui.add(
                                DragValue::new(v)
                                    .prefix(label)
                                    .suffix(" px")
                                    .range(-1000..=1000)
                                    .clamp_existing_to_range(false),
                            )
                            .on_hover_text(
                                "Déplacement depuis la position courante, dans la fenêtre active",
                            );
                        }
                    }
                    Self::Loop(times) => repeat_editor(ui, times),
                    Self::End => {
                        ui.label(hint("Reprendre après la boucle"));
                    }
                    Self::Macro(name) => {
                        ComboBox::from_id_salt("called")
                            .width(width.min(245.))
                            .truncate()
                            .selected_text(if name.is_empty() {
                                "Choisir une macro…"
                            } else {
                                name.as_str()
                            })
                            .show_ui(ui, |ui| {
                                for other in names.iter().filter(|n| n.as_str() != owner) {
                                    ui.selectable_value(name, other.clone(), other);
                                }
                                if !names.iter().any(|n| n != owner) {
                                    ui.label(hint("Crée d’abord une autre macro."));
                                }
                            });
                    }
                }
            });
        });
    }
}

fn choices(ui: &mut Ui, key: &mut String, names: &[&str]) {
    ComboBox::from_id_salt("choice")
        .width(170.)
        .selected_text(key.as_str())
        .show_ui(ui, |ui| {
            for &name in names {
                ui.selectable_value(key, name.to_owned(), name);
            }
        });
}

fn key_field(ui: &mut Ui, text: &mut String, width: f32) {
    let field = ui.add(
        TextEdit::singleline(text)
            .desired_width(width)
            .char_limit(80)
            .hint_text("Ctrl+Maj+S"),
    );
    if field.changed() {
        text.retain(|c| !matches!(c, ',' | '×'));
    }
    let button = ui
        .button("AZERTY")
        .on_hover_text("Composer une combinaison");
    crate::mapping::key_menu(ui, button, text, false);
    if let Err(why) = shortcuts::check_shortcut(text) {
        field.on_hover_text(why);
    } else {
        field.on_hover_text(
            "Ctrl, Alt, Maj + lettre, chiffre, F1–F24, Num0–Num9, Entrée, Tab, Espace ou flèche",
        );
    }
}

fn repeat_editor(ui: &mut Ui, n: &mut u8) {
    ui.add(
        DragValue::new(n)
            .range(1..=99)
            .clamp_existing_to_range(false)
            .suffix(" fois"),
    );
}

fn encode(items: &[Item], repeats: u8) -> String {
    let mut body = items
        .iter()
        .map(Item::encode)
        .collect::<Vec<_>>()
        .join(", ");
    if !items.is_empty() {
        // Keep one unfinished key row distinguishable from an empty timeline.
        // Either can be saved as a draft, but neither can be played.
        if body.is_empty() {
            body.push(' ');
        }
        if repeats != 1 {
            body.push_str(&format!(" ×{repeats}"));
        }
    }
    body
}

fn rows(body: &str) -> Vec<Item> {
    if body.is_empty() {
        Vec::new()
    } else {
        body.split(',').map(Item::parse).collect()
    }
}

fn reorder(items: &mut Vec<Item>, from: usize, gap: usize) {
    if from >= items.len() || gap > items.len() {
        return;
    }
    let to = gap - usize::from(gap > from);
    if to != from {
        let item = items.remove(from);
        items.insert(to, item);
    }
}

#[derive(Clone, Copy)]
struct Drag {
    editor: Id,
    index: usize,
}

/// Only explicit waits in this macro are edited. Holds, mouse double-clicks
/// and subroutine timings retain their semantics.
fn adjust_delays(text: &mut String, value: Option<u32>) {
    let (body, repeats) = shortcuts::split_repeat(text);
    let mut items = rows(body);
    let change = value.map_or(DelayEdit::Remove, DelayEdit::Uniform);
    items.retain_mut(|item| change.keep(item));
    *text = encode(&items, repeats);
}

fn selected_row(name: &str) -> Id {
    Id::new(("selected-macro-row", name))
}

fn steps_menu(ui: &mut Ui) -> Option<usize> {
    let mut result = None;
    ui.set_min_width(199.);
    ui.spacing_mut().button_padding.y = 4.;
    for kind in [0, 1, 3, 5, 4, 2, 6, 7, 8, 9, 10, 11, 12] {
        if matches!(kind, 4 | 8 | 11) {
            ui.separator();
        }
        if ui.button(TYPES[kind]).clicked() {
            result = Some(kind);
            ui.close();
        }
    }
    result
}

fn insert_step(text: &mut String, kind: usize) -> Option<usize> {
    let (body, repeats) = shortcuts::split_repeat(text);
    let mut items = rows(body);
    if items.len() >= MAX_STEPS {
        return None;
    }
    items.push(Item::new(kind));
    *text = encode(&items, repeats);
    Some(items.len() - 1)
}

fn retime(text: &mut String, percent: u32) {
    let (body, repeats) = shortcuts::split_repeat(text);
    let mut items = rows(body);
    items.retain_mut(|item| DelayEdit::Scale(percent).keep(item));
    *text = encode(&items, repeats);
}

pub(super) fn toolbar(ui: &mut Ui, rule: &mut Rule, history: &mut history::History) {
    let id = selected_row(&rule.name);
    let count = super::library::sequence_count(&rule.sequence);
    ui.add_space(6.);
    let add = ui
        .add_enabled(
            count < MAX_STEPS,
            Button::new(RichText::new("+  Étape").color(ACCENT)).frame(false),
        )
        .on_hover_text("Ajouter une commande à la fin de la séquence");
    Popup::menu(&add).show(|ui| {
        if let Some(kind) = steps_menu(ui)
            && let Some(index) = insert_step(&mut rule.sequence, kind)
        {
            history.selection = Selection::editor(index);
            ui.data_mut(|d| d.insert_temp(id.with("scroll"), index));
        }
    });
    ui.add_space(11.);
    let config = ui
        .add(Button::new("Séquence").frame(false))
        .on_hover_text("Répétitions, délais, vitesse et édition en texte");
    Popup::menu(&config)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_width(244.);
            if rule.sequence.is_empty() {
                ui.label(cap("PARTIR D’UN EXEMPLE"));
                for (name, _, body) in STARTERS {
                    if ui.button(name).on_hover_text(body).clicked() {
                        rule.sequence = body.into();
                        ui.close();
                    }
                }
            } else {
                let (body, n) = shortcuts::split_repeat(&rule.sequence);
                let mut repeat = n;
                let mut list = rows(body);
                ui.horizontal(|ui| {
                    ui.label("Répéter");
                    repeat_editor(ui, &mut repeat);
                });
                if repeat != n {
                    rule.sequence = encode(&list, repeat);
                }
                let partial = history.selection.grouped();
                let has_delay = if partial {
                    history.selection.delay_count(&list) > 0
                } else {
                    list.iter()
                        .any(|item| matches!(item, Item::Wait(_) | Item::Random(_, _)))
                };
                if has_delay {
                    ui.separator();
                    ui.label(cap(if partial {
                        "DÉLAIS SÉLECTIONNÉS"
                    } else {
                        "DÉLAIS ENTRE LES ACTIONS"
                    }));
                    if let Some(change) = selection::delay_controls(ui) {
                        if partial {
                            history.selection.apply(&mut list, Edit::Delay(change));
                            rule.sequence = encode(&list, repeat);
                        } else {
                            match change {
                                DelayEdit::Scale(percent) => retime(&mut rule.sequence, percent),
                                DelayEdit::Uniform(ms) => {
                                    adjust_delays(&mut rule.sequence, Some(ms))
                                }
                                DelayEdit::Remove => {
                                    adjust_delays(&mut rule.sequence, None);
                                    history.selection = Selection::default();
                                }
                            }
                        }
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button("Tout sélectionner").clicked() {
                    history.selection.apply(&mut list, Edit::All);
                    ui.data_mut(|d| d.remove::<bool>(id.with("text")));
                    ui.close();
                }
                if ui.button("Vider la séquence").clicked() {
                    rule.sequence.clear();
                    history.selection = Selection::default();
                    ui.data_mut(|d| d.remove::<usize>(id.with("scroll")));
                    ui.close();
                }
            }
            let text = id.with("text");
            let mut show = ui
                .data_mut(|d| d.get_temp::<bool>(text))
                .unwrap_or_default();
            if ui.checkbox(&mut show, "Modifier en texte").changed() {
                history.selection = Selection::default();
                ui.data_mut(|d| d.insert_temp(text, show));
                ui.close();
            }
        });
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        history.controls(ui, &mut rule.sequence)
    });
}

pub(super) fn preview(ui: &mut Ui, rule: &Rule, rules: &[Rule]) {
    let Ok(expanded) = program::expand(&rule.sequence, rules) else {
        return;
    };
    let Ok((actions, min, max)) = shortcuts::timing(&expanded) else {
        return;
    };
    let duration = if min == max {
        format!("{min} ms")
    } else {
        format!("{min} à {max} ms")
    };
    let label = format!(
        "Aperçu sans exécution   ·   {actions} action{}   ·   délais et maintiens {duration}",
        if actions == 1 { "" } else { "s" }
    );
    CollapsingHeader::new(label)
        .id_salt("preview")
        .show(ui, |ui| {
            let (base, n) = shortcuts::split_repeat(&expanded);
            let terms: Vec<_> = base.split(',').map(str::trim).collect();
            let count = terms.len() * usize::from(n);
            ui.label(hint(format!(
                "{count} étapes après développement des boucles, répétitions et appels."
            )));
            ScrollArea::vertical()
                .id_salt("trace")
                .max_height(165.)
                .show_rows(ui, 24., count, |ui, range| {
                    for index in range {
                        let token = terms[index % terms.len()];
                        let label = match Item::parse(token) {
                            Item::Text(text) => format!("Texte · {text}"),
                            Item::App(path) => format!("Application · {path}"),
                            Item::Site(url) => format!("Site · {url}"),
                            _ => token.to_owned(),
                        };
                        ui.horizontal(|ui| {
                            ui.colored_label(ACCENT, format!("{:03}", index + 1));
                            ui.add(Label::new(&label).truncate()).on_hover_text(&label);
                        });
                    }
                });
        });
}

impl Item {
    fn description(&self) -> String {
        match self {
            Self::Text(value)
            | Self::App(value)
            | Self::Site(value)
            | Self::Keys(value)
            | Self::Macro(value) => value.clone(),
            Self::Hold(ms, s) => {
                if s.is_empty() {
                    "".into()
                } else {
                    format!("{s}   ·   {ms} ms")
                }
            }
            Self::Move(x, y) => format!("X  {x:+} px      Y  {y:+} px"),
            Self::Random(lo, hi) => format!("{lo} à {hi} ms"),
            Self::Loop(n) => format!("{n} passages"),
            Self::End => "Reprendre la suite".into(),
            _ => self.encode(),
        }
    }
}

enum RowAction {
    Block(Edit),
    Select(usize),
    Move(usize, usize),
    Duplicate(usize),
    Insert(usize, usize),
    Wrap(usize),
    Remove(usize),
}

fn row_menu(ui: &mut Ui, i: usize, n: usize, step: &Item, command: &mut Option<RowAction>) {
    ui.set_min_width(170.);
    if ui.button("Modifier").clicked() {
        *command = Some(RowAction::Select(i));
        ui.close();
    }
    ui.add_enabled_ui(n < MAX_STEPS, |ui| {
        if ui.button("Dupliquer cette étape").clicked() {
            *command = Some(RowAction::Duplicate(i));
            ui.close();
        }
        ui.menu_button("Insérer après", |ui| {
            if let Some(kind) = steps_menu(ui) {
                *command = Some(RowAction::Insert(i + 1, kind));
            }
        });
    });
    if n + 2 <= MAX_STEPS
        && !matches!(step, Item::Loop(_) | Item::End)
        && ui.button("Entourer d’une boucle").clicked()
    {
        *command = Some(RowAction::Wrap(i));
        ui.close();
    }
    ui.separator();
    if ui.add_enabled(i > 0, Button::new("Monter")).clicked() {
        *command = Some(RowAction::Move(i, i - 1));
        ui.close();
    }
    if ui
        .add_enabled(i + 1 < n, Button::new("Descendre"))
        .clicked()
    {
        *command = Some(RowAction::Move(i, i + 2));
        ui.close();
    }
    ui.separator();
    if ui
        .button(RichText::new("Supprimer cette étape").color(RED))
        .clicked()
    {
        *command = Some(RowAction::Remove(i));
        ui.close();
    }
}

fn apply_row(items: &mut Vec<Item>, command: RowAction, current: &mut Selection) -> Option<usize> {
    let editor = match command {
        RowAction::Block(edit) => {
            current.apply(items, edit);
            return None;
        }
        RowAction::Select(i) => Some(i),
        RowAction::Move(from, gap) => {
            reorder(items, from, gap);
            None
        }
        RowAction::Duplicate(i) => {
            items.insert(i + 1, items[i].clone());
            Some(i + 1)
        }
        RowAction::Insert(i, kind) => {
            items.insert(i, Item::new(kind));
            Some(i)
        }
        RowAction::Remove(i) => {
            items.remove(i);
            None
        }
        RowAction::Wrap(i) => {
            items.insert(i, Item::Loop(2));
            items.insert(i + 2, Item::End);
            Some(i)
        }
    };
    *current = editor.map(Selection::editor).unwrap_or_default();
    editor
}

fn empty_timeline(ui: &mut Ui, rule: &mut Rule) {
    let height = (ui.clip_rect().bottom() - ui.cursor().min.y - 54.).clamp(128., 224.);
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let p = ui.painter();
    p.rect_filled(area, 6, RAIL);
    let center = area.center();
    let glyph_pos = center - vec2(0., 40.);
    p.line_segment(
        [glyph_pos - vec2(58., 0.), glyph_pos + vec2(58., 0.)],
        Stroke::new(1.4_f32, LINE),
    );
    for dx in [-55., 55.] {
        let c = glyph_pos + vec2(dx, 0.);
        p.circle_filled(c, 5., FIELD);
        p.circle_stroke(c, 5., Stroke::new(1.5_f32, MUTED));
    }
    p.circle_filled(glyph_pos, 19., SELECTED);
    p.circle_stroke(glyph_pos, 10., Stroke::new(1.5_f32, ACCENT));
    p.circle_filled(glyph_pos, 5., ACCENT);
    p.text(
        center + vec2(0., 5.),
        Align2::CENTER_CENTER,
        "Choisis ta première action",
        bold(17.),
        TEXT,
    );
    p.text(
        center + vec2(0., 34.),
        Align2::CENTER_CENTER,
        "Par exemple, choisis Touche, puis Ctrl et C pour copier.",
        FontId::proportional(14.),
        MUTED,
    );
    ui.horizontal_wrapped(|ui| {
        if rule.trigger.trim().is_empty() {
            ui.label(hint(
                "Tu pourras ensuite l’associer à une touche ou un bouton.",
            ));
        }
        let button = ui.link("Choisir un exemple");
        Popup::menu(&button).show(|ui| {
            for (name, _, body) in STARTERS {
                if ui.button(name).on_hover_text(body).clicked() {
                    rule.sequence = body.into();
                    ui.close();
                }
            }
        });
    });
}

pub(super) fn edit_sequence(
    ui: &mut Ui,
    rule: &mut Rule,
    names: &[String],
    current: &mut Selection,
) {
    let select = selected_row(&rule.name);
    if ui
        .data_mut(|d| d.get_temp::<bool>(select.with("text")))
        .unwrap_or_default()
    {
        *current = Selection::default();
        let limits = "Limites par lecture   ·   512 étapes développées, 4 096 actions et 10 min. Place un site ou une application à la fin, sans répétition.";
        Frame::new()
            .fill(RAIL)
            .inner_margin(12)
            .corner_radius(4)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(cap("SÉQUENCE EN TEXTE"));
                    if ui.link("Voir la chronologie").clicked() {
                        ui.data_mut(|d| d.remove::<bool>(select.with("text")));
                    }
                });
                ui.add(
                    TextEdit::singleline(&mut rule.sequence)
                        .desired_width(f32::INFINITY)
                        .char_limit(65536),
                );
                ui.label(hint("Exemple   Ctrl+C, 150 ms, Ctrl+V ×2"));
                ui.label(hint(limits));
            });
        return;
    }
    if rule.sequence.is_empty() {
        *current = Selection::default();
        empty_timeline(ui, rule);
        return;
    }
    let (body, mut repeats) = shortcuts::split_repeat(&rule.sequence);
    let original_repeats = repeats;
    let mut items = if body.is_empty() && repeats != 1 {
        vec![Item::new(0)]
    } else {
        rows(body)
    };
    let original = items.clone();
    let count = items.len();
    let editor = ui.id().with("macro_steps");
    if current.last().is_some_and(|i| i >= count) {
        *current = Selection::default();
    }
    let mut command = selection::shortcut(ui, current);
    let mut depth = 0usize;
    ui.horizontal(|ui| {
        ui.label(cap("CHRONOLOGIE"));
        ui.label(hint(format!("{count} / {MAX_STEPS}")));
        ui.add_space(7.);
        ui.label(hint("Répéter"));
        repeat_editor(ui, &mut repeats);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            selection::header(ui, current, &original, &mut command);
        });
    });
    let height = (ui.clip_rect().bottom() - ui.cursor().min.y - 62.).clamp(126., 530.);
    let reveal = ui.data_mut(|d| d.remove_temp::<usize>(select.with("scroll")));
    ScrollArea::vertical()
        .id_salt(editor)
        .max_height(height)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(6., 2.);
            for (index, item) in items.iter_mut().enumerate() {
                if matches!(item, Item::End) {
                    depth = depth.saturating_sub(1);
                }
                let accent = match item {
                    Item::Loop(_) | Item::End => GOLD,
                    Item::Wait(_) | Item::Random(_, _) => MUTED,
                    _ => ACCENT,
                };
                let selected = current.contains(index);
                let editing = current.editor_index() == Some(index);
                ui.push_id(index, |ui| {
                    let (r, row) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 43.), Sense::hover());
                    if reveal == Some(index) && !editing {
                        row.scroll_to_me(Some(Align::Center));
                    }
                    // Long recordings may have hundreds of rows. Reserve their
                    // space but only paint visible steps and the active editor.
                    if !editing && !ui.is_rect_visible(r) {
                        return;
                    }
                    let handle = ui
                        .interact(
                            Rect::from_min_size(r.min, vec2(58., 43.)),
                            ui.id().with("handle"),
                            Sense::click_and_drag(),
                        )
                        .on_hover_cursor(CursorIcon::Grab)
                        .on_hover_text(if selected && current.len() > 1 {
                            "Fais glisser ici pour déplacer la sélection."
                        } else {
                            "Fais glisser le numéro pour déplacer cette étape."
                        });
                    handle.dnd_set_drag_payload(Drag { editor, index });
                    if handle.dragged() {
                        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                    }
                    let select_area =
                        Rect::from_min_max(r.min + vec2(58., 0.), r.max - vec2(40., 0.));
                    let hit = ui
                        .interact(select_area, ui.id().with("select"), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand);
                    if hit.clicked() || handle.clicked() {
                        current.click(index, ui.input(|i| i.modifiers));
                    }
                    let more = ui
                        .interact(
                            Rect::from_min_size(r.right_top() - vec2(40., 0.), vec2(40., 43.)),
                            ui.id().with("menu"),
                            Sense::click(),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("Actions de l’étape");
                    let mut menu = |ui: &mut Ui| {
                        if current.contains(index) && current.len() > 1 {
                            selection::menu(ui, current, &original, &mut command);
                        } else {
                            row_menu(ui, index, count, item, &mut command);
                        }
                    };
                    Popup::menu(&more).show(&mut menu);
                    hit.context_menu(menu);
                    let p = ui.painter();
                    let bg = if selected {
                        SELECTED
                    } else if hit.hovered() || more.hovered() || handle.hovered() {
                        FIELD
                    } else {
                        RAIL
                    };
                    p.rect_filled(r, 4, bg);
                    if selected && !editing {
                        p.rect_filled(
                            Rect::from_min_size(r.left_top() + vec2(0., 6.), vec2(3., 31.)),
                            2,
                            ACCENT,
                        );
                    }
                    let center = r.left_center();
                    p.text(
                        center + vec2(11., 0.),
                        Align2::LEFT_CENTER,
                        format!("≡ {:02}", index + 1),
                        bold(14.),
                        if handle.hovered() { ACCENT } else { MUTED },
                    );
                    let node = center + vec2(65. + depth.min(5) as f32 * 8., 0.);
                    p.line_segment(
                        [pos2(node.x, r.top()), pos2(node.x, r.bottom())],
                        Stroke::new(1.3_f32, LINE),
                    );
                    p.circle_filled(node, 4.2, accent);
                    p.text(
                        node + vec2(15., 0.),
                        Align2::LEFT_CENTER,
                        TYPES[item.kind()],
                        bold(14.),
                        if selected { ACCENT } else { TEXT },
                    );
                    let description = item.description();
                    let start = node + vec2(166., 0.);
                    let clip = Rect::from_min_max(pos2(start.x, r.top()), r.max - vec2(47., 0.));
                    let ptext = p.with_clip_rect(clip);
                    if description.is_empty() {
                        ptext.text(start, Align2::LEFT_CENTER, "À compléter", bold(14.), GOLD);
                    } else if matches!(item, Item::Keys(_)) {
                        let mut x = start.x;
                        for label in description.split('+').take(4) {
                            let galley = ptext.layout_no_wrap(label.trim().into(), bold(14.), TEXT);
                            let key = Rect::from_center_size(
                                pos2(x + galley.size().x / 2. + 9., start.y),
                                vec2(galley.size().x + 18., 26.),
                            );
                            ptext.rect_filled(key, 4, FIELD);
                            ptext.rect_stroke(key, 4, Stroke::new(1_f32, LINE), StrokeKind::Inside);
                            ptext.galley(key.center() - galley.size() * 0.5, galley, TEXT);
                            x = key.right() + 4.;
                        }
                    } else {
                        ptext.text(
                            start,
                            Align2::LEFT_CENTER,
                            &description,
                            FontId::proportional(14.),
                            if matches!(item, Item::Wait(_) | Item::Random(_, _)) {
                                accent
                            } else {
                                MUTED
                            },
                        );
                    }
                    if description.chars().count() > 25 {
                        hit.on_hover_text(&description);
                    }
                    p.text(
                        r.right_center() - vec2(19., 2.),
                        Align2::CENTER_CENTER,
                        "•••",
                        bold(13.),
                        if more.hovered() { ACCENT } else { MUTED },
                    );
                    if row
                        .dnd_hover_payload::<Drag>()
                        .is_some_and(|d| d.editor == editor)
                        && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
                    {
                        let after = pos.y > r.center().y;
                        let y = if after { r.bottom() } else { r.top() };
                        p.line_segment(
                            [pos2(r.left(), y), pos2(r.right(), y)],
                            Stroke::new(2_f32, ACCENT),
                        );
                        if let Some(payload) = row.dnd_release_payload::<Drag>() {
                            let gap = index + usize::from(after);
                            command =
                                Some(if current.len() > 1 && current.contains(payload.index) {
                                    RowAction::Block(Edit::Move(gap))
                                } else {
                                    RowAction::Move(payload.index, gap)
                                });
                        }
                    }
                    if editing {
                        let inner = Frame::new()
                            .fill(RAIL)
                            .inner_margin(Margin::symmetric(10, 9))
                            .corner_radius(4)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.spacing_mut().button_padding = vec2(7., 4.);
                                ui.horizontal_wrapped(|ui| {
                                    item.editor(ui, names, &rule.name);
                                    if ui.link("Fermer").clicked() {
                                        *current = Selection::default();
                                    }
                                });
                            });
                        if reveal == Some(index) {
                            inner.response.scroll_to_me(Some(Align::Center));
                        }
                    }
                });
                if matches!(item, Item::Loop(_)) {
                    depth += 1;
                }
            }
        });
    if let Some(command) = command {
        let reveal = matches!(
            command,
            RowAction::Block(Edit::Move(_) | Edit::Duplicate | Edit::Wrap)
                | RowAction::Duplicate(_)
                | RowAction::Insert(_, _)
                | RowAction::Wrap(_)
        );
        apply_row(&mut items, command, current);
        if reveal && let Some(i) = current.first() {
            ui.data_mut(|d| d.insert_temp(select.with("scroll"), i));
        }
    }
    if original != items || repeats != original_repeats {
        rule.sequence = encode(&items, repeats);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retiming_rounds_and_clamps_only_waits() {
        let mut text = "1 ms, Aléatoire 3 19, Maintien 75 A, Macro Autre, 60000 ms ×2".to_owned();
        retime(&mut text, 50);
        assert_eq!(
            text,
            "1 ms, Aléatoire 2 10, Maintien 75 A, Macro Autre, 30000 ms ×2"
        );
        retime(&mut text, 200);
        retime(&mut text, 200);
        assert_eq!(
            text,
            "4 ms, Aléatoire 8 40, Maintien 75 A, Macro Autre, 60000 ms ×2"
        );
    }

    #[test]
    fn row_commands_preserve_repeats_and_loop_contents() {
        let mut text = "Ctrl+A ×2".to_owned();
        assert_eq!(insert_step(&mut text, 1), Some(1));
        let (body, repeats) = shortcuts::split_repeat(&text);
        let mut items = rows(body);
        let mut current = Selection::default();
        assert_eq!(
            apply_row(&mut items, RowAction::Duplicate(1), &mut current),
            Some(2)
        );
        assert_eq!(
            apply_row(&mut items, RowAction::Remove(1), &mut current),
            None
        );
        assert_eq!(
            apply_row(&mut items, RowAction::Wrap(0), &mut current),
            Some(0)
        );
        assert_eq!(
            apply_row(&mut items, RowAction::Insert(2, 1), &mut current),
            Some(2)
        );
        assert_eq!(
            encode(&items, repeats),
            "Boucle 2, Ctrl+A, 150 ms, Fin boucle, 150 ms ×2"
        );
        let expanded = program::expand(&encode(&items, repeats), &[]).unwrap();
        assert_eq!(expanded, "Ctrl+A, 150 ms, Ctrl+A, 150 ms, 150 ms ×2");
        shortcuts::check_sequence(&expanded).unwrap();
        let full = vec!["A"; MAX_STEPS].join(", ");
        let mut next = full.clone();
        assert_eq!(insert_step(&mut next, 1), None);
        assert_eq!(next, full);
    }

    #[test]
    fn bulk_timing_preserves_holds_escapes_calls_and_repetitions() {
        let mut text =
            "Macro X, 10 ms, Aléatoire 1 200, Maintien 100 Ctrl+C, Texte A%2CB ×3".to_owned();
        let rules = [Rule {
            name: "X".into(),
            sequence: "F8, 20 ms".into(),
            ..Default::default()
        }];
        let cost = |s: &str| shortcuts::timing(&program::expand(s, &rules).unwrap()).unwrap();
        assert_eq!(cost(&text), (15, 393, 990));
        adjust_delays(&mut text, Some(50));
        assert_eq!(cost(&text), (15, 660, 660));
        adjust_delays(&mut text, None);
        assert_eq!(text, "Macro X, Maintien 100 Ctrl+C, Texte A%2CB ×3");
        assert_eq!(cost(&text), (15, 360, 360));
    }
    #[test]
    fn visual_editor_preserves_steps_and_repeats() {
        let items = [
            Item::Keys("Ctrl+C".into()),
            Item::Wait(150),
            Item::Media(MEDIA[0].into()),
            Item::Mouse(MOUSE_ACTIONS[5].into()),
        ];
        let source = encode(&items, 2);
        assert_eq!(source, "Ctrl+C, 150 ms, Lecture / pause, Molette haut ×2");
        let (body, n) = shortcuts::split_repeat(&source);
        assert_eq!(n, 2);
        assert_eq!(body.split(',').map(Item::parse).collect::<Vec<_>>(), items);
    }

    #[test]
    fn all_steps_are_editable_and_escape_separators() {
        for i in 0..TYPES.len() {
            let item = Item::new(i);
            assert_eq!(item.kind(), i);
            assert_eq!(Item::parse(&item.encode()), item);
        }
        let items = [
            Item::Loop(99),
            Item::Text(" Merci, 50% ×2, 🎨 ms".into()),
            Item::Hold(60000, "Ctrl+Maj+S".into()),
            Item::Move(-500, 20),
            Item::Random(3, 10),
            Item::Macro("Édition, ×3".into()),
            Item::End,
            Item::App(r"C:\Program Files\A, B.exe".into()),
            Item::Site("https://example.org/a%20b".into()),
        ];
        let sequence = encode(&items, 99);
        let (body, n) = shortcuts::split_repeat(&sequence);
        assert_eq!(n, 99);
        assert_eq!(rows(body), items);
    }

    #[test]
    fn no_phantom_first_step_and_drop_into_any_gap() {
        let mut items = rows("");
        assert!(items.is_empty());
        items.push(Item::Wait(1));
        assert_eq!(encode(&items, 1), "1 ms");
        items.extend([Item::Wait(2), Item::Wait(3)]);
        reorder(&mut items, 0, 3);
        assert_eq!(encode(&items, 1), "2 ms, 3 ms, 1 ms");
        reorder(&mut items, 2, 0);
        reorder(&mut items, 1, 2);
        assert_eq!(encode(&items, 1), "1 ms, 2 ms, 3 ms");
        assert_eq!(encode(&[], 99), "");
        assert_eq!(rows(&encode(&[Item::new(0)], 1)), vec![Item::new(0)]);
    }

    #[test]
    fn menus_edit_and_undo_a_sequence_in_disconnected_egui() {
        let ctx = Context::default();
        crate::theme::setup(&ctx);
        let mut history = history::History::default();
        let mut rule = Rule {
            name: "Essai".into(),
            sequence: "Ctrl+A".into(),
            ..Rule::default()
        };
        let mut frame = |events| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(638., 580.))),
                events,
                ..Default::default()
            };
            ctx.run_ui(input, |ui| {
                history.begin(0, &rule);
                ui.horizontal_wrapped(|ui| toolbar(ui, &mut rule, &mut history));
                edit_sequence(ui, &mut rule, &[], &mut history.selection);
                history.finish(&rule.sequence, false);
            })
        };
        let mut click = |label: &str| {
            frame(vec![]);
            let output = frame(vec![]);
            let pos = output
                .shapes
                .iter()
                .rev()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == label => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing step command {label}"));
            for pressed in [true, false] {
                frame(vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        pressed,
                        button: PointerButton::Primary,
                        modifiers: Modifiers::NONE,
                    },
                ]);
            }
        };
        click("+  Étape");
        click("Délai");
        click("•••");
        click("Entourer d’une boucle");
        click("Séquence");
        click("Doubler");
        click("\u{E7A7}"); // undo, then redo
        click("\u{E7A6}");
        assert_eq!(rule.sequence, "Ctrl+A, Boucle 2, 300 ms, Fin boucle");
    }

    #[test]
    fn drag_handle_moves_a_row_after_another_in_disconnected_egui() {
        let ctx = Context::default();
        let mut fonts = FontDefinitions::default();
        fonts.families.insert(
            FontFamily::Name("bold".into()),
            fonts.families[&FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        let mut rule = Rule {
            name: "Essai".into(),
            sequence: "A, 25 ms, B".into(),
            ..Rule::default()
        };
        let mut current = Selection::default();
        let mut frame = |events| {
            ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(850., 510.))),
                    events,
                    ..Default::default()
                },
                |ui| edit_sequence(ui, &mut rule, &[], &mut current),
            )
        };
        frame(vec![]);
        let output = frame(vec![]);
        let handle = |label: &str| {
            output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == label => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .expect("missing handle")
        };
        let from = handle("≡ 01");
        let to = handle("≡ 03") + vec2(0., 6.);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        frame(vec![Event::PointerMoved(from), button(from, true)]);
        frame(vec![Event::PointerMoved(to)]);
        frame(vec![Event::PointerMoved(to)]);
        frame(vec![Event::PointerMoved(to), button(to, false)]);
        assert_eq!(rule.sequence, "25 ms, B, A");
    }
}
