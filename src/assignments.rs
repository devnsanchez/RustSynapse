//! Per-profile mappings. Only an explicit activation installs Windows handlers.
use crate::shortcuts::{self, Binding, Rule, Shortcuts};
use serde::{Deserialize, Serialize};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layer {
    #[default]
    Shift,
    Ctrl,
    Alt,
    Side,
    Side5,
}

impl Layer {
    fn modifier(self) -> u32 {
        match self {
            Self::Shift => MOD_SHIFT,
            Self::Ctrl => MOD_CONTROL,
            Self::Alt => MOD_ALT,
            Self::Side => shortcuts::SIDE,
            Self::Side5 => shortcuts::SIDE_5,
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    #[default]
    Default,
    Shortcut(String),
    Media(String),
    Macro(String),
    Text(String),
    Command(crate::commands::Command),
    Disabled,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Playback {
    #[default]
    Once,
    Times(u8),
    Held(u16),
    Toggle(u16),
    Sequence,
    Queue,
    Phases {
        start: u16,
        end: u16,
        interval: u16,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub key: u16,
    pub shifted: bool,
    pub action: Action,
    #[serde(default)]
    pub playback: Playback,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bindings {
    pub layer: Layer,
    pub gaming: bool,
    pub entries: Vec<Entry>,
}

/// Never take over text entry, standalone modifiers, primary mouse buttons,
/// Escape, Tab, Backspace, Enter, Delete, Windows keys or Alt+F4.
pub fn allowed(key: u16, shifted: bool, layer: Layer) -> bool {
    if (layer == Layer::Side && key == VK_XBUTTON1) || (layer == Layer::Side5 && key == VK_XBUTTON2)
    {
        return false;
    }
    if shifted && layer == Layer::Alt && key == VK_F4 {
        return false;
    }
    match key {
        VK_F1..=VK_F11
        | VK_F13..=VK_F24
        | VK_LEFT
        | VK_RIGHT
        | VK_UP
        | VK_DOWN
        | VK_INSERT
        | VK_HOME
        | VK_END
        | VK_PRIOR
        | VK_NEXT
        | VK_SCROLL
        | VK_PAUSE
        | VK_NUMPAD0..=VK_DIVIDE
        | VK_BROWSER_BACK..=VK_MEDIA_PLAY_PAUSE => true,
        _ if shortcuts::is_mouse(key) => true,
        VK_A..=VK_Z | VK_0..=VK_9 => shifted && layer != Layer::Shift,
        // Avoid intercepting Alt+Space, Ctrl+Space and AltGr punctuation.
        _ if key == VK_SPACE || shortcuts::azerty::punctuation(key).is_some() => {
            shifted && matches!(layer, Layer::Side | Layer::Side5)
        }
        _ => false,
    }
}

impl Bindings {
    pub fn get(&self, key: u16, shifted: bool) -> Action {
        self.entries
            .iter()
            .find(|e| (e.key, e.shifted) == (key, shifted))
            .map(|e| e.action.clone())
            .unwrap_or_default()
    }

    pub fn set(&mut self, key: u16, shifted: bool, action: Action) {
        if action == Action::Default {
            self.entries
                .retain(|e| (e.key, e.shifted) != (key, shifted));
        } else if let Some(e) = self
            .entries
            .iter_mut()
            .find(|e| (e.key, e.shifted) == (key, shifted))
        {
            if matches!(action, Action::Command(_) | Action::Disabled)
                || (matches!(e.playback, Playback::Phases { .. })
                    && !matches!(action, Action::Macro(_)))
            {
                e.playback = Playback::Once;
            }
            e.action = action;
        } else {
            self.entries.push(Entry {
                key,
                shifted,
                action,
                playback: Playback::Once,
            });
        }
    }

    pub fn is_empty(&self) -> bool {
        !self.gaming && self.entries.is_empty()
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.entries.len() > 192 {
            return Err("Trop d’affectations.".into());
        }
        for (i, e) in self.entries.iter().enumerate() {
            if !allowed(e.key, e.shifted, self.layer) {
                return Err(
                    "Touche protégée. Modifie la couche ou retire cette affectation.".into(),
                );
            }
            if self.entries[..i]
                .iter()
                .any(|a| (a.key, a.shifted) == (e.key, e.shifted))
            {
                return Err("Deux actions utilisent la même touche.".into());
            }
            if matches!(e.playback, Playback::Phases { .. })
                && !matches!(e.action, Action::Macro(_))
            {
                return Err("Choisis une macro pour la lecture en trois phases.".into());
            }
            match &e.action {
                Action::Disabled => {}
                Action::Text(s)
                    if !s.is_empty()
                        && s.chars().count() <= 1024
                        && !s.contains(char::is_control) => {}
                Action::Command(c) => c.validate()?,
                Action::Shortcut(code) => shortcuts::check_shortcut(code)?,
                Action::Media(key) if shortcuts::MEDIA.contains(&key.as_str()) => {}
                Action::Macro(name) if !name.trim().is_empty() && name.chars().count() <= 64 => {}
                _ => return Err("Action incorrecte. Choisis une autre action.".into()),
            }
        }
        Ok(())
    }

    /// Validate names, cross-profile macro references and collisions before saving.
    /// Compiling a mapping is pure and never installs a Windows handler.
    pub fn validate_with_rules(&self, rules: &[Rule]) -> Result<(), String> {
        self.compile(rules).map(drop)
    }

    pub(crate) fn compile(&self, rules: &[Rule]) -> Result<Vec<Binding>, String> {
        self.compile_with(&mut shortcuts::RuleSet::new(rules))
    }

    pub(crate) fn compile_with(
        &self,
        library: &mut shortcuts::RuleSet<'_>,
    ) -> Result<Vec<Binding>, String> {
        self.validate()?;
        let rules = library.rules();
        let mut compiled = Vec::with_capacity(self.entries.len());
        for entry in &self.entries {
            let expanded;
            let command_label;
            let (action, label) = match &entry.action {
                Action::Default => continue,
                Action::Command(c) => {
                    command_label = c.label();
                    (None, command_label.as_str())
                }
                Action::Text(s) => {
                    expanded = format!("Texte {}", crate::program::encode(s));
                    (Some(expanded.as_str()), "Texte")
                }
                Action::Disabled => (None, "Touche neutralisée"),
                Action::Media(text) | Action::Shortcut(text) => {
                    (Some(text.as_str()), text.as_str())
                }
                Action::Macro(name) => {
                    let mut matches = rules.iter().filter(|r| r.name == *name);
                    let rule = matches
                        .next()
                        .ok_or_else(|| format!("Macro « {name} » introuvable."))?;
                    if matches.next().is_some() {
                        return Err(format!("Plusieurs macros portent le nom « {name} »."));
                    }
                    expanded = crate::program::expand(&rule.sequence, rules)?;
                    (Some(expanded.as_str()), name.as_str())
                }
            };
            let mods = if entry.shifted {
                self.layer.modifier()
            } else {
                0
            };
            let mut binding = shortcuts::assignment(entry.key, mods, label.to_owned(), action)?;
            binding.set_playback(entry.playback);
            if let Action::Command(c) = &entry.action {
                binding.set_command(c.clone());
            }
            compiled.push(binding);
        }
        if self.gaming {
            let side_in_use = self.entries.iter().any(|e| e.shifted);
            for key in [VK_XBUTTON1, VK_XBUTTON2, VK_F1] {
                if self.get(key, false) == Action::Default
                    && (!side_in_use || allowed(key, false, self.layer))
                {
                    compiled.push(shortcuts::assignment(key, 0, "Mode jeu".into(), None)?);
                }
            }
        }
        library.compatible(&compiled)?;
        Ok(compiled)
    }
}

#[derive(Default)]
pub struct Runtime {
    handler: Shortcuts,
    // The user's consent persists across profiles with no assigned keys.
    session: bool,
}

impl Runtime {
    pub fn active(&self) -> bool {
        self.session
    }
    pub fn stop(&mut self) {
        *self = Self::default();
    }
    pub fn take_error(&self) -> Option<String> {
        self.handler.take_error()
    }
    pub fn start(&mut self, bindings: &Bindings, rules: &[Rule]) -> Result<(), String> {
        self.stop();
        self.handler.install(bindings.compile(rules)?)?;
        self.session = true;
        Ok(())
    }

    pub fn listening(&self) -> bool {
        self.handler.active()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Registers temporary Windows keys and the mouse hook, then explicitly releases them"]
    fn windows_profile_activates_and_releases_keys_and_mouse() {
        let mut b = Bindings::default();
        for key in [VK_XBUTTON1, VK_XBUTTON2, VK_MBUTTON, VK_F24] {
            b.set(key, true, Action::Disabled);
        }
        let mut main = Runtime::default();
        let mut other = Runtime::default();
        main.start(&b, &[]).unwrap();
        assert!(main.active() && main.listening());
        assert!(other.start(&b, &[]).is_err());
        assert!(!other.active());
        main.stop();
        assert!(!main.active() && !main.listening());
        other.start(&b, &[]).unwrap();
        assert!(other.active() && other.listening());
        other.stop();
        assert!(!other.listening());
    }

    #[test]
    fn primary_buttons_and_typing_are_protected() {
        for layer in [
            Layer::Shift,
            Layer::Alt,
            Layer::Ctrl,
            Layer::Side,
            Layer::Side5,
        ] {
            for key in [
                VK_LBUTTON, VK_RBUTTON, VK_ESCAPE, VK_LWIN, VK_DELETE, VK_F12, VK_RETURN,
            ] {
                assert!(!allowed(key, false, layer));
                assert!(!allowed(key, true, layer));
            }
            for key in (VK_A..=VK_Z).chain(VK_0..=VK_9) {
                assert!(!allowed(key, false, layer));
                assert_eq!(allowed(key, true, layer), layer != Layer::Shift);
            }
        }
        assert!(!allowed(VK_F4, true, Layer::Alt));
        assert!(!allowed(VK_XBUTTON1, false, Layer::Side));
        assert!(!allowed(VK_XBUTTON1, true, Layer::Side));
    }

    #[test]
    fn bindings_can_be_replaced_and_removed() {
        let mut b = Bindings::default();
        assert!(b.is_empty());
        assert!(!Runtime::default().active());
        b.set(VK_F5, false, Action::Disabled);
        b.set(VK_F5, false, Action::Media(shortcuts::MEDIA[0].into()));
        b.set(VK_F5, true, Action::Shortcut("Ctrl+S".into()));
        assert_eq!(b.compile(&[]).unwrap().len(), 2);
        b.set(VK_F5, true, Action::Default);
        assert_eq!(b.get(VK_F5, true), Action::Default);
        b.set(VK_F5, false, Action::Default);
        assert!(b.is_empty());
        b.gaming = true;
        assert_eq!(b.compile(&[]).unwrap().len(), 3);
        b.layer = Layer::Side;
        assert_eq!(b.compile(&[]).unwrap().len(), 3);
        b.set(VK_A, true, Action::Disabled);
        // F1 and button 5 are blocked, A is on the layer, button 4 opens it.
        assert_eq!(b.compile(&[]).unwrap().len(), 3);
        b.set(VK_A, true, Action::Default);
        assert_eq!(b.compile(&[]).unwrap().len(), 3);
    }

    #[test]
    fn linked_macro_must_exist_be_unique_and_not_retrigger_a_binding() {
        let mut b = Bindings {
            layer: Layer::Side,
            ..Default::default()
        };
        let r = Rule {
            name: "Essai".into(),
            sequence: "Ctrl+V".into(),
            ..Default::default()
        };
        b.set(VK_XBUTTON2, true, Action::Macro(r.name.clone()));
        assert!(b.validate_with_rules(&[]).is_err());
        assert!(b.compile(&[r.clone(), r.clone()]).is_err());
        assert_eq!(b.compile(std::slice::from_ref(&r)).unwrap().len(), 1);
        b.set(VK_A, true, Action::Shortcut("A".into()));
        assert!(b.compile(&[r]).is_err());
        b.layer = Layer::Shift;
        assert!(b.validate().is_err());
    }

    #[test]
    fn hotkeys_cannot_collide_with_or_retrigger_assignments() {
        let mut b = Bindings {
            layer: Layer::Ctrl,
            ..Default::default()
        };
        let r = Rule {
            name: "Essai".into(),
            trigger: "Ctrl+A".into(),
            sequence: "Ctrl+C".into(),
        };
        b.set(VK_A, true, Action::Disabled);
        assert!(b.validate_with_rules(std::slice::from_ref(&r)).is_err());
        b.set(VK_A, true, Action::Default);
        b.set(VK_C, true, Action::Disabled);
        assert!(b.validate_with_rules(std::slice::from_ref(&r)).is_err());
        b.set(VK_C, true, Action::Default);
        b.set(VK_MBUTTON, false, Action::Shortcut("Ctrl+A".into()));
        assert!(b.validate_with_rules(std::slice::from_ref(&r)).is_err());
        b.set(VK_MBUTTON, false, Action::Shortcut("Ctrl+V".into()));
        assert!(b.validate_with_rules(&[r]).is_ok());
    }
}
