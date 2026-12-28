//! Physical return test of a single, fixed F23 pulse on 007D or 02A6.
//! The USB owner runs the entire transaction, including timeout and recovery.
//! No input injection or background input. Only the chosen device can validate it.
mod keyboard;
use crate::{Config, Control, Device, Job, theme::*, worker::synapse_running};
use rustsynapse::hardware::{
    self,
    onboard::{
        self, Action, Snapshot, Target,
        firmware::{self, Step},
        mouse_map,
    },
};
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};
use winit::{
    event::{DeviceEvent, ElementState},
    keyboard::{KeyCode, PhysicalKey},
};

const TARGET: Target = Target {
    device: Device::Mouse,
    id: 4,
    shifted: false,
};
const MODIFIER: Target = Target { id: 5, ..TARGET };
const PROGRAM: [Step; 3] = [Step::Key(114, true), Step::Delay(80), Step::Key(114, false)];
const LIMIT: Duration = Duration::from_secs(150);

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rig {
    #[default]
    Mouse,
    Keyboard,
}
impl Rig {
    fn product(self) -> (Device, u16) {
        match self {
            Self::Mouse => (Device::Mouse, 0x007d),
            Self::Keyboard => (Device::Keyboard, 0x02a6),
        }
    }
}

#[derive(Default)]
pub(crate) struct Trial {
    rig: Rig,
    tx: Option<Sender<Option<u128>>>,
    since: Option<Instant>,
    down: Option<Instant>,
    pub(crate) result: Option<Result<Value, String>>,
    restoring: bool,
    shifted: bool,
    pulse: Option<u128>,
}
pub(crate) struct Task {
    rig: Rig,
    rx: Receiver<Option<u128>>,
    recover: bool,
    inspect: bool,
    shifted: bool,
}

impl Trial {
    pub(crate) fn active(&self) -> bool {
        self.tx.is_some()
    }
    pub(crate) fn ready(&mut self) {
        if !self.restoring {
            self.since = Some(Instant::now());
        }
    }
    pub(crate) fn finish(&mut self, result: Result<Value, String>) {
        self.tx = None;
        self.since = None;
        self.down = None;
        self.result = Some(result);
    }
    pub(crate) fn stop(&mut self) {
        if let Some(tx) = &self.tx
            && !self.restoring
        {
            self.restoring = true;
            let _ = tx.send(self.pulse);
        }
    }
    pub(crate) fn signal(&mut self, source: impl FnOnce() -> Option<u16>, ev: &DeviceEvent) {
        if self.since.is_none() || self.restoring {
            return;
        }
        if let DeviceEvent::Key(key) = ev
            && key.physical_key == PhysicalKey::Code(KeyCode::F23)
            && source() == Some(self.rig.product().1)
        {
            match key.state {
                ElementState::Pressed => {
                    self.down.get_or_insert_with(Instant::now);
                }
                ElementState::Released => {
                    if let Some(down) = self.down.take() {
                        self.pulse = Some(down.elapsed().as_millis());
                        self.stop();
                    }
                }
            }
        }
    }
    pub(crate) fn query(&mut self, rig: Rig, stop: bool, focused: bool) -> Result<Value, String> {
        if rig != self.rig {
            if stop && self.active() {
                return Err("Un essai de l’autre périphérique est actif.".into());
            }
            return Ok(Self {
                rig,
                ..Default::default()
            }
            .status(focused));
        }
        if stop {
            self.stop();
        }
        Ok(self.status(focused))
    }
    pub(crate) fn status(&self, focused: bool) -> Value {
        let phase = if !self.active() {
            match &self.result {
                None => "idle",
                Some(Ok(v)) if v["inspected"] == true => "inspected",
                Some(Ok(_)) => "restored",
                Some(Err(_)) => "error",
            }
        } else if self.restoring {
            "restoring"
        } else if self.since.is_some() {
            "ready"
        } else {
            "preparing"
        };
        json!({"phase":phase,"device":if self.rig==Rig::Keyboard {"keyboard"}else{"mouse"},"layer":if self.shifted{"hypershift"}else{"standard"},"focused":focused,"down":self.down.is_some(),"pulse_ms":self.pulse,
            "seconds_left":self.since.map(|s|LIMIT.saturating_sub(s.elapsed()).as_secs()),"report":self.result})
    }
    pub(crate) fn panel(&mut self, ui: &mut egui::Ui) {
        let keyboard = self.rig == Rig::Keyboard;
        let cancel =
            ui.input(|i| i.viewport().close_requested() || i.key_pressed(egui::Key::Escape));
        if cancel {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.stop();
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(32.0)).show_inside(ui,|ui|{
            ui.add_space(40.);
            ui.vertical_centered(|ui|{
                crate::product::thumbnail(ui,Some(if keyboard{0x2a6}else{0x7d}),egui::vec2(182.,90.));
                ui.label(cap(if keyboard{"HUNTSMAN V3 PRO    /    USB"}else{"DEATHADDER V2 PRO    /    HYPERSPEED"}));
                ui.add_space(16.);
                ui.label(title("Test de la macro embarquée",26.));
                ui.add_space(22.);
                if self.restoring{
                    ui.spinner();
                    ui.label(if keyboard {
                        if self.pulse.is_some(){"F23 reçue. Relâche les touches. Restauration et contrôle des deux couches…"}
                        else{"Restauration et contrôle du clavier…"}
                    }else if self.pulse.is_some(){"F23 reçu. Relâche les boutons. Restauration et contrôle des deux couches…"}else{"Restauration et vérification des boutons…"});
                }else if let Some(start)=self.since{
                    let left=LIMIT.saturating_sub(start.elapsed()).as_secs();
                    ui.colored_label(SUCCESS,"PRÊT");
                    if keyboard {
                        if self.shifted {
                            ui.label(title("Maintiens Fn et appuie une fois sur F7.",21.));
                            ui.label("Relâche F7, puis Fn. Garde cette fenêtre active.");
                        }else{
                            ui.label(title("Appuie une fois sur F7, puis relâche-la.",21.));
                            ui.label("Sans Fn ni autre touche. Garde cette fenêtre active.");
                        }
                    }else if self.shifted {
                        ui.label(title("Maintiens le bouton 5 et clique une fois sur le 4.",21.));
                        ui.label("5 à l’avant, vers la molette   ·   4 à l’arrière, vers le poignet");
                        ui.label("Relâche le bouton 4 puis le bouton 5. Garde cette fenêtre active.");
                    }else{
                        ui.label(title("Appuie une fois sur le bouton latéral arrière (4).",19.));
                        ui.label("Garde cette fenêtre active et relâche le bouton. Ne presse aucune touche du clavier.");
                    }
                    ui.label(hint(format!("Restauration automatique après réception ou dans {left} s.")));
                }else{
                    ui.spinner();
                    ui.label("Préparation en cours. Attends le signal avant d’appuyer.");
                }
                ui.add_space(16.);
                ui.label(hint(if keyboard{"Garde le clavier branché et conserve le même profil jusqu’à la fin."}else{"Laisse la souris allumée et le récepteur branché pendant la vérification."}));
                if !self.restoring && btn(ui,"Arrêter et restaurer",false).clicked(){self.stop();}
            });
        });
        ui.ctx().request_repaint_after(Duration::from_millis(150));
    }
}

impl Control {
    pub(crate) fn start_trial(
        &mut self,
        rig: Rig,
        recover: bool,
        inspect: bool,
        shifted: bool,
    ) -> Result<(), String> {
        let (device, pid) = rig.product();
        if self.waiting
            || self.trial.active()
            || self.synapse()
            || self.armed
            || self.auto
            || self.streaming
            || self.indicating
            || self.bindings.active()
            || self.config != self.saved
            || self.load_error.is_some()
            || self.dialog.is_some()
            || matches!(self.page, crate::Page::Lab)
            || self.reading(device).map(|m| m.pid) != Some(pid)
        {
            return Err("Vérifie le périphérique, ferme la zone de test, enregistre les modifications et suspends les automatismes.".into());
        }
        let (tx, rx) = mpsc::channel();
        if !self.send(Job::OnboardTrial(Task {
            rig,
            rx,
            recover,
            inspect,
            shifted,
        })) {
            return Err("Service USB indisponible.".into());
        }
        self.trial = Trial {
            rig,
            tx: Some(tx),
            restoring: recover,
            shifted,
            ..Default::default()
        };
        self.waiting = true;
        Ok(())
    }
}

fn map(dir: &Path) -> Result<String, String> {
    let rows = mouse_map::read(dir)?;
    if rows.pid != 0x007d || rows.slot != 1 || rows.ambiguous != 0 || rows.entries.len() != 10 {
        return Err("Les deux couches des dix boutons ne sont pas confirmées.".into());
    }
    rows.export_json()
}
fn restore(dir: &Path, target: Target) -> Result<(), String> {
    let now = onboard::read(target, dir)?;
    if now.pid() != 0x007d || now.slot() != 1 || !firmware::has_backup(now, dir) {
        return Err("Aucun journal pour cette souris et ce bouton.".into());
    }
    let restored = firmware::restore(now, dir, synapse_running)?;
    if firmware::has_backup(restored, dir)
        || !restored.layers_verified()
        || restored.action() != restored.sibling()
        || restored.action().description() != "Précédent (souris)"
    {
        return Err("Vérifie les deux affectations du bouton 4.".into());
    }
    Ok(())
}

fn assignment(name: &str) -> Result<Action, String> {
    onboard::ACTIONS
        .iter()
        .find(|(label, _)| *label == name)
        .map(|row| row.1)
        .ok_or_else(|| format!("Commande {name} absente du catalogue."))
}

// Reserve the modifier before any SET. Restoring it is independent from
// releasing the macro slot. A failure on one must not skip the other.
fn reserve(dir: &Path, before: Snapshot) -> Result<Snapshot, String> {
    use std::io::Write;
    let key = onboard::read(MODIFIER, dir)?;
    let forward = assignment("Suivant (souris)")?;
    if !key.same_bank(before)
        || !key.writable()
        || key.action() != forward
        || key.sibling() != forward
        || key.original().is_some_and(|a| a != forward)
    {
        return Err("Le bouton 5 doit être sur Suivant dans les deux couches.".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut f = std::fs::File::create_new(key.recovery_path(dir)?)
        .map_err(|e| format!("Journal indisponible. Vérifie le dernier essai Hypershift. {e}"))?;
    f.write_all(b"007D-1-5-forward-v1")
        .and_then(|_| f.sync_all())
        .map_err(|e| e.to_string())?;
    Ok(key)
}

fn reset_shift(dir: &Path, before: Snapshot) -> Result<(), String> {
    let file = before.recovery_path(dir)?;
    if std::fs::read(&file).map_err(|e| e.to_string())? != b"007D-1-5-forward-v1" {
        return Err("Journal du bouton 5 invalide.".into());
    }
    let current = onboard::read(MODIFIER, dir)?;
    let forward = assignment("Suivant (souris)")?;
    if !current.same_bank(before) || !current.writable() || current.sibling() != forward {
        return Err("Souris ou seconde couche du bouton 5 modifiée.".into());
    }
    if current.action() != forward {
        if current.action() != assignment("Hypershift")? || current.original() != Some(forward) {
            return Err("Le bouton 5 a changé depuis le test.".into());
        }
        let _ack = onboard::write(current, forward, dir, synapse_running);
    }
    let end = onboard::read(MODIFIER, dir)?;
    if !end.same_bank(before)
        || !end.layers_verified()
        || end.action() != forward
        || end.sibling() != forward
    {
        return Err("Restauration du bouton 5 non confirmée.".into());
    }
    std::fs::remove_file(file).map_err(|e| e.to_string())
}

fn combined(first: Result<(), String>, second: Result<(), String>) -> Result<(), String> {
    match (first, second) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(e), Ok(())) | (Ok(()), Err(e)) => Err(e),
        (Err(a), Err(b)) => Err(format!("{a} {b}")),
    }
}

impl Task {
    pub(crate) fn run(self, ready: impl FnOnce()) -> Result<Value, String> {
        if self.rig == Rig::Keyboard {
            return self.run_keyboard(ready);
        }
        let dir = Config::path()?.with_file_name(if self.shifted {
            "test-hypershift"
        } else {
            "test-hyperspeed"
        });
        let target = Target {
            shifted: self.shifted,
            ..TARGET
        };
        if synapse_running() {
            return Err("Synapse est actif.".into());
        }
        let before = onboard::read(target, &dir)?;
        if before.pid() != 0x007d || before.slot() != 1 || !before.layers_verified() {
            return Err("Récepteur ou mémoire inattendu.".into());
        }
        if self.recover {
            if self.shifted {
                let key = onboard::read(MODIFIER, &dir)?;
                if !key.same_bank(before) {
                    return Err("Souris différente.".into());
                }
                let has_marker = key
                    .recovery_path(&dir)?
                    .try_exists()
                    .map_err(|e| e.to_string())?;
                let has_macro = firmware::has_backup(before, &dir);
                if !has_marker && !has_macro {
                    return Err("Aucun essai Hypershift à reprendre.".into());
                }
                let macro_result = if has_macro {
                    restore(&dir, target)
                } else {
                    Ok(())
                };
                combined(
                    macro_result,
                    if has_marker {
                        reset_shift(&dir, key)
                    } else {
                        Ok(())
                    },
                )?;
            } else {
                restore(&dir, target)?;
            }
            let info = firmware::read_for(Device::Mouse, &dir)?;
            return Ok(
                json!({"recovered":true,"mapping":map(&dir)?,"ids":info.ids,"free":info.free,"recyclable":info.recyclable}),
            );
        }
        if firmware::has_backup(before, &dir)
            || !before.writable()
            || before.action() != before.sibling()
            || before.action().description() != "Précédent (souris)"
        {
            return Err("Le bouton 4 doit être sur Précédent dans les deux couches, sans autre test en attente.".into());
        }
        let storage = firmware::read_for(Device::Mouse, &dir)?;
        if !storage.ids.is_empty() {
            return Err("Ce test exige une liste de macros embarquées vide.".into());
        }
        let baseline = map(&dir)?;
        let prior = hardware::read(Device::Mouse)?.ok_or("Souris indisponible.")?;
        if prior.pid != 0x007d
            || prior.battery.unwrap_or(0) < 10
            || !prior.advanced.selected[rustsynapse::Advanced::IDLE]
            || prior.advanced.idle_seconds < 210
        {
            return Err("Vérifie le niveau de batterie et la veille avant le test.".into());
        }
        if !matches!(self.rx.try_recv(), Err(mpsc::TryRecvError::Empty)) {
            return Err("Essai annulé avant écriture.".into());
        }
        let modifier = if self.shifted {
            Some(reserve(&dir, before)?)
        } else {
            None
        };
        let run = || -> Result<Option<u128>, String> {
            if let Some(key) = modifier {
                let entered =
                    onboard::write(key, assignment("Hypershift")?, &dir, synapse_running)?;
                if !entered.same_bank(before) || entered.sibling() != key.sibling() {
                    return Err("Sélecteur Hypershift non confirmé.".into());
                }
            }
            if !matches!(self.rx.try_recv(), Err(mpsc::TryRecvError::Empty)) {
                return Err("Essai annulé avant la copie.".into());
            }
            let installed = firmware::install(before, &PROGRAM, &dir, synapse_running)?;
            let wait = || -> Result<Option<u128>, String> {
                if installed.action().macro_id() != Some(1)
                    || installed.sibling() != before.sibling()
                    || !installed.layers_verified()
                    || installed.target() != target
                    || !installed.same_bank(before)
                {
                    return Err("Affectation de la macro de test non confirmée.".into());
                }
                if let Some(key) = modifier {
                    let held = onboard::read(MODIFIER, &dir)?;
                    if !held.same_bank(key)
                        || !held.layers_verified()
                        || held.action() != assignment("Hypershift")?
                        || held.sibling() != key.sibling()
                    {
                        return Err("Bouton 5 non confirmé après la copie.".into());
                    }
                }
                ready();
                let pulse = self.rx.recv_timeout(LIMIT).ok().flatten();
                if self.shifted && pulse.is_some() {
                    std::thread::sleep(Duration::from_millis(850));
                }
                Ok(pulse)
            };
            let received = wait();
            restore(&dir, target)?;
            received
        };
        let outcome = run();
        let cleanup = modifier.map_or(Ok(()), |key| reset_shift(&dir, key));
        let pulse = match outcome {
            Ok(pulse) => {
                cleanup?;
                pulse
            }
            Err(e) => return combined(Err(e), cleanup).map(|_| Value::Null),
        };
        let end = onboard::read(target, &dir)?;
        let after = firmware::read_for(Device::Mouse, &dir)?;
        let all = map(&dir)?;
        let current = hardware::read(Device::Mouse)?.ok_or("Souris indisponible.")?;
        let settings = |r: &rustsynapse::Reading| {
            let mut v = json!(r);
            if let Some(o) = v.as_object_mut() {
                o.remove("battery");
                o.remove("charging");
            }
            v
        };
        if end.action() != before.action()
            || end.sibling() != before.sibling()
            || !end.layers_verified()
            || storage.ids != after.ids
            || storage.total != after.total
            || after.free.checked_add(256) != Some(storage.free)
            || storage.recyclable.checked_add(256) != Some(after.recyclable)
            || baseline != all
            || settings(&prior) != settings(&current)
        {
            return Err(
                "Restauration effectuée, différence détectée à la vérification finale.".into(),
            );
        }
        Ok(
            json!({"passed":pulse.is_some(),"source":"1532:007D","button":4,"layer":if self.shifted{"hypershift"}else{"standard"},"modifier":self.shifted.then_some(5),"key":"F23","pulse_ms":pulse,
            "settings_unchanged":true,"assignments_checked":20,"macro_ids":after.ids,"free_before":storage.free,
            "free":after.free,"recyclable_before":storage.recyclable,"recyclable":after.recyclable,"mapping":serde_json::from_str::<Value>(&all).ok()}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::event::RawKeyEvent;
    #[test]
    fn only_a_complete_receiver_pulse_finishes_the_test() {
        let (tx, rx) = mpsc::channel();
        let mut trial = Trial {
            tx: Some(tx),
            ..Default::default()
        };
        let key = |state| {
            DeviceEvent::Key(RawKeyEvent {
                physical_key: PhysicalKey::Code(KeyCode::F23),
                state,
            })
        };
        let down = key(ElementState::Pressed);
        let up = key(ElementState::Released);
        trial.signal(|| Some(0x007d), &down);
        trial.ready();
        trial.signal(|| Some(0x02a6), &down);
        trial.signal(|| Some(0x007d), &up);
        assert!(rx.try_recv().is_err());
        trial.signal(|| Some(0x007d), &down);
        trial.signal(|| Some(0x02a6), &up);
        assert!(rx.try_recv().is_err());
        trial.signal(|| Some(0x007d), &up);
        trial.stop();
        assert!(rx.try_recv().unwrap().is_some());
        assert!(rx.try_recv().is_err());
    }
    #[test]
    fn keyboard_test_ignores_the_mouse_wrong_key_and_wrong_stop() {
        for shifted in [false, true] {
            let (tx, rx) = mpsc::channel();
            let mut t = Trial {
                rig: Rig::Keyboard,
                tx: Some(tx),
                shifted,
                ..Default::default()
            };
            t.ready();
            assert!(t.query(Rig::Mouse, true, true).is_err());
            assert_eq!(t.query(Rig::Mouse, false, true).unwrap()["phase"], "idle");
            let key = |key, state| {
                DeviceEvent::Key(RawKeyEvent {
                    physical_key: PhysicalKey::Code(key),
                    state,
                })
            };
            let down = key(KeyCode::F23, ElementState::Pressed);
            let up = key(KeyCode::F23, ElementState::Released);
            t.signal(|| Some(0x007d), &down);
            t.signal(|| Some(0x02a6), &key(KeyCode::F7, ElementState::Pressed));
            t.signal(|| Some(0x02a6), &up);
            assert!(rx.try_recv().is_err());
            t.signal(|| Some(0x02a6), &down);
            t.signal(|| Some(0x007d), &up);
            assert!(rx.try_recv().is_err());
            t.signal(|| Some(0x02a6), &up);
            assert!(rx.try_recv().unwrap().is_some());
            assert_eq!(t.status(true)["phase"], "restoring");
            assert_eq!(
                t.status(true)["layer"],
                if shifted { "hypershift" } else { "standard" }
            );
        }
    }
    #[test]
    fn cancel_during_preparation_cannot_report_success() {
        let (tx, rx) = mpsc::channel();
        let mut trial = Trial {
            tx: Some(tx),
            ..Default::default()
        };
        trial.stop();
        trial.ready();
        assert_eq!(trial.status(true)["phase"], "restoring");
        assert_eq!(rx.try_recv().unwrap(), None);
    }
}
