//! Single owner of hardware I/O. Only explicit Apply and armed application links enqueue writes.
use std::{
    mem::size_of,
    os::windows::io::{FromRawHandle, OwnedHandle},
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    time::{Duration, Instant},
};

use rustsynapse::{
    Device, Reading, hardware,
    studio::{Motion, Scene},
};
use windows_sys::Win32::{Foundation::INVALID_HANDLE_VALUE, System::Diagnostics::ToolHelp::*};

use crate::{profiles::Profile, shortcuts::foreground_exe};

pub type State = Result<Option<Reading>, String>;
type Inventory = Result<Vec<hardware::Detected>, String>;

pub struct Snapshot {
    pub devices: [State; 2],
    pub dock: State,
    pub inventory: Result<Vec<hardware::Detected>, String>,
    pub synapse: bool,
}

impl Snapshot {
    pub fn get(&self, d: Device) -> Option<&Reading> {
        self.devices[d as usize].as_ref().ok()?.as_ref()
    }

    pub fn dock(&self) -> Option<&Reading> {
        self.dock.as_ref().ok()?.as_ref()
    }

    pub(crate) fn sleeping_receiver(&self) -> bool {
        self.get(Device::Mouse).is_none()
            && self.inventory.as_ref().is_ok_and(|items| {
                items
                    .iter()
                    .any(|d| d.supported && d.pid == 0x007d && d.count == 1)
            })
    }

    fn scan(inventory: Result<Vec<hardware::Detected>, String>) -> Self {
        Self {
            devices: Device::ALL.map(hardware::read),
            dock: hardware::read_dock(),
            inventory,
            synapse: synapse_running(),
        }
    }
}

pub(crate) fn synapse_running() -> bool {
    process_running(&[
        "RazerAppEngine.exe",
        "Razer Synapse.exe",
        "Razer Synapse 3.exe",
    ])
}
pub(crate) fn rocket_league() -> bool {
    process_running(&["RocketLeague.exe"])
}
fn process_running(names: &[&str]) -> bool {
    // SAFETY: this is a read-only snapshot of process names. OwnedHandle always closes it.
    unsafe {
        let handle = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if handle == INVALID_HANDLE_VALUE {
            return true;
        }
        let _owned = OwnedHandle::from_raw_handle(handle);
        let mut item = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(handle, &mut item);
        while more != 0 {
            let n = item
                .szExeFile
                .iter()
                .position(|&x| x == 0)
                .unwrap_or(item.szExeFile.len());
            let name = String::from_utf16_lossy(&item.szExeFile[..n]);
            if names.iter().any(|s| name.eq_ignore_ascii_case(s)) {
                return true;
            }
            more = Process32NextW(handle, &mut item);
        }
        windows_sys::Win32::Foundation::GetLastError()
            != windows_sys::Win32::Foundation::ERROR_NO_MORE_FILES
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope {
    Lights(Device),
    BothLights,
    Dock,
    Together([bool; 3]),
    Performance,
    Advanced(Device),
    Studio,
    Profile,
}

impl Scope {
    pub fn groups(self, d: Device) -> (bool, bool) {
        (
            self == Self::Lights(d)
                || matches!(self, Self::BothLights | Self::Profile)
                || matches!(self, Self::Together(mask) if mask[d as usize]),
            d == Device::Mouse && matches!(self, Self::Performance | Self::Profile),
        )
    }

    pub fn sends_dock(self, profile: &Profile) -> bool {
        self == Self::Dock
            || (self == Self::Profile && profile.include_dock)
            || matches!(self, Self::Together(mask) if mask[2])
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Lights(Device::Mouse) => "Éclairage de la souris",
            Self::Lights(Device::Keyboard) => "Éclairage du clavier",
            Self::BothLights => "Éclairage des deux périphériques",
            Self::Dock => "Éclairage du Mouse Dock",
            Self::Together(_) => "Effet commun sur les appareils sélectionnés",
            Self::Performance => "DPI et fréquence de la souris",
            Self::Studio => "Scène Chroma du clavier",
            Self::Advanced(Device::Mouse) => "Réglages avancés de la souris",
            Self::Advanced(Device::Keyboard) => "Réglages avancés du clavier",
            Self::Profile => "Réglages du profil pour les appareils cochés",
        }
    }
}

pub enum Job {
    Power(crate::energy::Command),
    Check(crate::checks::Check),
    OnboardTrial(crate::onboard_trial::Task),
    Scan,
    Stream(Box<Scene>, Motion, u16, u32),
    StopStream,
    StartIndicator(hardware::DockPalette, u16),
    StopIndicator,
    Dpi(hardware::DpiChange, Option<u64>, Instant),
    Release(u64),
    MouseMap,
    Onboard(crate::onboard::Request),
    Analog(crate::analog::Request),
    SnapTap(crate::snaptap::Request),
    Apply(Box<Profile>, Scope, Inventory),
    Auto(Vec<Profile>, Inventory),
    Shutdown,
}

pub enum Event {
    Power(crate::energy::State, bool),
    Checked(Result<serde_json::Value, String>),
    TrialReady,
    TrialEnd(Result<serde_json::Value, String>),
    Read {
        state: Box<Snapshot>,
        requested: bool,
    },
    Done(Result<String, String>),
    StreamEnded(Result<String, String>),
    IndicatorEnded(Result<String, String>),
    Dpi((u16, u16)),
    MouseMap(Result<Box<hardware::onboard::mouse_map::Report>, String>),
    Onboard(crate::onboard::Reply),
    Analog(crate::analog::Reply),
    SnapTap(crate::snaptap::Reply),
    Automated(String, Result<String, String>),
}

pub struct Worker {
    pub queue: Sender<Job>,
    pub events: Receiver<Event>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Finish a queued transaction, including readback, before the process exits.
        if let Some(thread) = self.thread.take() {
            let _ = self.queue.send(Job::Shutdown);
            let _ = thread.join();
        }
    }
}

fn write(profile: &Profile, scope: Scope) -> Result<String, String> {
    if scope == Scope::Profile && !profile.sends_usb() {
        return Ok("Profil logiciel sélectionné. Aucun envoi USB.".into());
    }
    let mut messages = vec![];
    let mut failed = false;
    for device in Device::ALL {
        let (lights, performance) = scope.groups(device);
        let advanced = scope == Scope::Advanced(device);
        let studio = device == Device::Keyboard
            && (scope == Scope::Studio || (scope == Scope::Profile && profile.use_studio));
        if scope == Scope::Profile && !profile.included[device as usize] {
            continue;
        }
        if lights || performance || advanced || studio {
            if synapse_running() {
                messages
                    .push("Envoi interrompu. Ferme Razer Synapse et vérifie les appareils.".into());
                return Err(messages.join("   /   "));
            }
            let settings = profile.settings(device);
            let result = if studio {
                hardware::apply_studio(&profile.scene)
            } else if advanced {
                hardware::apply_advanced(device, &settings)
            } else {
                hardware::apply(device, &settings, lights, performance)
            };
            let name = device.name();
            match result {
                Ok(()) if studio => {
                    messages.push(format!("{name} · scène envoyée, rendu à vérifier"))
                }
                Ok(()) => messages.push(format!("{name} · appliqué")),
                Err(reason) => {
                    failed = true;
                    messages.push(format!("{name} · {reason}"));
                }
            }
        }
    }
    if scope.sends_dock(profile) {
        if synapse_running() {
            messages.push("Dock · envoi interrompu, Synapse est actif.".into());
            return Err(messages.join("   /   "));
        }
        match hardware::apply_dock(&profile.dock) {
            Ok(()) => messages.push("Dock · commande envoyée".into()),
            Err(reason) => {
                failed = true;
                messages.push(format!("Dock · {reason}"));
            }
        }
    }
    let text = messages.join("   /   ");
    if failed { Err(text) } else { Ok(text) }
}

#[derive(Default)]
struct Links {
    profiles: Vec<Profile>,
    candidate: Option<usize>,
    last: Option<usize>,
}

impl Links {
    /// Require two consecutive samples. Keep the last profile when leaving a game.
    fn ready(&mut self, exe: Option<&str>) -> Option<usize> {
        // Never switch on an unknown, closing or protected foreground window.
        let Some(exe) = exe else {
            self.candidate = None;
            return None;
        };
        let next = self
            .profiles
            .iter()
            .position(|p| p.apps().any(|app| app == exe))
            .or_else(|| {
                self.profiles
                    .iter()
                    .position(|p| p.desktop)
                    .filter(|_| self.last.is_some())
            });
        let stable = self.candidate == next;
        self.candidate = next;
        if !stable || self.last == next {
            return None;
        }
        self.last = next;
        next
    }
}

#[derive(Default)]
struct Clutch(Option<(hardware::LiveDpi, Instant, u64)>);
impl Clutch {
    fn release(&mut self, send: &impl Fn(Event)) {
        if let Some((mut held, _, _)) = self.0.take() {
            let result = held.restore();
            drop(held);
            if let Err(e) = result {
                send(Event::Done(Err(e)))
            }
            if let Ok(Some(r)) = hardware::read(Device::Mouse)
                && let Some(xy) = r.dpi.zip(r.dpi_y)
            {
                send(Event::Dpi(xy))
            }
        }
    }
    fn change(&mut self, change: hardware::DpiChange, hold: Option<u64>, send: &impl Fn(Event)) {
        self.release(send);
        if synapse_running() {
            send(Event::Done(Err("DPI suspendus. Synapse est actif.".into())));
            return;
        }
        match hardware::LiveDpi::begin(change) {
            Ok(guard) => {
                send(Event::Dpi(guard.current()));
                if let Some(ticket) = hold {
                    self.0 = Some((guard, Instant::now() + Duration::from_secs(10), ticket));
                } else {
                    guard.keep();
                }
            }
            Err(e) => send(Event::Done(Err(e))),
        }
    }
}

// A running effect owns one verified endpoint. A disconnect must not redirect
// rows to a newly attached keyboard. Never retry a failed or partial frame.
struct Animation {
    output: hardware::StudioStream,
    meter: Option<crate::microphone::OutputMeter>,
    scene: Box<Scene>,
    motion: Motion,
    started: Instant,
    next_frame: Instant,
    limit: Option<Duration>,
}

impl Animation {
    const INTERVAL: Duration = Duration::from_millis(167);
    fn start(scene: Box<Scene>, motion: Motion, pid: u16, seconds: u32) -> Result<Self, String> {
        if !motion.active() || synapse_running() {
            return Err("Animation indisponible. Vérifie le mouvement et ferme Synapse.".into());
        }
        // Open and validate the meter before the first LED write, only for a
        // confirmed VU stream. A missing output never starts a simulated show.
        let meter = motion
            .uses_output_level()
            .then(crate::microphone::OutputMeter::open)
            .transpose()?;
        let first = Self::sample(&scene, motion, Duration::ZERO, meter.as_ref())?;
        let output = hardware::StudioStream::animate(&first, pid)?;
        let started = Instant::now();
        Ok(Self {
            output,
            meter,
            scene,
            motion,
            started,
            next_frame: started + Self::INTERVAL,
            limit: (seconds != 0).then(|| Duration::from_secs(u64::from(seconds))),
        })
    }

    fn sample(
        scene: &Scene,
        motion: Motion,
        elapsed: Duration,
        meter: Option<&crate::microphone::OutputMeter>,
    ) -> Result<Scene, String> {
        match meter {
            Some(meter) => motion.meter_frame(scene, meter.peak()?),
            None => motion.frame(scene, elapsed),
        }
    }

    fn finish(self) -> Result<String, String> {
        if synapse_running() {
            return Err("Animation arrêtée car Synapse est actif.".into());
        }
        self.output.finish(&self.scene)
    }

    fn tick(&mut self) -> Result<bool, String> {
        let now = Instant::now();
        let elapsed = now.duration_since(self.started);
        if self.limit.is_some_and(|d| elapsed >= d) {
            return Ok(false);
        }
        if synapse_running() {
            return Err("Animation interrompue car Synapse est actif.".into());
        }
        let frame = Self::sample(&self.scene, self.motion, elapsed, self.meter.as_ref())?;
        self.output.frame(&frame)?;
        self.next_frame = (now + Self::INTERVAL).max(Instant::now() + Duration::from_millis(10));
        Ok(true)
    }
}

fn unchanged(known: &Result<Vec<hardware::Detected>, String>) -> Result<(), String> {
    let current = hardware::inventory()?;
    if known.as_ref().ok() != Some(&current) {
        return Err("La liste des appareils a changé. Actualise avant de réessayer.".into());
    }
    Ok(())
}

#[derive(Default)]
struct Indicator(Option<(hardware::DockIndicator, Instant)>);

impl Indicator {
    fn schedule() -> Instant {
        Instant::now() + Duration::from_secs(20)
    }

    fn start(
        &mut self,
        palette: hardware::DockPalette,
        pid: u16,
        known: &Inventory,
    ) -> Result<(), String> {
        unchanged(known)?;
        if self.0.is_some() || synapse_running() {
            return Err("Vérifie le dock et ferme Synapse avant de démarrer l’indicateur.".into());
        }
        self.0 = Some((
            hardware::DockIndicator::start(palette, pid)?,
            Self::schedule(),
        ));
        Ok(())
    }

    fn stop(&mut self, send: &impl Fn(Event), cause: Option<String>) -> Result<(), String> {
        if let Some((indicator, _)) = self.0.take() {
            let status = if synapse_running() {
                Err("Indicateur arrêté. Synapse est actif, vérifie l’effet du dock.".to_string())
            } else {
                indicator.finish()
            };
            let result = match cause {
                None => status,
                Some(error) => Err(format!("{error} {}", status.unwrap_or_else(|e| e))),
            };
            send(Event::IndicatorEnded(result.clone()));
            result?;
        }
        Ok(())
    }

    fn tick(&mut self, send: &impl Fn(Event)) -> bool {
        if let Some((indicator, due)) = &mut self.0
            && *due <= Instant::now()
        {
            if synapse_running() {
                let _ = self.stop(send, None);
                return true;
            }
            if let Err(cause) = indicator.tick() {
                let _ = self.stop(send, Some(cause));
                return true;
            }
            *due = Self::schedule();
        }
        false
    }
}

impl Worker {
    #[cfg(test)]
    pub fn isolated() -> (Self, Receiver<Job>) {
        let (queue, jobs) = mpsc::channel();
        let (_, events) = mpsc::channel();
        (
            Self {
                queue,
                events,
                thread: None,
            },
            jobs,
        )
    }

    pub fn start(ctx: egui::Context) -> Self {
        let (queue, rx) = mpsc::channel();
        let (tx, events) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let send = |event| {
                let _ = tx.send(event);
                ctx.request_repaint();
            };
            let mut links = Links::default();
            let mut authorized = Ok(vec![]);
            let mut clutch = Clutch::default();
            let mut animation: Option<Animation> = None;
            let mut indicator = Indicator::default();
            let mut energy = crate::energy::Manager::default();
            let mut next_scan = Instant::now() + Duration::from_secs(60);
            let mut next_inventory = Instant::now();
            let mut known = Ok(Vec::new());
            let mut next_sample = Instant::now();
            loop {
                let until = if links.profiles.is_empty() {
                    next_scan
                } else {
                    next_scan.min(next_sample)
                };
                let until = energy.deadline(until.min(next_inventory));
                let until = indicator
                    .0
                    .as_ref()
                    .map_or(until, |(_, due)| until.min(*due));
                let until = animation
                    .as_ref()
                    .map_or(until, |a| until.min(a.next_frame));
                let until = if let Some((_, end, _)) = &clutch.0 {
                    until.min(*end)
                } else {
                    until
                };
                if clutch
                    .0
                    .as_ref()
                    .is_some_and(|(_, end, _)| *end <= Instant::now())
                {
                    clutch.release(&send);
                }
                let mut requested = false;
                let incoming = rx.recv_timeout(until.saturating_duration_since(Instant::now()));
                // Mutually exclusive with other writes. An explicit stop, clean shutdown
                // or another device transaction ends the stream using its original handle.
                if !matches!(
                    &incoming,
                    Err(RecvTimeoutError::Timeout)
                        | Ok(Job::Scan
                            | Job::Release(_)
                            | Job::Dpi(..)
                            | Job::StartIndicator(..)
                            | Job::StopIndicator)
                ) && let Some(a) = animation.take()
                {
                    send(Event::StreamEnded(a.finish()));
                    next_scan = Instant::now();
                }
                // A new lighting owner always releases the old brightness lease first.
                if matches!(
                    &incoming,
                    Ok(Job::StartIndicator(..)
                        | Job::Stream(..)
                        | Job::Apply(..)
                        | Job::OnboardTrial(..)
                        | Job::Auto(..)
                        | Job::Shutdown)
                ) && let Some(s) = energy.stop()
                {
                    send(Event::Power(s, false));
                }
                let scan = match incoming {
                    Ok(Job::Check(cmd)) => {
                        clutch.release(&send);
                        send(Event::Checked(unchanged(&known).and_then(|_| cmd.run())));
                        true
                    }
                    Ok(Job::Power(cmd)) => {
                        let s = energy.command(cmd);
                        send(Event::Power(s, true));
                        true
                    }
                    Err(RecvTimeoutError::Disconnected) | Ok(Job::Shutdown) => {
                        let _ = indicator.stop(&send, None);
                        return;
                    }
                    Ok(Job::StartIndicator(palette, pid)) => {
                        match indicator.start(palette, pid, &known) {
                            Err(reason) => send(Event::IndicatorEnded(Err(reason))),
                            Ok(()) => send(Event::Done(Ok(
                                "Indicateur du dock actif pour cette session.".into(),
                            ))),
                        }
                        true
                    }
                    Ok(Job::StopIndicator) => {
                        let _ = indicator.stop(&send, None);
                        true
                    }
                    Ok(Job::Stream(scene, motion, pid, seconds)) => {
                        clutch.release(&send);
                        match unchanged(&known)
                            .and_then(|_| Animation::start(scene, motion, pid, seconds))
                        {
                            Ok(a) => animation = Some(a),
                            Err(e) => send(Event::StreamEnded(Err(e))),
                        }
                        false
                    }
                    Ok(Job::StopStream) => false,
                    Ok(Job::Dpi(change, hold, at)) => {
                        if at.elapsed() < Duration::from_secs(1) {
                            clutch.change(change, hold, &send);
                        }
                        false
                    }
                    Ok(Job::Release(ticket)) => {
                        if clutch.0.as_ref().is_some_and(|(_, _, id)| *id == ticket) {
                            clutch.release(&send);
                        }
                        false
                    }
                    Ok(Job::SnapTap(request)) => {
                        clutch.release(&send);
                        send(Event::SnapTap(request.run()));
                        false
                    }
                    Ok(Job::Analog(request)) => {
                        clutch.release(&send);
                        send(Event::Analog(request.run()));
                        false
                    }
                    Ok(Job::OnboardTrial(task)) => {
                        clutch.release(&send);
                        let report =
                            unchanged(&known).and_then(|_| task.run(|| send(Event::TrialReady)));
                        send(Event::TrialEnd(report));
                        true
                    }
                    Ok(Job::MouseMap) => {
                        clutch.release(&send);
                        let result = crate::profiles::Config::path().and_then(|path| {
                            hardware::onboard::mouse_map::read(&path.with_file_name("affectations"))
                        });
                        send(Event::MouseMap(result.map(Box::new)));
                        false
                    }
                    Ok(Job::Onboard(request)) => {
                        clutch.release(&send);
                        send(Event::Onboard(request.run()));
                        false
                    }
                    Ok(Job::Scan) => {
                        requested = true;
                        true
                    }
                    Ok(Job::Apply(profile, scope, shown)) => {
                        clutch.release(&send);
                        requested = true;
                        send(Event::Done(unchanged(&shown).and_then(|_| {
                            if scope.sends_dock(&profile) {
                                indicator.stop(&send, None)?;
                            }
                            write(&profile, scope)
                        })));
                        true
                    }
                    Ok(Job::Auto(profiles, shown)) => {
                        authorized = shown;
                        links = Links {
                            profiles,
                            ..Links::default()
                        };
                        false
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        let mut changed = false;
                        if !links.profiles.is_empty() && Instant::now() >= next_sample {
                            next_sample = Instant::now() + Duration::from_secs(1);
                            if let Some(i) = links.ready(foreground_exe().as_deref()) {
                                clutch.release(&send);
                                let profile = &links.profiles[i];
                                send(Event::Automated(
                                    profile.name.clone(),
                                    if profile.sends_usb() {
                                        unchanged(&authorized).and_then(|_| {
                                            if profile.include_dock {
                                                indicator.stop(&send, None)?;
                                            }
                                            write(profile, Scope::Profile)
                                        })
                                    } else {
                                        write(profile, Scope::Profile)
                                    },
                                ));
                                changed = true;
                            }
                        }
                        changed
                    }
                };
                if let Some(mut a) = animation.take() {
                    if Instant::now() >= a.next_frame {
                        match a.tick() {
                            Ok(true) => animation = Some(a),
                            Ok(false) => {
                                send(Event::StreamEnded(a.finish()));
                                next_scan = Instant::now();
                            }
                            Err(e) => {
                                // Never compete with Synapse or re-issue a failed row.
                                let why = if synapse_running() {
                                    e
                                } else {
                                    a.output.after_interruption(e)
                                };
                                send(Event::StreamEnded(Err(why)));
                                next_scan = Instant::now();
                            }
                        }
                    } else {
                        animation = Some(a);
                    }
                }
                // Cheap discovery does not send feature reports. Refresh values only on
                // a topology change, explicit request, or the periodic battery check.
                let indicator_stopped = indicator.tick(&send);
                let power_change = energy.poll();
                let refresh = scan
                    || power_change.is_some()
                    || indicator_stopped
                    || Instant::now() >= next_scan;
                if let Some(s) = power_change {
                    send(Event::Power(s, false));
                }
                if refresh || Instant::now() >= next_inventory {
                    let inventory = hardware::inventory();
                    next_inventory = Instant::now() + Duration::from_secs(3);
                    if !refresh && inventory == known {
                        continue;
                    }
                    if inventory != known {
                        if let Some(s) = energy.stop() {
                            send(Event::Power(s, false));
                        }
                        let _ = indicator.stop(&send, None);
                    }
                    if inventory != known
                        && let Some(a) = animation.take()
                    {
                        // Only the original handle is allowed to restore the previous effect.
                        send(Event::StreamEnded(a.finish()));
                    }
                    known = inventory.clone();
                    let state = Box::new(Snapshot::scan(inventory));
                    // The receiver remains enumerated even while the wireless
                    // mouse sleeps. Recheck after wake without reapplying a profile.
                    let interval = if state.sleeping_receiver() && animation.is_none() {
                        8
                    } else {
                        60
                    };
                    send(Event::Read { state, requested });
                    next_scan = Instant::now() + Duration::from_secs(interval);
                }
            }
        });
        let _ = queue.send(Job::Scan);
        Self {
            queue,
            events,
            thread: Some(thread),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::Config;

    #[test]
    fn one_application_per_stable_foreground_change() {
        let mut cfg = Config::default();
        cfg.current_mut().exe = "Game.exe".into();
        let mut links = Links {
            profiles: cfg.profiles,
            ..Default::default()
        };
        let actual = [
            "game.exe", "chat.exe", "game.exe", "game.exe", "game.exe", "chat.exe", "chat.exe",
            "game.exe", "game.exe",
        ]
        .map(|app| links.ready(Some(app)));
        assert_eq!(
            actual,
            [None, None, None, Some(0), None, None, None, None, Some(0)]
        );
    }

    #[test]
    fn switch_back_only_after_a_game_and_a_stable_known_app() {
        let mut cfg = Config::default();
        cfg.current_mut().desktop = true;
        cfg.duplicate();
        cfg.current_mut().exe = "Game.exe,launcher.exe".into();
        let mut links = Links {
            profiles: cfg.profiles,
            ..Default::default()
        };
        let apps = [
            Some("desk.exe"),
            Some("desk.exe"),
            Some("launcher.exe"),
            Some("game.exe"),
            None,
            None,
            Some("desk.exe"),
            Some("desk.exe"),
        ];
        assert_eq!(
            apps.map(|a| links.ready(a)),
            [None, None, None, Some(1), None, None, None, Some(0)]
        );
    }
    #[test]
    fn scope_isolates_the_other_settings() {
        assert_eq!(Scope::Performance.groups(Device::Keyboard), (false, false));
        assert_eq!(
            Scope::Lights(Device::Mouse).groups(Device::Keyboard),
            (false, false)
        );
        assert_eq!(Scope::BothLights.groups(Device::Mouse), (true, false));
        assert_eq!(Scope::Profile.groups(Device::Keyboard), (true, false));
    }
}
