//! Measure sensor counts over a known physical distance. Only an explicit,
//! focused session consumes relative motion. No pointer coordinates or history.
mod height;

use crate::{Control, Page, devices::Section, theme::*};
use egui::{DragValue, Key, ProgressBar, Ui};
use height::Height;
use rustsynapse::{Device, Settings};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use winit::event::DeviceId;

const PREPARE: Duration = Duration::from_secs(3);
const RECORD: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, PartialEq, Eq)]
struct Source {
    profile: usize,
    pid: u16,
    dpi: [u16; 2],
}

#[derive(Default)]
struct Travel {
    net: [f64; 2],
    path: [f64; 2],
}

#[derive(Debug, Clone, Copy)]
struct Estimate {
    measured: f64,
    error_percent: f64,
    suggested: u16,
}

impl Travel {
    fn add(&mut self, (x, y): (f64, f64)) {
        for (i, delta) in [x, y].into_iter().enumerate() {
            self.net[i] += delta;
            self.path[i] += delta.abs();
        }
    }

    fn straight_counts(&self, axis: usize, dpi: [u16; 2]) -> Result<f64, &'static str> {
        let target = f64::from(dpi[axis]);
        let net = self.net[axis].abs();
        if net < 1. {
            return Err(
                "Aucun déplacement détecté sur cet axe. Vérifie la souris et le sens choisi.",
            );
        }
        // Compare both axes in inches, even when X and Y have different DPI.
        if net < 0.8 * self.path[axis]
            || self.path[1 - axis] / f64::from(dpi[1 - axis]) > 0.20 * net / target
        {
            return Err(
                "Mouvement en diagonale ou aller-retour. Fais un seul passage en ligne droite.",
            );
        }
        Ok(net)
    }

    fn measured(&self, axis: usize, mm: u16, dpi: [u16; 2]) -> Result<f64, &'static str> {
        let target = f64::from(dpi[axis]);
        let measured = self.straight_counts(axis, dpi)? * 25.4 / f64::from(mm);
        let ratio = measured / target;
        if !(0.7..=1.3).contains(&ratio) {
            return Err(
                "Écart supérieur à 30 %. Vérifie les repères et attends le signal vert avant de partir.",
            );
        }
        Ok(measured)
    }

    fn evaluate(&self, axis: usize, mm: u16, dpi: [u16; 2]) -> Result<Estimate, &'static str> {
        let target = f64::from(dpi[axis]);
        let measured = self.measured(axis, mm, dpi)?;
        let ratio = measured / target;
        // The DeathAdder accepts 50-DPI steps. Correct by the observed ratio
        // to target the sensitivity read from the mouse, never an unsaved draft.
        let suggested = ((target / ratio / 50.).round() * 50.) as u16;
        if !(100..=20_000).contains(&suggested) {
            return Err("La correction nécessaire dépasse la plage de 100 à 20 000 DPI.");
        }
        Ok(Estimate {
            measured,
            error_percent: (ratio - 1.) * 100.,
            suggested,
        })
    }
}

#[derive(Clone, Copy)]
enum Phase {
    Ready,
    Before,
    Countdown(Instant),
    Moving(Instant),
    After,
    Comparison,
    Finished(Result<Estimate, &'static str>),
}

struct Session {
    source: Source,
    axis: usize,
    mm: u16,
    phase: Phase,
    height: Option<Height>,
    device: Option<DeviceId>,
    travel: Travel,
}

impl Session {
    fn new(source: Source, axis: &str, mm: u16) -> Result<Self, String> {
        let axis = match axis {
            "x" => 0,
            "y" => 1,
            _ => return Err("Choisis un axe, x ou y.".into()),
        };
        if !(50..=300).contains(&mm) {
            return Err("Choisis une distance de 50 à 300 mm.".into());
        }
        Ok(Self {
            source,
            axis,
            mm,
            phase: Phase::Ready,
            height: None,
            device: None,
            travel: Travel::default(),
        })
    }

    fn target(&self) -> u16 {
        self.source.dpi[self.axis]
    }

    fn preparation(&self) -> Duration {
        if self.height.as_ref().is_some_and(Height::next_on_spacers) {
            Duration::from_secs(8)
        } else {
            PREPARE
        }
    }

    fn finish_pass(&mut self) {
        self.phase = if let Some(h) = &mut self.height {
            match h.record(&self.travel, self.mm, self.source.dpi) {
                Ok(()) => Phase::Comparison,
                Err(e) => Phase::Finished(Err(e)),
            }
        } else {
            Phase::Finished(self.travel.evaluate(self.axis, self.mm, self.source.dpi))
        };
    }

    fn finished(&self) -> bool {
        matches!(self.phase, Phase::Finished(_))
            || self.height.as_ref().is_some_and(Height::complete)
    }

    fn status(&self) -> Value {
        let (phase, deadline) = match self.phase {
            Phase::Ready => ("ready", None),
            Phase::Before => ("checking", None),
            Phase::Countdown(end) => ("countdown", Some(end)),
            Phase::Moving(end) => ("measuring", Some(end)),
            Phase::After => ("verifying", None),
            Phase::Comparison if self.finished() => ("completed", None),
            Phase::Comparison => ("comparison", None),
            Phase::Finished(Ok(_)) => ("completed", None),
            Phase::Finished(Err(_)) => ("rejected", None),
        };
        let axis = ["x", "y"][self.axis];
        let mut v = json!({
            "phase":phase, "source":format!("1532:{:04X}", self.source.pid),
            "mode": if self.height.is_some() { "height" } else { "dpi" },
            "axis":axis, "distance_mm":self.mm, "configured_dpi":self.target(),
            "remaining_ms":deadline.map(|end| end.saturating_duration_since(Instant::now()).as_millis() as u64),
            "counts":self.travel.net[self.axis].abs() as u64
        });
        if let Some(h) = &self.height {
            v["height"] = h.status();
        }
        match self.phase {
            Phase::Finished(Ok(e)) => {
                v["measured_dpi"] = json!(e.measured.round() as u32);
                v["error_percent"] = json!((e.error_percent * 10.).round() / 10.);
                v["suggested_dpi"] = json!(e.suggested);
            }
            Phase::Finished(Err(reason)) => v["error"] = json!(reason),
            _ => {}
        }
        v
    }
}

#[derive(Default)]
pub(crate) struct Measurement(Option<Session>);

impl Measurement {
    pub(crate) fn visible(&self) -> bool {
        self.0.is_some()
    }

    pub(crate) fn active(&self) -> bool {
        self.0.as_ref().is_some_and(|s| !s.finished())
    }

    pub(crate) fn status(&self) -> Value {
        self.0
            .as_ref()
            .map_or_else(|| json!({"phase":"idle"}), Session::status)
    }

    pub(crate) fn cancel(&mut self) {
        self.0 = None;
    }

    pub(crate) fn lost_focus(&mut self) {
        if self.0.as_ref().is_some_and(|s| {
            matches!(
                s.phase,
                Phase::Before | Phase::Countdown(_) | Phase::Moving(_) | Phase::After
            )
        }) {
            self.cancel();
        }
    }

    pub(crate) fn disconnected(&mut self, device: DeviceId) {
        if self.0.as_ref().is_some_and(|s| s.device == Some(device)) {
            self.cancel();
        }
    }

    pub(crate) fn collecting(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|s| matches!(s.phase, Phase::Moving(_)))
    }

    pub(crate) fn motion(
        &mut self,
        device: DeviceId,
        product: impl FnOnce() -> Option<u16>,
        delta: (f64, f64),
    ) {
        let Some(s) = &mut self.0 else { return };
        if !matches!(s.phase, Phase::Moving(end) if Instant::now() < end) {
            return;
        }
        // Resolve VID/PID on first motion only. Never combine two devices,
        // even if another mouse has the same product ID.
        if let Some(first) = s.device {
            if first != device {
                return;
            }
        } else if product() == Some(s.source.pid) {
            s.device = Some(device);
        } else {
            return;
        }
        s.travel.add(delta);
    }
}

fn edit_axis(draft: &mut Settings, axis: usize, dpi: u16) {
    let mut xy = [draft.dpi, draft.y()];
    xy[axis] = dpi;
    draft.dpi = xy[0];
    draft.dpi_y = (xy[0] != xy[1]).then_some(xy[1]);
}

impl Control {
    fn measurement_source(&self) -> Option<Source> {
        let r = self.reading(Device::Mouse)?;
        let dpi = [r.dpi?, r.dpi_y?];
        (matches!(r.pid, 0x007c | 0x007d) && dpi.iter().all(|v| (100..=20_000).contains(v)))
            .then_some(Source {
                profile: self.config.selected,
                pid: r.pid,
                dpi,
            })
    }

    pub(crate) fn start_measurement(&mut self, axis: &str, millimetres: u16) -> Result<(), String> {
        if self.waiting
            || self.trial.active()
            || self.live.active()
            || self.measurement.active()
            || self.dialog.is_some()
        {
            return Err("Termine l’opération en cours avant de mesurer la sensibilité.".into());
        }
        let source = self
            .measurement_source()
            .ok_or("Réveille la DeathAdder V2 Pro puis actualise les DPI de la souris.")?;
        self.measurement.0 = Some(Session::new(source, axis, millimetres)?);
        self.page = Page::Device(Device::Mouse);
        self.section = Section::Performance;
        Ok(())
    }

    pub(crate) fn check_measurement_context(&mut self) {
        let Some(s) = &self.measurement.0 else { return };
        if self.page != Page::Device(Device::Mouse)
            || self.section != Section::Performance
            || self.dialog.is_some()
            || self.trial.active()
            || self.live.active()
        {
            self.measurement.cancel();
        } else if self.measurement_source() != Some(s.source) {
            self.measurement.cancel();
            self.notice = Some(Err(
                "Mesure annulée. La souris, le profil ou les DPI ont changé.".into(),
            ));
        }
    }

    pub(crate) fn measurement_page(&mut self, ui: &mut Ui) {
        self.check_measurement_context();
        let Some(s) = &mut self.measurement.0 else {
            return;
        };
        let now = Instant::now();
        let mut scan = false;
        let mut close = ui.input(|i| i.key_pressed(Key::Escape));
        let mut apply = None;
        match s.phase {
            Phase::Before if !self.waiting => s.phase = Phase::Countdown(now + s.preparation()),
            Phase::Countdown(end) if now >= end => s.phase = Phase::Moving(now + RECORD),
            Phase::Moving(end) if now >= end && !self.waiting => {
                s.phase = Phase::After;
                scan = true;
            }
            Phase::After if !self.waiting => {
                s.finish_pass();
            }
            _ => {}
        }
        ui.horizontal(|ui| {
            crate::product::thumbnail(ui, Some(s.source.pid), egui::vec2(27., 42.));
            ui.label(title("Mesures sur le tapis", 23.));
        });
        if matches!(s.phase, Phase::Ready) {
            ui.horizontal_wrapped(|ui| {
                if choice(ui, "Sensibilité réelle", s.height.is_none(), 160.).clicked() {
                    s.height = None;
                }
                if choice(ui, "Suivi en hauteur", s.height.is_some(), 160.).clicked()
                    && s.height.is_none()
                {
                    s.axis = 0;
                    s.height = Some(Height::new(1.));
                }
            });
        }
        ui.label(hint(if s.height.is_some() {
            "Compare le suivi à plat et sur deux cales de même épaisseur. Aucun réglage de la souris ne change."
        } else {
            "Estime les DPI réels. La hauteur de décrochage et la reprise du suivi restent inchangées."
        }));
        ui.add_space(12.);
        panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            if matches!(s.phase, Phase::Ready) {
                ui.horizontal_wrapped(|ui| {
                    if let Some(h) = &mut s.height {
                        h.setup(ui);
                    } else {
                        for (axis, label) in ["Horizontal · X", "Vertical · Y"].into_iter().enumerate() {
                            if choice(ui, label, s.axis == axis, 130.).clicked() {
                                s.axis = axis;
                            }
                        }
                    }
                    ui.add_space(15.);
                    ui.label("Distance");
                    ui.add(DragValue::new(&mut s.mm).range(50..=300).suffix(" mm"));
                });
            }
            let axis = ["X", "Y"][s.axis];
            let ready = !self.waiting && ui.input(|i|i.focused);
            let mut retry = false;
            ui.add_space(10.);
            ui.label(cap(&format!("DEATHADDER V2 PRO    /    AXE {axis}    /    {} DPI LUS    /    {} MM", s.target(), s.mm)));
            ui.add_space(10.);
            match s.phase {
                Phase::Ready => {
                    if s.height.is_some() {
                        ui.label(title("1    /    Passage à plat", 20.));
                        ui.label(format!("Sans cales, place deux repères à {} mm l’un de l’autre pour un trajet horizontal.", s.mm));
                    } else {
                        ui.label(format!("Place deux repères à {} mm l’un de l’autre. Garde la souris dans le même sens.", s.mm));
                    }
                    ui.label("Au signal vert, va du premier repère au second en ligne droite, sans lever la souris. Reste ensuite immobile.");
                    ui.label(hint("Continue même si le pointeur atteint le bord de l’écran. Garde cette fenêtre active."));
                    ui.add_space(12.);
                    if ui.add_enabled_ui(ready, |ui| btn(ui, "Lancer la mesure", true)).inner.clicked() {
                        s.phase = Phase::Before;
                        scan = true;
                    }
                }
                Phase::Before | Phase::After => {
                    ui.spinner();
                    ui.label("Vérification des DPI de la souris…");
                }
                Phase::Countdown(end) | Phase::Moving(end) => {
                    let remaining = end.saturating_duration_since(now).as_secs_f32();
                    let moving = matches!(s.phase, Phase::Moving(_));
                    let (message, duration, color) = if moving {
                        (format!("Va jusqu’au second repère puis reste immobile · {:.0} s", remaining.ceil()), RECORD, ACCENT)
                    } else {
                        (format!("Place la souris au premier repère · {:.0} s", remaining.ceil()), s.preparation(), GOLD)
                    };
                    ui.label(title(message, 20.).color(color));
                    ui.add(ProgressBar::new(1. - remaining / duration.as_secs_f32()).fill(color));
                    ui.ctx().request_repaint_after(Duration::from_millis(40));
                }
                Phase::Comparison => {
                    if let Some(h) = &mut s.height && h.review(ui, s.mm, ready) {
                        s.phase = Phase::Before;
                        s.travel = Travel::default();
                        scan = true;
                    }
                    ui.add_space(8.);
                    retry = ui.link("Reprendre depuis le début").clicked();
                }
                Phase::Finished(result) => {
                    match result {
                        Ok(e) => {
                            ui.label(title(format!("{:.0} DPI mesurés    /    {:+.1} %", e.measured, e.error_percent), 22.).color(ACCENT));
                            if e.suggested == s.target() {
                                ui.label("La valeur lue est déjà la plus proche au pas de 50 DPI.");
                            } else {
                                ui.label(format!("Pour viser {} DPI réels, essaie {} DPI sur l’axe {axis}. Refais une mesure pour confirmer l’écart.", s.target(), e.suggested));
                                ui.label(hint("Seul le brouillon de l’axe choisi changera. L’envoi à la souris se fait ensuite dans Performances."));
                                if btn(ui, &format!("Reporter {} DPI sur {axis}", e.suggested), true).clicked() {
                                    apply = Some((s.axis, e.suggested));
                                }
                            }
                        }
                        Err(reason) => { ui.colored_label(GOLD, reason); }
                    }
                    ui.add_space(8.);
                    retry = ui.link("Refaire une mesure").clicked();
                }
            }
            if retry {
                s.phase = Phase::Ready;
                s.device = None;
                s.travel = Travel::default();
                if let Some(h) = &mut s.height { *h = Height::new(h.spacing); }
            }
            ui.add_space(14.);
            close |= ui.link(hint(if matches!(s.phase, Phase::Ready | Phase::Finished(_) | Phase::Comparison) {
                "Retour aux performances"
            } else {
                "Annuler la mesure"
            })).clicked();
        });
        if close {
            self.measurement.cancel();
        } else if let Some((axis, value)) = apply {
            edit_axis(
                &mut self.config.current_mut().devices[Device::Mouse as usize],
                axis,
                value,
            );
            self.measurement.cancel();
            self.notice = Some(Ok(
                "Valeur reportée dans le profil. Aucun réglage envoyé à la souris.".into(),
            ));
        } else if scan {
            self.waiting = self.send(crate::Job::Scan);
            if !self.waiting {
                self.measurement.cancel();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: Source = Source {
        profile: 1,
        pid: 0x007d,
        dpi: [800, 1600],
    };

    #[test]
    fn calibration_corrects_each_axis_in_both_directions() {
        let mut t = Travel::default();
        t.add((-3600., 50.));
        let e = t.evaluate(0, 127, SOURCE.dpi).unwrap();
        assert_eq!(e.measured, 720.);
        assert_eq!(e.suggested, 900);
        let mut t = Travel::default();
        t.add((0., 8800.));
        assert_eq!(t.evaluate(1, 127, SOURCE.dpi).unwrap().suggested, 1450);
        let mut t = Travel::default();
        t.add((200_000., 0.));
        assert_eq!(t.evaluate(0, 254, [20000, 800]).unwrap().suggested, 20000);
    }

    #[test]
    fn rejects_bad_distance_stationary_diagonal_backtracking_and_unlikely_counts() {
        assert!(Session::new(SOURCE, "z", 100).is_err());
        assert!(Session::new(SOURCE, "x", 301).is_err());
        assert!(Session::new(SOURCE, "y", 49).is_err());
        for (delta, extra) in [
            ((0., 0.), (0., 0.)),
            ((4000., 2000.), (0., 0.)),
            ((7000., 0.), (-3000., 0.)),
            ((12000., 0.), (0., 0.)),
        ] {
            let mut travel = Travel::default();
            travel.add(delta);
            travel.add(extra);
            assert!(travel.evaluate(0, 127, SOURCE.dpi).is_err());
        }
    }

    #[test]
    fn loses_active_measurement_on_blur_and_keeps_setup_inert() {
        let mut m = Measurement(Some(Session::new(SOURCE, "y", 100).unwrap()));
        assert!(!m.collecting());
        m.lost_focus();
        assert_eq!(m.status()["phase"], "ready");
        m.0.as_mut().unwrap().phase = Phase::Moving(Instant::now() + RECORD);
        assert!(m.collecting());
        m.lost_focus();
        assert!(!m.visible());
        assert_eq!(m.status()["phase"], "idle");
    }

    #[test]
    fn raw_motion_only_counts_during_the_accepted_mouse_window() {
        let mut m = Measurement(Some(Session::new(SOURCE, "x", 127).unwrap()));
        let id = DeviceId::dummy();
        m.motion(id, || panic!("idle input"), (100., 0.));
        m.0.as_mut().unwrap().phase = Phase::Moving(Instant::now() + RECORD);
        m.motion(id, || None, (100., 0.));
        m.motion(id, || Some(0x007c), (100., 0.));
        assert_eq!(m.status()["counts"], 0);
        m.motion(id, || Some(0x007d), (2400., 0.));
        m.motion(id, || panic!("already attributed"), (1600., 0.));
        m.0.as_mut().unwrap().phase = Phase::Moving(Instant::now());
        m.motion(id, || panic!("late input"), (100., 0.));
        assert_eq!(m.status()["counts"], 4000);
        let s = m.0.as_mut().unwrap();
        s.phase = Phase::Finished(s.travel.evaluate(s.axis, s.mm, s.source.dpi));
        let report = m.status();
        assert_eq!(report["phase"], "completed");
        assert_eq!(report["source"], "1532:007D");
        assert_eq!(report["axis"], "x");
        assert_eq!(report["measured_dpi"], 800);
        assert_eq!(report["suggested_dpi"], 800);
        assert!(!m.active());
    }

    #[test]
    fn comparison_never_offers_a_dpi_edit_and_finishes_after_flat_control() {
        let mut s = Session::new(SOURCE, "x", 127).unwrap();
        s.height = Some(Height::new(1.5));
        for (next, count) in [("flat", 4000.), ("spacers", 2500.), ("return", 4000.)] {
            assert_eq!(s.status()["height"]["next_pass"], next);
            s.travel = Travel::default();
            s.travel.add((count, 0.));
            s.finish_pass();
            assert!(s.status().get("suggested_dpi").is_none());
        }
        assert!(s.finished());
        assert_eq!(s.status()["phase"], "completed");
        assert!(s.status()["height"]["next_pass"].is_null());
    }

    #[test]
    fn draft_keeps_other_axis_and_all_unrelated_settings() {
        let original = Settings {
            dpi: 800,
            dpi_y: None,
            ..Settings::default()
        };
        let mut draft = original;
        edit_axis(&mut draft, 0, 950);
        assert_eq!(
            draft,
            Settings {
                dpi: 950,
                dpi_y: Some(800),
                ..original
            }
        );
        edit_axis(&mut draft, 1, 950);
        assert_eq!(
            draft,
            Settings {
                dpi: 950,
                ..original
            }
        );
    }
}
