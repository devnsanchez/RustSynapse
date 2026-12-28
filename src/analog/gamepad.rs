use super::*;
use rustsynapse::hardware::analog::joystick::State;

#[derive(Default)]
pub(super) struct Gamepad {
    state: Option<State>,
    confirm: Option<bool>,
    error: Option<String>,
    verified: bool,
}

// Official Huntsman V3 Pro guide, PDF page 11, table of on-board profiles.
// https://dl.razerzone.com/master-guides/RazerSynapse3/HUNTSMANV3PRO-00000678-fr.pdf#page=11
// These labels do not invoke key events or select a profile.
fn physical_profiles(ui: &mut Ui) {
    ui.label(cap("RACCOURCIS DU HUNTSMAN V3 PRO"));
    ui.label(hint("Note le raccourci de ton profil actuel avant de changer de profil. Réutilise-le ensuite pour le retrouver."));
    let profiles = [
        (
            "Fn + Suppr",
            "Bleu",
            Color32::from_rgb(118, 179, 255),
            "Stick gauche · ZQSD sur AZERTY",
        ),
        (
            "Fn + Fin",
            "Jaune",
            GOLD,
            "Course · accélérer, tourner et freiner",
        ),
        (
            "Fn + Début",
            "Vert",
            Color32::from_rgb(101, 223, 136),
            "Saisie d’usine · répète pour revenir au profil précédent",
        ),
        ("Fn + Inser", "Blanc", TEXT, "Dernier profil Synapse"),
        ("Fn + Page ↑", "Rouge", RED, "FPS et Rapid Trigger"),
        (
            "Fn + Page ↓",
            "Cyan",
            Color32::from_rgb(89, 219, 236),
            "Haute sensibilité",
        ),
    ];
    Grid::new("huntsman-physical-profiles")
        .num_columns(3)
        .spacing(vec2(16., 4.))
        .show(ui, |ui| {
            for (shortcut, color, rgb, description) in profiles {
                ui.label(title(shortcut, 14.));
                ui.colored_label(rgb, color);
                ui.label(hint(description));
                ui.end_row();
            }
        });
    ui.label(hint("Certains profils ont pu être personnalisés. Ces raccourcis changent le profil du clavier. Le profil de RustSynapse reste inchangé."));
    ui.colored_label(
        GOLD,
        "Selon le guide Razer, les fonctions manette de ces profils nécessitent Synapse installé.",
    );
    ui.label(hint("Guide Razer Huntsman V3 Pro · page 11 du PDF"));
}

impl Gamepad {
    pub(super) fn receive(&mut self, reply: Result<State, String>, writing: bool) {
        self.confirm = None;
        self.verified = writing && reply.is_ok();
        match reply {
            Ok(mode) => {
                self.state = Some(mode);
                self.error = None;
            }
            Err(e) => {
                self.state = None;
                self.error = Some(e);
            }
        }
    }

    pub(super) fn draw(&mut self, ui: &mut Ui, conflict: bool) -> Option<Request> {
        ui.collapsing(
            title("Profils physiques et commande manette du clavier", 16.),
            |ui| self.content(ui, conflict),
        )
        .body_returned
        .flatten()
    }
    fn content(&mut self, ui: &mut Ui, conflict: bool) -> Option<Request> {
        let mut action = None;
        if let Some(error) = &self.error {
            if error == "Commande non prise en charge par ce micrologiciel." {
                ui.colored_label(
                    GOLD,
                    "Le clavier refuse la commande directe. Les doubles actions par maintien restent disponibles.",
                );
            } else {
                ui.colored_label(RED, error);
            }
        }
        let Some(state) = self.state else {
            physical_profiles(ui);
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                let text = if self.error.is_some() {
                    "Relire le mode manette"
                } else {
                    "Lire le mode manette"
                };
                if ui.link(text).clicked() {
                    action = Some(Request::ModeRead);
                }
                ui.label(hint("Vérifie si le clavier accepte le contrôle direct."));
            });
            return action;
        };
        if self.confirm.is_none() {
            ui.horizontal_wrapped(|ui| {
                ui.label(hint(format!(
                    "Mémoire {}   ·   {}",
                    state.slot,
                    if state.enabled {
                        "Manette activée"
                    } else {
                        "Manette désactivée"
                    }
                )));
                if ui.link("Relire le mode").clicked() {
                    action = Some(Request::ModeRead);
                }
                if self.verified {
                    ui.colored_label(SUCCESS, "Mode vérifié.");
                }
            });
        }
        if conflict {
            ui.colored_label(GOLD, "Ferme Razer Synapse avant de modifier le mode.");
        }
        if let Some(next) = self.confirm {
            ui.label(title(
                if next {
                    "Activer les signaux de manette ?"
                } else {
                    "Couper les signaux de manette ?"
                },
                16.,
            ));
            ui.colored_label(GOLD,"Ce mode peut rester actif après fermeture. Une touche attribuée à une manette peut cesser de saisir du texte.");
            ui.label(hint("Le mode initial est sauvegardé sur ce PC. Garde la souris disponible pour revenir ici et le restaurer."));
            ui.horizontal_wrapped(|ui| {
                if btn(ui, "Annuler", false).clicked() {
                    self.confirm = None;
                }
                if ui
                    .add_enabled_ui(!conflict, |ui| btn(ui, "Confirmer le mode", true))
                    .inner
                    .clicked()
                {
                    self.confirm = None;
                    action = Some(Request::ModeChange(state, next));
                }
            });
        } else {
            ui.label(hint(
                "Active ou coupe les signaux de manette sans modifier les affectations.",
            ));
            let target = !state.enabled;
            let caption = match (state.original == Some(target), target) {
                (true, true) => "Restaurer le mode initial · Activer…",
                (true, false) => "Restaurer le mode initial · Désactiver…",
                (false, true) => "Activer la manette…",
                (false, false) => "Désactiver la manette…",
            };
            if ui
                .add_enabled_ui(!conflict, |ui| btn(ui, caption, false))
                .inner
                .clicked()
            {
                self.confirm = Some(target);
            }
            ui.separator();
            physical_profiles(ui);
        }
        action
    }
}
