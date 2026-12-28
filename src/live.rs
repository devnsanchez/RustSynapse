//! Session-only analog controls. The F7 diagnostic never sends input.
mod engine;
pub(crate) use engine::Preset;
mod editor;
use crate::{Control, Device, gamepad_output, theme::*};
use egui::{self, Key, Ui};
use rustsynapse::hardware::analog::depth::Stream;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct Editor {
    test: Option<Trial>,
    running: Option<engine::Run>,
    driver: Option<(Instant, Result<(), String>)>,
    report: Option<Value>,
}

#[derive(Default)]
struct Sample {
    frames: u32,
    peak: u16,
    low: bool,
    high: bool,
    released: bool,
    held_ms: u64,
    pressed: Option<Instant>,
    ended: Option<Instant>,
}
impl Sample {
    fn depth(&mut self, raw: u16) {
        self.frames = self.frames.saturating_add(1);
        self.peak = self.peak.max(raw);
        if raw >= 16380 {
            self.low = true;
        }
        if raw >= 49140 {
            self.high = true;
        }
        if self.high && raw < 8190 {
            self.released = true;
        }
    }
    fn digital(&mut self, down: bool, now: Instant) {
        if down && self.ended.is_none() {
            self.pressed.get_or_insert(now);
        }
        if let Some(at) = self.pressed
            && self.ended.is_none()
        {
            self.held_ms = now.saturating_duration_since(at).as_millis() as u64;
            if !down {
                self.ended = Some(now);
            }
        }
    }
    fn info(&self) -> Value {
        json!({"reports":self.frames,"depth_mm_max":(self.peak as f32/1638.).round()/10.,"first":self.low,"second":self.high,"released":self.released,
            "hold_ms":self.held_ms,"hold_second":engine::timed_second(self.held_ms),"digital_release":self.ended.is_some()})
    }
}
struct Trial {
    start: Instant,
    focused: bool,
    stream: Option<Stream>,
    error: Option<String>,
    sample: Sample,
}
impl Trial {
    fn new() -> Self {
        Self {
            start: Instant::now(),
            focused: false,
            stream: None,
            error: None,
            sample: Sample::default(),
        }
    }
    fn tick(&mut self, ui: &Ui) -> Option<&'static str> {
        if self.start.elapsed().as_secs() >= 120 {
            return Some("expired");
        }
        let (focused, down, cancel) = ui.input(|i| {
            (
                i.focused,
                i.key_down(Key::F7),
                i.key_pressed(Key::Escape) || i.viewport().close_requested(),
            )
        });
        if cancel {
            return Some("cancelled");
        }
        if !focused {
            return self.focused.then_some("focus_lost");
        }
        if !self.focused {
            if down {
                return None;
            }
            self.focused = true;
            match Stream::start(&[118]) {
                Ok(s) => self.stream = Some(s),
                Err(e) => self.error = Some(e),
            }
        }
        let now = Instant::now();
        self.sample.digital(down, now);
        if let Some(s) = self.stream.as_mut() {
            for _ in 0..64 {
                match s.poll(Duration::from_millis(1)) {
                    Ok(Some(v)) => self.sample.depth(v[0]),
                    Ok(None) => break,
                    Err(e) => {
                        self.error = Some(e);
                        self.stream = None;
                        break;
                    }
                }
                if now.elapsed() >= Duration::from_millis(4) {
                    break;
                }
            }
        }
        if self
            .sample
            .ended
            .is_some_and(|at| at.elapsed() > Duration::from_millis(450))
            || self.sample.released && self.sample.pressed.is_none()
        {
            return Some("complete");
        }
        None
    }
    fn info(&self, phase: &str) -> Value {
        json!({"phase":phase,"sample":self.sample.info(),"error":self.error,"output":false})
    }
}

impl Control {
    pub(crate) fn start_depth_test(&mut self) -> Result<(), String> {
        if self.waiting
            || self.armed
            || self.auto
            || self.streaming
            || self.indicating
            || self.bindings.active()
            || self.synapse()
            || self.trial.active()
            || self.measurement.active()
            || self.live.active()
            || self.dialog.is_some()
            || self.reading(Device::Keyboard).map(|d| d.pid) != Some(0x02a6)
        {
            return Err("Branche le Huntsman et termine les opérations en cours.".into());
        }
        self.live.test = Some(Trial::new());
        Ok(())
    }
}
impl Editor {
    pub(crate) fn testing(&self) -> bool {
        self.test.is_some()
    }
    pub(crate) fn active(&self) -> bool {
        self.testing() || self.running.is_some()
    }
    pub(crate) fn status(&self) -> Value {
        let trial = self
            .test
            .as_ref()
            .map(|t| t.info(if t.focused { "ready" } else { "awaiting_focus" }))
            .or_else(|| self.report.clone());
        json!({"active":self.active(),"session":self.running.is_some(),"test":trial,"controller":gamepad_output::status()})
    }
    fn end(&mut self, phase: &str) {
        if let Some(mut t) = self.test.take() {
            if let Some(s) = t.stream.take()
                && let Err(e) = s.finish()
            {
                t.error = Some(e);
            }
            self.report = Some(t.info(phase));
        }
    }
    pub(crate) fn stop(&mut self) {
        self.end("cancelled");
        self.running = None;
    }
    pub(crate) fn test_panel(&mut self, ui: &mut Ui) {
        let Some(t) = self.test.as_mut() else {
            return;
        };
        let mut end = t.tick(ui);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(32.))
            .show_inside(ui, |ui| {
                ui.add_space(44.);
                ui.vertical_centered(|ui| {
                    crate::product::thumbnail(ui, Some(0x02a6), egui::vec2(182., 90.));
                    ui.label(cap("HUNTSMAN V3 PRO    /    ESSAI SANS SORTIE"));
                    ui.add_space(14.);
                    ui.label(title("Profondeur et double action", 26.));
                    ui.add_space(20.);
                    if !t.focused {
                        ui.label("Clique dans le fond de cette fenêtre, F7 relâchée.");
                    } else {
                        ui.colored_label(SUCCESS, "PRÊT");
                        ui.label(title("Enfonce lentement F7 jusqu’en bas.", 20.));
                        ui.label("Garde la touche enfoncée une seconde, puis relâche-la.");
                    }
                    ui.add_space(24.);
                    ui.set_max_width(430.);
                    ui.label(hint("Course maximale mesurée sur le capteur"));
                    let f = t.sample.peak as f32 / 65535.;
                    ui.add(egui::ProgressBar::new(f).text(if t.sample.frames > 0 {
                        format!("{:.1} mm", f * 4.)
                    } else {
                        "Aucun signal de profondeur".into()
                    }));
                    ui.label(hint("Maintien mesuré par Windows"));
                    ui.add(
                        egui::ProgressBar::new((t.sample.held_ms as f32 / 250.).min(1.))
                            .text(format!("{} ms", t.sample.held_ms)),
                    );
                    if let Some(e) = &t.error {
                        ui.colored_label(GOLD, e);
                    }
                    ui.add_space(18.);
                    ui.label(hint("Aucune touche envoyée. Aucun réglage modifié."));
                    if ui.link("Annuler l’essai").clicked() {
                        end = Some("cancelled");
                    }
                });
            });
        if let Some(reason) = end {
            self.end(reason);
        }
        ui.ctx().request_repaint_after(Duration::from_millis(12));
    }
}
#[test]
fn different_signals_never_imply_each_other() {
    let mut s = Sample::default();
    let t = Instant::now();
    s.digital(true, t);
    s.digital(false, t + Duration::from_millis(280));
    assert!(!s.high && s.held_ms == 280);
    s.depth(19000);
    assert!(s.low && !s.high);
    s.depth(51000);
    assert!(!s.released && s.high);
    s.depth(0);
    assert!(s.released);
}
