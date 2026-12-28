//! Single-pair editor for Huntsman V3 Pro. Reads are explicit, editing is local.
use crate::{
    Control, Job,
    analog::{SwitchMark, switch_outline, switch_photo},
    profiles::Config,
    theme::*,
    worker::synapse_running,
};
use egui::*;
use rustsynapse::{
    Device,
    hardware::{
        analog::{keyboard_id, keys},
        snaptap::{self, Snapshot, Values, supported},
    },
};

pub enum Request {
    Read,
    Change(Snapshot, Option<Values>),
}

pub struct Reply(Result<Snapshot, String>, bool);

impl Request {
    pub fn run(self) -> Reply {
        let writing = matches!(self, Self::Change(..));
        let result = Config::path().and_then(|path| {
            let dir = path.with_file_name("analogique");
            match self {
                Self::Read => snaptap::read(&dir),
                Self::Change(before, values) => {
                    snaptap::apply(before, values, &dir, synapse_running)
                }
            }
        });
        Reply(result, writing)
    }
}

#[derive(Clone, Copy)]
enum Confirmation {
    Save,
    Restore,
}

#[derive(Default)]
pub struct Editor {
    pending: bool,
    verified: bool,
    state: Option<Snapshot>,
    draft: Option<Values>,
    confirm: Option<Confirmation>,
    error: Option<String>,
    selected: usize,
}

fn label(id: u8) -> &'static str {
    if id == 0 {
        return "Choisir…";
    }
    keys()
        .find(|k| k.0 == id)
        .map_or("Touche protégée", |k| k.1)
}

fn summary(v: Values) -> String {
    if v.pair == [0, 0] {
        return "Désactivé   /   Aucune paire".into();
    }
    format!(
        "{}   /   {} + {}",
        if v.enabled { "Activé" } else { "Désactivé" },
        label(v.pair[0]),
        label(v.pair[1])
    )
}

fn choose(ui: &mut Ui, draft: &mut Values, selected: &mut usize) {
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut draft.enabled, title("Activer Snap Tap", 16.));
        ui.add_space(12.);
        for i in 0..2 {
            let name = if i == 0 { "Touche 1" } else { "Touche 2" };
            ui.selectable_value(selected, i, name)
                .on_hover_text("Choisis ensuite une touche sur le clavier.");
            ComboBox::from_id_salt(("pair", i))
                .width(135.)
                .selected_text(label(draft.pair[i]))
                .show_ui(ui, |ui| {
                    for (id, name) in keys() {
                        if supported(id)
                            && id != draft.pair[1 - i]
                            && ui.selectable_value(&mut draft.pair[i], id, name).clicked()
                        {
                            *selected = 1 - i;
                        }
                    }
                });
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(hint("Paires rapides"));
        for (pair, text) in [
            ([31, 33], "Q + D"),
            ([18, 32], "Z + S"),
            ([79, 89], "← + →"),
            ([83, 84], "↑ + ↓"),
        ] {
            if ui.selectable_value(&mut draft.pair, pair, text).clicked() {
                *selected = 0;
            }
        }
        ui.label(hint(format!(
            "Clique sur le clavier pour choisir la touche {}.",
            *selected + 1
        )));
    });
    let board = switch_photo(ui);
    for key in crate::studio_ui::keyboard(false) {
        let rect = board.key(&key);
        let id = keyboard_id(key.index).filter(|id| supported(*id));
        let response = ui.interact(
            rect,
            ui.id().with(("snap", key.index)),
            if id.is_some() {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        let mark = match id {
            Some(id) if id == draft.pair[*selected] => SwitchMark::Selected,
            Some(id) if id == draft.pair[1 - *selected] => SwitchMark::Alternate,
            Some(_) => SwitchMark::Plain,
            None => SwitchMark::Locked,
        };
        switch_outline(ui, rect, mark, response.hovered());
        if let Some(id) = id
            && response
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(label(id))
                .clicked()
        {
            if id != draft.pair[1 - *selected] {
                draft.pair[*selected] = id;
            }
            *selected = 1 - *selected;
        }
    }
}

impl Editor {
    pub fn receive(&mut self, reply: Reply) {
        // A hardware change resets the editor and invalidates outstanding replies.
        if !self.pending {
            return;
        }
        *self = Self::default();
        match reply.0 {
            Ok(snapshot) => {
                self.state = Some(snapshot);
                self.draft = Some(snapshot.values());
                self.verified = reply.1;
            }
            Err(error) => self.error = Some(error),
        }
    }

    fn draw(&mut self, ui: &mut Ui, conflict: bool) -> Option<Request> {
        let mut read = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(title("Snap Tap", 19.));
            if let Some(state) = self.state {
                ui.label(hint(format!(
                    "Mémoire {}   /   {}",
                    state.slot(),
                    summary(state.values())
                )));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let text = if self.pending {
                    "Communication…"
                } else if self.state.is_some() {
                    "Relire la paire"
                } else {
                    "Lire la paire"
                };
                read = ui
                    .add_enabled_ui(self.confirm.is_none(), |ui| {
                        btn(ui, text, self.state.is_none())
                    })
                    .inner
                    .clicked();
            });
        });
        ui.label(hint("Une seule paire sur ce modèle. Si tu maintiens les deux touches, la dernière enfoncée est prioritaire."));
        ui.label(hint(
            "Vérifie les règles de ton jeu avant d’activer cette fonction.",
        ));
        if read {
            return Some(Request::Read);
        }
        if let Some(error) = &self.error {
            ui.colored_label(RED, error);
        }
        let Some(state) = self.state else {
            // The product is visible before a read, with no interactive targets.
            switch_photo(ui);
            return None;
        };
        let draft = self.draft.as_mut()?;
        ui.separator();
        if conflict {
            ui.colored_label(GOLD, "Ferme Razer Synapse avant de modifier le clavier.");
        }
        let mut action = None;
        if let Some(confirm) = self.confirm {
            let edit = match confirm {
                Confirmation::Save => Some(*draft),
                Confirmation::Restore => None,
            };
            let target = edit.or(state.original())?;
            ui.label(title(
                format!(
                    "{}   /   Mémoire {}",
                    if edit.is_some() {
                        "Écrire sur le clavier"
                    } else {
                        "Restaurer l’original"
                    },
                    state.slot()
                ),
                17.,
            ));
            ui.label(title(summary(target), 18.).color(ACCENT));
            ui.label(hint("Le changement peut persister après fermeture. La paire d’origine sera sauvegardée sur ce PC avant la première écriture."));
            ui.horizontal_wrapped(|ui| {
                if btn(ui, "Annuler", false).clicked() {
                    self.confirm = None;
                }
                if ui
                    .add_enabled_ui(!conflict, |ui| btn(ui, "Confirmer l’écriture", true))
                    .inner
                    .clicked()
                {
                    action = Some(Request::Change(state, edit));
                }
            });
            return action;
        }
        let previous = *draft;
        choose(ui, draft, &mut self.selected);
        if *draft != previous {
            self.verified = false;
        }
        let valid = draft.valid() && draft.pair != [0, 0];
        if !valid {
            ui.colored_label(GOLD, "Choisis deux touches différentes.");
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled_ui(!conflict && valid && state.values() != *draft, |ui| {
                    btn(ui, "Appliquer la paire…", true)
                })
                .inner
                .clicked()
            {
                self.confirm = Some(Confirmation::Save);
            }
            if state.values() != *draft && btn(ui, "Réinitialiser", false).clicked() {
                *draft = state.values();
            }
            if state.original().is_some()
                && ui
                    .add_enabled_ui(!conflict, |ui| btn(ui, "Restaurer l’original…", false))
                    .inner
                    .clicked()
            {
                self.confirm = Some(Confirmation::Restore);
            }
            if self.verified {
                ui.colored_label(SUCCESS, "Paire vérifiée sur le clavier.");
            }
        });
        None
    }
}

impl Control {
    pub fn snaptap_page(&mut self, ui: &mut Ui) {
        if self.reading(Device::Keyboard).map(|state| state.pid) != Some(0x02a6) {
            ui.label(hint("Branche le Huntsman V3 Pro pour utiliser Snap Tap."));
            return;
        }
        let conflict = self.synapse();
        let request = panel()
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_enabled_ui(!self.waiting && !self.snaptap.pending, |ui| {
                    self.snaptap.draw(ui, conflict)
                })
                .inner
            })
            .inner;
        if let Some(request) = request {
            if matches!(request, Request::Change(..)) {
                self.stop_auto();
            }
            self.waiting = self.send(Job::SnapTap(request));
            self.snaptap.pending = self.waiting;
            self.snaptap.confirm = None;
        }
    }
}

#[test]
fn snap_tap_uses_the_same_photo_before_and_after_reading_the_pair() {
    let mut editor = Editor::default();
    crate::analog::assert_switch_photo(|ui| {
        assert!(editor.draw(ui, false).is_none());
    });
    let mut draft = Values {
        enabled: false,
        pair: [31, 33],
    };
    let mut selected = 0;
    crate::analog::assert_switch_photo(|ui| choose(ui, &mut draft, &mut selected));
    assert_eq!(draft.pair, [31, 33]);
    assert_eq!(selected, 0);
}
