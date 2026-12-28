//! Windows session notifications and an opt-in lighting watchdog.
//! No input interception. A timestamp is enough to detect inactivity.
use crate::{
    Control, Device,
    theme::*,
    worker::{Job, synapse_running},
};
use egui::*;
use rustsynapse::hardware::energy::Lights;
use std::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicU8, Ordering},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    System::{
        Power::*, SystemInformation::GetTickCount, SystemServices::GUID_SESSION_DISPLAY_STATUS,
    },
    UI::{
        Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
        WindowsAndMessaging::{DEVICE_NOTIFY_CALLBACK, PBT_POWERSETTINGCHANGE},
    },
};
static DISPLAY: AtomicU8 = AtomicU8::new(255);
unsafe extern "system" fn changed(_: *const c_void, event: u32, setting: *const c_void) -> u32 {
    if event == PBT_POWERSETTINGCHANGE && !setting.is_null() {
        // SAFETY: this callback is registered only for GUID_SESSION_DISPLAY_STATUS.
        // The variable-length POWERBROADCAST_SETTING contains a DWORD in Data.
        unsafe {
            let data = setting.cast::<POWERBROADCAST_SETTING>();
            if ptr::addr_of!((*data).DataLength).read_unaligned() == 4 {
                let v = ptr::addr_of!((*data).Data).cast::<u32>().read_unaligned();
                if v <= 2 {
                    DISPLAY.store(v as u8, Ordering::Relaxed);
                }
            }
        }
    }
    0
}

struct DisplayWatch {
    handle: HPOWERNOTIFY,
    _params: Box<DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS>,
}
impl DisplayWatch {
    fn new() -> Result<Self, String> {
        DISPLAY.store(255, Ordering::Relaxed);
        let mut params = Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(changed),
            Context: ptr::null_mut(),
        });
        let mut registration = ptr::null_mut();
        // SAFETY: the subscription and callback live until unregistration. No
        // dynamic context is accessed by a callback racing with unregistration.
        let code = unsafe {
            PowerSettingRegisterNotification(
                &GUID_SESSION_DISPLAY_STATUS,
                DEVICE_NOTIFY_CALLBACK,
                ptr::from_mut(&mut *params).cast(),
                &mut registration,
            )
        };
        if code != 0 {
            return Err(format!("État de l’écran indisponible ({code})."));
        }
        Ok(Self {
            handle: registration as isize,
            _params: params,
        })
    }
}
impl Drop for DisplayWatch {
    fn drop(&mut self) {
        // SAFETY: handle returned by our one successful registration.
        unsafe {
            PowerSettingUnregisterNotification(self.handle);
        }
    }
}
fn idle_seconds() -> Option<u32> {
    let mut last = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: initialized output structure. No key, button or cursor data.
    unsafe {
        if GetLastInputInfo(&mut last) == 0 {
            return None;
        }
        let ms = GetTickCount().wrapping_sub(last.dwTime);
        (ms <= i32::MAX as u32).then_some(ms / 1000)
    }
}
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub(crate) struct Rule {
    pub pids: [Option<u16>; 3],
    pub display: bool,
    pub minutes: u8,
}
impl Rule {
    fn due(self, screen: u8, idle: Option<u32>) -> bool {
        (self.display && screen == 0)
            || (self.minutes > 0 && idle.is_some_and(|s| s >= u32::from(self.minutes) * 60))
    }
}
pub(crate) enum Command {
    Enable(Rule),
    Test(Rule),
    Stop,
}
#[derive(Clone, Default, serde::Serialize)]
pub(crate) struct State {
    pub rule: Option<Rule>,
    dark: bool,
    pub message: String,
    pub error: bool,
    verified: Vec<(u16, u8)>,
}
impl State {
    fn failed(message: String) -> Self {
        Self {
            error: true,
            message,
            ..Default::default()
        }
    }
    fn summary(&self) -> &str {
        if self.dark {
            "En veille"
        } else if self.rule.is_some() {
            "Activée"
        } else {
            "Désactivée"
        }
    }
}
pub(crate) struct Watch {
    lights: Lights,
    rule: Rule,
    _display: Option<DisplayWatch>,
    dark: bool,
    retry: bool,
    due: Instant,
}
#[derive(Default)]
pub(crate) struct Manager(Option<Watch>);
impl Manager {
    pub fn deadline(&self, other: Instant) -> Instant {
        self.0.as_ref().map_or(other, |w| w.due.min(other))
    }
    fn setup(&mut self, cmd: Command) -> Result<State, String> {
        let rule = match cmd {
            Command::Stop => {
                return self
                    .stop()
                    .map(|s| if s.error { Err(s.message) } else { Ok(s) })
                    .unwrap_or_else(|| Ok(State::default()));
            }
            Command::Enable(r) | Command::Test(r) => r,
        };
        if self.0.is_some() {
            return Err("Arrête d’abord la veille d’éclairage.".into());
        }
        if synapse_running() {
            return Err("Ferme Synapse.".into());
        }
        let mut lights = Lights::connect(rule.pids)?;
        if matches!(cmd, Command::Test(_)) {
            let verified = lights.test(synapse_running)?;
            return Ok(State {
                verified,
                message: "Extinction vérifiée, luminosités initiales restaurées.".into(),
                ..Default::default()
            });
        }
        let display = if rule.display {
            Some(DisplayWatch::new()?)
        } else {
            None
        };
        self.0 = Some(Watch {
            lights,
            rule,
            _display: display,
            dark: false,
            retry: false,
            due: Instant::now(),
        });
        Ok(State {
            rule: Some(rule),
            message: "Veille d’éclairage activée pour cette session.".into(),
            ..Default::default()
        })
    }
    pub fn command(&mut self, cmd: Command) -> State {
        match self.setup(cmd) {
            Ok(v) => v,
            Err(e) => {
                if let Some(w) = &self.0 {
                    State {
                        dark: w.dark,
                        rule: Some(w.rule),
                        ..State::failed(e)
                    }
                } else {
                    State::failed(e)
                }
            }
        }
    }
    pub fn stop(&mut self) -> Option<State> {
        let mut w = self.0.take()?;
        if let Err(e) = w.lights.restore() {
            if w.lights.pending() {
                w.retry = true;
                w.due = Instant::now() + Duration::from_secs(4);
                let rule = w.rule;
                self.0 = Some(w);
                return Some(State {
                    rule: Some(rule),
                    dark: true,
                    ..State::failed(format!(
                        "Restauration en attente. Réveille les appareils. {e}"
                    ))
                });
            }
            return Some(State::failed(e));
        }
        Some(State {
            message: "Veille d’éclairage arrêtée.".into(),
            ..Default::default()
        })
    }
    pub fn poll(&mut self) -> Option<State> {
        let w = self.0.as_mut()?;
        if w.due > Instant::now() {
            return None;
        }
        if w.retry {
            return self.stop();
        }
        w.due = Instant::now() + Duration::from_secs(1);
        let dark = w.rule.due(DISPLAY.load(Ordering::Relaxed), idle_seconds());
        if w.dark == dark {
            return None;
        }
        let result = if dark {
            w.lights.sleep(synapse_running).map(|_| ())
        } else {
            w.lights.restore()
        };
        if let Err(e) = result {
            let mut s = self.stop()?;
            s.error = true;
            s.message = format!("{e} {}", s.message);
            return Some(s);
        }
        w.dark = dark;
        Some(State {
            dark,
            rule: Some(w.rule),
            message: if dark {
                "Éclairage en veille."
            } else {
                "Luminosités restaurées."
            }
            .into(),
            ..Default::default()
        })
    }
}
#[derive(Default)]
pub(crate) struct Editor {
    pub state: State,
    pub pending: bool,
    display: bool,
    idle: bool,
    minutes: u8,
}
impl Editor {
    pub fn status(&self) -> serde_json::Value {
        let mut s = serde_json::json!(self.state);
        s["pending"] = self.pending.into();
        s["display_state"] = match DISPLAY.load(Ordering::Relaxed) {
            0 => "off",
            1 => "on",
            2 => "dim",
            _ => "unknown",
        }
        .into();
        s
    }
}
impl Control {
    pub(crate) fn power_request(&mut self, cmd: Command) -> Result<(), String> {
        if self.energy.pending || self.waiting || self.trial.active() {
            return Err("Une opération est déjà en cours.".into());
        }
        if !matches!(cmd, Command::Stop)
            && (self.synapse()
                || self.auto
                || self.streaming
                || self.indicating
                || self.energy.state.rule.is_some())
        {
            return Err("Suspends Synapse, le changement de profil, l’animation et l’indicateur de batterie.".into());
        }
        if !self.send(Job::Power(cmd)) {
            return Err("Service USB indisponible.".into());
        }
        self.energy.pending = true;
        self.waiting = true;
        Ok(())
    }
    pub(crate) fn power_rule(
        &self,
        mask: [bool; 3],
        display: bool,
        minutes: u8,
    ) -> Result<Rule, String> {
        if !mask.contains(&true) || minutes > 120 || (!display && minutes == 0) {
            return Err(
                "Sélectionne un appareil et l’écran ou un délai de 1 à 120 minutes.".into(),
            );
        }
        let readings = [
            self.reading(Device::Mouse),
            self.reading(Device::Keyboard),
            self.dock(),
        ];
        let mut pids = [None; 3];
        for i in 0..3 {
            if mask[i] {
                pids[i] = Some(
                    readings[i]
                        .ok_or("Appareil absent. Actualise la liste.")?
                        .pid,
                );
            }
        }
        Ok(Rule {
            pids,
            display,
            minutes,
        })
    }
    pub(crate) fn power_controls(&mut self, ui: &mut Ui, mask: [bool; 3]) {
        let active = self.energy.state.rule;
        let mut command = None;
        ui.menu_button(if active.is_some(){format!("Veille · {}",self.energy.state.summary())}else{"Veille".into()},|ui|{
            ui.set_width(326.);
            ui.label(cap("VEILLE DE L’ÉCLAIRAGE"));
            if let Some(rule)=active{
                let targets=["Souris","Clavier","Dock"].into_iter().zip(rule.pids).filter_map(|(n,p)|p.map(|_|n)).collect::<Vec<_>>().join(", ");
                ui.label(format!("{targets}  ·  {}",self.energy.state.message));
                if btn(ui,"Arrêter et rétablir",false).clicked(){command=Some(Ok(Command::Stop));}
            }else{
                ui.label(hint("Éteindre les appareils cochés et rétablir la luminosité au réveil. Garde RustSynapse ouvert."));
                ui.checkbox(&mut self.energy.display,"Quand Windows éteint l’écran");
                ui.horizontal_wrapped(|ui|{
                    ui.checkbox(&mut self.energy.idle,"Après une inactivité de");
                    if self.energy.minutes==0{self.energy.minutes=5;}
                    ui.add_enabled(self.energy.idle,DragValue::new(&mut self.energy.minutes).range(1..=120).suffix(" min"));
                    let rule=self.power_rule(mask,self.energy.display,if self.energy.idle{self.energy.minutes}else{0});
                    if ui.add_enabled_ui(rule.is_ok()&&!self.waiting,|ui|btn(ui,"Activer pour cette session",true)).inner.clicked(){
                        command=Some(rule.map(Command::Enable));ui.close();
                    }
                });
            }
        });
        if let Some(cmd) = command
            && let Err(e) = cmd.and_then(|c| self.power_request(c))
        {
            self.notice = Some(Err(e));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn display_off_and_idle_are_independent_and_wake_requires_both_clear() {
        let mut r = Rule {
            pids: [None; 3],
            display: true,
            minutes: 3,
        };
        assert!(!r.due(255, None));
        assert!(!r.due(2, Some(179)));
        assert!(r.due(0, None));
        assert!(r.due(1, Some(180)));
        r.minutes = 0;
        assert!(!r.due(1, Some(1000)));
        r.display = false;
        r.minutes = 1;
        assert!(!r.due(0, Some(59)));
        assert!(r.due(0, Some(60)));
    }
}
