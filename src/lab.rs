//! Foreground-only checks. No user actions run in the test window.
pub(crate) mod source;
use crate::{
    Control, Page,
    assignments::{Action, Bindings},
    shortcuts::{self, Rule, runtime::Loopback},
    theme::*,
};
use egui::*;
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

const TESTS: [(&str, &str, u16, bool); 5] = [
    ("F7", "RSRS", VK_F7, false),
    ("Maj + F7", "HS", VK_F7, true),
    ("Bouton 4", "S4", VK_XBUTTON1, false),
    ("Bouton 5", "S5", VK_XBUTTON2, false),
    ("Clic molette", "CM", VK_MBUTTON, false),
];

pub(crate) fn samples() -> Result<Vec<shortcuts::Binding>, String> {
    let mut mappings = Bindings::default();
    let mut rules = vec![];
    for (name, out, key, shift) in TESTS {
        rules.push(Rule {
            name: name.to_string(),
            trigger: String::new(),
            sequence: if key == VK_F7 && !shift {
                "Boucle 2, Texte RS, 65 ms, Fin boucle".into()
            } else {
                format!("45 ms, Texte {out}")
            },
        });
        mappings.set(key, shift, Action::Macro(name.into()));
    }
    mappings.compile(&rules)
}

#[derive(Default)]
pub(crate) struct Lab {
    pub back: Option<Page>,
    pub(crate) signal: Option<source::Signal>,
    selection: Option<String>,
    simulation: Option<Instant>,
    running: Option<(usize, Instant, Loopback)>,
    auto: Option<(usize, Instant)>,
    observed: String,
    status: [Option<bool>; 5],
    message: Option<Result<String, String>>,
    focus: bool,
    matched: Option<usize>,
    selected_route: usize,
    manual: [bool; 5],
    finished: bool,
}

fn step_preview(
    ui: &mut Ui,
    rule: &Rule,
    rules: &[Rule],
    start: &mut Option<Instant>,
) -> Result<(), String> {
    if rule.draft() {
        return Err("Brouillon vide. Ajoute une étape pour lancer un aperçu.".into());
    }
    let seq = crate::program::expand(&rule.sequence, rules)?;
    let (actions, min, max) = shortcuts::timing(&seq)?;
    let (body, loops) = shortcuts::split_repeat(&seq);
    let steps = body.split(',').map(str::trim).collect::<Vec<_>>();
    ui.horizontal_wrapped(|ui| {
        if btn(
            ui,
            if start.is_some() {
                "Arrêter"
            } else {
                "Simuler"
            },
            true,
        )
        .clicked()
        {
            *start = if start.is_none() {
                Some(Instant::now())
            } else {
                None
            };
        }
        let timing = if min == max {
            format!("{max} ms")
        } else {
            format!("{min} à {max} ms")
        };
        ui.label(hint(format!(
            "{actions} action{}    ·    {timing}    ·    {loops} passage{}",
            if actions > 1 { "s" } else { "" },
            if loops > 1 { "s" } else { "" }
        )));
    });
    let elapsed = start.map(|v| v.elapsed().as_millis() as u64);
    let times = steps
        .iter()
        .map(|s| {
            if let Some(v) = shortcuts::delay(s) {
                return u64::from(v);
            }
            if s.starts_with("Maintien ") || s.starts_with("Aléatoire ") {
                return s
                    .split_whitespace()
                    .nth(1)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(180);
            }
            180
        })
        .collect::<Vec<_>>();
    let duration = times.iter().sum::<u64>().max(1);
    let mut cursor = 0;
    let active = elapsed.and_then(|ms| {
        times.iter().position(|&n| {
            cursor += n;
            cursor > ms % duration
        })
    });
    let shown = active.unwrap_or(0);
    ui.add_space(4.);
    let total = duration * u64::from(loops);
    ui.add(
        ProgressBar::new(elapsed.unwrap_or_default() as f32 / total as f32)
            .fill(ACCENT)
            .desired_height(4.),
    );
    ui.horizontal_wrapped(|ui| {
        let first = shown.saturating_sub(2);
        for (i, s) in steps.iter().enumerate().skip(first).take(6) {
            let on = Some(i) == active;
            Frame::new()
                .fill(if on { SELECTED } else { FIELD })
                .corner_radius(6)
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    let mut short = s.chars().take(24).collect::<String>();
                    if s.chars().count() > 24 {
                        short.push('…');
                    }
                    ui.label(
                        RichText::new(format!("{:02}   {short}", i + 1)).color(if on {
                            ACCENT
                        } else {
                            TEXT
                        }),
                    )
                    .on_hover_text(*s);
                });
        }
        if first + 6 < steps.len() {
            ui.label(hint(format!("+ {}", steps.len() - first - 6)));
        }
    });
    ui.label(hint(
        "Aperçu sans exécution. Les frappes sont ralenties à 180 ms pour rester lisibles.",
    ));
    if elapsed.is_some_and(|t| t >= total) {
        *start = None;
        ui.ctx().request_repaint();
    }
    if start.is_some() {
        ui.ctx().request_repaint_after(Duration::from_millis(24));
    }
    Ok(())
}

fn match_route(event: &Event, side: bool, bindings: &Bindings) -> Option<usize> {
    use crate::assignments::Layer;
    let (vk, mods) = match event {
        Event::PointerButton {
            pressed: true,
            button,
            modifiers,
            ..
        } => (
            match button {
                PointerButton::Extra1 => VK_XBUTTON1,
                PointerButton::Extra2 => VK_XBUTTON2,
                PointerButton::Middle => VK_MBUTTON,
                _ => return None,
            },
            *modifiers,
        ),
        Event::MouseWheel {
            delta, modifiers, ..
        } => (crate::mapping::wheel_key(*delta)?, *modifiers),
        Event::Key {
            key,
            physical_key,
            modifiers,
            pressed: true,
            repeat: false,
            ..
        } => (
            crate::mapping::detected_key(*key, *physical_key)?,
            *modifiers,
        ),
        _ => return None,
    };
    if mods.mac_cmd || (mods.command && !mods.ctrl) {
        return None;
    }
    let flags = (mods.ctrl, mods.alt, mods.shift);
    let shifted = match (bindings.layer, flags) {
        (Layer::Ctrl, (true, false, false))
        | (Layer::Alt, (false, true, false))
        | (Layer::Shift, (false, false, true)) => true,
        (_, (false, false, false)) => side,
        _ => return None,
    };
    let find = |shift| {
        bindings
            .entries
            .iter()
            .position(|e| e.key == vk && e.shifted == shift)
    };
    find(shifted).or_else(|| {
        if side && flags == (false, false, false) {
            find(false)
        } else {
            None
        }
    })
}

impl Lab {
    pub(crate) fn accepts_input(&self) -> bool {
        self.focus && self.running.is_none() && self.auto.is_none()
    }
    fn begin(&mut self, index: usize, manual: bool) {
        if self.running.is_some() {
            return;
        }
        self.finished = false;
        self.observed.clear();
        self.message = None;
        self.status[index] = None;
        self.manual[index] = manual;
        match Loopback::start(index) {
            Ok(worker) => self.running = Some((index, Instant::now(), worker)),
            Err(e) => {
                self.message = Some(Err(e));
                self.auto = None;
            }
        }
    }

    // Compare only local, focused input against the selected profile.
    // Preview the resolved action without ever executing an imported command.
    fn routes(
        &mut self,
        ui: &mut Ui,
        profile: &crate::profiles::Profile,
        rules: &[Rule],
        enabled: bool,
    ) {
        let bindings = &profile.assignments;
        if bindings.entries.is_empty() {
            return;
        }
        let active =
            enabled && ui.input(|i| i.focused) && self.auto.is_none() && self.running.is_none();
        let triggered = active
            .then(|| {
                ui.input(|i| {
                    let side = match bindings.layer {
                        crate::assignments::Layer::Side => {
                            i.pointer.button_down(PointerButton::Extra1)
                        }
                        crate::assignments::Layer::Side5 => {
                            i.pointer.button_down(PointerButton::Extra2)
                        }
                        _ => false,
                    };
                    i.events.iter().find_map(|e| match_route(e, side, bindings))
                })
            })
            .flatten();
        if let Some(i) = triggered {
            self.selected_route = i;
            self.matched = Some(i);
            if let Action::Macro(name) = &bindings.entries[i].action {
                self.selection = Some(name.clone());
                self.simulation = Some(Instant::now());
            }
        }
        let entry_name = |e: &crate::assignments::Entry| {
            let key = crate::mapping::key_name(e.key);
            if e.shifted {
                format!("{} + {key}", crate::mapping::layer_name(bindings.layer))
            } else {
                key
            }
        };
        let old = self.selected_route.min(bindings.entries.len() - 1);
        self.selected_route = old;
        panel().show(ui,|ui|{
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui|{
                ui.label(title("Affectations du profil",18.));
                ui.label(hint(&profile.name));
                if let Err(e)=bindings.validate_with_rules(rules){ui.colored_label(GOLD,e);}
            });
            ui.horizontal_wrapped(|ui|{
                ComboBox::from_id_salt("preview-mapping").width(210.).truncate().selected_text(entry_name(&bindings.entries[old])).show_ui(ui,|ui|{
                    for (i,e) in bindings.entries.iter().enumerate(){ui.selectable_value(&mut self.selected_route,i,entry_name(e));}
                });
                let entry=&bindings.entries[self.selected_route];
                if old!=self.selected_route{
                    self.matched=None;
                    if let Action::Macro(name)=&entry.action{self.selection=Some(name.clone());self.simulation=None;}
                }
                ui.label(hint("→"));
                let description=crate::mapping::describe(&entry.action);
                ui.add(Label::new(RichText::new(&description).font(bold(15.))).truncate()).on_hover_text(description);
            });
            if self.matched==Some(self.selected_route){
                ui.colored_label(SUCCESS,"Déclencheur reçu. L’action du profil reste simulée.");
            }else{
                ui.label(hint("Choisis une affectation ou appuie sur sa commande dans cette fenêtre. Les touches système peuvent être interceptées par Windows."));
            }
        });
        ui.add_space(8.);
    }

    fn listen(&mut self, ui: &mut Ui, enabled: bool) {
        self.focus = enabled && ui.input(|i| i.focused);
        if !self.focus || ui.input(|i| i.key_pressed(Key::Escape)) {
            if self.running.is_some() || self.auto.is_some() {
                self.running = None;
                self.auto = None;
                self.message = Some(Err("Test interrompu.".into()));
            }
            return;
        }
        if let Some((index, since, worker)) = self.running.as_ref() {
            let index = *index;
            let expected = TESTS[index].1;
            // Do not collect arbitrary typed text. Accept only the next expected marker.
            ui.input(|input| {
                for event in &input.events {
                    if let Event::Text(text) = event
                        && expected[self.observed.len()..].starts_with(text)
                    {
                        self.observed.push_str(text);
                    }
                }
            });
            let mut err = None;
            if !self.finished
                && let Some(result) = worker.result()
            {
                self.finished = true;
                err = result.err();
            }
            if err.is_some()
                || (self.finished && self.observed == expected)
                || since.elapsed() > Duration::from_secs(3)
            {
                self.running = None;
                let pass = err.is_none() && self.finished && self.observed == expected;
                self.status[index] = Some(pass);
                self.message = Some(if pass {
                    Ok(format!(
                        "{}    →    {expected}     ·     Séquence reçue dans RustSynapse",
                        TESTS[index].0
                    ))
                } else {
                    Err(err.unwrap_or_else(|| {
                        "Retour incomplet. Relâche les touches et réessaie.".into()
                    }))
                });
                if !pass || index + 1 == TESTS.len() {
                    self.auto = None;
                } else if self.auto.is_some() {
                    self.auto = Some((index + 1, Instant::now() + Duration::from_millis(150)));
                }
            }
        } else if let Some((i, due)) = self.auto {
            if due <= Instant::now() {
                self.begin(i, false);
            }
        } else {
            let manual = ui.input(|i| {
                i.events.iter().find_map(|e| match e {
                    Event::Key {
                        key: Key::F7,
                        pressed: false,
                        modifiers,
                        ..
                    } => Some(usize::from(modifiers.shift)),
                    Event::PointerButton {
                        pressed: false,
                        button,
                        ..
                    } => match button {
                        PointerButton::Extra1 => Some(2),
                        PointerButton::Extra2 => Some(3),
                        PointerButton::Middle => Some(4),
                        _ => None,
                    },
                    _ => None,
                })
            });
            if let Some(i) = manual {
                self.begin(i, true);
            }
        }
    }
}

impl Control {
    pub(crate) fn open_lab(&mut self, macro_name: Option<String>) {
        if matches!(self.notice, Some(Ok(_))) {
            self.notice = None;
        }
        let preferred = macro_name.or_else(|| {
            let first = self.config.current().assignments.entries.first()?;
            if let Action::Macro(name) = &first.action {
                Some(name.clone())
            } else {
                None
            }
        });
        self.lab = Lab {
            back: Some(self.page),
            selection: preferred,
            ..Default::default()
        };
        self.page = Page::Lab;
    }

    pub(crate) fn lab_page(&mut self, ui: &mut Ui) {
        let enabled = !self.bindings.active()
            && !self.armed
            && self.dialog.is_none()
            && !egui::Popup::is_any_open(ui.ctx());
        let photos = [rustsynapse::Device::Keyboard, rustsynapse::Device::Mouse]
            .map(|d| self.photo_pid(Some(d)));
        let lab = &mut self.lab;
        lab.routes(ui, self.config.current(), &self.config.rules, enabled);
        lab.listen(ui, enabled);
        let busy = lab.auto.is_some() || lab.running.is_some();
        let demo_first = lab.back != Some(Page::Macros);
        for demo in [demo_first, !demo_first] {
            if demo {
                panel().show(ui,|ui|{
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui|{
                        for (pid,width) in photos.into_iter().zip([58.,18.]){
                            crate::product::thumbnail(ui,pid,egui::vec2(width,30.));
                        }
                        ui.label(title("Clavier et souris",19.));
                        ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                            if ui.add_enabled_ui(enabled,|ui|btn(ui,if busy{"Arrêter le test"}else{"Test automatique"},!busy)).inner.clicked(){
                                if busy {lab.auto=None;lab.running=None;lab.message=None;}
                                else{lab.signal=None;lab.status=[None;5];lab.manual=[false;5];lab.auto=Some((0,Instant::now()));}
                            }
                        });
                    });
                    if self.bindings.active()||self.armed{
                        ui.colored_label(GOLD,"Suspends d’abord les affectations et raccourcis actifs.");
                    }else{
                        ui.label(hint("Appuie sur les commandes ci-dessous dans cette fenêtre. Le test automatique simule les déclencheurs."));
                    }
                    ui.add_space(9.);
                    ui.columns(TESTS.len(),|cols|{
                        for (i,(label,out,_,_)) in TESTS.iter().enumerate(){
                            let ui=&mut cols[i];
                            let active=lab.running.as_ref().is_some_and(|r|r.0==i);
                            let pass=lab.status[i]==Some(true);
                            let color=if active||pass{SUCCESS}else if lab.status[i]==Some(false){RED}else{MUTED};
                            let (area,_)=ui.allocate_exact_size(vec2(ui.available_width(),106.),Sense::hover());
                            let p=ui.painter();
                            p.rect_filled(area,7,if active||pass{SELECTED}else{RAIL});
                            let top=area.center_top();
                            p.text(top+vec2(0.,22.),Align2::CENTER_CENTER,*label,bold(16.),TEXT);
                            p.text(top+vec2(0.,52.),Align2::CENTER_CENTER,if active{lab.observed.as_str()}else{out},FontId::monospace(19.),color);
                            p.text(top+vec2(0.,83.),Align2::CENTER_CENTER,if active{"Lecture…"}else if pass && lab.manual[i]{"Entrée reçue"}else if pass{"Simulation réussie"}else if lab.status[i].is_some(){"À vérifier"}else{"En attente"},FontId::proportional(13.),color);
                        }
                    });
                    ui.add_space(7.);
                    if let Some(signal)=&lab.signal{
                        ui.label(hint(signal.label()));
                    }
                    match &lab.message{
                        Some(Ok(s))=>{ui.colored_label(SUCCESS,s);}
                        Some(Err(e))=>{ui.colored_label(RED,e);}
                        None=>{ui.label(hint("Seules les séquences de test s’exécutent. Échap ou le changement de fenêtre interrompt l’essai."));}
                    }
                });
            } else if self.config.rules.iter().any(|r| !r.draft()) {
                panel().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(title("Aperçu de macro", 19.));
                        let old = lab.selection.clone();
                        let name = lab.selection.get_or_insert_with(|| {
                            self.config
                                .rules
                                .iter()
                                .find(|r| !r.draft())
                                .unwrap()
                                .name
                                .clone()
                        });
                        ComboBox::from_id_salt("lab_macro")
                            .width(260.)
                            .selected_text(name.as_str())
                            .truncate()
                            .show_ui(ui, |ui| {
                                for rule in self.config.rules.iter().filter(|r| !r.draft()) {
                                    ui.selectable_value(name, rule.name.clone(), &rule.name);
                                }
                            });
                        if old != lab.selection {
                            lab.simulation = None;
                        }
                    });
                    ui.add_space(6.);
                    if let Some(rule) = self
                        .config
                        .rules
                        .iter()
                        .find(|r| Some(&r.name) == lab.selection.as_ref())
                        && let Err(e) =
                            step_preview(ui, rule, &self.config.rules, &mut lab.simulation)
                    {
                        ui.colored_label(GOLD, e);
                    }
                });
            }
            ui.add_space(8.);
        }
        if lab.running.is_some() || lab.auto.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(14));
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn side_and_shift_match_without_touching_the_user_library() {
        use super::*;
        let mut b = Bindings::default();
        b.set(VK_F7, false, Action::Disabled);
        b.set(VK_F7, true, Action::Macro("A".into()));
        let key = |modifiers| Event::Key {
            key: Key::F7,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        assert_eq!(match_route(&key(Modifiers::NONE), false, &b), Some(0));
        assert_eq!(match_route(&key(Modifiers::SHIFT), false, &b), Some(1));
        assert_eq!(match_route(&key(Modifiers::CTRL), false, &b), None);
        b.layer = crate::assignments::Layer::Side;
        assert_eq!(match_route(&key(Modifiers::NONE), true, &b), Some(1));
        assert_eq!(match_route(&key(Modifiers::SHIFT), true, &b), None);
    }
    #[test]
    fn five_bounded_text_only_routes() {
        assert_eq!(super::samples().unwrap().len(), 5);
    }
}
