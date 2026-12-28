use super::engine::{self, BUTTONS, Pad, Rule, sources};
use super::*;
use egui::{ComboBox, Slider, TextEdit};
fn name(id: u8) -> &'static str {
    sources()
        .find(|&(key, _)| id == key)
        .map(|p| p.1)
        .unwrap_or("Choisir")
}
fn choose(ui: &mut Ui, id: &str, value: &mut String, native: bool, pad: bool) {
    ComboBox::from_id_salt(id)
        .selected_text(if value.is_empty() {
            "Touche seule"
        } else {
            value.as_str()
        })
        .width(116.)
        .show_ui(ui, |ui| {
            if native {
                ui.selectable_value(value, String::new(), "Touche seule");
            }
            if pad {
                for (s, _) in BUTTONS {
                    ui.selectable_value(value, s.to_string(), s);
                }
                ui.separator();
            }
            for s in ["Maj", "Ctrl", "Espace"] {
                ui.selectable_value(value, s.to_string(), s);
            }
            for s in ('A'..='Z')
                .map(|c| c.to_string())
                .chain((1..=24).map(|i| format!("F{i}")))
            {
                ui.selectable_value(value, s.clone(), s);
            }
        });
}
fn line(ui: &mut Ui, rule: &mut Rule, analog: bool, pad: bool) -> bool {
    let mut remove = false;
    ui.horizontal_wrapped(|ui| {
        ComboBox::from_id_salt("source")
            .selected_text(name(rule.source))
            .width(82.)
            .show_ui(ui, |ui| {
                for (id, s) in sources() {
                    ui.selectable_value(&mut rule.source, id, s);
                }
            });
        ui.label(hint("1"));
        choose(ui, "first", &mut rule.first, true, pad);
        ui.label(hint("2"));
        choose(ui, "second", &mut rule.second, false, pad);
        if !rule.first.is_empty() {
            ui.checkbox(&mut rule.replace, "Remplacer 1");
        }
        remove = ui.link(hint("Retirer")).clicked();
    });
    if analog {
        ui.horizontal_wrapped(|ui| {
            ui.label(hint("Début"));
            ui.add(
                Slider::new(&mut rule.low, 1..=rule.high.saturating_sub(1).max(1))
                    .show_value(false),
            );
            ui.label(format!("{:.1} mm", rule.low as f32 / 10.));
            ui.label(hint("Puis"));
            ui.add(Slider::new(&mut rule.high, rule.low + 1..=40).show_value(false));
            ui.label(format!("{:.1} mm", rule.high as f32 / 10.));
        });
    } else {
        ui.horizontal_wrapped(|ui| {
            ui.label(hint("Deuxième action après"));
            ui.add(
                Slider::new(&mut rule.delay, 40..=2000)
                    .step_by(10.)
                    .suffix(" ms"),
            );
        });
    }
    remove
}
fn pad_label(v: Pad) -> &'static str {
    match v {
        Pad::Off => "Désactivée",
        Pad::Stick => "Stick gauche",
        Pad::Racing => "Conduite",
        Pad::Buttons => "Boutons Xbox",
    }
}
fn settings(ui: &mut Ui, p: &mut Preset, signal: bool) {
    ui.horizontal_wrapped(|ui| {
        ui.label(cap("DÉCLENCHEMENT"));
        ui.selectable_value(&mut p.analog, false, "Maintien");
        ui.add_enabled_ui(signal, |ui| {
            ui.selectable_value(&mut p.analog, true, "Profondeur")
        });
    });
    if !signal {
        ui.label(hint("La profondeur se débloque après un essai F7 avec deux seuils et un relâchement mesurés."));
    }
    ui.add_space(5.);
    ui.label(cap("DOUBLES ACTIONS"));
    ui.label(hint("La touche physique reste active. Par exemple, garde Z enfoncée pour ajouter Maj et courir. En mode Maintien, les autres claviers Windows déclenchent aussi les commandes du jeu."));
    let pad = p.pad != Pad::Off;
    let mut remove = None;
    for (i, r) in p.rules.iter_mut().enumerate() {
        if ui.push_id(i, |ui| line(ui, r, p.analog, pad)).inner {
            remove = Some(i);
        }
    }
    if let Some(i) = remove {
        p.rules.remove(i);
    }
    if p.rules.len() < 8 && ui.link("Ajouter une touche").clicked() {
        let id = [31, 32, 33, 61, 118, 18, 17, 19, 20]
            .into_iter()
            .find(|id| !p.rules.iter().any(|r| r.source == *id))
            .unwrap_or(18);
        p.rules.push(Rule {
            source: id,
            second: format!("F{}", 13 + p.rules.len()),
            ..Default::default()
        });
    }
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        ui.label(cap("MANETTE VIRTUELLE"));
        ComboBox::from_id_salt("gamepad")
            .selected_text(pad_label(p.pad))
            .show_ui(ui, |ui| {
                for mode in [Pad::Off, Pad::Stick, Pad::Racing, Pad::Buttons] {
                    ui.selectable_value(&mut p.pad, mode, pad_label(mode));
                }
            });
    });
    if matches!(p.pad, Pad::Stick | Pad::Racing) {
        ui.label(hint(if p.pad == Pad::Stick {
            "ZQSD pilotent le stick gauche."
        } else {
            "Q et D pour tourner, Z pour accélérer avec RT, S pour freiner avec LT."
        }));
        if !p.analog {
            ui.horizontal_wrapped(|ui| {
                ui.label("Temps pour atteindre le maximum");
                ui.add(Slider::new(&mut p.ramp, 20..=1500).suffix(" ms"));
            });
        }
    }
    if p.pad != Pad::Off {
        ui.label(hint("ViGEmBus requis. Connexion au premier plan du jeu, retrait quand tu le quittes. Bloquée pour Rocket League."));
    }
}
impl Control {
    pub(crate) fn update_game(&mut self, ctx: &egui::Context) {
        let Some(run) = &self.live.running else {
            return;
        };
        if run.done()
            || run.profile != self.config.selected
            || self.config != self.saved
            || self.synapse()
            || self.armed
            || self.auto
            || self.bindings.active()
            || self.trial.active()
            || self.exiting
            || self.reading(Device::Keyboard).map(|r| r.pid) != Some(0x02a6)
        {
            if let Some(mut run) = self.live.running.take() {
                self.notice = Some(run.finish().map(|()| "Commandes de jeu arrêtées.".into()));
            }
        } else {
            ctx.request_repaint_after(Duration::from_millis(400));
        }
    }
    pub(crate) fn game_panel(&mut self, ui: &mut Ui) {
        let running = self.live.running.is_some();
        let confirmed = self.live.report.as_ref().is_some_and(|t| {
            t["phase"] == "complete" && t["sample"]["released"] == true && t["error"].is_null()
        });
        let busy = self.synapse()
            || self.armed
            || self.bindings.active()
            || self.auto
            || self.measurement.active()
            || self.waiting
            || self.streaming
            || self.indicating;
        panel().show(ui,|ui|{
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui|{
                crate::product::thumbnail(ui,Some(0x02a6),egui::vec2(86.,43.));
                ui.label(title("Doubles actions et manette",18.));
                if running{
                    ui.colored_label(SUCCESS,"Session activée");
                    if btn(ui,"Arrêter",false).clicked(){self.live.stop();}
                }else if ui.add_enabled_ui(!busy,|ui|ui.link("Essayer F7")).inner.clicked()&&let Err(e)=self.start_depth_test(){self.notice=Some(Err(e));}
            });
            if let Some(t)=&self.live.report{
                let s=&t["sample"];
                if t["phase"]=="complete"{
                    let first=if s["hold_second"]==true{"maintien atteint"}else if s["digital_release"]==true{"appui court"}else{"signal numérique absent"};
                    ui.label(hint(format!("F7   ·   {} ms   ·   {first}   ·   {}",s["hold_ms"],if confirmed{"profondeur confirmée"}else{"profondeur non confirmée"})));
                    if let Some(e)=t["error"].as_str(){ui.colored_label(GOLD,e);}
                }else{ui.label(hint("Essai terminé sans mesure complète."));}
            }
            if running{
                ui.label(hint("Les sorties sont limitées aux jeux du profil. Échap dans le jeu arrête la session."));
                return;
            }
            let profile=self.config.current_mut();
            if profile.live.is_none(){
                ui.label(hint("Une seconde commande au maintien, ou ZQSD pour conduire. Aucune manette créée par défaut."));
                if ui.link("Configurer ce profil").clicked(){profile.live=Some(Preset::default());}
                return;
            }
            let mut discard=false;
            let Some(p)=profile.live.as_mut() else{return};
            ui.horizontal_wrapped(|ui|{
                ui.label(hint("Jeux du profil"));
                ui.add(TextEdit::singleline(&mut profile.exe).hint_text("jeu.exe").desired_width(235.));
                if ui.link("Parcourir…").clicked(){
                    match crate::transfer::game_exe(){
                        Ok(Some(name))=>{if !profile.exe.trim().is_empty(){profile.exe.push_str(", ")}profile.exe.push_str(&name);}
                        Ok(None)=>{},Err(e)=>self.notice=Some(Err(e))
                    }
                }
            });
            settings(ui,p,confirmed);
            let mut err=p.validate().err();
            if p.pad!=Pad::Off{
                if self.live.driver.as_ref().is_none_or(|(t,_)|t.elapsed()>Duration::from_secs(3)){
                    self.live.driver=Some((Instant::now(),gamepad_output::status()));
                }
                if let Some((_,Err(e)))=&self.live.driver{err=Some(e.clone());}
            }
            if p.analog&&!confirmed{err=Some("Confirme la profondeur avec F7 ou choisis Maintien.".into());}
            let preset=p.clone();
            let apps=profile.apps().collect::<Vec<_>>();
            if apps.is_empty()&&err.is_none(){err=Some("Choisis un jeu pour limiter les commandes à sa fenêtre.".into());}
            if preset.pad!=Pad::Off && apps.iter().any(|a|a=="rocketleague.exe"){err=Some("Pour Rocket League, garde la manette virtuelle désactivée.".into());}
            if let Some(e)=&err {ui.colored_label(GOLD,e);}
            else if busy{ui.label(hint("Termine les autres opérations et suspends les automatismes."));}
            else if self.config!=self.saved{ui.label(hint("Enregistre le profil avec Ctrl + S avant l’activation."));}
            else{ui.label(hint("Session manuelle. Échap arrête les commandes dans le jeu. Changer de fenêtre les relâche."));}
            ui.horizontal_wrapped(|ui|{
                if ui.add_enabled_ui(!busy&&err.is_none()&&self.config==self.saved,|ui|btn(ui,"Activer pour cette session",true)).inner.clicked(){
                    match engine::Run::spawn(preset,apps,self.config.selected){
                        Ok(run)=>self.live.running=Some(run),
                        Err(e)=>self.notice=Some(Err(e))
                    }
                }
                discard=ui.link(hint("Retirer ces commandes")).clicked();
            });
            if discard{self.config.current_mut().live=None;}
        });
    }
}
