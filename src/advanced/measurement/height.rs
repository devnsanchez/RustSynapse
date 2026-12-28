//! A spacer test observes horizontal motion only. Silence at a given height
//! is ambiguous, including loss of radio connectivity or a missed pass.
use super::*;

#[derive(Default)]
pub(super) struct Height {
    pub(super) spacing: f64,
    reference: Option<f64>,
    raised: Option<f64>,
    returned: Option<f64>,
    confirmed_pass: bool,
}

impl Height {
    pub(super) fn new(spacing: f64) -> Self {
        Self {
            spacing,
            ..Self::default()
        }
    }

    pub(super) fn setup(&mut self, ui: &mut Ui) {
        ui.label("Épaisseur des cales");
        ui.add(
            DragValue::new(&mut self.spacing)
                .range(0.1..=5.)
                .speed(0.1)
                .fixed_decimals(1)
                .suffix(" mm"),
        );
    }

    pub(super) fn next_on_spacers(&self) -> bool {
        self.reference.is_some() && self.raised.is_none()
    }

    pub(super) fn complete(&self) -> bool {
        self.returned.is_some()
    }

    pub(super) fn observation(&self) -> &'static str {
        match (self.raised, self.returned) {
            (None, _) => "pending",
            (Some(0.), None) => "inconclusive",
            (Some(0.), Some(_)) if self.confirmed_pass => "no_motion_between_flat_controls",
            (Some(0.), Some(_)) => "inconclusive",
            (Some(_), _) => "motion_detected",
        }
    }

    pub(super) fn status(&self) -> Value {
        json!({
            "spacer_mm": self.spacing,
            "flat_counts": self.reference,
            "raised_counts": self.raised,
            "return_counts": self.returned,
            "next_pass": if self.complete() { None } else if self.raised.is_some() { Some("return") } else if self.reference.is_some() { Some("spacers") } else { Some("flat") },
            "observation": self.observation(),
            "lift_threshold_mm": null,
        })
    }

    pub(super) fn record(
        &mut self,
        travel: &Travel,
        mm: u16,
        dpi: [u16; 2],
    ) -> Result<(), &'static str> {
        // A completely silent pass is meaningful only between two valid
        // controls. Vertical-only movement is not a silent pass.
        if self.next_on_spacers() && travel.path == [0., 0.] {
            self.raised = Some(0.);
            return Ok(());
        }
        let count = travel.straight_counts(0, dpi)?;
        let Some(reference) = self.reference else {
            travel.measured(0, mm, dpi)?;
            self.reference = Some(count);
            return Ok(());
        };
        if self.raised.is_none() {
            if count > 1.3 * reference {
                return Err(
                    "Le passage sur cales dépasse la référence de plus de 30 %. Vérifie les repères.",
                );
            }
            self.raised = Some(count);
        } else {
            if !(0.8..=1.2).contains(&(count / reference)) {
                return Err(
                    "Retour à plat trop différent de la référence. Vérifie que la souris est réveillée et refais le test.",
                );
            }
            self.returned = Some(count);
        }
        Ok(())
    }

    /// Returns true only on an explicit request for the next physical pass.
    pub(super) fn review(&mut self, ui: &mut Ui, mm: u16, ready: bool) -> bool {
        let reference = self.reference.unwrap_or_default();
        let Some(raised) = self.raised else {
            ui.label(title("2    /    Passage sur cales", 20.));
            ui.label(format!("Prépare deux bandes rigides de {:.1} mm d’épaisseur. Place-les parallèlement au trajet, sous les patins avant et arrière. Laisse le capteur au-dessus du tapis, à découvert.", self.spacing));
            ui.label(format!("Clique avant de poser la souris sur les bandes. Tu auras 8 secondes pour la placer. Au signal vert, refais les {mm} mm, même si le pointeur reste immobile."));
            ui.label(hint(
                "Après le passage, repose la souris à plat pour reprendre la main.",
            ));
            ui.add_space(10.);
            return ui
                .add_enabled_ui(ready, |ui| btn(ui, "Tester sur les cales", true))
                .inner
                .clicked();
        };
        ui.label(title(format!("Cales de {:.1} mm", self.spacing), 20.));
        ui.label(format!("{reference:.0} unités à plat    /    {raised:.0} sur cales    /    {:.1} % du déplacement initial", 100. * raised / reference));
        if raised > 0. {
            ui.label("Le capteur a transmis du mouvement sur les cales. La mesure ne garantit pas un suivi continu.");
        } else if self.returned.is_some() && self.confirmed_pass {
            ui.label("La souris a répondu à plat avant et après le passage. Aucun mouvement reçu sur cales pendant cet essai.");
        } else {
            ui.colored_label(GOLD, "Aucun mouvement reçu sur cales. Sans vérification à plat, une mise en veille reste possible.");
        }
        ui.label(hint("Ce test compare des mouvements. Il ne donne pas la hauteur exacte de décrochage ou de reprise."));
        ui.add_space(10.);
        if let Some(returned) = self.returned {
            ui.label(format!("Retour à plat confirmé · {returned:.0} unités."));
            return false;
        }
        ui.label(format!("Retire les cales et refais le même trajet de {mm} mm à plat pour vérifier que la souris répond toujours."));
        if raised == 0. {
            ui.checkbox(
                &mut self.confirmed_pass,
                "J’ai fait le passage complet sur les cales pendant le signal vert.",
            );
        }
        ui.add_enabled_ui(ready && (raised != 0. || self.confirmed_pass), |ui| {
            btn(ui, "Vérifier le retour à plat", true)
        })
        .inner
        .clicked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DPI: [u16; 2] = [800, 1600];
    fn pass(x: f64) -> Travel {
        let mut travel = Travel::default();
        travel.add((x, 0.));
        travel
    }

    #[test]
    fn silence_requires_two_consistent_flat_controls_and_a_confirmed_pass() {
        let mut h = Height::default();
        assert!(h.record(&pass(0.), 127, DPI).is_err());
        h.record(&pass(4000.), 127, DPI).unwrap();
        h.record(&pass(0.), 127, DPI).unwrap();
        assert_eq!(h.observation(), "inconclusive");
        assert!(h.record(&pass(2800.), 127, DPI).is_err());
        h.record(&pass(4050.), 127, DPI).unwrap();
        assert_eq!(h.observation(), "inconclusive");
        h.confirmed_pass = true;
        assert_eq!(h.observation(), "no_motion_between_flat_controls");
        assert!(h.status()["lift_threshold_mm"].is_null());
    }

    #[test]
    fn no_motion_is_distinct_from_partial_motion_and_wrong_axis() {
        let mut h = Height::default();
        h.record(&pass(4000.), 127, DPI).unwrap();
        let mut vertical = Travel::default();
        vertical.add((0., 5000.));
        assert!(h.record(&vertical, 127, DPI).is_err());
        h.record(&pass(200.), 127, DPI).unwrap();
        assert_eq!(h.observation(), "motion_detected");
        assert!(h.status()["return_counts"].is_null());
    }
}
