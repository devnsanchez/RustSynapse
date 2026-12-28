//! Local, opt-in capture. Only the focused area receives input. A transient
//! pointer anchor is discarded on exit; the sequence contains relative deltas.
use super::*;

const CAPTURE_SECONDS: f64 = 10.;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Timing {
    None,
    #[default]
    Recorded,
    Fixed,
}
impl Timing {
    fn label(self) -> &'static str {
        match self {
            Self::None => "Sans délai",
            Self::Recorded => "Enregistré",
            Self::Fixed => "Fixe",
        }
    }
}

#[derive(Clone, Copy)]
struct Options {
    countdown: u8,
    timing: Timing,
    fixed_ms: u32,
    motion: bool,
    hold: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            countdown: 0,
            timing: Timing::Recorded,
            fixed_ms: 150,
            motion: false,
            hold: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Press {
    Key(Key),
    Mouse(PointerButton),
}

#[derive(Clone, Copy)]
struct Recorder {
    owner: Id,
    frame: u64,
    started: f64,
    previous: Option<f64>,
    pending: Option<Press>,
    settings: Options,
    area: Rect,
    cursor: Option<Pos2>,
    scale: f32,
}
fn recorder_id() -> Id {
    Id::new("macro_recording")
}

pub fn recording(ctx: &Context) -> bool {
    ctx.data_mut(|d| d.get_temp::<Recorder>(recorder_id()))
        .is_some_and(|r| {
            r.frame + 1 >= ctx.cumulative_frame_nr()
                && ctx.memory(|m| m.has_focus(r.owner))
                && ctx.input(|i| i.focused)
        })
}

fn key_name(key: Key, mods: Modifiers) -> Result<String, String> {
    if mods.mac_cmd || (mods.command && !mods.ctrl) {
        return Err("Raccourci système ignoré.".into());
    }
    let mut name = String::new();
    for (down, prefix) in [
        (mods.ctrl, "Ctrl+"),
        (mods.alt, "Alt+"),
        (mods.shift, "Maj+"),
    ] {
        if down {
            name.push_str(prefix);
        }
    }
    name.push_str(match key {
        Key::ArrowUp => "Haut",
        Key::ArrowDown => "Bas",
        Key::ArrowLeft => "Gauche",
        Key::ArrowRight => "Droite",
        Key::Enter => "Entrée",
        Key::Backspace => "Retour",
        Key::Delete => "Suppr",
        Key::Comma => "Virgule",
        Key::Space => "Espace",
        Key::Home => "Début",
        Key::End => "Fin",
        Key::PageUp => "PgUp",
        Key::PageDown => "PgDn",
        _ => key.name(),
    });
    shortcuts::check_shortcut(&name)?;
    Ok(name)
}

impl Recorder {
    fn append(&mut self, text: &mut String, action: &str, now: f64) -> Result<(), String> {
        let (body, repeats) = shortcuts::split_repeat(text);
        let mut next = body.trim().trim_end_matches(',').trim_end().to_owned();
        if !next.is_empty() {
            next.push_str(", ");
            if let Some(previous) = self.previous {
                let ms = match self.settings.timing {
                    Timing::None => 0,
                    Timing::Recorded => ((now - previous).max(0.) * 1000.).round() as u32,
                    Timing::Fixed => self.settings.fixed_ms,
                };
                if ms > 0 {
                    next.push_str(&format!("{ms} ms, "));
                }
            }
        }
        next.push_str(action);
        if repeats != 1 {
            next.push_str(&format!(" ×{repeats}"));
        }
        self.commit(text, next, action, now)
    }

    fn commit(
        &mut self,
        text: &mut String,
        next: String,
        action: &str,
        now: f64,
    ) -> Result<(), String> {
        // Treat each action and its timing as one edit. References require the
        // full library, so the surrounding editor validates those separately.
        if next.split(',').count() > MAX_STEPS || next.len() > 65536 {
            return Err("Séquence pleine.".into());
        }
        if next
            .split(',')
            .any(|s| s.trim_start().starts_with("Macro "))
        {
            shortcuts::check_sequence(action)?;
        } else {
            shortcuts::check_sequence(&crate::program::expand(&next, &[])?)?;
        }
        *text = next;
        self.previous = Some(now);
        self.pending = None;
        Ok(())
    }

    // Only collapse an uninterrupted press followed by its matching release.
    // An intervening action keeps the first tap and its original timing intact.
    fn release(&mut self, text: &mut String, source: Press, now: f64) -> Result<(), String> {
        if self.pending != Some(source) {
            return Ok(());
        }
        self.pending = None;
        let Some(started) = self.previous else {
            return Ok(());
        };
        let ms = ((now - started).max(0.) * 1000.).round() as u32;
        if ms < 20 {
            return Ok(());
        }
        let (body, repeats) = shortcuts::split_repeat(text);
        let (head, last) = body.rsplit_once(',').unwrap_or(("", body));
        let action = format!("Maintien {ms} {}", last.trim());
        let mut next = if head.is_empty() {
            action.clone()
        } else {
            format!("{head}, {action}")
        };
        if repeats != 1 {
            next.push_str(&format!(" ×{repeats}"));
        }
        self.commit(text, next, &action, now)
    }

    fn motion(&mut self, text: &mut String, now: f64, point: Pos2) -> Result<(), String> {
        if !self.area.contains(point) {
            self.cursor = None;
            return Ok(());
        }
        let previous = self.cursor.replace(point);
        if self.settings.motion
            && let Some(previous) = previous
        {
            let from = (previous.to_vec2() * self.scale).round();
            let delta = (point.to_vec2() * self.scale).round() - from;
            let (dx, dy) = (delta.x as i32, delta.y as i32);
            if dx != 0 || dy != 0 {
                self.append(text, &format!("Déplacer {dx} {dy}"), now)?;
            }
        }
        Ok(())
    }

    fn feed(&mut self, text: &mut String, events: &[Event], now: f64) -> Result<bool, String> {
        // A blur may arrive together with a key press. Drop the entire batch.
        if now - self.started >= CAPTURE_SECONDS
            || events.iter().any(|e| match e {
                Event::WindowFocused(false) => true,
                Event::PointerButton {
                    pressed: true, pos, ..
                } => !self.area.contains(*pos),
                _ => false,
            })
        {
            return Ok(false);
        }
        let mut events = events.iter().peekable();
        while let Some(event) = events.next() {
            if matches!(
                event,
                Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    ..
                }
            ) {
                return Ok(false);
            }
            if now < self.started {
                continue;
            }
            match event {
                Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } => {
                    self.append(text, &key_name(*key, *modifiers)?, now)?;
                    self.pending = self.settings.hold.then_some(Press::Key(*key));
                }
                Event::Key {
                    key,
                    pressed: false,
                    ..
                } => self.release(text, Press::Key(*key), now)?,
                // Clipboard shortcuts arrive as commands. Do not inspect text,
                // clipboard contents, IME strings or raw devices.
                Event::Copy => self.append(text, "Ctrl+C", now)?,
                Event::Cut => self.append(text, "Ctrl+X", now)?,
                Event::Paste(_) => self.append(text, "Ctrl+V", now)?,
                Event::PointerMoved(point) => {
                    // High polling rates can produce many samples with the same
                    // frame timestamp. Preserve the endpoint before the next
                    // click, wheel event or exit, never bridge an outside gap.
                    if !self.area.contains(*point) {
                        self.cursor = None;
                    } else {
                        self.cursor.get_or_insert(*point);
                        let mut last = *point;
                        while let Some(Event::PointerMoved(p)) = events.peek()
                            && self.area.contains(*p)
                        {
                            last = *p;
                            events.next();
                        }
                        self.motion(text, now, last)?;
                    }
                }
                Event::PointerGone => self.cursor = None,
                Event::PointerButton {
                    pos,
                    button,
                    pressed: true,
                    ..
                } if self.area.contains(*pos) => {
                    let name = match button {
                        PointerButton::Primary => "Clic gauche",
                        PointerButton::Secondary => "Clic droit",
                        PointerButton::Middle => "Clic molette",
                        PointerButton::Extra1 => "Bouton 4",
                        PointerButton::Extra2 => "Bouton 5",
                    };
                    self.cursor = Some(*pos);
                    self.append(text, name, now)?;
                    self.pending = self.settings.hold.then_some(Press::Mouse(*button));
                }
                Event::PointerButton {
                    pos,
                    button,
                    pressed: false,
                    ..
                } if self.area.contains(*pos) => self.release(text, Press::Mouse(*button), now)?,
                Event::MouseWheel { delta, .. }
                    if self.cursor.is_some_and(|p| self.area.contains(p)) =>
                {
                    if delta.y != 0. {
                        self.append(
                            text,
                            if delta.y > 0. {
                                "Molette haut"
                            } else {
                                "Molette bas"
                            },
                            now,
                        )?;
                    }
                    if delta.x != 0. {
                        self.append(
                            text,
                            if delta.x < 0. {
                                "Molette droite"
                            } else {
                                "Molette gauche"
                            },
                            now,
                        )?;
                    }
                }
                _ => continue,
            }
            if text.split(',').count() >= MAX_STEPS {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

fn settings_ui(ui: &mut Ui, settings: &mut Options) {
    Grid::new("recording_delay_grid")
        .num_columns(2)
        .spacing(vec2(12., 7.))
        .show(ui, |ui| {
            ui.label(hint("Départ dans"));
            ui.add(
                DragValue::new(&mut settings.countdown)
                    .range(0..=5)
                    .suffix(" s"),
            )
            .on_hover_text("Compte à rebours avant l’enregistrement");
            ui.end_row();
            ui.label(hint("Délai"));
            ComboBox::from_id_salt("timing")
                .width(112.)
                .selected_text(settings.timing.label())
                .show_ui(ui, |ui| {
                    for mode in [Timing::Recorded, Timing::None, Timing::Fixed] {
                        ui.selectable_value(&mut settings.timing, mode, mode.label());
                    }
                });
            ui.end_row();
            if settings.timing == Timing::Fixed {
                ui.label(hint("Intervalle"));
                ui.add(
                    DragValue::new(&mut settings.fixed_ms)
                        .speed(5)
                        .range(1..=60000)
                        .suffix(" ms"),
                );
                ui.end_row();
            }
        });
    ui.separator();
    ui.checkbox(&mut settings.motion, "Mouvements de souris")
        .on_hover_text("Ajouter les déplacements relatifs à l’intérieur du cadre uniquement.");
    ui.checkbox(&mut settings.hold, "Durée des appuis")
        .on_hover_text("Mesurer les appuis isolés d’au moins 20 ms, sans autre action entre l’appui et le relâchement.");
}

pub(super) fn record_zone(
    ui: &mut Ui,
    rule: &mut Rule,
    available: bool,
    tools: impl FnOnce(&mut Ui, &mut Rule),
) -> Result<bool, String> {
    let id = recorder_id();
    let frame = ui.ctx().cumulative_frame_nr();
    let (now, focused) = ui.input(|i| (i.time, i.focused));
    let active = ui.data_mut(|d| d.get_temp::<Recorder>(id));
    let mut settings = ui.data_mut(|d| {
        d.get_temp::<Options>(id.with("settings"))
            .unwrap_or_default()
    });
    let guidance = "La capture dure 10 secondes dans le cadre. Échap pour arrêter.";
    let help = "La capture s’arrête aussi en quittant la fenêtre.";
    let control = ui
        .horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding = vec2(9., 6.);
            ui.spacing_mut().item_spacing.x = 6.;
            let label = if active.is_some() {
                "Arrêter"
            } else {
                "Enregistrer ici"
            };
            let label = RichText::new(label).font(bold(14.));
            let button = if active.is_some() {
                Button::new(label.color(BG)).fill(GOLD)
            } else {
                Button::new(label).fill(FIELD).corner_radius(4)
            };
            let response = ui
                .add_enabled(available, button.min_size(vec2(137., 34.)))
                .on_hover_text(guidance);
            if active.is_none() {
                ui.painter()
                    .circle_filled(response.rect.left_center() + vec2(12., 0.), 4.5, RED);
                let settings_button = ui
                    .add_enabled(
                        available,
                        Button::new(RichText::new("\u{E713}").font(glyph(16.)))
                            .min_size(vec2(31., 34.)),
                    )
                    .on_hover_text("Réglages de capture");
                Popup::menu(&settings_button)
                    .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                    .show(|ui| {
                        ui.set_width(224.);
                        ui.label(cap("CAPTURE LOCALE"));
                        settings_ui(ui, &mut settings);
                        ui.label(hint(help));
                    });
                tools(ui, rule);
            } else {
                let stop = Rect::from_center_size(
                    response.rect.left_center() + vec2(24., 0.),
                    vec2(9., 9.),
                );
                ui.painter().rect_filled(stop, 1, BG);
            }
            response
        })
        .inner;
    ui.data_mut(|d| d.insert_temp(id.with("settings"), settings));
    // Only a press that began while idle may start a capture. In particular,
    // releasing the stop button after focus loss cannot restart it.
    if ui.input(|i| i.pointer.button_pressed(PointerButton::Primary)) {
        let start = active.is_none() && control.contains_pointer();
        ui.data_mut(|d| d.insert_temp(id.with("start"), start));
    }
    let clicked = control.clicked_by(PointerButton::Primary);
    let allowed = available && focused && ui.is_enabled();
    if active.is_none()
        && !(clicked
            && allowed
            && ui.data_mut(|d| d.get_temp::<bool>(id.with("start")).unwrap_or(false)))
    {
        return Ok(false);
    }
    let (rect, zone) = ui.allocate_exact_size(vec2(ui.available_width(), 94.), Sense::click());
    let area = rect.intersect(ui.clip_rect());
    let scale = ui.ctx().pixels_per_point();
    let mut r = if let Some(mut r) = active {
        let keep = if !allowed
            || r.owner != zone.id
            || !zone.has_focus()
            || clicked
            || r.frame + 1 < frame
            || !area.is_positive()
        {
            Ok(false)
        } else if r.frame != frame {
            if r.area != area || r.scale != scale {
                r.cursor = None;
            }
            r.area = area;
            r.scale = scale;
            ui.input(|i| r.feed(&mut rule.sequence, &i.events, now))
        } else {
            Ok(true)
        };
        if !matches!(keep, Ok(true)) {
            ui.data_mut(|d| d.remove::<Recorder>(id));
            zone.surrender_focus();
            ui.ctx().request_repaint();
            return keep;
        }
        r
    } else {
        zone.request_focus();
        ui.scroll_to_rect(rect, Some(Align::Center));
        ui.ctx().request_repaint();
        Recorder {
            owner: zone.id,
            frame,
            started: now + f64::from(settings.countdown),
            previous: None,
            pending: None,
            settings,
            area,
            cursor: None,
            scale,
        }
    };
    if zone.hovered() {
        ui.input_mut(|i| {
            i.smooth_scroll_delta = Vec2::ZERO;
        });
    }
    let status = if now < r.started {
        format!(
            "Départ dans {:.0} s   ·   Échap pour annuler",
            (r.started - now).ceil()
        )
    } else {
        let remaining = (CAPTURE_SECONDS + r.started - now).max(0.).ceil();
        let count = if rule.sequence.is_empty() {
            0
        } else {
            rule.sequence.split(',').count()
        };
        format!(
            "●   Capture locale   ·   {remaining:.0} s   ·   {count} / {MAX_STEPS}   ·   Échap pour finir"
        )
    };
    let tip = if r.settings.motion {
        "Touches, clics, molette et mouvements relatifs dans ce cadre"
    } else {
        "Touches, clics et molette dans ce cadre"
    };
    let p = ui.painter().with_clip_rect(area);
    p.rect_filled(rect, 8, RAIL);
    p.rect_stroke(rect, 8, Stroke::new(1.5_f32, GOLD), StrokeKind::Inside);
    p.text(
        rect.center() - vec2(0., 13.),
        Align2::CENTER_CENTER,
        status,
        bold(16.),
        GOLD,
    );
    p.text(
        rect.center() + vec2(0., 14.),
        Align2::CENTER_CENTER,
        tip,
        FontId::proportional(14.),
        TEXT,
    );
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
    r.frame = frame;
    ui.data_mut(|d| d.insert_temp(id, r));
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(200));
    Ok(true)
}
#[cfg(test)]
mod tests {
    use super::*;

    fn recorder() -> Recorder {
        Recorder {
            owner: Id::new("test"),
            frame: 0,
            started: 0.,
            previous: None,
            pending: None,
            settings: Options::default(),
            area: Rect::from_min_size(Pos2::ZERO, vec2(500., 200.)),
            cursor: None,
            scale: 1.,
        }
    }

    fn press(key: Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn recorder_button_requires_focus_and_does_not_resume_after_blur() {
        let ctx = Context::default();
        let mut fonts = FontDefinitions::default();
        fonts.families.insert(
            FontFamily::Name("bold".into()),
            fonts.families[&FontFamily::Proportional].clone(),
        );
        fonts.families.insert(
            FontFamily::Name("glyph".into()),
            fonts.families[&FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        let mut rule = Rule::default();
        let mut frame = |events, focused| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 130.))),
                events,
                focused,
                ..Default::default()
            };
            let _ = ctx.run_ui(input, |ui| {
                record_zone(ui, &mut rule, true, |_, _| {}).unwrap();
            });
        };
        frame(vec![press(Key::X)], true);
        let pos = pos2(65., 17.);
        for pressed in [true, false] {
            frame(
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
                true,
            );
        }
        assert!(recording(&ctx));
        frame(vec![press(Key::A)], true);
        let inside = ctx.data_mut(|d| d.get_temp::<Recorder>(recorder_id()).unwrap().area.center());
        frame(
            vec![
                Event::PointerMoved(inside),
                click(inside, PointerButton::Primary),
            ],
            true,
        );
        frame(
            vec![
                Event::PointerButton {
                    pos: inside,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                },
                wheel(vec2(0., 1.)),
            ],
            true,
        );
        assert!(recording(&ctx));
        frame(vec![Event::WindowFocused(false), press(Key::B)], false);
        assert!(!recording(&ctx));
        frame(vec![Event::WindowFocused(true), press(Key::C)], true);
        let actions = rule
            .sequence
            .split(", ")
            .filter(|s| !s.ends_with(" ms"))
            .collect::<Vec<_>>();
        assert_eq!(actions, ["A", "Clic gauche", "Molette haut"]);
    }

    #[test]
    fn capture_keeps_only_keys_until_escape() {
        let mut r = recorder();
        let mut text = String::new();
        let mut repeated = press(Key::A);
        if let Event::Key { repeat, .. } = &mut repeated {
            *repeat = true;
        }
        assert!(
            r.feed(
                &mut text,
                &[Event::Text("ignored".into()), repeated, Event::Copy],
                0.1
            )
            .unwrap()
        );
        assert!(
            r.feed(&mut text, &[Event::Paste("never stored".into())], 0.253)
                .unwrap()
        );
        assert!(
            !r.feed(&mut text, &[press(Key::Escape), press(Key::B)], 1.)
                .unwrap()
        );
        assert_eq!(text, "Ctrl+C, 153 ms, Ctrl+V");
        assert_eq!(key_name(Key::S, Modifiers::CTRL).unwrap(), "Ctrl+S");
        assert_eq!(key_name(Key::Num1, Modifiers::NONE).unwrap(), "1");
    }

    #[test]
    fn timed_capture_keeps_gaps_repeats_and_only_uninterrupted_presses() {
        let mut r = recorder();
        r.settings.hold = true;
        let release = |key| {
            let mut up = press(key);
            if let Event::Key { pressed, .. } = &mut up {
                *pressed = false;
            }
            up
        };
        let mut s = "F8 ×2".to_owned();
        r.feed(&mut s, &[press(Key::A)], 0.1).unwrap();
        r.feed(&mut s, &[release(Key::A)], 0.35).unwrap();
        let mouse = click(pos2(20., 20.), PointerButton::Secondary);
        let mut up = mouse.clone();
        if let Event::PointerButton { pressed, .. } = &mut up {
            *pressed = false;
        }
        r.feed(&mut s, &[mouse], 0.4).unwrap();
        r.feed(&mut s, &[up], 0.5).unwrap();
        assert_eq!(s, "F8, Maintien 250 A, 50 ms, Maintien 100 Clic droit ×2");
        r.feed(&mut s, &[press(Key::B)], 0.6).unwrap();
        r.feed(&mut s, &[press(Key::C)], 0.7).unwrap();
        r.feed(&mut s, &[release(Key::B)], 0.75).unwrap();
        r.feed(&mut s, &[release(Key::C)], 0.8).unwrap();
        assert!(s.ends_with("100 ms, B, 100 ms, Maintien 100 C ×2"));
    }

    #[test]
    fn losing_focus_or_timing_out_stops_before_appending() {
        let mut r = recorder();
        let mut text = String::new();
        assert!(
            !r.feed(
                &mut text,
                &[press(Key::X), Event::WindowFocused(false), press(Key::A)],
                0.5
            )
            .unwrap()
        );
        assert!(!r.feed(&mut text, &[press(Key::Z)], 10.).unwrap());
        assert!(text.is_empty());
    }

    #[test]
    fn capture_respects_timing_repeats_and_limits_atomically() {
        let mut r = recorder();
        let mut text = "Ctrl+S ×2".to_owned();
        r.append(&mut text, "A", 0.).unwrap();
        r.append(&mut text, "B", 3.).unwrap();
        r.settings.timing = Timing::None;
        r.append(&mut text, "C", 4.).unwrap();
        assert_eq!(text, "Ctrl+S, A, 3000 ms, B, C ×2");
        let mut text = ["A"; MAX_STEPS - 1].join(", ");
        let previous = text.clone();
        r.settings.timing = Timing::Recorded;
        assert!(r.append(&mut text, "B", 4.3).is_err());
        assert_eq!(text, previous);
    }

    fn click(pos: Pos2, button: PointerButton) -> Event {
        Event::PointerButton {
            pos,
            button,
            pressed: true,
            modifiers: Modifiers::NONE,
        }
    }
    fn wheel(value: Vec2) -> Event {
        Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            phase: TouchPhase::Move,
            delta: value,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn countdown_ignores_input_and_escape_can_cancel() {
        let mut r = recorder();
        r.started = 2.;
        let mut s = String::new();
        assert!(
            r.feed(
                &mut s,
                &[press(Key::A), click(pos2(10., 10.), PointerButton::Middle)],
                1.
            )
            .unwrap()
        );
        assert!(s.is_empty());
        assert!(!r.feed(&mut s, &[press(Key::Escape)], 1.5).unwrap());
        r.settings.timing = Timing::Fixed;
        r.settings.fixed_ms = 83;
        r.feed(&mut s, &[press(Key::B), press(Key::C)], 2.1)
            .unwrap();
        assert_eq!(s, "B, 83 ms, C");
    }

    #[test]
    fn pointer_events_stay_in_the_visible_area() {
        let mut r = recorder();
        let outside = pos2(501., 60.);
        let inside = pos2(20., 50.);
        let mut s = String::new();
        r.feed(
            &mut s,
            &[
                Event::PointerMoved(outside),
                wheel(vec2(0., 1.)),
                Event::PointerMoved(inside),
                Event::PointerMoved(pos2(21., 50.)),
                click(inside, PointerButton::Secondary),
                wheel(vec2(0., -1.)),
                click(inside, PointerButton::Extra1),
                wheel(vec2(1., 0.)),
            ],
            0.,
        )
        .unwrap();
        assert_eq!(s, "Clic droit, Molette bas, Bouton 4, Molette gauche");
        r.settings.motion = true;
        r.feed(
            &mut s,
            &[
                Event::PointerGone,
                Event::PointerMoved(inside),
                Event::PointerMoved(pos2(8., 73.)),
                Event::PointerMoved(outside),
                Event::PointerMoved(inside),
            ],
            0.,
        )
        .unwrap();
        assert_eq!(
            s,
            "Clic droit, Molette bas, Bouton 4, Molette gauche, Déplacer -12 23"
        );
        let before = s.clone();
        assert!(
            !r.feed(
                &mut s,
                &[press(Key::A), click(outside, PointerButton::Primary)],
                0.5
            )
            .unwrap()
        );
        assert_eq!(s, before);
    }
}
