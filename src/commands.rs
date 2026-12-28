//! Windows and device actions are delivered outside the input hook. Never
//! execute commands on import, startup or inside the recording widget.
use crate::{Control, Job, Scope, assignments::Action, program};
use rustsynapse::{Device, hardware::DpiChange};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, VecDeque},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::{
    Shell::ShellExecuteW,
    WindowsAndMessaging::{GetForegroundWindow, SW_SHOWNORMAL},
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Command {
    DpiUp,
    DpiDown,
    Cycle,
    Adjust(i16),
    SetDpi(u16),
    Clutch(u16),
    NextProfile,
    PreviousProfile,
    Profile(String),
    Lights(String, Device),
    Launch(String),
    Site(String),
    Microphone,
}
impl Command {
    pub fn is_hold(&self) -> bool {
        matches!(self, Self::Clutch(_))
    }
    pub fn profile(&self) -> Option<&str> {
        match self {
            Self::Profile(p) | Self::Lights(p, _) => Some(p),
            _ => None,
        }
    }
    pub fn label(&self) -> String {
        match self {
            Self::DpiUp => "Palier DPI suivant".into(),
            Self::DpiDown => "Palier DPI précédent".into(),
            Self::Cycle => "Cycle des paliers DPI".into(),
            Self::Adjust(n) => format!("Variation {n:+} DPI"),
            Self::SetDpi(n) => format!("{n} DPI"),
            Self::Clutch(n) => format!("{n} DPI au maintien"),
            Self::NextProfile => "Profil suivant".into(),
            Self::PreviousProfile => "Profil précédent".into(),
            Self::Profile(p) => format!("Profil · {p}"),
            Self::Lights(p, d) => format!("Éclairage · {} · {p}", d.name()),
            Self::Launch(s) => format!("Lancer · {s}"),
            Self::Site(s) => format!("Ouvrir · {s}"),
            Self::Microphone => "Couper ou réactiver le microphone".into(),
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::SetDpi(n) | Self::Clutch(n)
                if !((100..=20000).contains(n) && n.is_multiple_of(50)) =>
            {
                Err("Choisis un multiple de 50 entre 100 et 20 000 DPI.".into())
            }
            Self::Adjust(n)
                if *n == 0 || n.unsigned_abs() > 5000 || !n.unsigned_abs().is_multiple_of(50) =>
            {
                Err("Variation requise entre 50 et 5 000 DPI, par pas de 50.".into())
            }
            Self::Profile(p) | Self::Lights(p, _)
                if p.trim().is_empty()
                    || p.chars().count() > 32
                    || p.contains(char::is_control) =>
            {
                Err("Choisis un profil valide.".into())
            }
            Self::Launch(path) => {
                let file = std::path::Path::new(path);
                let name = file
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if path.len() > 1024
                    || !matches!(
                        path.as_bytes(),
                        [b'A'..=b'Z' | b'a'..=b'z', b':', b'\\', ..]
                    )
                    || path[2..].contains([':', '/', '"', '*', '?', '<', '>', '|'])
                    || path.contains(char::is_control)
                    || !name.ends_with(".exe")
                    || path
                        .split('\\')
                        .any(|p| p.is_empty() || p.ends_with([' ', '.']))
                    || matches!(
                        name.as_str(),
                        "cmd.exe"
                            | "powershell.exe"
                            | "pwsh.exe"
                            | "wscript.exe"
                            | "cscript.exe"
                            | "mshta.exe"
                            | "rundll32.exe"
                            | "regsvr32.exe"
                            | "wsl.exe"
                            | "conhost.exe"
                            | "wt.exe"
                    )
                {
                    Err("Sélectionne un programme .exe local, sans arguments ni interpréteur de commandes.".into())
                } else {
                    Ok(())
                }
            }
            Self::Site(url) => {
                let host = url
                    .strip_prefix("https://")
                    .or_else(|| url.strip_prefix("http://"))
                    .and_then(|s| s.split(['/', '?', '#']).next())
                    .unwrap_or_default();
                if host.is_empty()
                    || host.contains('@')
                    || !host.chars().any(|c| c.is_alphanumeric())
                    || url.len() > 2048
                    || url.contains(['"', '\\', '<', '>', '|'])
                    || url.chars().any(|c| c.is_whitespace() || c.is_control())
                {
                    Err("Indique une adresse http:// ou https:// complète.".into())
                } else {
                    Ok(())
                }
            }
            _ => Ok(()),
        }
    }
}

pub fn parse_token(token: &str) -> Result<Command, String> {
    let cmd = if let Some(s) = token.strip_prefix("Lancer ") {
        Command::Launch(program::decode(s)?)
    } else if let Some(s) = token.strip_prefix("Site ") {
        Command::Site(program::decode(s)?)
    } else {
        return Err("Commande inconnue.".into());
    };
    cmd.validate()?;
    Ok(cmd)
}

struct Pending {
    cmd: Command,
    pressed: bool,
    ticket: u64,
    window: usize,
    at: Instant,
}
static QUEUE: Mutex<VecDeque<Pending>> = Mutex::new(VecDeque::new());
static WAKE: OnceLock<egui::Context> = OnceLock::new();
pub fn init(ctx: &egui::Context) {
    let _ = WAKE.set(ctx.clone());
}
pub fn submit(cmd: Command, window: usize) -> Option<u64> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let ctx = WAKE.get()?;
    let ticket = NEXT.fetch_add(1, Ordering::Relaxed);
    let mut q = QUEUE.lock().ok()?;
    if q.len() >= 32 {
        return None;
    }
    q.push_back(Pending {
        cmd,
        pressed: true,
        window,
        ticket,
        at: Instant::now(),
    });
    drop(q);
    ctx.request_repaint();
    Some(ticket)
}
pub fn release(cmd: Command, window: usize, ticket: u64) {
    if let Some(ctx) = WAKE.get()
        && let Ok(mut q) = QUEUE.lock()
    {
        // One release per accepted clutch. A release must survive a full queue.
        q.push_back(Pending {
            cmd,
            pressed: false,
            window,
            ticket,
            at: Instant::now(),
        });
        drop(q);
        ctx.request_repaint();
    }
}

pub(crate) fn open_site(url: &str) -> Result<(), String> {
    let wide: Vec<_> = url.encode_utf16().chain([0]).collect();
    // SAFETY: NUL terminated UTF-16 buffers live past the synchronous call.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            windows_sys::w!("open"),
            wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        Err("Impossible d’ouvrir l’adresse.".into())
    } else {
        Ok(())
    }
}

impl Control {
    pub fn review_commands(&self, ui: &mut egui::Ui, bindings: bool) {
        let mut targets = BTreeSet::new();
        if bindings {
            for p in &self.config.profiles {
                for e in &p.assignments.entries {
                    if let Action::Command(c) = &e.action {
                        targets.insert(c.label());
                    }
                }
            }
        }
        for r in &self.config.rules {
            for item in crate::shortcuts::split_repeat(&r.sequence).0.split(',') {
                if let Ok(c) = parse_token(item.trim()) {
                    targets.insert(c.label());
                }
            }
        }
        if !targets.is_empty() {
            ui.colored_label(crate::theme::GOLD,"Vérifie les commandes de cette bibliothèque avant de les autoriser. Les DPI et l’éclairage agissent directement sur tes périphériques.");
            egui::ScrollArea::vertical()
                .max_height(136.)
                .show(ui, |ui| {
                    for label in targets {
                        ui.add(egui::Label::new(label).wrap());
                    }
                });
        }
    }
    pub fn process_commands(&mut self) {
        let Ok(mut q) = QUEUE.lock() else { return };
        let pending = std::mem::take(&mut *q);
        drop(q);
        for Pending {
            cmd,
            pressed,
            ticket,
            window,
            at,
        } in pending
        {
            if !pressed && cmd.is_hold() {
                self.send(Job::Release(ticket));
                continue;
            }
            // SAFETY: this query has no preconditions and returns a borrowed HWND.
            if !(self.armed || self.bindings.active())
                || self.dialog.is_some()
                || !pressed
                || window == 0
                || unsafe { GetForegroundWindow() } as usize != window
                || at.elapsed() > Duration::from_secs(1)
            {
                continue;
            }
            if let Err(e) = self.run_command(cmd, ticket) {
                self.notice = Some(Err(e));
            }
        }
    }
    fn run_command(&mut self, cmd: Command, ticket: u64) -> Result<(), String> {
        use Command::*;
        cmd.validate()?;
        let n = self.config.profiles.len();
        let find = |s: &str| {
            self.config
                .profiles
                .iter()
                .position(|p| p.name == s)
                .ok_or("Profil introuvable.")
        };
        match &cmd {
            Profile(_) | NextProfile | PreviousProfile => {
                let i = match cmd {
                    Profile(ref p) => find(p)?,
                    NextProfile => (self.config.selected + 1) % n,
                    _ => (self.config.selected + n - 1) % n,
                };
                self.select_profile(i);
            }
            Site(url) => open_site(url)?,
            Launch(path) => {
                if !std::path::Path::new(path).is_file() {
                    return Err("Exécutable introuvable.".into());
                }
                let _child = std::process::Command::new(path)
                    .spawn()
                    .map_err(|e| format!("Échec de l’ouverture. {e}"))?;
            }
            Microphone => {
                self.notice = Some(crate::microphone::toggle());
            }
            Lights(name, device) => {
                if self.waiting || self.synapse() {
                    return Err("Service USB occupé ou Synapse actif.".into());
                }
                let profile = &self.config.profiles[find(name)?];
                let scope = if *device == Device::Keyboard && profile.use_studio {
                    Scope::Studio
                } else {
                    Scope::Lights(*device)
                };
                self.waiting = self.send(Job::Apply(
                    Box::new(profile.clone()),
                    scope,
                    self.topology(),
                ));
            }
            _ => {
                if self.waiting || self.synapse() {
                    return Err("Service USB occupé ou Synapse actif.".into());
                }
                let change = match cmd {
                    DpiUp => DpiChange::Next,
                    DpiDown => DpiChange::Previous,
                    Cycle => DpiChange::Cycle,
                    Adjust(n) => DpiChange::Adjust(n),
                    SetDpi(n) | Clutch(n) => DpiChange::Set(n),
                    _ => unreachable!(),
                };
                self.send(Job::Dpi(
                    change,
                    cmd.is_hold().then_some(ticket),
                    Instant::now(),
                ));
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_shells_arguments_network_paths_or_custom_schemes() {
        for file in [
            r"\\example\tool.exe",
            r"C:\Windows\cmd.exe",
            r"C:\file.exe /k",
            r"C:\a.exe:bad.exe",
            "test.exe",
        ] {
            assert!(Command::Launch(file.into()).validate().is_err())
        }
        for site in [
            "file:///C:/test",
            "javascript:alert(1)",
            "https://",
            "https://a@b",
            "https://a\nb",
        ] {
            assert!(Command::Site(site.into()).validate().is_err())
        }
        assert!(parse_token("Site https://example.com/").is_ok());
        assert!(parse_token(r"Lancer C:\Program%20Files\Test.exe").is_ok());
    }
}
