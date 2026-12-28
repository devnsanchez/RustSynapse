//! Direct application commands. No playback of shortcuts, synthetic input or launches.
use crate::onboard_trial::Rig;
use crate::{Config, Control, Device, Job, Question, Scope, macros, profiles, shortcuts};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
type Reply = Result<Value, String>;
// Validate the named-pipe boundary even if a local caller skips the CLI.
fn validate_request(action: &str, args: &Value) -> Result<(), String> {
    static SPEC: std::sync::OnceLock<Vec<Value>> = std::sync::OnceLock::new();
    let catalogue = SPEC.get_or_init(|| {
        serde_json::from_str(include_str!("../rustpilot.json")).expect("catalogue RustSynapse")
    });
    let entry = catalogue
        .iter()
        .find(|row| row["name"] == action)
        .ok_or("Action inconnue")?;
    let fields = entry["args"].as_object().ok_or("Schéma absent")?;
    let params = args.as_object().ok_or("Objet attendu")?;
    if params
        .keys()
        .any(|key| !fields.keys().any(|k| k.trim_end_matches('?') == key))
    {
        return Err("Paramètre inconnu".into());
    }
    for (field, kind) in fields {
        let key = field.trim_end_matches('?');
        let Some(v) = params.get(key) else {
            if field.ends_with('?') {
                continue;
            }
            return Err(format!("Paramètre requis : {key}"));
        };
        let valid = match kind.as_str() {
            Some("integer") => v.is_u64() || v.is_i64(),
            Some("number") => v.is_number(),
            Some("boolean") => v.is_boolean(),
            Some("string") => v.is_string(),
            Some("array") => v.is_array(),
            Some("object") => v.is_object(),
            _ => false,
        };
        if !valid {
            return Err(format!("Type incorrect pour {key}"));
        }
    }
    Ok(())
}
fn field<T: DeserializeOwned>(p: &Value, key: &str) -> Result<T, String> {
    serde_json::from_value(p[key].clone()).map_err(|_| format!("Valeur incorrecte pour {key}"))
}
fn yes(p: &Value) -> Result<(), String> {
    if p["confirm"] == true {
        Ok(())
    } else {
        Err("Confirmation explicite requise".into())
    }
}
fn device(p: &Value) -> Result<Device, String> {
    match p["device"].as_str() {
        Some("mouse") => Ok(Device::Mouse),
        Some("keyboard") => Ok(Device::Keyboard),
        _ => Err("Appareil inconnu".into()),
    }
}
fn index(config: &Config, p: &Value) -> Result<usize, String> {
    field::<usize>(p, "index")?
        .checked_sub(1)
        .filter(|i| *i < config.profiles.len())
        .ok_or("Numéro de profil invalide".into())
}
fn draft(c: &mut Config, action: &str, p: &Value) -> Result<(), String> {
    let set = |k: &str| p.get(k).is_some();
    match action {
        "profiles.duplicate" => {
            if c.profiles.len() >= profiles::MAX_PROFILES {
                return Err("Limite de profils atteinte".into());
            }
            c.duplicate();
            c.rename_profile(field(p, "name")?)?;
        }
        "profiles.rename" => c.rename_profile(field(p, "name")?)?,
        "profiles.delete" => {
            yes(p)?;
            if p["name"] != c.current().name || c.referenced() || c.profiles.len() == 1 {
                return Err("Profil protégé ou nom incorrect".into());
            }
            c.remove();
        }
        "profiles.set" => {
            let r = c.current_mut();
            if set("included") {
                r.included = field(p, "included")?
            }
            if set("include_dock") {
                r.include_dock = field(p, "include_dock")?
            }
            if set("use_studio") {
                r.use_studio = field(p, "use_studio")?
            }
            if set("desktop") {
                r.desktop = field(p, "desktop")?
            }
            if set("exe") {
                r.exe = field(p, "exe")?
            }
        }
        "analog.set" => {
            if p.get("preset").is_some() == (p["clear"] == true) {
                return Err("Indique preset ou clear=true.".into());
            }
            c.current_mut().live = if p["clear"] == true {
                None
            } else {
                Some(field(p, "preset")?)
            };
        }
        "lights.set" => {
            let r = c.current_mut();
            let l = if p["device"] == "dock" {
                &mut r.dock
            } else {
                &mut r.devices[device(p)? as usize].lighting
            };
            if set("rgb") {
                l.rgb = field(p, "rgb")?
            }
            if set("brightness") {
                l.brightness = field(p, "brightness")?
            }
            if set("custom") && set("effect") {
                return Err("Choisir effect ou custom".into());
            }
            if set("effect") {
                l.effect = field(p, "effect")?
            }
            if set("custom") {
                l.effect = field(p, "custom")?
            }
        }
        "mouse.set" => {
            let s = &mut c.current_mut().devices[Device::Mouse as usize];
            if set("dpi") {
                s.dpi = field(p, "dpi")?
            }
            if set("hz") {
                s.hz = field(p, "hz")?
            }
            if set("dpi_y") {
                s.dpi_y = Some(field(p, "dpi_y")?)
            }
            if p["sync"] == true {
                if set("dpi_y") {
                    return Err("Choisir dpi_y ou sync".into());
                }
                s.dpi_y = None;
            }
        }
        "advanced.set" => {
            c.current_mut().devices[device(p)? as usize].advanced = field(p, "advanced")?
        }
        "studio.set" => {
            if set("scene") {
                c.current_mut().scene = field(p, "scene")?
            }
            if set("animation") {
                c.current_mut().animation = Some(field(p, "animation")?)
            }
            if p["clear_animation"] == true {
                c.current_mut().animation = None
            }
        }
        "dock.set" => {
            c.current_mut().charge_palette = if p["clear"] == true {
                None
            } else {
                Some(field(p, "palette")?)
            }
        }
        "assignments.set" => c.current_mut().assignments = field(p, "bindings")?,
        "macros.set" => {
            let name: String = field(p, "name")?;
            let rule = shortcuts::Rule {
                name: name.clone(),
                trigger: field(p, "trigger")?,
                sequence: field(p, "sequence")?,
            };
            if let Some(old) = c.rules.iter_mut().find(|r| r.name == name) {
                *old = rule
            } else {
                c.rules.push(rule)
            }
            if set("folder") {
                let folder: String = field(p, "folder")?;
                if folder.is_empty() {
                    c.folders.remove(&name);
                } else {
                    c.folders.insert(name, folder);
                }
            }
        }
        "macros.delete" => {
            yes(p)?;
            let name: String = field(p, "name")?;
            let i = c
                .rules
                .iter()
                .position(|v| v.name == name)
                .ok_or("Macro inconnue")?;
            c.rules.remove(i);
            c.folders.remove(&name);
        }
        _ => return Err("Action RustSynapse inconnue".into()),
    }
    c.validate()
}
impl Control {
    pub(crate) fn pilot(&mut self, ctx: &egui::Context, action: &str, p: &Value) -> Reply {
        validate_request(action, p)?;
        let rig = if action.starts_with("keyboard.") {
            Rig::Keyboard
        } else {
            Rig::Mouse
        };
        match action {
            "analog.preview"=>{
                let preset:crate::live::Preset=if p.get("preset").is_some(){field(p,"preset")?}else{self.config.current().live.clone().ok_or("Aucune commande de jeu dans ce profil.")?};
                return preset.preview(field(p,"source")?,p.get("hold_ms").map(|_|field(p,"hold_ms")).transpose()?,p.get("depth_tenths").map(|_|field(p,"depth_tenths")).transpose()?);
            }
            "analog.status"=>return Ok(self.live.status()),
            "analog.stop"=>{ self.live.stop();return Ok(self.live.status()) }
            "mouse.measure.status"=>return Ok(self.measurement.status()),
            "mouse.measure.stop"=>{self.measurement.cancel();return Ok(self.measurement.status())}
            "checks.status"=>return Ok(self.audit.clone()),
            "power.status"=>return Ok(self.energy.status()),
            "mouse.test.status"|"mouse.test.stop"|"keyboard.test.status"|"keyboard.test.stop"=>
                return self.trial.query(rig,action.ends_with(".stop"),ctx.input(|i|i.focused)),
            "state"=>return Ok(json!({"profile":self.config.current().name,"index":self.config.selected+1,
                "analog_active":self.live.active(),"measuring":self.measurement.active(),"dirty":self.config!=self.saved,"waiting":self.waiting,"dialog":self.dialog.is_some(),
                "shortcuts":self.armed,"assignments":self.bindings.active(),"auto":self.auto,
                "streaming":self.streaming,"indicator":self.indicating,"synapse":self.synapse(),
                "notice":self.notice,"load_error":self.load_error})),
            "devices.list"=>return Ok(json!({"mouse":self.reading(Device::Mouse),"keyboard":self.reading(Device::Keyboard),"dock":self.dock(),
                "inventory":self.state.as_ref().and_then(|s|s.inventory.as_ref().ok()),
                "inventory_error":self.state.as_ref().and_then(|s|s.inventory.as_ref().err()),
                "waiting":self.waiting,"mouse_asleep":self.state.as_ref().is_some_and(|s|s.sleeping_receiver()),
                "errors":self.state.as_ref().map(|s|[s.devices[0].as_ref().err(),s.devices[1].as_ref().err(),s.dock.as_ref().err()])})),
            "profiles.list"=>return Ok(json!(self.config.profiles.iter().enumerate().map(|(i,r)|json!({"index":i+1,"selected":i==self.config.selected,"name":r.name,"included":r.included,"include_dock":r.include_dock})).collect::<Vec<_>>())),
            "profiles.get"=>{
                let i=if p.get("index").is_some(){index(&self.config,p)?}else{self.config.selected};
                return Ok(json!(self.config.profiles[i]));
            }
            "profiles.validate"=>{self.config.validate()?;return Ok(json!({"valid":true}))}
            "macros.list"=>return Ok(json!(self.config.rules.iter().map(|r|json!({"name":r.name,"trigger":r.trigger,"folder":self.config.folders.get(&r.name)})).collect::<Vec<_>>())),
            "macros.get"=>return Ok(json!(self.config.rules.iter().find(|r|p["name"]==r.name).ok_or("Macro inconnue")?)),
            "assignments.get"=>return Ok(json!(self.config.current().assignments)),
            "studio.stop"=>{self.stop_stream();return Ok(json!({"requested":true}))}
            "dock.stop"=>{self.stop_indicator();return Ok(json!({"requested":true}))}
            "automation.stop"=>{
                self.live.stop();
                self.stop_auto();self.bindings.stop();self.shortcuts.configure(&[])?;self.armed=false;
                self.forget_session()?;return Ok(json!({"stopped":true}));
            }
            _=>{}
        }
        if self.exiting
            || self.live.active()
            || self.measurement.active()
            || self.waiting
            || self.dialog.is_some()
            || self.map_ui.detecting()
            || macros::recording(ctx)
        {
            return Err("Application occupée. Vérifier state.".into());
        }
        match action {
            "mouse.measure.start" => self.start_measurement(
                p["axis"].as_str().ok_or("Axe absent")?,
                field(p, "distance_mm")?,
            )?,
            "analog.test" => {
                yes(p)?;
                self.start_depth_test()?;
            }
            "checks.gamepad" => {
                yes(p)?;
                self.check(crate::checks::Check::Gamepad)?;
            }
            "checks.read" => self.check(crate::checks::Check::Read)?,
            "checks.depth" => self.check(crate::checks::Check::Depth)?,
            "checks.sensor" => self.check(crate::checks::Check::Sensor)?,
            "checks.meter" => {
                yes(p)?;
                self.check(crate::checks::Check::Meter)?;
            }
            "checks.analog" | "checks.copy" => {
                yes(p)?;
                let recover = field(p, "recover")?;
                let check = match action {
                    "checks.analog" => crate::checks::Check::Analog(recover),
                    _ => crate::checks::Check::Copy(recover),
                };
                self.check(check)?;
            }
            "power.start" | "power.test" => {
                yes(p)?;
                let mask: [bool; 3] = field(p, "devices")?;
                let test = action == "power.test";
                let r = self.power_rule(
                    mask,
                    test || field(p, "display")?,
                    if test { 0 } else { field(p, "minutes")? },
                )?;
                self.power_request(if test {
                    crate::energy::Command::Test(r)
                } else {
                    crate::energy::Command::Enable(r)
                })?;
            }
            "power.stop" => self.power_request(crate::energy::Command::Stop)?,
            "keyboard.test.inspect" => self.start_trial(Rig::Keyboard, false, true, false)?,
            "mouse.test.start"
            | "mouse.test.recover"
            | "mouse.test.hypershift"
            | "mouse.test.recover_shift"
            | "keyboard.test.start"
            | "keyboard.test.hypershift"
            | "keyboard.test.recover"
            | "keyboard.test.recover_shift" => {
                yes(p)?;
                self.start_trial(
                    rig,
                    action.ends_with(".recover") || action.ends_with(".recover_shift"),
                    false,
                    action.ends_with(".hypershift") || action.ends_with(".recover_shift"),
                )?;
            }
            "devices.refresh" => {
                self.waiting = self.send(Job::Scan);
                if !self.waiting {
                    return Err("Service USB indisponible".into());
                }
            }
            "profiles.select" => {
                let i = index(&self.config, p)?;
                if self.auto || self.bindings.active() {
                    return Err("Suspendre les affectations avant la sélection".into());
                }
                self.select_profile(i);
            }
            "profiles.save" => {
                if !self.save_local() {
                    return Err(self
                        .notice
                        .clone()
                        .and_then(Result::err)
                        .unwrap_or_else(|| "Échec de l’enregistrement".into()));
                }
            }
            "usb.apply" | "studio.start" | "dock.start" => {
                yes(p)?;
                self.config.validate()?;
                self.topology()?;
                if self.synapse() || self.streaming || self.indicating {
                    return Err("Service matériel ou animation déjà actif".into());
                }
                if action == "studio.start" {
                    if self.reading(Device::Keyboard).is_none() {
                        return Err("Clavier indisponible".into());
                    }
                    self.confirm(Question::Stream, ctx);
                    if !self.streaming {
                        return Err("Animation non démarrée".into());
                    }
                } else if action == "dock.start" {
                    if !self.charge_available() {
                        return Err("Suivi de charge indisponible".into());
                    }
                    self.confirm(Question::Indicator, ctx);
                    if !self.indicating {
                        return Err("Suivi non démarré".into());
                    }
                } else {
                    let scope = match p["scope"].as_str() {
                        Some("mouse_lights") => Scope::Lights(Device::Mouse),
                        Some("keyboard_lights") => Scope::Lights(Device::Keyboard),
                        Some("lights") => Scope::BothLights,
                        Some("dock") => Scope::Dock,
                        Some("performance") => Scope::Performance,
                        Some("mouse_advanced") => Scope::Advanced(Device::Mouse),
                        Some("keyboard_advanced") => Scope::Advanced(Device::Keyboard),
                        Some("studio") => Scope::Studio,
                        Some("profile") => Scope::Profile,
                        _ => return Err("Sélection USB inconnue".into()),
                    };
                    let r = self.config.current();
                    if (scope == Scope::Profile && !r.sends_usb())
                        || (scope.sends_dock(r) && self.dock().is_none())
                    {
                        return Err("Aucun appareil ou dock absent".into());
                    }
                    for d in Device::ALL {
                        let (led, perf) = scope.groups(d);
                        let required = if scope == Scope::Profile {
                            r.included[d as usize]
                        } else {
                            led || perf
                                || scope == Scope::Advanced(d)
                                || (scope == Scope::Studio && d == Device::Keyboard)
                        };
                        if required && self.reading(d).is_none() {
                            return Err(format!("{} indisponible", d.name()));
                        }
                    }
                    self.confirm(Question::Write(scope), ctx);
                    if !self.waiting {
                        return Err("Envoi refusé par la file USB".into());
                    }
                }
            }
            "app.quit" => {
                yes(p)?;
                if self.config != self.saved || self.streaming || self.indicating {
                    return Err("Modifications ou opération en cours".into());
                }
                self.confirm(Question::Close, ctx);
            }
            _ => {
                let mut next = self.config.clone();
                if action == "profiles.revert" {
                    yes(p)?;
                    next = self.saved.clone()
                } else {
                    draft(&mut next, action, p)?
                }
                if self.config != next {
                    self.stop_auto();
                    self.stop_stream();
                    self.stop_indicator();
                    self.bindings.stop();
                    if self.config.rules != next.rules && self.armed {
                        self.shortcuts.configure(&[])?;
                        self.armed = false
                    }
                    self.config = next;
                    self.editor = Default::default();
                    self.map_ui = Default::default();
                    self.recall_animation();
                }
            }
        }
        Ok(
            json!({"accepted":true,"waiting":self.waiting,"profile":self.config.current().name,"dirty":self.config!=self.saved}),
        )
    }
}
