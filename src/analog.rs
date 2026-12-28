//! Selection and drafts stay local until the user confirms the complete diff.
mod gamepad;
use crate::{
    Control, Job,
    product::keyboard::{Board, Model},
    profiles::Config,
    theme::*,
    worker::synapse_running,
};
use egui::*;
use rustsynapse::{
    Device,
    hardware::analog::{self, Edit, Group, Values, joystick, keyboard_id},
};

pub enum Request {
    ModeRead,
    ModeChange(joystick::State, bool),
    Read(u8),
    ReadGroup(Vec<u8>),
    Change(Box<Group>, Edit),
}
pub enum Reply {
    Group(Result<Group, String>, bool),
    Mode(Result<joystick::State, String>, bool),
}

impl Request {
    pub fn run(self) -> Reply {
        let dir = Config::path().map(|path| path.with_file_name("analogique"));
        match self {
            Self::ModeRead => Reply::Mode(dir.and_then(|d| joystick::read(&d)), false),
            Self::ModeChange(before, enabled) => Reply::Mode(
                dir.and_then(|d| joystick::apply(before, enabled, &d, synapse_running)),
                true,
            ),
            Self::Read(id) => Reply::Group(dir.and_then(|d| analog::read_group(&[id], &d)), false),
            Self::ReadGroup(ids) => {
                Reply::Group(dir.and_then(|d| analog::read_group(&ids, &d)), false)
            }
            Self::Change(state, edit) => Reply::Group(
                dir.and_then(|d| analog::apply_group(&state, edit, &d, synapse_running)),
                true,
            ),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Draft {
    press: Option<u8>,
    rapid: Option<bool>,
    up: Option<u8>,
    down: Option<u8>,
}

impl Draft {
    const fn preset(press: u8, rapid: Option<u8>) -> Self {
        Self {
            press: Some(press),
            rapid: Some(rapid.is_some()),
            up: rapid,
            down: rapid,
        }
    }
    fn edit(self) -> Edit {
        Edit::Set {
            press: self.press,
            rapid: self.rapid,
            up: self.up,
            down: self.down,
        }
    }
}
const PRESETS: &[(&str, Draft)] = &[
    ("Jeu rapide · 1,2 mm", Draft::preset(12, Some(3))),
    ("Jeu précis · 1,8 mm", Draft::preset(18, Some(5))),
    ("Saisie · 2,0 mm", Draft::preset(20, None)),
    ("Appui profond · 2,8 mm", Draft::preset(28, None)),
];
type KeyFilter = fn(u8) -> bool;
const GROUPS: &[(&str, KeyFilter)] = &[
    ("ZQSD", |id| matches!(id, 18 | 31..=33)),
    ("WASD", |id| matches!(id, 46 | 17 | 32 | 33)),
    ("Flèches", |id| matches!(id, 79 | 83 | 84 | 89)),
    ("Lettres", |id| matches!(id,17..=26|31..=40|46..=51)),
    ("Chiffres", |id| matches!(id, 2..=11)),
    ("F1 à F12", |id| matches!(id, 112..=123)),
    ("Pavé numérique", |id| matches!(id, 90..=108)),
    ("Tout le clavier", |_| true),
];

fn select_group(filter: fn(u8) -> bool) -> Vec<u8> {
    analog::keys()
        .map(|(id, _)| id)
        .filter(|&id| filter(id))
        .collect()
}

pub struct Editor {
    gamepad: gamepad::Gamepad,
    selected: Vec<u8>,
    state: Option<Group>,
    draft: Draft,
    confirm: Option<Edit>,
    error: Option<String>,
    verified: bool,
    pending: bool,
}
impl Default for Editor {
    fn default() -> Self {
        Self {
            gamepad: Default::default(),
            selected: vec![18],
            state: None,
            draft: Draft::default(),
            confirm: None,
            error: None,
            verified: false,
            pending: false,
        }
    }
}
fn label(id: u8) -> &'static str {
    analog::keys()
        .find(|key| key.0 == id)
        .map_or("Touche protégée", |key| key.1)
}

fn mm(value: u8) -> String {
    format!("{},{} mm", value / 10, value % 10)
}
fn summary(v: Values) -> String {
    if v.rapid {
        format!("{} · RT ↓ {}  ↑ {}", mm(v.press), mm(v.down), mm(v.up))
    } else {
        format!("{} · RT inactif", mm(v.press))
    }
}

fn distance(
    ui: &mut Ui,
    name: &str,
    patch: &mut Option<u8>,
    state: &Group,
    read: fn(Values) -> u8,
) {
    let initial = read(state.keys()[0].values);
    let varying = state.keys().iter().any(|key| read(key.values) != initial);
    let mut value = patch.unwrap_or(initial);
    ui.horizontal_wrapped(|ui| {
        ui.label(hint(name));
        if patch.is_none() && varying {
            ui.label(hint("Variable"));
            if ui
                .link(mm(initial))
                .on_hover_text("Uniformiser sur cette valeur")
                .clicked()
            {
                *patch = Some(initial);
            }
        } else {
            ui.label(title(mm(value), 16.).color(ACCENT));
        }
    });
    ui.spacing_mut().slider_width = ui.available_width().max(64.);
    let response = ui.add(
        Slider::new(&mut value, 1..=40)
            .show_value(false)
            .trailing_fill(true),
    );
    if response.changed() || (varying && response.clicked()) {
        *patch = Some(value);
    }
}
/// Keep the same height as the old picker on compact displays, including
/// the controls above and below the keyboard. Both editors use the same
/// calibrated product crop, French legends and physical hit regions.
pub(crate) fn switch_photo(ui: &mut Ui) -> Board {
    let model = Model::Huntsman;
    let width = ui.available_width().max(1.);
    let height =
        (width / model.aspect()).min((ui.ctx().content_rect().height() - 526.).clamp(183., 297.));
    let (area, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let board = Board::fit(model, area);
    board.paint(ui.painter(), &[], None);
    board
}

pub(crate) enum SwitchMark {
    Locked,
    Plain,
    Alternate,
    Selected,
}

// The French key names belong to the photo. Mark only the perimeter.
pub(crate) fn switch_outline(ui: &Ui, rect: Rect, mark: SwitchMark, hover: bool) {
    let (color, width) = match mark {
        SwitchMark::Selected => (ACCENT, 2_f32),
        SwitchMark::Alternate => (GOLD, 2_f32),
        SwitchMark::Plain if hover => (TEXT, 1_f32),
        _ => return,
    };
    let p = ui.painter();
    p.rect_stroke(
        rect.expand(1.),
        3,
        Stroke::new(width + 1.5, Color32::from_black_alpha(165)),
        StrokeKind::Inside,
    );
    p.rect_stroke(rect, 3, Stroke::new(width, color), StrokeKind::Inside);
}

fn keymap(ui: &mut Ui, selected: &[u8], state: Option<&Group>) -> Option<u8> {
    let board = switch_photo(ui);
    let mut clicked = None;
    for key in crate::studio_ui::keyboard(false) {
        let bounds = board.key(&key);
        let id = keyboard_id(key.index);
        let response = ui.interact(
            bounds,
            ui.id().with(("analog-key", key.index)),
            if id.is_some() {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        let mark = match id {
            Some(id) if selected.contains(&id) => SwitchMark::Selected,
            Some(_) => SwitchMark::Plain,
            None => SwitchMark::Locked,
        };
        switch_outline(ui, bounds, mark, response.hovered());
        if let Some(id) = id {
            if response.clicked() {
                clicked = Some(id);
            }
            response
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(
                    match state.and_then(|s| s.keys().iter().find(|k| k.id == id)) {
                        Some(k) => format!(
                            "{} · {}\nCtrl + clic pour modifier la sélection",
                            label(id),
                            summary(k.values)
                        ),
                        None => format!("Lire {} · Ctrl + clic pour ajouter ou retirer", label(id)),
                    },
                );
        }
    }
    clicked
}

fn confirmation(
    ui: &mut Ui,
    state: &Group,
    edit: Edit,
    conflict: bool,
    confirm: &mut Option<Edit>,
) -> Option<Request> {
    let changes = match state.changes(edit) {
        Ok(changes) => changes,
        Err(e) => {
            ui.colored_label(RED, e);
            if btn(ui, "Retour", false).clicked() {
                *confirm = None;
            }
            return None;
        }
    };
    let heading = match edit {
        Edit::Restore => "Restaurer les valeurs d’origine",
        Edit::Recover => "Reprendre la restauration",
        Edit::Set { .. } => "Vérifier les modifications",
    };
    ui.label(title(heading, 18.));
    ui.label(hint(format!(
        "Mémoire {}   ·   {} modification(s) sur {} touche(s) sélectionnée(s)",
        state.keys()[0].slot,
        changes.len(),
        state.keys().len()
    )));
    if !changes.is_empty() {
        ScrollArea::vertical()
            .id_salt("analog-diff")
            .max_height(190.)
            .show(ui, |ui| {
                Grid::new("analog-values")
                    .num_columns(3)
                    .striped(true)
                    .spacing(vec2(16., 6.))
                    .show(ui, |ui| {
                        ui.label(cap("TOUCHE"));
                        ui.label(cap("AVANT"));
                        ui.label(cap("APRÈS"));
                        ui.end_row();
                        for change in changes {
                            ui.label(label(change.id));
                            ui.label(hint(summary(change.before)));
                            ui.colored_label(ACCENT, summary(change.after));
                            ui.end_row();
                        }
                    });
            });
        ui.label(hint("RT = Rapid Trigger. Les flèches indiquent la descente puis la remontée. Les valeurs d’origine sont sauvegardées sur ce PC."));
    }
    ui.label(hint(
        "Laisse le clavier branché et conserve le même profil jusqu’à la fin de la vérification.",
    ));
    ui.horizontal_wrapped(|ui| {
        if btn(ui, "Annuler", false).clicked() {
            *confirm = None;
        }
        let text = if edit == Edit::Recover {
            "Confirmer la restauration"
        } else {
            "Confirmer l’écriture"
        };
        ui.add_enabled_ui(!conflict, |ui| btn(ui, text, true))
            .inner
            .clicked()
            .then(|| Request::Change(Box::new(state.clone()), edit))
    })
    .inner
}

impl Editor {
    pub fn receive(&mut self, reply: Reply) {
        self.pending = false;
        let (result, writing) = match reply {
            Reply::Mode(state, writing) => {
                self.gamepad.receive(state, writing);
                return;
            }
            Reply::Group(result, writing) => (result, writing),
        };
        self.state = None;
        self.draft = Draft::default();
        self.confirm = None;
        self.error = None;
        self.verified = false;
        match result {
            Ok(group)
                if group.pending()
                    || group
                        .keys()
                        .iter()
                        .map(|k| k.id)
                        .eq(self.selected.iter().copied()) =>
            {
                self.selected = group.keys().iter().map(|k| k.id).collect();
                self.state = Some(group);
                self.verified = writing;
            }
            Ok(_) => self.error = Some("La sélection a changé. Relis les touches.".into()),
            Err(e) => self.error = Some(e),
        }
    }

    fn set_keys(&mut self, ids: Vec<u8>) {
        *self = Self {
            selected: ids,
            gamepad: std::mem::take(&mut self.gamepad),
            ..Default::default()
        };
    }

    fn pick(&mut self, ui: &mut Ui) -> Option<Request> {
        let mut next = None;
        let mut read = false;
        let n = self.selected.len();
        let name = if n == 1 {
            label(self.selected[0]).to_owned()
        } else {
            GROUPS
                .iter()
                .find(|(_, filter)| select_group(*filter) == self.selected)
                .map_or_else(
                    || format!("{n} touches"),
                    |(name, _)| format!("{name} · {n}"),
                )
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(cap("SÉLECTION"));
            ComboBox::from_id_salt("analog-key-list")
                .width(176.)
                .selected_text(name)
                .show_ui(ui, |ui| {
                    ui.label(cap("GROUPES"));
                    for &(group, filter) in GROUPS {
                        let ids = select_group(filter);
                        if ui.selectable_label(ids == self.selected, group).clicked() {
                            next = Some(ids);
                        }
                    }
                    ui.separator();
                    ui.label(cap("TOUCHES"));
                    for (id, name) in analog::keys() {
                        if ui.selectable_label(self.selected == [id], name).clicked() {
                            next = Some(vec![id]);
                        }
                    }
                });
            let caption = if self.pending {
                "En cours…"
            } else if n == 1 {
                "Lire la touche"
            } else {
                "Lire la sélection"
            };
            read = btn(ui, caption, self.state.is_none()).clicked();
            if let Some(state) = &self.state {
                ui.label(hint(format!(
                    "Mémoire {} · {} touche(s)",
                    state.keys()[0].slot,
                    state.keys().len()
                )));
            }
        });
        ui.add_space(2.);
        if let Some(id) = keymap(ui, &self.selected, self.state.as_ref()) {
            if ui.input(|i| i.modifiers.ctrl || i.modifiers.command) {
                let mut ids = self.selected.clone();
                if ids.contains(&id) {
                    if ids.len() > 1 {
                        ids.retain(|&v| v != id);
                    }
                } else {
                    ids.push(id);
                }
                self.set_keys(ids);
                return None;
            }
            next = Some(vec![id]);
        }
        if let Some(ids) = next {
            self.set_keys(ids);
            read = true;
        }
        if read {
            self.error = None;
            self.verified = false;
            return Some(if self.selected.len() == 1 {
                Request::Read(self.selected[0])
            } else {
                Request::ReadGroup(self.selected.clone())
            });
        }
        None
    }

    fn draw(&mut self, ui: &mut Ui, conflict: bool) -> Option<Request> {
        if self.confirm.is_none() {
            if let Some(request) = self.pick(ui) {
                return Some(request);
            }
            if let Some(error) = &self.error {
                ui.colored_label(RED, error);
            }
        }
        let Some(state) = self.state.as_ref() else {
            ui.label(hint("Clique sur une touche ou choisis un groupe. Ctrl + clic ajoute ou retire une touche. Lis la sélection avant modification."));
            return None;
        };
        if conflict {
            ui.colored_label(GOLD, "Ferme Razer Synapse avant de modifier le clavier.");
        }
        if let Some(edit) = self.confirm {
            return confirmation(ui, state, edit, conflict, &mut self.confirm);
        }
        ui.separator();
        if state.pending() {
            ui.colored_label(GOLD,"Une modification de ce profil a été interrompue. Vérifie les valeurs avant de reprendre.");
            if btn(ui, "Reprendre la restauration…", true).clicked() {
                self.confirm = Some(Edit::Recover);
            }
            return None;
        }
        let previous = self.draft;
        ui.horizontal_wrapped(|ui|{
            ui.menu_button("Préréglages",|ui|{
                for &(name,preset) in PRESETS{
                    if ui.selectable_label(self.draft==preset,name).clicked(){self.draft=preset;ui.close();}
                }
                ui.separator();
                if ui.button("Reprendre les valeurs lues").clicked(){self.draft=Draft::default();ui.close();}
                if state.keys().iter().any(|key|key.original().is_some()) && ui.button("Restaurer l’original…").clicked(){
                    self.confirm=Some(Edit::Restore);ui.close();
                }
            });
            if state.keys().len()==1{
                ui.label(hint(summary(state.keys()[0].values)));
            }else{
                ui.label(hint("Seuls les paramètres modifiés seront uniformisés. Survole une touche pour voir ses valeurs."));
            }
        });
        ui.columns(2, |cols| {
            cols[0].scope(|ui| {
                ui.label(title("Point d’activation", 17.));
                ui.label(hint("Course de la touche avant la première frappe."));
                distance(ui, "Enfoncement", &mut self.draft.press, state, |v| v.press);
            });
            cols[1].scope(|ui| {
                let initial = state.keys()[0].values.rapid;
                let mixed = self.draft.rapid.is_none()
                    && state.keys().iter().any(|key| key.values.rapid != initial);
                let mut enabled = self.draft.rapid.unwrap_or(initial && !mixed);
                if ui
                    .add(
                        Checkbox::new(&mut enabled, title("Rapid Trigger", 17.))
                            .indeterminate(mixed),
                    )
                    .changed()
                {
                    self.draft.rapid = Some(enabled);
                    if !enabled {
                        self.draft.up = None;
                        self.draft.down = None;
                    }
                }
                ui.label(hint(if mixed {
                    "État variable selon la touche."
                } else {
                    "Réarme la touche dès qu’elle remonte."
                }));
                ui.add_enabled_ui(enabled, |ui| {
                    distance(ui, "Descente", &mut self.draft.down, state, |v| v.down);
                    distance(ui, "Remontée", &mut self.draft.up, state, |v| v.up);
                });
            });
        });
        if previous != self.draft {
            self.verified = false;
        }
        let edit = self.draft.edit();
        match state.changes(edit) {
            Err(e) => {
                ui.colored_label(RED, e);
            }
            Ok(rows) => {
                ui.horizontal_wrapped(|ui| {
                    let caption = if state.keys().len() == 1 {
                        "Appliquer à cette touche…".to_owned()
                    } else {
                        format!("Modifier {} touches…", rows.len())
                    };
                    if ui
                        .add_enabled_ui(!conflict && !rows.is_empty(), |ui| btn(ui, &caption, true))
                        .inner
                        .clicked()
                    {
                        self.confirm = Some(edit);
                    }
                    if self.draft != Draft::default() && ui.link("Réinitialiser").clicked() {
                        self.draft = Draft::default();
                    }
                    if self.verified {
                        ui.colored_label(SUCCESS, "Réglages vérifiés sur le clavier.");
                    }
                });
            }
        }
        None
    }
}
impl Control {
    pub fn analog_page(&mut self, ui: &mut Ui) {
        if self.reading(Device::Keyboard).map(|r| r.pid) != Some(0x02a6) {
            ui.label(hint(
                "Branche le Huntsman V3 Pro pour régler les touches analogiques.",
            ));
            return;
        }
        let game = self.section == crate::devices::Section::Game;
        if game {
            self.game_panel(ui);
            ui.add_space(8.);
        }
        let conflict = self.synapse();
        let request = panel()
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_enabled_ui(
                    !self.live.active() && !self.waiting && !self.analog.pending,
                    |ui| {
                        if game {
                            self.analog.gamepad.draw(ui, conflict)
                        } else {
                            self.analog.draw(ui, conflict)
                        }
                    },
                )
                .inner
            })
            .inner;
        if let Some(request) = request {
            if matches!(request, Request::Change(..) | Request::ModeChange(..)) {
                self.stop_auto();
            }
            self.waiting = self.send(Job::Analog(request));
            self.analog.pending = self.waiting;
            self.analog.confirm = None;
        }
    }
}

#[test]
fn keyboard_exposes_distinct_analog_ids_except_fn() {
    let mut ids = std::collections::BTreeSet::new();
    for key in crate::studio_ui::keyboard(false) {
        let id = keyboard_id(key.index);
        assert_eq!(id.is_none(), key.label == "Fn", "{}", key.label);
        if let Some(id) = id {
            assert!(ids.insert(id));
        }
    }
    assert_eq!(ids.len(), analog::keys().count());
    assert_eq!(ids.len(), 104);
    for (id, name) in analog::keys() {
        assert!(ids.contains(&id), "{name}");
    }
}

#[test]
fn azerty_groups_have_no_duplicates_or_firmware_only_keys() {
    for (&(name, filter), count) in GROUPS.iter().zip([4, 4, 4, 26, 10, 12, 17, 104]) {
        let ids = select_group(filter);
        assert_eq!(ids.len(), count, "{name}");
        assert_eq!(
            ids.iter().collect::<std::collections::BTreeSet<_>>().len(),
            count
        );
    }
    let names = select_group(GROUPS[0].1)
        .into_iter()
        .map(label)
        .collect::<Vec<_>>();
    assert_eq!(names, ["Z", "Q", "S", "D"]);
    assert_eq!(
        Draft::default().edit(),
        Edit::Set {
            press: None,
            rapid: None,
            up: None,
            down: None
        }
    );
    assert_eq!(
        Draft::preset(20, None).edit(),
        Edit::Set {
            press: Some(20),
            rapid: Some(false),
            down: None,
            up: None
        }
    );
}

#[cfg(test)]
pub(crate) fn assert_switch_photo(mut draw: impl FnMut(&mut Ui)) {
    let ctx = Context::default();
    setup(&ctx);
    for (width, height) in [(445., 635.), (800., 710.), (1160., 950.)] {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(width, height));
        let output = ctx.run_ui(
            RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            &mut draw,
        );
        let case = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Mesh(mesh)
                    if mesh.texture_id != TextureId::default()
                        && mesh.calc_bounds().height() > 100. =>
                {
                    let r = mesh.calc_bounds();
                    assert!(s.clip_rect.expand(0.5).contains_rect(r));
                    Some(r)
                }
                _ => None,
            })
            .expect("photo du Huntsman");
        assert!(screen.expand(0.5).contains_rect(case));
        assert!((case.aspect_ratio() - Model::Huntsman.aspect()).abs() < 0.01);
        crate::product::keyboard::assert_native_legends(&output);
    }
}

#[test]
fn rapid_trigger_uses_photographed_switches_at_compact_and_wide_sizes() {
    assert_switch_photo(|ui| {
        assert_eq!(keymap(ui, &[18, 31, 32, 33], None), None);
    });
}
