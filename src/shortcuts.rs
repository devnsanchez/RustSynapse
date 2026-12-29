//! Hotkeys are registered on a dedicated, sleeping Win32 thread. No keyboard hook.
mod actions;
pub(crate) mod azerty;
pub(crate) mod firmware;
mod player;
pub(crate) use player::game_key;
pub(crate) mod runtime;
#[cfg(test)]
mod tests;

use crate::{assignments::Playback, commands::Command};
use actions::{Button, MouseAction, Step, sequence};
use runtime::listen;
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::Path,
    ptr::{null, null_mut},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{HANDLE, POINT, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::LibraryLoader::GetModuleHandleW,
    System::Threading::{
        CreateEventW, INFINITE, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW, SetEvent, WaitForSingleObject,
    },
    UI::{
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::{
            CallNextHookEx, GA_ROOT, GetAncestor, GetCursorPos, GetForegroundWindow,
            GetWindowThreadProcessId, HC_ACTION, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT,
            MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW, QS_ALLINPUT,
            SetCursorPos, SetWindowsHookExW, UnhookWindowsHookEx, WH_MOUSE_LL, WM_HOTKEY,
            WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEWHEEL, WM_QUIT, WM_XBUTTONDOWN,
            WM_XBUTTONUP, WindowFromPoint, XBUTTON1, XBUTTON2,
        },
    },
};

/// Only expose the file name. A protected or closing application is unknown.
pub fn foreground_exe() -> Option<String> {
    let mut pid = 0;
    let mut path = vec![0_u16; 32768];
    let mut len = path.len() as u32;
    // SAFETY: all output buffers are valid for the call, and the query handle
    // has one owner even if the foreground changes during the query.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() || GetWindowThreadProcessId(hwnd, &mut pid) == 0 {
            return None;
        }
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let process = OwnedHandle::from_raw_handle(handle);
        if QueryFullProcessImageNameW(process.as_raw_handle(), 0, path.as_mut_ptr(), &mut len) == 0
            || hwnd != GetForegroundWindow()
        {
            return None;
        }
    }
    let path = String::from_utf16(&path[..len as usize]).ok()?;
    Some(Path::new(&path).file_name()?.to_str()?.to_lowercase())
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub name: String,
    pub trigger: String,
    pub sequence: String,
}

impl Rule {
    /// An empty editor row is a draft only while nothing can run it.
    /// Assignments, imported macros and nested calls expand their targets
    /// separately and reject an empty body before installing anything.
    pub(crate) fn draft(&self) -> bool {
        self.trigger.trim().is_empty()
            && self.sequence.len() <= 65536
            && self.sequence.trim().is_empty()
    }
}

pub const MAX_STEPS: usize = 512;
pub const MAX_RULES: usize = 256;
pub const MOUSE_ACTIONS: [&str; 10] = [
    "Clic gauche",
    "Clic droit",
    "Clic molette",
    "Bouton 4",
    "Bouton 5",
    "Molette haut",
    "Molette bas",
    "Double clic",
    "Molette gauche",
    "Molette droite",
];

pub const MEDIA: [&str; 7] = [
    "Lecture / pause",
    "Piste suivante",
    "Piste précédente",
    "Arrêter",
    "Volume haut",
    "Volume bas",
    "Muet",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
struct Chord {
    mods: u32,
    key: u16,
}

fn chord(text: &str) -> Result<Chord, String> {
    let upper = text.to_uppercase();
    let mut parts = upper.split('+').map(str::trim);
    let key = match parts.next_back().unwrap_or_default() {
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => s.as_bytes()[0] as u16,
        "SPACE" | "ESPACE" => VK_SPACE,
        "RETURN" | "ENTER" | "ENTRÉE" | "ENTREE" => VK_RETURN,
        "TAB" => VK_TAB,
        "RETOUR" | "RETOUR ARRIÈRE" | "BACKSPACE" => VK_BACK,
        "SUPPR" | "SUPPRIMER" | "DEL" | "DELETE" => VK_DELETE,
        "ESC" | "ÉCHAP" | "ECHAP" => VK_ESCAPE,
        "UP" | "HAUT" => VK_UP,
        "DOWN" | "BAS" => VK_DOWN,
        "LEFT" | "GAUCHE" => VK_LEFT,
        "RIGHT" | "DROITE" => VK_RIGHT,
        "INS" | "INSER" | "INSERT" => VK_INSERT,
        "HOME" | "DÉBUT" | "DEBUT" => VK_HOME,
        "END" | "FIN" => VK_END,
        "PGUP" | "PAGEUP" | "PAGE HAUT" => VK_PRIOR,
        "PGDN" | "PAGEDOWN" | "PAGE BAS" => VK_NEXT,
        "NUM*" => VK_MULTIPLY,
        "NUM-" => VK_SUBTRACT,
        "NUM/" => VK_DIVIDE,
        "NUM." => VK_DECIMAL,
        "NUMPLUS" => VK_ADD,
        s if s.len() == 4 && s.starts_with("NUM") && s.as_bytes()[3].is_ascii_digit() => {
            VK_NUMPAD0 + u16::from(s.as_bytes()[3] - b'0')
        }
        "LECTURE / PAUSE" => VK_MEDIA_PLAY_PAUSE,
        "PISTE SUIVANTE" => VK_MEDIA_NEXT_TRACK,
        "PISTE PRÉCÉDENTE" => VK_MEDIA_PREV_TRACK,
        "ARRÊTER" => VK_MEDIA_STOP,
        "VOLUME HAUT" => VK_VOLUME_UP,
        "VOLUME BAS" => VK_VOLUME_DOWN,
        "MUET" => VK_VOLUME_MUTE,
        "" => return Err("Touche manquante.".into()),
        s => match s.strip_prefix('F').and_then(|n| n.parse::<u16>().ok()) {
            Some(n @ 1..=24) => VK_F1 + n - 1,
            _ => azerty::extra_key(s).ok_or_else(|| format!("Touche « {s} » inconnue."))?,
        },
    };
    let mut mods = 0;
    for modifier in parts {
        let flag = match modifier {
            "CTRL" | "CONTROL" => MOD_CONTROL,
            "ALT" => MOD_ALT,
            "SHIFT" | "MAJ" => MOD_SHIFT,
            _ => return Err("Utilisez Ctrl, Alt ou Maj avant la touche.".into()),
        };
        if mods & flag != 0 {
            return Err("Modificateur en double.".into());
        }
        mods |= flag;
    }
    if (mods & MOD_ALT != 0 && matches!(key, VK_TAB | VK_F4 | VK_ESCAPE | VK_SPACE))
        || (mods & MOD_CONTROL != 0 && key == VK_ESCAPE)
        || (mods & MOD_ALT != 0 && mods & MOD_CONTROL != 0 && key == VK_DELETE)
    {
        return Err("Combinaison système réservée.".into());
    }
    Ok(Chord { mods, key })
}

pub(crate) struct Binding {
    name: String,
    trigger: Chord,
    steps: Vec<Step>,
    mode: Playback,
    command: Option<Command>,
}

impl Binding {
    pub(crate) fn set_playback(&mut self, mode: Playback) {
        self.mode = mode;
    }
    pub(crate) fn set_command(&mut self, cmd: Command) {
        self.command = Some(cmd);
    }
}

fn codes(step: Chord) -> Vec<u16> {
    let mut keys = Vec::with_capacity(4);
    for (flag, key) in [
        (MOD_CONTROL, VK_CONTROL),
        (MOD_SHIFT, VK_SHIFT),
        (MOD_ALT, VK_MENU),
    ] {
        if step.mods & flag != 0 {
            keys.push(key);
        }
    }
    keys.push(step.key);
    keys
}

pub(crate) fn chord_codes(text: &str) -> Result<Vec<u16>, String> {
    chord(text).map(codes)
}

pub fn split_repeat(text: &str) -> (&str, u8) {
    match text.rsplit_once('×') {
        Some((base, n)) => (base.trim_end(), n.trim().parse().unwrap_or(0)),
        None => (text, 1),
    }
}

pub fn delay(text: &str) -> Option<u32> {
    text.trim().strip_suffix("ms")?.trim().parse().ok()
}

pub fn check_shortcut(text: &str) -> Result<(), String> {
    actions::shortcut(text)
}

fn global_chord(text: &str) -> Result<Chord, String> {
    let c = chord(text)?;
    if c.mods & (MOD_CONTROL | MOD_ALT) == 0 || matches!(c.key, VK_F12 | VK_DELETE | VK_BACK) {
        return Err("Utilise Ctrl ou Alt avec une touche autre que F12, Suppr ou Retour.".into());
    }
    Ok(c)
}

pub(crate) fn check_trigger(text: &str) -> Result<(), String> {
    global_chord(text).map(drop)
}

pub fn check_sequence(text: &str) -> Result<(), String> {
    sequence(text).map(drop)
}

/// Inspect the same validated events as the player without registering
/// shortcuts or creating input. Counts include repetitions and nested calls.
pub(crate) fn timing(text: &str) -> Result<(usize, u64, u64), String> {
    let mut min_ms = 0;
    let mut max_ms = 0;
    let mut actions = 0;
    for step in sequence(text)? {
        let (cost, ms) = step.cost();
        actions += cost;
        min_ms += if let Step::Random(lo, _) = step {
            u64::from(lo)
        } else {
            ms
        };
        max_ms += ms;
    }
    Ok((actions, min_ms, max_ms))
}

fn parse(rules: &[Rule]) -> Result<Vec<Binding>, String> {
    if rules.len() > MAX_RULES {
        return Err(format!("{MAX_RULES} macros maximum."));
    }
    let mut bindings: Vec<Binding> = Vec::new();
    for (i, rule) in rules.iter().enumerate() {
        let name = rule.name.trim();
        if name.is_empty() || name.chars().count() > 64 || rule.name.contains(char::is_control) {
            return Err(format!(
                "Macro {} · Donnez un nom de 1 à 64 caractères.",
                i + 1
            ));
        }
        if rules[..i]
            .iter()
            .any(|other| other.name.trim().eq_ignore_ascii_case(name))
        {
            return Err(format!("Plusieurs macros portent le nom « {name} »."));
        }
        if rule.trigger.len() > 80 {
            return Err(format!("{name} · Raccourci trop long."));
        }
        if rule.draft() {
            continue;
        }
        let trigger = if rule.trigger.trim().is_empty() {
            Chord { mods: 0, key: 0 }
        } else {
            global_chord(&rule.trigger).map_err(|why| format!("{name} · {why}"))?
        };
        if trigger.key != 0 && bindings.iter().any(|b| b.trigger == trigger) {
            return Err(format!("{name} · Raccourci déjà utilisé."));
        }
        let steps = crate::program::expand(&rule.sequence, rules)
            .and_then(|text| sequence(&text))
            .map_err(|why| format!("{name} · {why}"))?;
        bindings.push(Binding {
            name: name.into(),
            trigger,
            steps,
            mode: Playback::Once,
            command: None,
        });
    }
    check_overlap(&bindings, &bindings)?;
    Ok(bindings)
}

pub const SIDE: u32 = 1 << 16;
pub const SIDE_5: u32 = 1 << 17;
pub const WHEEL_UP: u16 = 0x100;
pub const WHEEL_DOWN: u16 = 0x101;
pub const WHEEL_LEFT: u16 = 0x102;
pub const WHEEL_RIGHT: u16 = 0x103;

fn side_button(mods: u32) -> Option<u16> {
    match mods {
        SIDE => Some(VK_XBUTTON1),
        SIDE_5 => Some(VK_XBUTTON2),
        _ => None,
    }
}
pub(crate) fn is_wheel(key: u16) -> bool {
    matches!(key, WHEEL_UP | WHEEL_DOWN | WHEEL_LEFT | WHEEL_RIGHT)
}
pub(crate) fn is_mouse(key: u16) -> bool {
    mouse_index(key).is_some() || is_wheel(key)
}

fn check_overlap(outputs: &[Binding], inputs: &[Binding]) -> Result<(), String> {
    // Scan each expanded sequence once, even with 256 active hotkeys.
    let triggers: std::collections::HashSet<_> = inputs
        .iter()
        .filter(|b| b.trigger.key != 0 && !is_mouse(b.trigger.key))
        .map(|b| Chord {
            mods: b.trigger.mods & !(SIDE | SIDE_5),
            ..b.trigger
        })
        .collect();
    if triggers.is_empty() {
        return Ok(());
    }
    for b in outputs {
        if b.steps
            .iter()
            .filter_map(Step::pressed_key)
            .any(|c| triggers.contains(&c))
        {
            return Err(format!(
                "{} · La séquence déclenche une autre affectation.",
                b.name
            ));
        }
    }
    Ok(())
}

pub(crate) fn assignment(
    key: u16,
    mods: u32,
    name: String,
    action: Option<&str>,
) -> Result<Binding, String> {
    Ok(Binding {
        name,
        trigger: Chord { mods, key },
        mode: Playback::Once,
        command: None,
        steps: match action {
            Some(text) => sequence(text)?,
            None => Vec::new(),
        },
    })
}

/// Shared only for the lifetime of one immutable library validation.
pub(crate) struct RuleSet<'a> {
    rules: &'a [Rule],
    hotkeys: Option<Vec<Binding>>,
}

impl<'a> RuleSet<'a> {
    pub(crate) fn new(rules: &'a [Rule]) -> Self {
        Self {
            rules,
            hotkeys: None,
        }
    }

    pub(crate) fn rules(&self) -> &[Rule] {
        self.rules
    }

    pub(crate) fn compatible(&mut self, assignments: &[Binding]) -> Result<(), String> {
        for b in assignments {
            actions::validate_playback(b).map_err(|why| format!("{} · {why}", b.name))?;
        }
        // Parse lazily to keep the original priority of validation errors.
        let hotkeys = match &mut self.hotkeys {
            Some(bindings) => bindings,
            slot @ None => {
                let mut bindings = parse(self.rules)?;
                // Button-only rules contribute outputs only where assigned.
                bindings.retain(|b| b.trigger.key != 0);
                slot.insert(bindings)
            }
        };
        if assignments.is_empty() {
            return Ok(());
        }
        if assignments
            .iter()
            .any(|a| hotkeys.iter().any(|b| b.trigger == a.trigger))
        {
            return Err("Un raccourci de macro utilise déjà cette affectation.".into());
        }
        check_overlap(assignments, assignments)?;
        check_overlap(assignments, hotkeys)?;
        check_overlap(hotkeys, assignments)
    }
}

pub fn validate(rules: &[Rule]) -> Result<(), String> {
    parse(rules).map(drop)
}

#[derive(Default)]
pub struct Shortcuts(Option<Worker>);

struct Worker {
    stop: Arc<OwnedHandle>,
    thread: Option<JoinHandle<()>>,
    errors: mpsc::Receiver<String>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        // SAFETY: both threads own the event until the worker has exited.
        unsafe { SetEvent(self.stop.as_raw_handle()) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Shortcuts {
    /// Replaces all bindings. Empty or invalid rules leave no hotkeys active.
    pub fn configure(&mut self, rules: &[Rule]) -> Result<(), String> {
        self.0 = None;
        let mut bindings = parse(rules)?;
        bindings.retain(|b| b.trigger.key != 0);
        self.install(bindings)
    }

    pub(crate) fn active(&self) -> bool {
        self.0
            .as_ref()
            .and_then(|w| w.thread.as_ref())
            .is_some_and(|t| !t.is_finished())
    }

    pub(crate) fn install(&mut self, bindings: Vec<Binding>) -> Result<(), String> {
        self.0 = None;
        for b in &bindings {
            actions::validate_playback(b)?;
        }
        if bindings.is_empty() {
            return Ok(());
        }
        // SAFETY: anonymous manual-reset event, no custom security attributes.
        let event = unsafe { CreateEventW(null(), 1, 0, null()) };
        if event.is_null() {
            return Err(io::Error::last_os_error().to_string());
        }
        let stop = Arc::new(unsafe { OwnedHandle::from_raw_handle(event) });
        let signal = Arc::clone(&stop);
        let (ready, result) = mpsc::sync_channel(0);
        let (send, errors) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("RustSynapse hotkeys".into())
            .spawn(move || {
                let mut registered = Vec::new();
                for (i, b) in bindings.iter().enumerate() {
                    if is_mouse(b.trigger.key) || side_button(b.trigger.mods).is_some() {
                        continue;
                    }
                    // SAFETY: null HWND registers for this thread only. IDs are local.
                    let ok = unsafe {
                        RegisterHotKey(
                            null_mut(),
                            i as i32 + 1,
                            b.trigger.mods | MOD_NOREPEAT,
                            b.trigger.key.into(),
                        )
                    };
                    if ok == 0 {
                        let why = io::Error::last_os_error();
                        let _ = ready
                            .send(Err(format!("{} · Raccourci indisponible ({why}).", b.name)));
                        for id in registered {
                            unsafe { UnregisterHotKey(null_mut(), id) };
                        }
                        return;
                    }
                    registered.push(i as i32 + 1);
                }
                listen(&signal, &bindings, send, ready);
                for id in registered {
                    unsafe { UnregisterHotKey(null_mut(), id) };
                }
            })
            .map_err(|e| e.to_string())?;
        let worker = Worker {
            stop,
            thread: Some(thread),
            errors,
        };
        result
            .recv()
            .map_err(|_| "Impossible d’activer les macros.")??;
        self.0 = Some(worker);
        Ok(())
    }

    pub fn take_error(&self) -> Option<String> {
        self.0.as_ref()?.errors.try_recv().ok()
    }
}

fn mouse_index(key: u16) -> Option<usize> {
    match key {
        VK_XBUTTON1 => Some(0),
        VK_XBUTTON2 => Some(1),
        VK_MBUTTON => Some(2),
        _ => None,
    }
}
