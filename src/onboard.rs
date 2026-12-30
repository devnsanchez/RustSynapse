//! Explicit operations only. No onboard writes on profile activation or app launch.
use crate::{Control, Job, profiles::Config, theme::*, worker::synapse_running};
use egui::*;
use rustsynapse::{
    Device,
    hardware::onboard::{self, Action, Snapshot, Target, keyboard_id, sources},
};

mod chooser;
mod report;
use crate::mapping::visual;
use crate::product::keyboard::Model;
use crate::shortcuts::{Rule, firmware::convert};
use chooser::Chooser;
use onboard::firmware::{self, Step, Storage};
use onboard::mouse_map;

pub enum Request {
    Read(Target),
    Write(Snapshot, Action),
    Install(Snapshot, Vec<Step>),
    Restore(Snapshot),
}

pub struct Reply(
    Result<Snapshot, String>,
    bool,
    Option<Result<Storage, String>>,
    bool,
);

impl Request {
    pub fn run(self, dpi_restored: bool) -> Reply {
        let is_write = !matches!(&self, Self::Read(..));
        if !dpi_restored {
            return Reply(
                Err("Opération annulée. Actualise les DPI de la souris avant de reprendre.".into()),
                false,
                None,
                false,
            );
        }
        let mut storage = None;
        let mut recover = false;
        let result = Config::path().and_then(|path| {
            let dir = path.with_file_name("affectations");
            let after = match self {
                Self::Read(target) => onboard::read(target, &dir),
                Self::Write(state, next) => {
                    if synapse_running() {
                        return Err("Ferme Razer Synapse avant l’écriture.".into());
                    }
                    onboard::write(state, next, &dir, synapse_running)
                }
                Self::Install(state, steps) => {
                    firmware::install(state, &steps, &dir, synapse_running)
                }
                Self::Restore(state) => firmware::restore(state, &dir, synapse_running),
            }?;
            if after.pid() == 0x02a6 || after.pid() == 0x007d && after.layers_verified() {
                storage = Some(firmware::read_for(after.target().device, &dir));
                recover = firmware::has_backup(after, &dir);
            }
            Ok(after)
        });
        Reply(result, is_write, storage, recover)
    }
}

#[test]
fn aborted_lease_cancels_onboard_access_before_the_device_is_opened() {
    let response = Request::Read(Target {
        device: Device::Mouse,
        id: 4,
        shifted: false,
    })
    .run(false);
    assert!(matches!(response.0, Err(e) if e.contains("DPI")));
    assert!(!response.1 && response.2.is_none() && !response.3);
}

#[derive(Default)]
pub struct Editor {
    mouse_report: Option<mouse_map::Report>,
    use_windows: Option<Target>,
    open_library: bool,
    read_report: bool,
    keyboard: bool,
    id: u8,
    shifted: bool,
    state: Option<Snapshot>,
    chooser: Chooser,
    storage: Option<Result<Storage, String>>,
    recovery: bool,
    physical: bool,
    selected: String,
    preferred: bool,
    review: Option<(String, Vec<Step>)>,
    undo: bool,
    confirmation: Option<Action>,
    error: Option<String>,
    verified: bool,
    pending: bool,
}

fn layer(shifted: bool) -> &'static str {
    if shifted { "Hypershift" } else { "Standard" }
}

impl Editor {
    pub(crate) fn prepare(&mut self, name: String) {
        *self = Self {
            keyboard: true,
            preferred: true,
            selected: name,
            ..Self::default()
        };
    }

    pub(crate) fn prepare_mouse(&mut self, name: String) {
        *self = Self {
            keyboard: false,
            id: 4,
            selected: name,
            preferred: true,
            ..Self::default()
        };
    }

    pub fn receive(&mut self, reply: Reply) {
        self.pending = false;
        self.reset();
        match reply.0 {
            Ok(state) if state.target() == self.target() => {
                self.state = Some(state);
                self.verified = reply.1;
                self.storage = reply.2;
                self.recovery = reply.3;
                self.physical = self.preferred && self.storage.is_some();
                if self.preferred && !self.physical {
                    self.error=Some("Copie embarquée indisponible sur cette connexion. Vérifie le récepteur ou utilise l’affectation Windows.".into());
                }
                self.preferred = false;
            }
            Ok(_) => self.error = Some("La commande sélectionnée a changé. Relis-la.".into()),
            Err(e) => self.error = Some(e),
        }
    }

    fn reset(&mut self) {
        self.state = None;
        self.review = None;
        self.storage = None;
        self.recovery = false;
        self.undo = false;
        self.physical = false;
        self.chooser = Chooser::default();
        self.confirmation = None;
        self.error = None;
        self.verified = false;
    }

    fn target(&self) -> Target {
        let device = if self.keyboard {
            Device::Keyboard
        } else {
            Device::Mouse
        };
        let id = if self.id == 0 {
            sources(device)[0].0
        } else {
            self.id
        };
        Target {
            device,
            id,
            shifted: self.shifted,
        }
    }

    fn tabs(&mut self, ui: &mut Ui, names: [&str; 2]) {
        let old = self.target();
        ui.horizontal_wrapped(|ui| {
            for d in Device::ALL {
                let selected = self.target().device == d;
                if visual::tab(ui, d.name(), selected).clicked() && !selected {
                    self.keyboard = d == Device::Keyboard;
                    self.preferred = false;
                    self.id = sources(d)[0].0;
                }
            }
            ui.separator();
            for shifted in [false, true] {
                if visual::tab(ui, layer(shifted), self.shifted == shifted).clicked() {
                    self.shifted = shifted;
                }
            }
            ui.label(hint(names[self.target().device as usize]));
            if !self.keyboard
                && ui
                    .link("Relevé des 10 boutons")
                    .on_hover_text("Comparer les réponses des deux couches. Lecture seule.")
                    .clicked()
            {
                self.read_report = true;
            }
        });
        if self.target() != old {
            self.reset();
        }
        if self.preferred {
            ui.horizontal_wrapped(|ui| {
                ui.label(hint(format!("Macro à copier   ·   {}", self.selected)));
                if ui.link("Annuler").clicked() {
                    self.preferred = false;
                }
            });
        }
    }

    fn select_target(
        &mut self,
        ui: &mut Ui,
        light: rustsynapse::Lighting,
        model: Model,
    ) -> Option<Request> {
        let old = self.target();
        if self.keyboard {
            self.keyboard_view(ui, model);
        } else {
            let ids = [5, 4, 9, 3, 10];
            let t = self.target();
            let pins = ids.map(|id| visual::Source {
                label: Target { id, ..t }.label().to_string(),
                detail: if id == t.id {
                    self.state.map_or_else(
                        || "Sélectionné".into(),
                        |state| state.action().description(),
                    )
                } else {
                    String::new()
                },
                active: id == t.id,
                enabled: true,
            });
            if let Some(i) = visual::diagram(ui, pins, light) {
                self.id = ids[i];
            }
        }
        let mut job = None;
        ui.horizontal_wrapped(|ui| {
            let t = self.target();
            self.id = t.id;
            ComboBox::from_id_salt(("physical-key", self.keyboard))
                .width(183.)
                .selected_text(t.label())
                .show_ui(ui, |ui| {
                    for &(id, name) in sources(t.device) {
                        ui.selectable_value(&mut self.id, id, name);
                    }
                });
            if old != self.target() {
                self.reset();
            }
            if self.keyboard {
                model.photo_button(ui);
            }
            let label = if self.pending {
                "Vérification…"
            } else if self.state.is_some() {
                "Relire"
            } else {
                "Lire l’affectation"
            };
            if btn(ui, label, self.state.is_none()).clicked() {
                job = Some(Request::Read(self.target()));
            }
        });
        if let Some(e) = &self.error {
            ui.colored_label(RED, e);
        } else if self.state.is_none() && self.keyboard {
            ui.label(hint(
                "Touches grisées protégées. Maintiens Fn pour activer Hypershift.",
            ));
        }
        job
    }

    fn keyboard_view(&mut self, ui: &mut Ui, model: Model) {
        let board = visual::keyboard_photo(ui, model, 956.);
        for key in crate::studio_ui::keyboard(false) {
            let bounds = board.key(&key);
            let id = keyboard_id(key.index);
            let response = ui.interact(
                bounds,
                ui.id().with(("onboard-key", key.index)),
                if id.is_some() {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            let active = id == Some(self.target().id);
            let (bg, fg) = if active {
                (ACCENT, ON_ACCENT)
            } else if id.is_none() {
                (BG, Color32::from_gray(115))
            } else if response.hovered() {
                (LINE, TEXT)
            } else {
                (FIELD, TEXT)
            };
            visual::key_face(ui, model, bounds, key.label, active, (bg, fg));
            if let Some(id) = id {
                if response.clicked() {
                    self.id = id;
                }
                let name = Target {
                    id,
                    ..self.target()
                }
                .label();
                response
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(name);
            } else {
                response.on_hover_text("Touche protégée");
            }
        }
    }

    fn show_state(
        &mut self,
        ui: &mut Ui,
        state: Snapshot,
        conflict: bool,
        rules: &[Rule],
    ) -> Option<Request> {
        let t = state.target();
        ui.horizontal_wrapped(|ui| {
            ui.label(title(
                format!(
                    "{} · {} · mémoire {}",
                    t.label(),
                    layer(t.shifted),
                    state.slot()
                ),
                17.,
            ));
            if self.verified {
                ui.colored_label(SUCCESS, "Écriture vérifiée sur les deux couches.");
            }
        });
        if !state.layers_verified() {
            ui.label(hint(format!(
                "Réponse reçue · {}",
                state.action().description()
            )));
        } else {
            ui.label(hint(format!(
                "{}   ·   Autre couche ({})  {}",
                state.action().description(),
                layer(!t.shifted),
                state.sibling().description()
            )));
        }
        if self.recovery {
            let mut job = None;
            if self.undo {
                ui.colored_label(
                    GOLD,
                    "Rétablir l’affectation précédente et retirer la macro créée par RustSynapse ?",
                );
                ui.horizontal(|ui| {
                    if btn(ui, "Annuler", false).clicked() {
                        self.undo = false;
                    }
                    if ui
                        .add_enabled_ui(!conflict, |ui| btn(ui, "Confirmer la restauration", true))
                        .inner
                        .clicked()
                    {
                        job = Some(Request::Restore(state));
                    }
                });
            } else if ui
                .add_enabled_ui(!conflict, |ui| btn(ui, "Restaurer avant la macro…", false))
                .inner
                .on_disabled_hover_text("Ferme Synapse avant la restauration.")
                .clicked()
            {
                self.undo = true;
            }
            return job;
        }
        if let Some(reason) = state.blocked_reason() {
            ui.colored_label(GOLD, format!("Lecture seule. {reason}"));
            return None;
        }
        if conflict {
            ui.colored_label(GOLD, "Ferme Razer Synapse pour modifier la mémoire.");
        }
        ui.add_space(6.);
        let mut job = None;
        if self.storage.is_some() && self.review.is_none() && self.confirmation.is_none() {
            ui.horizontal_wrapped(|ui| {
                if visual::tab(ui, "Action simple", !self.physical).clicked() {
                    self.physical = false;
                }
                if visual::tab(ui, "Macro embarquée", self.physical).clicked() {
                    self.physical = true;
                }
                if let Some(Ok(info)) = &self.storage {
                    let count = info.ids.len();
                    let suffix = if count > 1 { "s" } else { "" };
                    ui.label(hint(format!(
                        "{count} macro{suffix}    ·    {} Ko libres",
                        info.free / 1024
                    )))
                    .on_hover_text(if t.device == Device::Mouse {
                        format!(
                            "{} octets libres · {} recyclables · {} au total",
                            info.free, info.recyclable, info.total
                        )
                    } else {
                        format!("{} octets libres sur {}", info.free, info.total)
                    });
                }
            });
        }
        if self.physical {
            return self.macro_controls(ui, state, conflict, rules);
        }
        if let Some(next) = self.confirmation {
            ui.label(title(
                format!(
                    "{}   →   {}",
                    state.action().description(),
                    next.description()
                ),
                16.,
            ));
            ui.colored_label(
                GOLD,
                format!(
                    "Modifier durablement cette commande sur {} ?",
                    t.device.name()
                ),
            );
            ui.label(hint("Les deux couches seront sauvegardées sur ce PC puis relues. La modification reste active après fermeture."));
            ui.horizontal_wrapped(|ui| {
                if btn(ui, "Annuler", false).clicked() {
                    self.confirmation = None;
                }
                if ui
                    .add_enabled_ui(!conflict, |ui| btn(ui, "Confirmer l’écriture", true))
                    .inner
                    .clicked()
                {
                    job = Some(Request::Write(state, next));
                }
            });
        } else {
            let next = self.chooser.draw(ui, t);
            let changed = next.is_some_and(|a| a != state.action());
            ui.add_space(5.);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled_ui(changed && !conflict, |ui| btn(ui, "Écrire…", true))
                    .inner
                    .clicked()
                {
                    self.confirmation = next;
                }
                if let Some(saved) = state.original() {
                    if saved != state.action()
                        && ui
                            .add_enabled_ui(!conflict, |ui| btn(ui, "Restaurer l’original…", false))
                            .inner
                            .clicked()
                    {
                        self.confirmation = Some(saved);
                    }
                    ui.label(hint(format!(
                        "Original sur ce PC · {}",
                        saved.description()
                    )));
                } else {
                    ui.label(hint("L’original sera conservé sur ce PC avant l’écriture."));
                }
            });
        }
        job
    }

    fn macro_controls(
        &mut self,
        ui: &mut Ui,
        state: Snapshot,
        conflict: bool,
        rules: &[Rule],
    ) -> Option<Request> {
        match &self.storage {
            Some(Ok(_)) => {}
            Some(Err(e)) => {
                ui.colored_label(GOLD, e);
                return None;
            }
            None => return None,
        }
        let mut job = None;
        if let Some((name, steps)) = &self.review {
            if !rules
                .iter()
                .any(|r| r.name == *name && convert(r, rules).is_ok_and(|v| v == *steps))
            {
                self.review = None;
                ui.colored_label(GOLD, "La macro a changé. Vérifie la nouvelle séquence.");
                return None;
            }
            ui.label(title(
                format!("{}   →   {name}", state.action().description()),
                16.,
            ));
            let location = if state.target().device == Device::Mouse {
                "la souris"
            } else {
                "le clavier"
            };
            ui.colored_label(GOLD,format!("Copier cette macro dans {location} ? Elle fonctionnera aussi après fermeture de RustSynapse."));
            if state.pid() == 0x007d {
                let bytes = firmware::encode_for(Device::Mouse, steps)
                    .map(|p| p.len().div_ceil(256) * 256)
                    .unwrap_or_default();
                ui.label(hint(format!("Prévois environ {bytes} octets. La mémoire libérée à la suppression est classée comme recyclable par la souris.")));
            }
            ui.label(hint("Un appui lance une lecture. Conserve la sauvegarde locale pour rétablir la commande et retirer la copie."));
            let mut cancel = false;
            ui.horizontal(|ui| {
                cancel = btn(ui, "Annuler", false).clicked();
                if ui
                    .add_enabled_ui(!conflict, |ui| btn(ui, "Confirmer l’écriture", true))
                    .inner
                    .clicked()
                {
                    job = Some(Request::Install(state, steps.clone()));
                }
            });
            if cancel {
                self.review = None;
            }
            return job;
        }
        let mut choices = rules.iter().filter(|r| !r.draft());
        let Some(first) = choices.clone().next() else {
            ui.label(hint(
                "Crée une macro avec des frappes, des délais ou des clics. Choisis ensuite Options pour l’affecter.",
            ));
            if ui.link("Ouvrir les macros").clicked() {
                self.open_library = true;
            }
            return None;
        };
        if !choices.clone().any(|r| r.name == self.selected) {
            self.selected.clone_from(&first.name);
        }
        ui.horizontal_wrapped(|ui| {
            ComboBox::from_id_salt("physical-macro")
                .width(245.)
                .truncate()
                .selected_text(&self.selected)
                .show_ui(ui, |ui| {
                    for r in choices.by_ref() {
                        ui.selectable_value(&mut self.selected, r.name.clone(), &r.name);
                    }
                });
            if let Some(rule) = rules.iter().find(|r| r.name == self.selected) {
                match convert(rule, rules).and_then(|steps| {
                    firmware::encode_for(state.target().device, &steps).map(|_| steps)
                }) {
                    Ok(steps) => {
                        ui.label(hint(format!(
                            "{} événements  ·  AZERTY  ·  une lecture",
                            steps.len()
                        )));
                        if ui
                            .add_enabled_ui(!conflict, |ui| {
                                btn(
                                    ui,
                                    if state.target().device == Device::Mouse {
                                        "Copier dans la souris…"
                                    } else {
                                        "Copier dans le clavier…"
                                    },
                                    true,
                                )
                            })
                            .inner
                            .clicked()
                        {
                            self.review = Some((rule.name.clone(), steps));
                        }
                    }
                    Err(e) => {
                        ui.colored_label(GOLD, e);
                    }
                }
            }
        });
        job
    }

    fn draw(
        &mut self,
        ui: &mut Ui,
        conflict: bool,
        light: rustsynapse::Lighting,
        names: [&str; 2],
        model: Model,
        rules: &[Rule],
    ) -> Option<Request> {
        self.tabs(ui, names);
        let mut job = None;
        let column = |ui: &mut Ui, ed: &mut Self, height: f32, job: &mut Option<Request>| {
            if ed.keyboard && ed.state.is_none() {
                return;
            }
            panel().inner_margin(Margin::same(16)).show(ui,|ui|{
                ui.set_width(ui.available_width());
                ui.set_min_height((height-34.).max(0.));
                ui.label(cap("02   AFFECTATION"));
                if let Some(state) = ed.state {
                    if job.is_none() && !ed.pending {
                        *job = ed.show_state(ui, state, conflict, rules);
                    }
                } else if !ed.pending {
                    let t = ed.target();
                    ui.label(title(format!("{}   ·   {}", t.label(), layer(t.shifted)), 18.));
                    ui.add_space(5.);
                    ui.label("Choisis un bouton, puis clique sur « Lire l’affectation » pour voir ce qu’il fait sur les deux couches.");
                    ui.add_space(6.);
                    ui.label(hint("Tu pourras lui attribuer une touche, une action ou une macro. Une confirmation sera demandée avant l’écriture."));
                    if t.shifted {
                        ui.add_space(12.);
                        ui.label(hint("Pour utiliser Hypershift, affecte d’abord un bouton à maintenir sur la couche Standard."));
                    }
                }
                if ed.pending {
                    ui.horizontal_wrapped(|ui|{
                        ui.spinner();
                        ui.label("Vérification en cours…");
                    });
                    ui.label(hint(if ed.keyboard { "Garde le clavier connecté." } else { "Garde la souris éveillée et le récepteur connecté." }));
                }
            });
        };
        let draw_source = |ui: &mut Ui, ed: &mut Self, job: &mut Option<Request>| {
            panel()
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(cap("01   COMMANDE"));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let t=ed.target();
                            if (ed.keyboard || matches!(t.id, 3..=5 | 9 | 10))
                                && ui.link("Configurer sous Windows")
                                    .on_hover_text("Ouvrir cette commande dans le profil sans modifier l’appareil.")
                                    .clicked()
                            {
                                ed.use_windows = Some(t);
                            }
                        });
                    });
                    *job = ed.select_target(ui, light,model);
                })
                .response
                .rect
                .height()
        };
        if !self.keyboard && ui.available_width() >= 886. {
            ui.columns(2, |cols| {
                let height = draw_source(&mut cols[0], self, &mut job);
                column(&mut cols[1], self, height, &mut job);
            });
        } else {
            draw_source(ui, self, &mut job);
            ui.add_space(7.);
            column(ui, self, 0., &mut job);
        }
        ui.add_space(5.);
        ui.label(hint(
            "La mémoire reste active sans RustSynapse. Les affectations Windows restent sur ce PC.",
        ));
        job
    }
}

impl Control {
    pub fn onboard_page(&mut self, ui: &mut Ui) {
        if let Some(report) = self.onboard.mouse_report.take() {
            self.mouse_report_page(ui, report);
            return;
        }
        let conflict = self.synapse();
        let light = self.config.current().settings(Device::Mouse).lighting;
        let names = Device::ALL.map(|device| self.device_name(device));
        let model = Model::for_pid(self.photo_pid(Some(Device::Keyboard)));
        let request = ui
            .add_enabled_ui(!self.waiting && !self.onboard.pending, |ui| {
                self.onboard
                    .draw(ui, conflict, light, names, model, &self.config.rules)
            })
            .inner;
        if std::mem::take(&mut self.onboard.open_library) {
            self.page = crate::Page::Macros;
        } else if let Some(target) = self.onboard.use_windows.take() {
            self.windows_source(target);
        } else if std::mem::take(&mut self.onboard.read_report) {
            self.request_mouse_report();
        } else if let Some(request) = request {
            if !matches!(request, Request::Read(..)) {
                self.stop_auto();
            }
            self.waiting = self.send(Job::Onboard(request));
            self.onboard.pending = self.waiting;
            self.onboard.confirmation = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn iso_view_matches_every_physical_selector_except_the_two_extra_controls() {
        let keys = crate::studio_ui::keyboard(false);
        let visible = keys
            .iter()
            .filter_map(|k| keyboard_id(k.index))
            .collect::<Vec<_>>();
        let supported = sources(Device::Keyboard);
        assert_eq!(visible.len() + 2, supported.len());
        for &(id, _) in supported {
            assert_eq!(visible.contains(&id), !matches!(id, 200 | 205));
        }
        for k in keys {
            if matches!(
                k.label,
                "Fn" | "Win"
                    | "Ctrl"
                    | "Alt"
                    | "Maj"
                    | "F9"
                    | "F10"
                    | "F11"
                    | "F12"
                    | "Menu"
                    | "Éch"
                    | "Tab"
            ) {
                assert_eq!(keyboard_id(k.index), None);
            }
        }
    }
}
