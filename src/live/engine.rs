use super::*;
use crate::{gamepad_output::Gamepad, shortcuts};
use rustsynapse::hardware::analog;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
};
use windows_sys::Win32::UI::{
    Input::KeyboardAndMouse::*, WindowsAndMessaging::GetForegroundWindow,
};

#[derive(Default, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, Debug)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Pad {
    #[default]
    Off,
    Stick,
    Racing,
    Buttons,
}
#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rule {
    pub source: u8,
    pub first: String,
    pub second: String,
    pub low: u8,
    pub high: u8,
    pub delay: u16,
    pub replace: bool,
}
impl Default for Rule {
    fn default() -> Self {
        Self {
            source: 18,
            first: String::new(),
            second: "Maj".into(),
            low: 10,
            high: 30,
            delay: 250,
            replace: false,
        }
    }
}
#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Preset {
    pub analog: bool,
    pub pad: Pad,
    pub ramp: u16,
    pub rules: Vec<Rule>,
}
impl Default for Preset {
    fn default() -> Self {
        Self {
            analog: false,
            pad: Pad::Off,
            ramp: 240,
            rules: vec![Rule::default()],
        }
    }
}
pub(super) fn sources() -> impl Iterator<Item = (u8, &'static str)> {
    analog::keys().filter(|(_, name)| {
        name.len() == 1 && name.as_bytes()[0].is_ascii_uppercase()
            || *name == "Espace"
            || name
                .strip_prefix('F')
                .is_some_and(|s| s.parse::<u8>().is_ok_and(|n| (1..=12).contains(&n)))
    })
}
pub(super) const BUTTONS: [(&str, u16); 10] = [
    ("Xbox A", 0x1000),
    ("Xbox B", 0x2000),
    ("Xbox X", 0x4000),
    ("Xbox Y", 0x8000),
    ("Xbox LB", 0x100),
    ("Xbox RB", 0x200),
    ("Xbox ↑", 1),
    ("Xbox ↓", 2),
    ("Xbox ←", 4),
    ("Xbox →", 8),
];
fn vk(name: &str) -> Option<u16> {
    match name {
        "Maj" => Some(VK_LSHIFT),
        "Ctrl" => Some(VK_LCONTROL),
        "Espace" => Some(VK_SPACE),
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_uppercase() => Some(s.as_bytes()[0] as u16),
        _ => name
            .strip_prefix('F')?
            .parse::<u16>()
            .ok()
            .filter(|i| (1..=24).contains(i) && name == format!("F{i}"))
            .map(|i| VK_F1 + i - 1),
    }
}
fn source(id: u8) -> Result<u16, String> {
    sources()
        .find(|&(key, _)| id == key)
        .and_then(|(_, name)| vk(name))
        .ok_or_else(|| "Touche source inconnue.".into())
}
impl Preset {
    fn ids(&self) -> Vec<u8> {
        let mut ids = if matches!(self.pad, Pad::Stick | Pad::Racing) {
            vec![18, 31, 32, 33]
        } else {
            Vec::new()
        };
        for r in &self.rules {
            if !ids.contains(&r.source) {
                ids.push(r.source)
            }
        }
        ids
    }
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.rules.len() > 8 || !(20..=1500).contains(&self.ramp) {
            return Err(
                "Choisis jusqu’à huit doubles actions et une progression de 20 à 1 500 ms.".into(),
            );
        }
        let mut used = BTreeSet::new();
        let ids = self
            .ids()
            .into_iter()
            .map(source)
            .collect::<Result<Vec<_>, _>>()?;
        for r in &self.rules {
            if !used.insert(r.source)
                || !(1..=39).contains(&r.low)
                || r.high <= r.low
                || r.high > 40
                || !(40..=2000).contains(&r.delay)
            {
                return Err("Vérifie les doublons, les seuils et la durée de maintien.".into());
            }
            if r.second.is_empty() {
                return Err("Choisis une deuxième action.".into());
            }
            for dst in [&r.first, &r.second].into_iter().filter(|s| !s.is_empty()) {
                match vk(dst) {
                    Some(k) if !ids.contains(&k) => {}
                    Some(_) => return Err("Une sortie ne peut pas être une touche source.".into()),
                    None if self.pad != Pad::Off && BUTTONS.iter().any(|&(n, _)| n == dst) => {}
                    _ => {
                        return Err(
                            "Sortie indisponible. Pour une commande Xbox, active la manette."
                                .into(),
                        );
                    }
                }
            }
        }
        Ok(())
    }
}
#[derive(Default, Clone, Copy)]
struct Stage {
    first: bool,
    second: bool,
}
fn threshold(value: u16, tenths: u8, was: bool) -> bool {
    let t = u16::from(tenths) * 1638;
    value
        >= if was {
            t.saturating_sub(2457).max(1)
        } else {
            t
        }
}
impl Stage {
    fn step(&mut self, rule: &Rule, raw: u16, held: Option<u32>, analog: bool) {
        if analog {
            self.first = threshold(raw, rule.low, self.first);
            self.second = self.first && threshold(raw, rule.high, self.second);
        } else {
            self.first = held.is_some();
            self.second = held.is_some_and(|ms| ms >= u32::from(rule.delay));
        }
    }
}

#[derive(Default, PartialEq, Eq, Clone, Copy, Debug)]
struct Axes {
    i: i16,
    j: i16,
    left: u8,
    right: u8,
    buttons: u16,
}
fn position(pad: Pad, v: &[u16]) -> Axes {
    let mut a = Axes::default();
    if !matches!(pad, Pad::Stick | Pad::Racing) {
        return a;
    }
    let axis = |p: u16, n: u16| ((i32::from(p) - i32::from(n)) / 2) as i16;
    a.i = axis(v[3], v[1]);
    if pad == Pad::Stick {
        a.j = axis(v[0], v[2]);
    } else {
        a.left = (v[2] / 257) as u8;
        a.right = (v[0] / 257) as u8;
    }
    a
}
fn amount(ms: Option<u32>, ramp: u16) -> u16 {
    (ms.unwrap_or_default().min(u32::from(ramp)) * 65535 / u32::from(ramp)) as u16
}
#[derive(Default)]
struct Output {
    window: usize,
    keys: BTreeSet<u16>,
    pad: Option<Gamepad>,
    last: Axes,
}
impl Output {
    fn apply(&mut self, want: &BTreeSet<u16>, axes: Axes) -> Result<(), String> {
        for key in self.keys.difference(want).copied().collect::<Vec<_>>() {
            shortcuts::game_key(self.window, key, false)?;
            self.keys.remove(&key);
        }
        for &key in want {
            if !self.keys.contains(&key) {
                shortcuts::game_key(self.window, key, true)?;
                self.keys.insert(key);
            }
        }
        if self.last != axes
            && let Some(pad) = &mut self.pad
        {
            pad.update(axes.i, axes.j, axes.left, axes.right, axes.buttons)?;
            self.last = axes;
        }
        Ok(())
    }
    fn clear(&mut self) -> Result<(), String> {
        self.apply(&BTreeSet::new(), Axes::default())
    }
}
impl Drop for Output {
    fn drop(&mut self) {
        for &key in &self.keys {
            let _ = shortcuts::game_key(self.window, key, false);
        }
        // Gamepad's own destructor neutralises and removes only our pad.
    }
}
fn foreground() -> usize {
    unsafe { GetForegroundWindow() as usize }
}
fn pressed(key: u16) -> bool {
    unsafe { GetAsyncKeyState(key.into()) < 0 }
}
fn allowed(apps: &[String]) -> bool {
    shortcuts::foreground_exe().is_some_and(|s| {
        apps.contains(&s)
            && ![
                "rustsynapse",
                "rustmeeter",
                "sillage",
                "aurora",
                "luma",
                "rustpilot",
            ]
            .iter()
            .any(|name| s.starts_with(name))
    })
}
fn evaluate(
    p: &Preset,
    indices: &[usize],
    stages: &mut [Stage],
    depths: &[u16],
    held: &[Option<u32>],
) -> (BTreeSet<u16>, Axes) {
    let mut want = BTreeSet::new();
    let mut axes = position(p.pad, depths);
    let mut add = |name: &str| {
        if let Some(key) = vk(name) {
            want.insert(key);
        }
        if let Some(&(_, mask)) = BUTTONS.iter().find(|&&(n, _)| name == n) {
            axes.buttons |= mask;
        }
    };
    for ((stage, rule), &i) in stages.iter_mut().zip(&p.rules).zip(indices) {
        stage.step(rule, depths[i], held[i], p.analog);
        if stage.first && (!rule.replace || !stage.second) {
            add(&rule.first)
        }
        if stage.second {
            add(&rule.second)
        }
    }

    (want, axes)
}
pub(super) fn timed_second(ms: u64) -> bool {
    let mut stage = Stage::default();
    stage.step(
        &Rule::default(),
        0,
        Some(ms.min(u32::MAX as u64) as u32),
        false,
    );
    stage.second
}
impl Preset {
    pub(crate) fn preview(
        &self,
        source_id: u8,
        hold: Option<u32>,
        depth: Option<u8>,
    ) -> Result<Value, String> {
        self.validate()?;
        if self.analog != depth.is_some()
            || self.analog == hold.is_some()
            || depth.is_some_and(|d| d > 40)
            || hold.is_some_and(|ms| ms > 60000)
        {
            return Err("Indique uniquement hold_ms (0–60000) en maintien ou depth_tenths (0–40) en profondeur.".into());
        }
        let ids = self.ids();
        let k = ids
            .iter()
            .position(|&id| id == source_id)
            .ok_or("Touche absente de ce réglage.")?;
        let indices = self
            .rules
            .iter()
            .map(|r| {
                ids.iter()
                    .position(|&id| id == r.source)
                    .expect("validated")
            })
            .collect::<Vec<_>>();
        let mut stages = vec![Stage::default(); indices.len()];
        let mut held = vec![None; ids.len()];
        let mut depths = vec![0; ids.len()];
        held[k] = hold;
        depths[k] = depth
            .map(|d| u16::from(d) * 1638)
            .unwrap_or_else(|| amount(hold, self.ramp));
        let (keys, axes) = evaluate(self, &indices, &mut stages, &depths, &held);
        let activated = stages.iter().any(|s| s.second);
        held.fill(None);
        depths.fill(0);
        let (released, neutral) = evaluate(self, &indices, &mut stages, &depths, &held);
        Ok(
            json!({"simulated":true,"sent":false,"second":activated,"keys_vk":keys,"stick":[axes.i,axes.j],"lt":axes.left,"rt":axes.right,"buttons":axes.buttons,"neutral_after_release":released.is_empty()&&neutral==Axes::default()}),
        )
    }
}
fn virtual_allowed(apps: &[String], rocket_running: bool) -> bool {
    !rocket_running
        && !apps
            .iter()
            .any(|a| a.eq_ignore_ascii_case("RocketLeague.exe"))
}
#[test]
fn rocket_league_prevents_even_an_unfocused_pad() {
    assert!(!virtual_allowed(&["RocketLeague.exe".into()], false));
    assert!(!virtual_allowed(&["jeu.exe".into()], true));
    assert!(virtual_allowed(&["jeu.exe".into()], false));
}
fn play(p: Preset, apps: Vec<String>, stop: Arc<AtomicBool>) -> Result<(), String> {
    let ids = p.ids();
    let keys = ids
        .iter()
        .copied()
        .map(source)
        .collect::<Result<Vec<_>, _>>()?;
    let mut output = Output::default();
    if p.pad != Pad::Off {
        gamepad_output::status()?;
        if !virtual_allowed(&apps, crate::worker::rocket_league()) {
            return Err("Sortie manette bloquée pour Rocket League.".into());
        }
    }
    let indices = p
        .rules
        .iter()
        .map(|r| {
            ids.iter()
                .position(|&id| id == r.source)
                .expect("validated key")
        })
        .collect::<Vec<_>>();
    let mut stages = vec![Stage::default(); indices.len()];
    let mut times = vec![None; ids.len()];
    let mut elapsed = vec![None; ids.len()];
    let mut depths = vec![0; ids.len()];
    let mut stream = None;
    let mut ready = false;
    let mut last_packet = Instant::now();
    let mut last_device_check: Option<Instant> = None;
    let mut last_check = Instant::now();
    let mut accepted = false;
    while !stop.load(Ordering::Acquire) {
        let now = Instant::now();
        let window = foreground();
        if window != output.window || last_check.elapsed() >= Duration::from_millis(500) {
            if window != output.window {
                last_device_check = None;
                output.clear()?;
                output.pad = None;
                output.window = window;
                ready = false;
                times.fill(None);
                stages.fill(Stage::default());
                depths.fill(0);
                stream = None;
            }
            accepted = window != 0 && allowed(&apps) && foreground() == window;
            if accepted && last_device_check.is_none_or(|t| t.elapsed() >= Duration::from_secs(2)) {
                if !rustsynapse::hardware::analog::depth::present()? {
                    return Err("Huntsman V3 Pro déconnecté.".into());
                }
                last_device_check = Some(now);
            }
            if p.pad != Pad::Off && crate::worker::rocket_league() {
                return Err("Manette retirée pour Rocket League.".into());
            }
            if crate::worker::synapse_running() {
                return Err("Arrêt des commandes pendant la session Synapse.".into());
            }
            last_check = now;
        }
        if !accepted {
            output.clear()?;
            output.pad = None;
            ready = false;
            stream = None;
            thread::sleep(Duration::from_millis(40));
            continue;
        }
        if foreground() != window {
            output.clear()?;
            continue;
        }
        if pressed(VK_ESCAPE) {
            break;
        }
        if p.pad != Pad::Off && output.pad.is_none() {
            if foreground() != window || !allowed(&apps) || crate::worker::rocket_league() {
                break;
            }
            output.pad = Some(Gamepad::connect()?);
            continue;
        }
        if p.analog {
            if stream.is_none() {
                stream = Some(Stream::start(&ids)?);
                last_packet = now;
            }
            let Some(sensor) = &mut stream else { break };
            if let Some(packet) = sensor.poll(Duration::from_millis(8))? {
                last_packet = now;
                depths = packet;
            } else {
                if last_packet.elapsed() > Duration::from_millis(160)
                    && (depths.iter().any(|&v| v > 0) || !output.keys.is_empty())
                {
                    return Err("Signal de profondeur interrompu. Commandes relâchées.".into());
                }
                continue;
            }
        } else {
            thread::sleep(Duration::from_millis(4));
            for (i, &key) in keys.iter().enumerate() {
                if pressed(key) {
                    times[i].get_or_insert(now);
                } else {
                    times[i] = None;
                }
                depths[i] = amount(
                    times[i].map(|t| now.saturating_duration_since(t).as_millis() as u32),
                    p.ramp,
                );
            }
        }
        if !ready {
            ready = if p.analog {
                depths.iter().all(|&d| d < 800)
            } else {
                times.iter().all(Option::is_none)
            };
            continue;
        }
        for (elapsed, t) in elapsed.iter_mut().zip(&times) {
            *elapsed = t.map(|at| now.saturating_duration_since(at).as_millis() as u32);
        }
        let (want, axes) = evaluate(&p, &indices, &mut stages, &depths, &elapsed);
        if foreground() != window || stop.load(Ordering::Acquire) {
            output.clear()?;
            continue;
        }
        if pressed(VK_MENU)
            || pressed(VK_LWIN)
            || pressed(VK_RWIN)
            || (pressed(VK_CONTROL) && !output.keys.contains(&VK_LCONTROL))
        {
            output.clear()?;
            ready = false;
            continue;
        }
        output.apply(&want, axes)?;
    }
    output.clear()
}

pub(super) struct Run {
    pub profile: usize,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<Result<(), String>>>,
}
impl Run {
    pub fn spawn(p: Preset, apps: Vec<String>, profile: usize) -> Result<Self, String> {
        p.validate()?;
        if apps.is_empty() || p.ids().is_empty() {
            return Err("Associe un jeu au profil et choisis au moins une commande.".into());
        }
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let worker = thread::Builder::new()
            .name("Commandes du jeu".into())
            .spawn(move || play(p, apps, flag))
            .map_err(|e| e.to_string())?;
        Ok(Self {
            profile,
            stop,
            worker: Some(worker),
        })
    }
    pub fn done(&self) -> bool {
        self.worker.as_ref().is_none_or(|t| t.is_finished())
    }
    pub fn finish(&mut self) -> Result<(), String> {
        self.stop.store(true, Ordering::Release);
        if let Some(job) = self.worker.take() {
            return job.join().map_err(|_| "Commandes interrompues.")?;
        }
        Ok(())
    }
}
impl Drop for Run {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn short_and_long_physical_durations_have_different_results() {
        let mut p = Preset::default();
        p.rules[0].source = 118;
        for (ms, stage2) in [
            (0, false),
            (123, false),
            (249, false),
            (250, true),
            (605, true),
        ] {
            let v = p.preview(118, Some(ms), None).unwrap();
            assert_eq!(v["second"], stage2);
            assert_eq!(
                v["keys_vk"],
                if stage2 {
                    json!([VK_LSHIFT])
                } else {
                    json!([])
                }
            );
            assert_eq!(v["neutral_after_release"], true);
            assert_eq!(v["sent"], false);
            assert_eq!(timed_second(ms.into()), stage2);
        }
    }
    #[test]
    fn hysteresis_separates_down_and_up() {
        let mut p = Preset {
            analog: true,
            ..Default::default()
        };
        p.rules[0].first = "F16".into();
        p.rules[0].replace = true;
        let mut stages = [Stage::default()];
        for (tenths, expected) in [
            (9, None),
            (10, Some(VK_F16)),
            (29, Some(VK_F16)),
            (30, Some(VK_LSHIFT)),
            (29, Some(VK_LSHIFT)),
            (28, Some(VK_F16)),
            (9, Some(VK_F16)),
            (8, None),
            (0, None),
        ] {
            let (keys, axes) = evaluate(&p, &[0], &mut stages, &[tenths * 1638], &[None]);
            assert_eq!(keys, expected.into_iter().collect());
            assert_eq!(axes, Axes::default());
        }
    }
    #[test]
    fn opposing_keys_cancel_steering_and_independent_triggers_work() {
        let p = Preset {
            pad: Pad::Racing,
            rules: vec![],
            ..Default::default()
        };
        assert_eq!(p.ids(), [18, 31, 32, 33]);
        for (id, stick, lt, rt) in [
            (18, 0, 0, 255),
            (31, -32767, 0, 0),
            (32, 0, 255, 0),
            (33, 32767, 0, 0),
        ] {
            let v = p.preview(id, Some(300), None).unwrap();
            assert_eq!(v["stick"], json!([stick, 0]));
            assert_eq!(v["lt"], lt);
            assert_eq!(v["rt"], rt);
            assert_eq!(v["neutral_after_release"], true);
        }
        let a = position(Pad::Racing, &[65535, 65535, 65535, 65535]);
        assert_eq!((a.i, a.left, a.right), (0, 255, 255));
        assert_eq!(position(Pad::Stick, &[65535, 0, 0, 0]).j, 32767);
        assert_eq!(position(Pad::Stick, &[0, 0, 65535, 0]).j, -32767);
        assert_eq!(amount(Some(120), 240), 32767);
        assert_eq!(amount(None, 240), 0);
    }
    #[test]
    fn no_feedback_or_ambiguous_units() {
        let mut p = Preset::default();
        assert!(p.preview(18, Some(50), Some(25)).is_err());
        assert!(p.preview(18, None, None).is_err());
        assert!(p.preview(118, Some(500), None).is_err());
        p.rules[0].second = "Z".into();
        assert!(p.validate().is_err());
        p.rules[0].second = "Xbox A".into();
        assert!(p.validate().is_err());
        p.pad = Pad::Buttons;
        assert!(p.validate().is_ok());
        assert_eq!(p.preview(18, Some(300), None).unwrap()["buttons"], 0x1000);
        p.rules.push(p.rules[0].clone());
        assert!(p.validate().is_err());
    }
    #[test]
    fn full_release_is_neutral_even_at_minimum_sensitivity() {
        let mut p = Preset {
            analog: true,
            ..Default::default()
        };
        p.rules[0].low = 1;
        p.rules[0].high = 2;
        p.rules[0].first = "F14".into();
        let v = p.preview(18, None, Some(40)).unwrap();
        assert_eq!(v["second"], true);
        assert_eq!(v["neutral_after_release"], true);
        assert!(p.preview(18, None, Some(41)).is_err());
    }
    #[test]
    fn defaults_do_not_change_old_profiles_or_arm_an_output() {
        let before = crate::Config::default();
        let bytes = serde_json::to_value(&before).unwrap();
        assert!(bytes["profiles"][0].get("live").is_none());
        let mut restored: crate::Config = serde_json::from_value(bytes).unwrap();
        assert_eq!(restored, before);
        let preset = Preset::default();
        assert_eq!(preset.pad, Pad::Off);
        restored.current_mut().live = Some(preset);
        restored.validate().unwrap();
        assert_eq!(
            serde_json::from_value::<crate::Config>(serde_json::to_value(&restored).unwrap())
                .unwrap(),
            restored
        );
    }
}
