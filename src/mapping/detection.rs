//! Recognize a single source in the focused modal. No Windows listener,
//! clipboard access, text buffer, persisted history, or change to a binding.
use super::*;
use rustsynapse::hardware::onboard::{Target, keyboard_id};

const TIMEOUT: f64 = 10.;
const PROTECTED: &str = "Cette commande est protégée. Essaie une touche de fonction ou une combinaison avec Ctrl, Alt ou un bouton latéral.";
const SINGLE_MODIFIER: &str =
    "Maintiens un seul modificateur pour Hypershift. Ctrl, Maj, Alt ou un bouton latéral.";
const UNKNOWN: &str =
    "Windows ne permet pas de reconnaître cette touche ici. Choisis-la sur le schéma.";
const PRIMARY: &str =
    "Les clics gauche et droit restent disponibles. Essaie le clic molette ou un bouton latéral.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Source {
    key: u16,
    layer: Option<Layer>,
}

impl Source {
    fn name(self) -> String {
        match self.layer {
            Some(layer) => format!("{} + {}", layer_name(layer), key_name(self.key)),
            None => key_name(self.key),
        }
    }

    fn check(self, b: &Bindings) -> Result<(), String> {
        let layer = self.layer.unwrap_or(b.layer);
        if !allowed(self.key, self.layer.is_some(), layer) {
            if matches!(self.key, VK_XBUTTON1 | VK_XBUTTON2) {
                return Err(format!(
                    "{} sert déjà au maintien Hypershift. Maintiens-le et presse une autre commande.",
                    key_name(self.key)
                ));
            }
            return Err(PROTECTED.into());
        }
        // Switching the layer remaps every shifted entry in a profile. Only
        // suggest a new modifier if no existing action will change.
        if self.layer.is_some() && layer != b.layer && !can_suggest(b, self.key, layer) {
            return Err(format!(
                "Ce profil utilise déjà {} pour Hypershift ou une action sur {}. Vérifie ses affectations avant de changer de modificateur.",
                layer_name(b.layer),
                layer_name(layer)
            ));
        }
        Ok(())
    }
}

impl Editor {
    pub(crate) fn detecting(&self) -> bool {
        self.detector.is_some()
    }

    pub(crate) fn stop_detection(&mut self) {
        self.detector = None;
    }

    fn select(&mut self, source: Source) {
        self.stop_detection();
        self.onboard = false;
        self.mouse = shortcuts::is_mouse(source.key);
        self.key = source.key;
        self.shifted = source.layer.is_some();
        self.transfer_error = None;
    }

    /// Switch to the corresponding Windows source without touching hardware,
    /// changing the current Hypershift modifier, or replacing any action.
    pub(crate) fn select_windows(&mut self, target: Target, b: &Bindings) -> Result<(), String> {
        let key = match target.device {
            Device::Mouse => match target.id {
                3 => VK_MBUTTON,
                4 => VK_XBUTTON1,
                5 => VK_XBUTTON2,
                9 => shortcuts::WHEEL_UP,
                10 => shortcuts::WHEEL_DOWN,
                _ => return Err("Commande interne à la souris. Utilise Détecter si elle envoie une commande à Windows.".into()),
            },
            Device::Keyboard => keyboard(false)
                .iter()
                .find(|k| keyboard_id(k.index) == Some(target.id))
                .map(keycode)
                .ok_or(UNKNOWN)?,
        };
        let source = Source {
            key,
            layer: target.shifted.then_some(b.layer),
        };
        source.check(b)?;
        self.select(source);
        Ok(())
    }
}

// winit on Windows reverses WM_MOUSEHWHEEL into the direction of content
// movement. The assignment engine compares native wheel directions instead.
pub(crate) fn wheel_key(delta: Vec2) -> Option<u16> {
    if !delta.is_finite() {
        return None;
    }
    if delta.x.abs() > delta.y.abs() {
        Some(if delta.x > 0. {
            shortcuts::WHEEL_LEFT
        } else {
            shortcuts::WHEEL_RIGHT
        })
    } else if delta.y > 0. {
        Some(shortcuts::WHEEL_UP)
    } else if delta.y < 0. {
        Some(shortcuts::WHEEL_DOWN)
    } else {
        None
    }
}

pub(crate) fn key_code(key: Key, physical: Option<Key>) -> Option<u16> {
    // On AZERTY the number row may report a punctuation key when Shift
    // isn't down. Retain the logical letter for Latin layouts (A vs Q).
    match (key, physical) {
        (Key::Quote, Some(Key::Num4)) => return Some(VK_4),
        (Key::Minus, Some(Key::Num6)) => return Some(VK_6),
        (Key::Plus, Some(Key::Plus)) => return Some(VK_ADD),
        _ => {}
    }
    let name = match key {
        Key::Space => "Espace",
        Key::ArrowUp => "Haut",
        Key::ArrowDown => "Bas",
        Key::ArrowLeft => "Gauche",
        Key::ArrowRight => "Droite",
        Key::PageUp => "PgUp",
        Key::PageDown => "PgDn",
        Key::Comma => "Virgule",
        Key::Colon => ":",
        Key::Semicolon => ";",
        Key::Equals => "=",
        Key::Exclamationmark => "!",
        _ => key.name(),
    };
    shortcuts::chord_codes(name).ok()?.last().copied()
}

fn modifier(mods: Modifiers, side: Option<u16>) -> Result<Option<Layer>, &'static str> {
    if mods.mac_cmd || (mods.command && !mods.ctrl) {
        return Err(PROTECTED);
    }
    match (mods.ctrl, mods.alt, mods.shift, side) {
        (false, false, false, None) => Ok(None),
        (true, false, false, None) => Ok(Some(Layer::Ctrl)),
        (false, true, false, None) => Ok(Some(Layer::Alt)),
        (false, false, true, None) => Ok(Some(Layer::Shift)),
        (false, false, false, Some(VK_XBUTTON1)) => Ok(Some(Layer::Side)),
        (false, false, false, Some(VK_XBUTTON2)) => Ok(Some(Layer::Side5)),
        _ => Err(SINGLE_MODIFIER),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Listening,
    // winit folds both number rows into the same egui key. Never infer one.
    Digit(Source),
    Review(Source),
    Failed(&'static str),
}

// egui-winit replaces certain key-down events by clipboard commands. Only
// use the paired key release, which distinguishes Ctrl+C from Ctrl+Insert.
// Never read Event::Text or the payload of Paste.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CommandKey {
    Copy,
    Cut,
    Paste,
}

impl CommandKey {
    fn matches(self, key: Key, mods: Modifiers) -> bool {
        match self {
            Self::Copy => mods.ctrl && matches!(key, Key::C | Key::Insert),
            Self::Cut => mods.ctrl && key == Key::X,
            Self::Paste => (mods.ctrl && key == Key::V) || (mods.shift && key == Key::Insert),
        }
    }
}

pub(super) struct Detector {
    profile: usize,
    frame: u64,
    started: f64,
    side: Option<u16>,
    command: Option<CommandKey>,
    stage: Stage,
}

impl Detector {
    fn new(profile: usize, frame: u64, started: f64) -> Self {
        Self {
            profile,
            frame,
            started,
            side: None,
            command: None,
            stage: Stage::Listening,
        }
    }

    fn recognize(&mut self, key: u16, mods: Modifiers) {
        self.stage = match modifier(mods, self.side) {
            Err(why) => Stage::Failed(why),
            Ok(layer) => {
                let source = Source { key, layer };
                if (VK_0..=VK_9).contains(&key) {
                    Stage::Digit(source)
                } else if !allowed(key, layer.is_some(), layer.unwrap_or_default()) {
                    Stage::Failed(PROTECTED)
                } else {
                    Stage::Review(source)
                }
            }
        };
        self.side = None;
        self.command = None;
    }

    /// A loss of focus or a click outside the dedicated area invalidates
    /// the entire batch, even when it arrives after a key in the same frame.
    fn events(&mut self, events: &[Event], area: Rect, cursor: Option<Pos2>) -> bool {
        if events.iter().any(|e| match e {
            Event::WindowFocused(false) | Event::PointerGone => true,
            Event::Key {
                key: Key::Escape,
                pressed: true,
                ..
            } => true,
            Event::PointerButton { pos, .. } => !area.contains(*pos),
            _ => false,
        }) {
            return false;
        }
        for event in events {
            if self.stage != Stage::Listening {
                break;
            }
            match event {
                Event::PointerButton {
                    button,
                    pressed,
                    modifiers,
                    ..
                } => {
                    let key = match button {
                        PointerButton::Extra1 => VK_XBUTTON1,
                        PointerButton::Extra2 => VK_XBUTTON2,
                        PointerButton::Middle => VK_MBUTTON,
                        _ if *pressed => {
                            self.stage = Stage::Failed(PRIMARY);
                            continue;
                        }
                        _ => continue,
                    };
                    if !pressed {
                        if self.side == Some(key) {
                            self.side = None;
                            self.recognize(key, Modifiers::NONE);
                        }
                    } else if key != VK_MBUTTON
                        && self.side.is_none()
                        && modifier(*modifiers, None) == Ok(None)
                    {
                        // A single release means button 4/5. A second source
                        // before the release means Hypershift.
                        self.side = Some(key);
                    } else {
                        self.recognize(key, *modifiers);
                    }
                }
                Event::MouseWheel {
                    delta, modifiers, ..
                } => {
                    if !cursor.is_some_and(|p| area.contains(p)) {
                        return false;
                    }
                    if let Some(key) = super::wheel_key(*delta) {
                        self.recognize(key, *modifiers);
                    }
                }
                Event::Copy => self.command = Some(CommandKey::Copy),
                Event::Cut => self.command = Some(CommandKey::Cut),
                Event::Paste(_) => self.command = Some(CommandKey::Paste),
                Event::Key {
                    key,
                    physical_key,
                    modifiers,
                    pressed,
                    repeat: false,
                } if *pressed || self.command.is_some_and(|c| c.matches(*key, *modifiers)) => {
                    if let Some(vk) = key_code(*key, *physical_key) {
                        self.recognize(vk, *modifiers);
                    } else {
                        self.stage = Stage::Failed(UNKNOWN);
                    }
                }
                _ => {}
            }
        }
        true
    }
}

fn focus_id() -> Id {
    Id::new("assignment_input_zone")
}

impl Detector {
    fn begin(ctx: &Context, profile: usize) -> Self {
        ctx.memory_mut(|m| m.request_focus(focus_id()));
        ctx.request_repaint();
        Self::new(profile, ctx.cumulative_frame_nr(), ctx.input(|i| i.time))
    }

    fn listen(&mut self, ui: &mut Ui) -> bool {
        let frame = ui.ctx().cumulative_frame_nr();
        let now = ui.input(|i| i.time);
        if now - self.started >= TIMEOUT {
            self.stage = Stage::Failed("Aucune commande reconnue en dix secondes.");
            return true;
        }
        let (_, area) = ui.allocate_space(vec2(ui.available_width(), 112.));
        let zone = ui.interact(area, focus_id(), Sense::click());
        if zone.contains_pointer() {
            ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
        }
        if self.frame == frame {
            zone.request_focus();
        } else if !zone.has_focus()
            || !ui.input(|i| self.events(&i.events, area, i.pointer.latest_pos()))
        {
            return false;
        }
        if self.stage != Stage::Listening {
            zone.surrender_focus();
            ui.ctx().request_repaint();
            return true;
        }
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                zone.id,
                EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: true,
                },
            )
        });
        let p = ui.painter();
        p.rect_filled(area, 6, RAIL);
        p.rect_stroke(area, 6, Stroke::new(1.2_f32, ACCENT), StrokeKind::Inside);
        let (main, sub) = if let Some(side) = self.side {
            (
                format!("{} maintenu", key_name(side)),
                "Relâche-le ou ajoute une commande pour Hypershift.",
            )
        } else {
            (
                "Appuie sur une touche ou un bouton".into(),
                "Pour la souris, place le pointeur dans ce cadre.",
            )
        };
        p.text(
            area.center() - vec2(0., 13.),
            Align2::CENTER_CENTER,
            main,
            bold(18.),
            TEXT,
        );
        p.text(
            area.center() + vec2(0., 15.),
            Align2::CENTER_CENTER,
            sub,
            FontId::proportional(14.),
            MUTED,
        );
        let remaining = (TIMEOUT - (now - self.started)).max(0.);
        let width = area.width() * (remaining / TIMEOUT).clamp(0., 1.) as f32;
        p.rect_filled(
            Rect::from_min_size(area.left_bottom() - vec2(0., 3.), vec2(width, 3.)),
            2,
            ACCENT,
        );
        ui.label(hint("Pour Hypershift, maintiens Ctrl, Alt, Maj, le bouton 4 ou le bouton 5 puis appuie sur la commande."));
        ui.label(hint(format!(
            "Dans cette fenêtre uniquement   ·   {:.0} s   ·   Échap pour annuler",
            remaining.ceil()
        )));
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
        true
    }

    fn review(&mut self, ui: &mut Ui, b: &Bindings) -> Option<Source> {
        match self.stage {
            Stage::Digit(source) => {
                ui.label(hint(format!(
                    "Chiffre {} détecté. Où se trouve cette touche ?",
                    key_name(source.key)
                )));
                let pad = Source {
                    key: VK_NUMPAD0 + source.key - VK_0,
                    ..source
                };
                ui.horizontal(|ui| {
                    for (label, candidate) in [("Rangée du haut", source), ("Pavé numérique", pad)]
                    {
                        if ui.button(label).on_hover_text(candidate.name()).clicked() {
                            self.stage = Stage::Review(candidate);
                        }
                    }
                });
            }
            Stage::Review(source) => {
                ui.label(RichText::new(source.name()).font(bold(23.)).color(ACCENT));
                if let Err(why) = source.check(b) {
                    ui.colored_label(GOLD, why);
                } else {
                    if let Some(layer) = source.layer
                        && layer != b.layer
                    {
                        ui.label(hint(format!(
                            "{} deviendra le modificateur Hypershift de ce profil.",
                            layer_name(layer)
                        )));
                    }
                    let action = b.get(source.key, source.layer.is_some());
                    if action != Action::Default {
                        let label = format!("Action actuelle   ·   {}", describe(&action));
                        ui.add(Label::new(hint(&label)).truncate())
                            .on_hover_text(label);
                    }
                    ui.label(hint("Tu pourras ensuite choisir ou confirmer l’action."));
                    if btn(ui, "Sélectionner", true).clicked() {
                        return Some(source);
                    }
                }
            }
            Stage::Failed(why) => {
                ui.colored_label(GOLD, why);
            }
            Stage::Listening => {}
        }
        None
    }
}

impl Editor {
    pub(super) fn detect_button(&mut self, ui: &mut Ui, allowed: bool, profile: usize) {
        let enabled = allowed && !self.detecting() && ui.input(|i| i.focused);
        if ui
            .add_enabled(
                enabled,
                Button::new(RichText::new("Détecter").color(ACCENT)).frame(false),
            )
            .on_hover_text("Choisir une commande en appuyant dessus dans cette fenêtre")
            .on_disabled_hover_text(
                "Suspends les affectations et les raccourcis avant la détection.",
            )
            .clicked()
        {
            self.detector = Some(Detector::begin(ui.ctx(), profile));
        }
    }

    pub(super) fn detector_dialog(
        &mut self,
        ctx: &Context,
        allowed: bool,
        profile: usize,
        b: &mut Bindings,
    ) {
        let Some(mut detector) = self.detector.take() else {
            return;
        };
        let frame = ctx.cumulative_frame_nr();
        let cancelled = !allowed
            || profile != detector.profile
            || detector.frame + 1 < frame
            || ctx.input(|i| {
                !i.focused
                    || i.events.iter().any(|e| {
                        matches!(
                            e,
                            Event::WindowFocused(false)
                                | Event::Key {
                                    key: Key::Escape,
                                    pressed: true,
                                    ..
                                }
                        )
                    })
            });
        if cancelled {
            ctx.memory_mut(|m| m.surrender_focus(focus_id()));
            return;
        }
        let mut keep = true;
        let mut chosen = None;
        let modal = Modal::new(Id::new("assignment_detector"))
            .frame(panel())
            .show(ctx, |ui| {
                ui.set_width(436.);
                ui.label(cap("DÉTECTION SOUS WINDOWS"));
                ui.add_space(5.);
                if detector.stage == Stage::Listening {
                    keep = detector.listen(ui);
                }
                if detector.stage != Stage::Listening {
                    ctx.memory_mut(|m| m.surrender_focus(focus_id()));
                    detector.side = None;
                    detector.command = None;
                    chosen = detector.review(ui, b);
                }
                ui.add_space(4.);
                ui.horizontal(|ui| {
                    if detector.stage != Stage::Listening && ui.link("Réessayer").clicked() {
                        detector = Detector::begin(ctx, profile);
                    }
                    if ui.link("Annuler").clicked() {
                        keep = false;
                    }
                });
            });
        if !keep || modal.should_close() {
            ctx.memory_mut(|m| m.surrender_focus(focus_id()));
            return;
        }
        if let Some(source) = chosen {
            if let Some(layer) = source.layer {
                b.layer = layer;
            }
            self.select(source);
        } else {
            detector.frame = frame;
            self.detector = Some(detector);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> Rect {
        Rect::from_min_size(Pos2::ZERO, vec2(320., 120.))
    }

    fn key_event(key: Key, mods: Modifiers, pressed: bool) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: mods,
        }
    }

    fn button(button: PointerButton, pressed: bool) -> Event {
        Event::PointerButton {
            pos: area().center(),
            button,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    fn wheel(delta: Vec2) -> Event {
        Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta,
            modifiers: Modifiers::NONE,
            phase: TouchPhase::Move,
        }
    }

    fn detected(events: &[Event]) -> Stage {
        let mut d = Detector::new(0, 0, 0.);
        assert!(d.events(events, area(), Some(area().center())));
        d.stage
    }

    fn review(key: u16, layer: Option<Layer>) -> Stage {
        Stage::Review(Source { key, layer })
    }

    #[test]
    fn clicks_tilts_wheel_and_side_combinations() {
        for (btn, key, layer) in [
            (PointerButton::Extra1, VK_XBUTTON1, Layer::Side),
            (PointerButton::Extra2, VK_XBUTTON2, Layer::Side5),
        ] {
            let press = button(btn, true);
            assert_eq!(detected(std::slice::from_ref(&press)), Stage::Listening);
            assert_eq!(
                detected(&[press.clone(), button(btn, false)]),
                review(key, None)
            );
            assert_eq!(
                detected(&[
                    press.clone(),
                    key_event(Key::A, Modifiers::NONE, true),
                    button(btn, false)
                ]),
                review(VK_A, Some(layer))
            );
            assert_eq!(
                detected(&[press.clone(), button(PointerButton::Middle, true)]),
                review(VK_MBUTTON, Some(layer))
            );
            assert_eq!(
                detected(&[press, wheel(vec2(0., -1.))]),
                review(shortcuts::WHEEL_DOWN, Some(layer))
            );
        }
        assert_eq!(
            detected(&[button(PointerButton::Middle, true)]),
            review(VK_MBUTTON, None)
        );
        for (delta, vk) in [
            (vec2(0., 1.), shortcuts::WHEEL_UP),
            (vec2(0., -1.), shortcuts::WHEEL_DOWN),
            (vec2(1., 0.), shortcuts::WHEEL_LEFT),
            (vec2(-1., 0.), shortcuts::WHEEL_RIGHT),
        ] {
            assert_eq!(detected(&[wheel(delta)]), review(vk, None));
        }
        assert_eq!(detected(&[wheel(Vec2::ZERO)]), Stage::Listening);
    }

    #[test]
    fn only_a_single_supported_keyboard_chord_is_considered() {
        assert_eq!(key_code(Key::A, Some(Key::Q)), Some(VK_A));
        assert_eq!(key_code(Key::Minus, Some(Key::Num6)), Some(VK_6));
        assert_eq!(key_code(Key::Quote, Some(Key::Num4)), Some(VK_4));
        assert_eq!(key_code(Key::Plus, Some(Key::Plus)), Some(VK_ADD));
        for (key, mods, vk, layer) in [
            (Key::F3, Modifiers::NONE, VK_F3, None),
            (Key::ArrowUp, Modifiers::SHIFT, VK_UP, Some(Layer::Shift)),
            (Key::A, Modifiers::CTRL, VK_A, Some(Layer::Ctrl)),
            (Key::Z, Modifiers::ALT, VK_Z, Some(Layer::Alt)),
        ] {
            assert_eq!(
                detected(&[
                    key_event(key, mods, true),
                    key_event(Key::F5, Modifiers::NONE, true)
                ]),
                review(vk, layer)
            );
        }
        assert_eq!(
            detected(&[key_event(Key::Num1, Modifiers::CTRL, true)]),
            Stage::Digit(Source {
                key: VK_1,
                layer: Some(Layer::Ctrl)
            })
        );
        assert_eq!(
            detected(&[
                Event::Text("ignored".into()),
                Event::Paste("never stored".into())
            ]),
            Stage::Listening
        );
        assert_eq!(
            detected(&[Event::Copy, key_event(Key::Insert, Modifiers::CTRL, false)]),
            review(VK_INSERT, Some(Layer::Ctrl))
        );
        assert_eq!(
            detected(&[Event::Copy, key_event(Key::C, Modifiers::CTRL, false)]),
            review(VK_C, Some(Layer::Ctrl))
        );
        assert_eq!(
            detected(&[
                Event::Paste("ignored".into()),
                key_event(Key::V, Modifiers::CTRL, false)
            ]),
            review(VK_V, Some(Layer::Ctrl))
        );
        assert_eq!(
            detected(&[key_event(Key::V, Modifiers::CTRL, false)]),
            Stage::Listening
        );
    }

    #[test]
    fn unsafe_and_ambiguous_sources_never_change_an_existing_layer() {
        for event in [
            key_event(Key::A, Modifiers::NONE, true),
            key_event(Key::A, Modifiers::SHIFT, true),
            key_event(Key::F4, Modifiers::ALT, true),
            key_event(Key::C, Modifiers::CTRL | Modifiers::ALT, true),
            key_event(Key::F12, Modifiers::NONE, true),
            button(PointerButton::Primary, true),
            button(PointerButton::Secondary, true),
        ] {
            assert!(matches!(detected(&[event]), Stage::Failed(_)));
        }
        let mut b = Bindings::default();
        b.set(VK_F2, true, Action::Disabled);
        let ctrl = Source {
            key: VK_A,
            layer: Some(Layer::Ctrl),
        };
        assert!(ctrl.check(&b).is_err());
        b.set(VK_F2, true, Action::Default);
        assert!(ctrl.check(&b).is_ok());
        b.set(VK_XBUTTON1, false, Action::Disabled);
        let side = Source {
            key: VK_A,
            layer: Some(Layer::Side),
        };
        assert!(side.check(&b).is_err());
        assert_eq!(b.layer, Layer::Shift);
        assert_eq!(b.get(VK_XBUTTON1, false), Action::Disabled);
    }

    #[test]
    fn the_whole_batch_is_dropped_on_focus_loss_escape_or_outside_mouse() {
        let mut d = Detector::new(0, 0, 0.);
        for last in [
            Event::WindowFocused(false),
            Event::PointerGone,
            key_event(Key::Escape, Modifiers::NONE, true),
            Event::PointerButton {
                pos: pos2(800., 200.),
                button: PointerButton::Extra1,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ] {
            assert!(!d.events(
                &[key_event(Key::F4, Modifiers::NONE, true), last],
                area(),
                None
            ));
            assert_eq!(d.stage, Stage::Listening);
        }
        assert!(!d.events(&[wheel(vec2(0., 1.))], area(), None));
        assert_eq!(d.stage, Stage::Listening);
    }

    #[test]
    fn ambiguous_hardware_routes_only_to_known_windows_controls() {
        let mut ed = Editor::default();
        let b = Bindings::default();
        for shifted in [false, true] {
            for (id, vk) in [
                (3, VK_MBUTTON),
                (4, VK_XBUTTON1),
                (5, VK_XBUTTON2),
                (9, shortcuts::WHEEL_UP),
                (10, shortcuts::WHEEL_DOWN),
            ] {
                ed.hardware();
                ed.select_windows(
                    Target {
                        device: Device::Mouse,
                        id,
                        shifted,
                    },
                    &b,
                )
                .unwrap();
                assert!(!ed.onboard && ed.mouse);
                assert_eq!((ed.key, ed.shifted), (vk, shifted));
            }
        }
        ed.hardware();
        let previous = ed.key;
        for id in [1, 2, 11, 12, 14, 255] {
            assert!(
                ed.select_windows(
                    Target {
                        device: Device::Mouse,
                        id,
                        shifted: false
                    },
                    &b
                )
                .is_err()
            );
            assert!(ed.onboard);
            assert_eq!(ed.key, previous);
        }
        ed.select_windows(
            Target {
                device: Device::Keyboard,
                id: 112,
                shifted: false,
            },
            &b,
        )
        .unwrap();
        assert!(!ed.onboard && !ed.mouse);
        assert_eq!(ed.key, VK_F1);
        assert_eq!(b, Bindings::default());
    }

    struct Harness {
        ctx: Context,
        ed: Editor,
        bindings: Bindings,
        now: f64,
        enabled: bool,
        profile: usize,
    }

    impl Harness {
        fn new() -> Self {
            let ctx = Context::default();
            setup(&ctx);
            Self {
                ctx,
                ed: Editor::default(),
                bindings: Bindings::default(),
                now: 0.,
                enabled: true,
                profile: 0,
            }
        }

        fn frame(&mut self, events: Vec<Event>) -> FullOutput {
            self.now += 0.016;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(920., 680.))),
                time: Some(self.now),
                events,
                ..Default::default()
            };
            self.ctx.run_ui(input, |ui| {
                self.ed.detect_button(ui, self.enabled, self.profile);
                self.ed
                    .detector_dialog(ui.ctx(), self.enabled, self.profile, &mut self.bindings);
                action_editor(
                    ui,
                    &mut self.ed,
                    &mut self.bindings,
                    &[shortcuts::Rule {
                        name: "Test".into(),
                        sequence: "F8".into(),
                        ..Default::default()
                    }],
                    &["Bureau".into()],
                    0,
                );
            })
        }

        fn position(&mut self, label: &str) -> Pos2 {
            self.frame(vec![]);
            let output = self.frame(vec![]);
            output
                .shapes
                .iter()
                .rev()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == label => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing label {label}"))
        }

        fn click(&mut self, label: &str) {
            let pos = self.position(label);
            for pressed in [true, false] {
                self.frame(vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ]);
            }
        }
    }

    #[test]
    fn local_detection_preselects_the_source_but_only_confirmation_assigns_a_macro() {
        let mut h = Harness::new();
        h.ed.prepare_macro("Test".into());
        h.click("Détecter");
        h.frame(vec![]);
        assert!(h.ed.detecting());
        h.frame(vec![key_event(Key::A, Modifiers::CTRL, true)]);
        assert_eq!(h.bindings, Bindings::default());
        h.click("Sélectionner");
        assert!(!h.ed.detecting());
        assert_eq!(h.ed.key, VK_A);
        assert!(h.ed.shifted && !h.ed.mouse);
        assert_eq!(h.bindings.layer, Layer::Ctrl);
        assert!(h.bindings.entries.is_empty());
        h.click("Affecter « Test »");
        assert_eq!(h.bindings.get(VK_A, true), Action::Macro("Test".into()));
        assert_eq!(h.bindings.get(VK_A, false), Action::Default);
    }

    #[test]
    fn retry_after_protected_typing_can_select_the_numeric_keypad() {
        let mut h = Harness::new();
        h.click("Détecter");
        h.frame(vec![key_event(Key::A, Modifiers::NONE, true)]);
        h.click("Réessayer");
        h.frame(vec![]);
        h.frame(vec![key_event(Key::Num1, Modifiers::NONE, true)]);
        h.click("Pavé numérique");
        h.click("Sélectionner");
        assert_eq!(h.ed.key, VK_NUMPAD1);
        assert!(!h.ed.shifted && !h.ed.mouse);
        assert_eq!(h.bindings, Bindings::default());
    }

    #[test]
    fn pressing_and_releasing_a_single_side_button_in_the_modal_selects_it() {
        let mut h = Harness::new();
        h.click("Détecter");
        let pos = h.position("Appuie sur une touche ou un bouton");
        for pressed in [true, false] {
            h.frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Extra2,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }
        h.click("Sélectionner");
        assert_eq!(h.ed.key, VK_XBUTTON2);
        assert!(h.ed.mouse && !h.ed.shifted);
        assert_eq!(h.bindings, Bindings::default());
    }

    #[test]
    fn local_selector_closes_on_profile_change_blur_or_global_activation() {
        let mut h = Harness::new();
        h.enabled = false;
        h.click("Détecter");
        assert!(!h.ed.detecting());
        h.enabled = true;
        h.click("Détecter");
        h.frame(vec![]);
        h.profile += 1;
        h.frame(vec![key_event(Key::F5, Modifiers::NONE, true)]);
        assert!(!h.ed.detecting());
        h.click("Détecter");
        h.enabled = false;
        h.frame(vec![]);
        assert!(!h.ed.detecting());
        h.enabled = true;
        h.click("Détecter");
        h.frame(vec![Event::WindowFocused(false)]);
        assert!(!h.ed.detecting());
        h.frame(vec![Event::WindowFocused(true)]);
        h.click("Détecter");
        h.now += TIMEOUT;
        h.frame(vec![key_event(Key::F7, Modifiers::NONE, true)]);
        assert!(
            h.ed.detector
                .as_ref()
                .is_some_and(|d| matches!(d.stage, Stage::Failed(_)))
        );
        h.click("Annuler");
        assert!(!h.ed.detecting());
        assert_eq!(h.bindings, Bindings::default());
        assert_eq!(h.ed.key, VK_XBUTTON1);
    }
}
