#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod advanced;
mod analog;
mod assignments;
mod charging;
mod checks;
mod commands;
mod dashboard;
mod desktop;
mod devices;
mod energy;
mod gamepad_output;
mod icon;
mod lab;
mod live;
mod macro_import;
mod macros;
mod mapping;
mod microphone;
mod onboard;
mod onboard_trial;
mod pages;
mod pilot;
mod preview;
mod product;
mod profiles;
mod program;
mod recovery;
mod rustpilot;
mod session;
mod shortcuts;
mod snaptap;
mod startup;
mod studio_ui;
mod theme;
mod transfer;
mod tray;
mod updates;
mod worker;

use egui::*;
use profiles::Config;
use rustsynapse::{Device, Reading};
use shortcuts::Shortcuts;
use theme::*;
use worker::{Event, Job, Scope, Snapshot, Worker};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Dock,
    Diagnostics,
    Lab,
    Device(Device),
    Profiles,
    Macros,
    Assignments,
    Studio,
}

#[derive(Clone, Copy)]
enum Question {
    Close,
    Delete,
    Write(Scope),
    Stream,
    Indicator,
    Auto,
    Activate,
    Resume,
    Bindings,
    Import,
}

struct Control {
    config: Config,
    saved: Config,
    load_error: Option<String>,
    import_first: bool,
    state: Option<Box<Snapshot>>,
    trial: onboard_trial::Trial,
    measurement: advanced::Measurement,
    live: live::Editor,
    energy: energy::Editor,
    audit: serde_json::Value,
    worker: Worker,
    waiting: bool,
    shortcuts: Shortcuts,
    armed: bool,
    auto: bool,
    software_auto: bool,
    resume_links: bool,
    resume: Option<session::Resume>,
    tray: Option<tray_icon::TrayIcon>,
    window_preferences: tray::Preferences,
    page: Page,
    lab: lab::Lab,
    sync: dashboard::Sync,
    motion: rustsynapse::studio::Motion,
    indicating: bool,
    streaming: bool,
    stream_seconds: u32,
    section: devices::Section,
    editor: studio_ui::Editor,
    bindings: assignments::Runtime,
    map_ui: mapping::Editor,
    incoming: Option<Config>,
    onboard: onboard::Editor,
    analog: analog::Editor,
    snaptap: snaptap::Editor,
    notice: Option<Result<String, String>>,
    updates: updates::Assistant,
    dialog: Option<Question>,
    exiting: bool,
}

impl Control {
    fn new(ctx: &Context) -> Self {
        setup(ctx);
        commands::init(ctx);
        let mut load_error = None;
        let (stored, legacy) = Config::load_current().unwrap_or_else(|e| {
            load_error = Some(format!(
                "Chargement impossible. Fichier protégé contre l’écrasement. {e}"
            ));
            (None, false)
        });
        let import_first = stored.is_none();
        let config = stored.unwrap_or_default();
        let tray = tray::create(ctx, &icon::data(32));
        let mut notice = tray.as_ref().err().cloned().map(Err).or_else(|| {
            legacy.then(|| {
                Ok("Tes anciens profils sont chargés. Enregistre-les dans RustSynapse.".into())
            })
        });
        let window_preferences = Config::path()
            .and_then(|path| tray::Preferences::load(&path))
            .unwrap_or_else(|error| {
                notice = Some(Err(error));
                tray::Preferences::default()
            });
        let mut control = Self {
            saved: config.clone(),
            config,
            load_error,
            import_first,
            state: None,
            trial: Default::default(),
            measurement: Default::default(),
            live: Default::default(),
            energy: Default::default(),
            audit: Default::default(),
            worker: Worker::start(ctx.clone()),
            waiting: true,
            shortcuts: Shortcuts::default(),
            armed: false,
            auto: false,
            software_auto: false,
            resume_links: false,
            resume: None,
            tray: tray.ok(),
            window_preferences,
            page: Page::Home,
            lab: Default::default(),
            sync: Default::default(),
            motion: Default::default(),
            indicating: false,
            streaming: false,
            stream_seconds: 300,
            section: Default::default(),
            editor: Default::default(),
            map_ui: Default::default(),
            bindings: Default::default(),
            incoming: None,
            onboard: Default::default(),
            analog: Default::default(),
            snaptap: Default::default(),
            notice,
            updates: Default::default(),
            dialog: None,
            exiting: false,
        };
        control.recall_animation();
        if !legacy {
            control.launch_session();
        }
        control
    }

    fn reading(&self, d: Device) -> Option<&Reading> {
        self.state.as_ref()?.get(d)
    }
    fn dock(&self) -> Option<&Reading> {
        self.state.as_ref()?.dock()
    }

    fn device_name(&self, d: Device) -> &'static str {
        self.photo_pid(Some(d))
            .map(rustsynapse::hardware::model_name)
            .unwrap_or_else(|| d.name())
    }
    fn topology(&self) -> Result<Vec<rustsynapse::hardware::Detected>, String> {
        self.state
            .as_ref()
            .ok_or("Détection en cours.")?
            .inventory
            .clone()
    }
    fn synapse(&self) -> bool {
        self.state.as_ref().is_some_and(|s| s.synapse)
    }

    fn events(&mut self) {
        self.process_commands();
        while let Ok(event) = self.worker.events.try_recv() {
            match event {
                Event::Checked(report) => {
                    self.waiting = false;
                    self.notice = Some(match &report {
                        Err(e) => Err(e.clone()),
                        Ok(v) if v["passed"] == false => Err(format!(
                            "Essai non confirmé. {}",
                            v["error"].as_str().unwrap_or("Vérifie le relevé.")
                        )),
                        Ok(v) if v["inspected"] == true => {
                            Ok("Lecture terminée. Aucune modification.".into())
                        }
                        Ok(v) if v.get("keyboard").is_some() => {
                            Ok("Relevé matériel terminé. Consulte le diagnostic.".into())
                        }
                        Ok(_) => Ok("Contrôle terminé. Réglages restaurés.".into()),
                    });
                    self.audit = serde_json::json!({"pending":false,"report":report});
                }
                Event::Power(status, requested) => {
                    if requested {
                        self.waiting = false;
                        self.energy.pending = false;
                    }
                    self.notice = Some(if status.error {
                        Err(status.message.clone())
                    } else {
                        Ok(status.message.clone())
                    });
                    self.energy.state = status;
                }
                Event::TrialReady => self.trial.ready(),
                Event::TrialEnd(report) => {
                    self.waiting = false;
                    self.notice = Some(match &report {
                        Ok(v) if v["inspected"] == true => {
                            Ok("Lecture de F7 terminée. Aucune écriture.".into())
                        }
                        Ok(v) if v["recovered"] == true => {
                            Ok("Restauration de l’essai interrompu confirmée.".into())
                        }
                        Ok(v) if v["passed"] == true => {
                            let layer = if v["layer"] == "hypershift" {
                                "Hypershift"
                            } else {
                                "Standard"
                            };
                            let name = if v["source"] == "1532:02A6" {
                                "Huntsman V3 Pro"
                            } else {
                                "DeathAdder V2 Pro"
                            };
                            Ok(format!(
                                "{name} · {layer} · F23 reçue pendant {} ms. Réglages restaurés et vérifiés.",
                                v["pulse_ms"]
                            ))
                        }
                        Ok(_) => Ok(
                            "Test terminé sans appui validé. Réglages restaurés et vérifiés."
                                .into(),
                        ),
                        Err(e) => Err(e.clone()),
                    });
                    self.trial.finish(report);
                }
                Event::Read { state, requested } => {
                    if self
                        .state
                        .as_ref()
                        .is_some_and(|s| s.inventory != state.inventory)
                    {
                        if matches!(
                            self.dialog,
                            Some(
                                Question::Write(_)
                                    | Question::Auto
                                    | Question::Stream
                                    | Question::Indicator
                            )
                        ) {
                            self.dialog = None;
                            self.notice = Some(Err("La liste des appareils a changé. Vérifie la sélection avant l’envoi.".into()));
                        }
                        if self.auto
                            && !self.software_auto
                            && self
                                .config
                                .profiles
                                .iter()
                                .any(|profile| profile.sends_usb())
                        {
                            self.stop_auto();
                            self.notice=Some(Err("Changement automatique suspendu. Vérifie les nouveaux appareils avant de le réactiver.".into()));
                        }
                        self.onboard = Default::default();
                        self.analog = Default::default();
                        self.snaptap = Default::default();
                    }
                    if self.state.is_none() {
                        self.sync.live_preset(&state);
                    }
                    if self.import_first && self.config == self.saved {
                        for device in Device::ALL {
                            self.config.current_mut().included[device as usize] =
                                state.get(device).is_some();
                            if let Some(r) = state.get(device) {
                                self.config.current_mut().import(device, r);
                            }
                        }
                        if let Some(r) = state.dock() {
                            self.config.current_mut().import_dock(r);
                        }
                        self.saved = self.config.clone();
                    }
                    self.import_first = false;
                    self.state = Some(state);
                    if requested {
                        self.waiting = false;
                    }
                }
                Event::SnapTap(reply) => {
                    self.waiting = false;
                    self.snaptap.receive(reply);
                }
                Event::Analog(reply) => {
                    self.waiting = false;
                    self.analog.receive(reply);
                }
                Event::MouseMap(reply) => {
                    self.waiting = false;
                    self.onboard.receive_map(reply);
                }
                Event::Onboard(reply) => {
                    self.waiting = false;
                    self.onboard.receive(reply);
                }
                Event::IndicatorEnded(result) => {
                    self.indicating = false;
                    self.notice = Some(result);
                }
                Event::StreamEnded(result) => {
                    self.streaming = false;
                    self.notice = Some(result);
                }
                Event::Done(result) => self.notice = Some(result),
                Event::Dpi(pid, result) => {
                    if let Some(state) = &mut self.state
                        && let Ok(Some(mouse)) = &mut state.devices[Device::Mouse as usize]
                        && mouse.pid == pid
                    {
                        let observed = result.as_ref().ok();
                        mouse.dpi = observed.map(|xy| xy.0);
                        mouse.dpi_y = observed.map(|xy| xy.1);
                        self.notice =
                            Some(result.map(|(x, y)| format!("Sensibilité · {x} × {y} DPI")));
                    } else {
                        self.notice = Some(Err(result.err().unwrap_or_else(|| {
                            "La souris a changé. Actualise les appareils pour vérifier les DPI."
                                .into()
                        })));
                    }
                }
                Event::Automated(name, result) => {
                    if !self.auto {
                        continue;
                    }
                    self.notice = None;
                    if result.is_ok()
                        && let Some(i) = self.config.profiles.iter().position(|p| p.name == name)
                    {
                        let clean_selection = self.config.selected == self.saved.selected;
                        self.select_profile(i);
                        if clean_selection {
                            self.saved.selected = self.config.selected;
                        }
                    }
                    // Preserve both failures when a device and a hotkey are unavailable.
                    self.notice = Some(match (result, self.notice.take()) {
                        (Err(a), Some(Err(b))) => Err(format!("{a}   /   {b}")),
                        (Err(e), _) | (_, Some(Err(e))) => Err(e),
                        (Ok(msg), _) => Ok(format!("Profil {name}   /   {msg}")),
                    });
                }
            }
        }
        if let Some(error) = self.bindings.take_error() {
            self.notice = Some(Err(error));
        }
        if self.bindings.active()
            && !self.config.current().assignments.is_empty()
            && !self.bindings.listening()
        {
            self.bindings.stop();
            self.notice = Some(Err("Le service des affectations s’est arrêté.".into()));
        }
        if self.armed && !self.shortcuts.active() {
            self.armed = false;
            self.notice = Some(Err("Le service des raccourcis s’est arrêté.".into()));
        }
        if let Some(error) = self.shortcuts.take_error() {
            self.notice = Some(Err(error));
        }
    }

    fn send(&mut self, job: Job) -> bool {
        if self.worker.queue.send(job).is_err() {
            self.notice = Some(Err(
                "Le service USB s’est arrêté. Relance RustSynapse.".into()
            ));
            return false;
        }
        true
    }

    fn save_local(&mut self) -> bool {
        let result = if let Some(err) = &self.load_error {
            Err(err.clone())
        } else {
            if (self.config != self.saved || self.resume.is_some_and(|s| !s.approved(&self.config)))
                && let Err(e) = self.forget_session()
            {
                self.notice = Some(Err(e));
                return false;
            }
            Config::path().and_then(|p| self.config.save(&p))
        };
        match result {
            Ok(()) => {
                self.import_first = false;
                self.saved = self.config.clone();
                self.notice = Some(Ok("Profils et macros enregistrés sur ce PC.".into()));
                true
            }
            Err(err) => {
                self.notice = Some(Err(err));
                false
            }
        }
    }

    fn select_profile(&mut self, i: usize) {
        if i == self.config.selected {
            return;
        }
        self.stop_stream();
        self.stop_indicator();
        self.editor = Default::default();
        self.config.selected = i;
        self.recall_animation();
        if self.bindings.active() {
            self.activate_bindings();
        }
    }

    fn activate_bindings(&mut self) {
        let b = &self.config.current().assignments;
        self.notice = Some(match self.bindings.start(b, &self.config.rules) {
            Ok(()) if b.is_empty() => {
                Ok("Aucune affectation sur ce profil. La session reste active.".into())
            }
            Ok(()) => Ok(format!(
                "Affectations actives pour « {} ».",
                self.config.current().name
            )),
            Err(e) => Err(format!("Affectations désactivées. {e}")),
        });
    }

    fn stop_indicator(&mut self) {
        if self.indicating {
            self.send(Job::StopIndicator);
        }
    }

    fn stop_stream(&mut self) {
        if self.streaming {
            self.send(Job::StopStream);
            self.streaming = false;
        }
    }

    fn stop_auto(&mut self) {
        if self.auto {
            self.send(Job::Auto(Vec::new(), Ok(vec![])));
            self.auto = false;
            self.cancel_linked_resume();
            self.software_auto = false;
        }
    }

    fn confirm(&mut self, q: Question, ctx: &Context) {
        match q {
            Question::Resume => self.notice = Some(self.remember_session()),
            Question::Indicator => {
                if self.charge_available()
                    && let Some(pid) = self.reading(Device::Mouse).map(|r| r.pid)
                {
                    self.stop_auto();
                    self.notice = None;
                    self.indicating = self.send(Job::StartIndicator(
                        self.config.current().charge_palette.unwrap_or_default(),
                        pid,
                    ));
                }
            }
            Question::Stream => {
                if self.motion.effect == rustsynapse::studio::Movement::Layers
                    && !self.config.current().scene.has_motion()
                {
                    self.notice = Some(Err(
                        "Choisis un mouvement sur un calque visible avec des touches peintes."
                            .into(),
                    ));
                    return;
                }
                if let Some(pid) = self.reading(Device::Keyboard).map(|r| r.pid) {
                    self.stop_auto();
                    self.notice = None;
                    self.streaming = self.send(Job::Stream(
                        Box::new(self.config.current().scene.clone()),
                        self.motion,
                        pid,
                        self.stream_seconds,
                    ));
                }
            }
            Question::Write(scope) => {
                self.stop_auto();
                if let Scope::Together(mask) = scope {
                    self.sync.copy_to(self.config.current_mut(), mask);
                }
                self.waiting = self.send(Job::Apply(
                    Box::new(self.config.current().clone()),
                    scope,
                    self.topology(),
                ));
                if self.waiting {
                    self.notice = None;
                }
            }
            Question::Close => {
                self.live.stop();
                self.measurement.cancel();
                self.exiting = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Question::Delete => {
                self.stop_stream();
                self.stop_indicator();
                self.bindings.stop();
                self.config.remove();
                self.recall_animation();
                self.editor = Default::default();
            }
            Question::Bindings => {
                if self.save_local() {
                    self.activate_bindings();
                }
            }
            Question::Import => {
                if let Some(incoming) = self.incoming.take() {
                    self.stop_auto();
                    self.bindings.stop();
                    let _ = self.shortcuts.configure(&[]);
                    self.armed = false;
                    self.import_first = false;
                    self.stop_stream();
                    self.stop_indicator();
                    self.config = incoming;
                    self.recall_animation();
                    self.editor = Default::default();
                    self.map_ui = Default::default();
                    self.notice = Some(Ok(
                        "Bibliothèque importée. Vérifie le contenu avant de l’enregistrer ou de l’activer.".into()
                    ));
                }
            }
            Question::Auto => {
                if self.save_local() {
                    if self.config.profiles.iter().any(|p| p.include_dock) {
                        self.stop_indicator();
                    }
                    self.auto = self.send(Job::Auto(self.config.profiles.clone(), self.topology()));
                    if self.auto {
                        self.notice = Some(Ok(
                            "Changement automatique activé pour cette session.".into()
                        ));
                    }
                }
            }
            Question::Activate => {
                if self.save_local() {
                    let result = self.shortcuts.configure(&self.config.rules);
                    self.armed = result.is_ok()
                        && self
                            .config
                            .rules
                            .iter()
                            .any(|r| !r.trigger.trim().is_empty());
                    self.notice =
                        Some(result.map(|_| "Raccourcis actifs pour cette session.".into()));
                }
            }
        }
    }

    fn question(&mut self, ctx: &Context) {
        let consent = Id::new("confirmation.portee_windows");
        let Some(q) = self.dialog else {
            ctx.data_mut(|data| data.remove::<bool>(consent));
            return;
        };
        let dialog = Modal::new(Id::new("confirmation"))
            .frame(panel())
            .show(ctx, |ui| {
                ui.set_width(425.);
                let (header, label) = match q {
                    Question::Resume=>("Réactiver les commandes à chaque ouverture ?", "Mémoriser"),
                    Question::Write(_) => ("Envoyer les réglages ?", "Appliquer"),
                    Question::Indicator=>("Suivre la batterie sur le dock ?", "Démarrer"),
                    Question::Stream => ("Animer le clavier ?", "Démarrer"),
                    Question::Auto => (
                        "Activer les profils automatiques ?",
                        "Enregistrer et activer",
                    ),
                    Question::Activate => {
                        ("Activer les raccourcis globaux ?", "Enregistrer et activer")
                    }
                    Question::Bindings => ("Activer les affectations ?", "Enregistrer et activer"),
                    Question::Import => ("Remplacer la bibliothèque en cours ?", "Importer"),
                    Question::Delete => ("Retirer ce profil ?", "Retirer"),
                    Question::Close => {
                        ("Modifications non enregistrées", "Quitter sans enregistrer")
                    }
                };
                ui.label(title(header, 21.));
                match q {
                    Question::Resume=>{
                        ui.label("Les commandes déjà actives s’appliqueront à toutes les applications Windows à l’ouverture de RustSynapse, même en mode réduit.");
                        if self.bindings.active(){ui.label("•  Affectations du profil et macros associées");}
                        if self.armed{ui.label("•  Raccourcis globaux de macros");}
                        if self.bindings.active() && self.config.profiles.iter().any(|p| p.apps().next().is_some()){
                            ui.checkbox(&mut self.resume_links,"Suivre les programmes liés à chaque ouverture");
                            ui.label(hint("Seules les affectations changent avec le programme. L’éclairage et les performances restent inchangés."));
                        }
                        ui.label(hint("Aucun réglage USB au démarrage. Désactiver les commandes ou enregistrer une modification annule cette reprise."));
                    }
                    Question::Indicator=>self.charge_confirmation(ui),
                    Question::Stream => {
                        ui.label(format!("{}    /    {}",self.device_name(Device::Keyboard),self.motion.label()));
                        ui.label(hint("Envoi temporaire sur le clavier, jusqu’à six images par seconde. Les changements automatiques de profil seront suspendus."));
                        if self.motion.uses_output_level(){ui.label(hint("Le VU-mètre utilise le niveau sonore de la sortie Windows active au démarrage. Aucun enregistrement ni accès au micro."));}
                        ui.label(cap("DURÉE"));
                        ui.horizontal_wrapped(|ui|{
                            for (secs, label) in rustsynapse::studio::Animation::DURATIONS{
                                ui.selectable_value(&mut self.stream_seconds,secs,label);
                            }
                        });
                        ui.label(hint("À l’arrêt, le clavier retrouve son effet précédent si RustSynapse peut le reproduire. Sinon, il conserve la scène fixe du Studio."));
                    }
                    Question::Write(scope) => {
                        let mut profile = self.config.current().clone();
                        if let Scope::Together(mask) = scope {
                            self.sync.copy_to(&mut profile, mask);
                            ui.label(hint("L’effet sera également copié dans le profil en cours. Les DPI et la fréquence resteront inchangés."));
                        }
                        ui.label(format!(
                            "{} · {}",
                            self.config.current().name,
                            scope.label()
                        ));
                        if let Scope::Advanced(d)=scope {
                            ui.label(advanced::summary(d,&self.config.current().settings(d)));
                            ui.label(hint("Les valeurs choisies peuvent rester enregistrées sur l’appareil."));
                        }
                        if scope==Scope::Studio || (scope==Scope::Profile && self.config.current().use_studio && self.config.current().included[1]) {
                            ui.label(hint("Scène personnalisée du clavier. Vérifie le résultat après l’envoi."));
                        }
                        for d in Device::ALL {
                            if scope==Scope::Profile && (!self.config.current().included[d as usize] || (d==Device::Keyboard && self.config.current().use_studio)){continue;}
                            let (led, perf) = scope.groups(d);
                            let s = profile.settings(d);
                            if led {
                                ui.label(hint(format!("{} · {}", self.device_name(d), devices::effect_summary(s.lighting))));
                            }
                            if perf {
                                ui.label(hint(advanced::performance_summary(&s)));
                            }
                        }
                        if scope.sends_dock(&profile) {
                            ui.label(hint(format!("Mouse Dock · {}", devices::effect_summary(profile.dock))));
                        }
                        if self.auto {
                            ui.label("Une application manuelle suspend les profils automatiques.");
                        }
                    }
                    Question::Auto => {
                        ui.label(
                            "Après deux détections du programme au premier plan, RustSynapse enverra les réglages cochés et changera les affectations déjà activées. Le retour au bureau dépend du profil choisi.",
                        );
                    }
                    Question::Activate => {
                        ui.label(
                            "Les raccourcis s’appliqueront à toutes les applications, \
                        même quand RustSynapse est réduit. Vérifie les séquences \
                        avant de les activer.",
                        );
                    }
                    Question::Bindings => {
                        ui.label(format!("Profil « {} »",self.config.current().name));
                        ui.label("En changeant de profil, tu actives aussi ses affectations et ses macros associées.");
                        ui.label("Les commandes remplacent les touches et boutons choisis sur tous les claviers et souris de Windows, même lorsque RustSynapse est réduit.");
                        ui.label("Les macros associées peuvent agir dans la fenêtre active. Les clics principaux restent disponibles. Désactive les affectations ou quitte RustSynapse pour rétablir les fonctions normales.");
                    }
                    Question::Import => {
                        if let Some(new)=&self.incoming {
                            ui.label(format!("{} profil(s) et {} macro(s).",new.profiles.len(),new.rules.len()));
                        }
                        ui.label("Les modifications non enregistrées seront perdues. Les automatisations seront désactivées et les fichiers existants resteront inchangés jusqu’au prochain enregistrement.");
                    }
                    Question::Delete => {
                        ui.label(format!(
                            "Retirer « {} » de la liste des profils ?",
                            self.config.current().name
                        ));
                    }
                    Question::Close => {
                        ui.label(
                            "Enregistrer les profils et les macros sur ce PC avant de quitter ?",
                        );
                    }
                }
                if matches!(q, Question::Activate | Question::Bindings) {
                    self.review_commands(ui,matches!(q,Question::Bindings));
                    ui.label(hint("Les actions souris utilisent la position du pointeur dans la fenêtre active."));
                }
                if matches!(q, Question::Write(_) | Question::Auto | Question::Stream) {
                    if matches!(q, Question::Write(Scope::Lights(_) | Scope::BothLights | Scope::Profile | Scope::Studio | Scope::Dock | Scope::Together(_))) {
                        ui.label(hint("L’éclairage peut rester en mémoire sur l’appareil."));
                    }
                    if self.synapse() {
                        ui.colored_label(
                            GOLD,
                            "Synapse semble actif. Il peut remplacer ces réglages. \
                    Ferme-le avant l’envoi pour éviter un conflit.",
                        );
                    }
                }
                let global = matches!(q, Question::Bindings | Question::Activate | Question::Resume)
                    || (matches!(q, Question::Auto) && self.bindings.active());
                let mut acknowledged = ctx.data_mut(|data|data.get_temp::<bool>(consent)).unwrap_or_default();
                if global {
                    ui.colored_label(GOLD, "Ces commandes peuvent agir dans la fenêtre active depuis tous les claviers et souris de la session Windows, y compris les autres marques.");
                    ui.checkbox(&mut acknowledged,"J’accepte cette portée sur toute la session Windows.");
                    ctx.data_mut(|data|data.insert_temp(consent, acknowledged));
                }
                ui.add_space(6.);
                ui.horizontal_wrapped(|ui| {
                    if btn(ui, "Annuler", false).clicked() {
                        self.dialog = None;
                    }
                    let close = matches!(q, Question::Close);
                    let enabled=match q{
                        Question::Indicator=>self.charge_available(),
                        Question::Stream=> !self.waiting && !self.streaming && !self.synapse() && self.motion.active() && self.reading(Device::Keyboard).is_some(),
                        Question::Write(scope)=> !self.waiting && (scope==Scope::Profile && !self.config.current().sends_usb() || !self.synapse()),
                        Question::Auto=> !self.waiting && (!self.synapse() || self.config.profiles.iter().all(|p|!p.sends_usb())),
                        _=>true,
                    };
                    if ui.add_enabled_ui(enabled && (!global || acknowledged),|ui|btn(ui,label,!close)).inner.clicked() {
                        self.dialog = None;
                        self.confirm(q, ctx);
                    }
                    if close && btn(ui, "Enregistrer", true).clicked() {
                        self.dialog = None;
                        if self.save_local() {
                            self.confirm(q, ctx);
                        }
                    }
                });
            });
        if dialog.should_close() {
            self.dialog = None;
        }
        if self.dialog.is_none() {
            ctx.data_mut(|data| data.remove::<bool>(consent));
        }
    }
}

impl Control {
    fn ui(&mut self, root: &mut Ui) {
        let ctx = &root.ctx().clone();
        self.events();
        self.update_game(ctx);
        if self.live.testing() {
            self.live.test_panel(root);
            return;
        }
        if self.trial.active() {
            self.trial.panel(root);
            return;
        }
        if !self.exiting
            && ctx.input(|i| i.viewport().close_requested())
            && self.config != self.saved
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.dialog = Some(Question::Close);
        }
        if self.dialog.is_none()
            && !macros::recording(ctx)
            && !self.map_ui.detecting()
            && ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::S))
        {
            self.save_local();
        }
        if self.armed || self.bindings.active() {
            ctx.request_repaint_after(std::time::Duration::from_secs(2));
        }
        self.updates.poll(&mut self.notice);
        // Keep servicing RustPilot, tray commands, USB results and safety
        // checks in the background. Stateful input panels must still see
        // focus loss, and a requested close must run the unsaved draft dialog.
        if ctx.input(|i| i.viewport().minimized == Some(true) && !i.viewport().close_requested())
            && !matches!(self.page, Page::Lab | Page::Macros)
            && !self.map_ui.detecting()
            && !self.measurement.active()
        {
            self.finish_frame();
            return;
        }
        let previous = self.page;
        self.navigation(root);
        if self.page != previous && matches!(self.notice, Some(Ok(_))) {
            self.notice = None;
        }
        self.footer(root);
        CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(
                ((root.available_width() - 1420.) * 0.5).clamp(28., 127.) as i8,
                16,
            )))
            .show_inside(root, |ui| {
                self.topbar(ui);
                ui.add_space(11.);
                ScrollArea::vertical()
                    .id_salt((
                        "content",
                        std::mem::discriminant(&self.page),
                        matches!(self.page, Page::Device(Device::Keyboard)),
                        self.section,
                    ))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        match self.page {
                            Page::Home => self.dashboard(ui),
                            Page::Dock => self.dock_page(ui),
                            Page::Diagnostics => self.diagnostics(ui),
                            Page::Device(d) => self.device_page(ui, d),
                            Page::Profiles => self.profiles_page(ui),
                            Page::Assignments => self.assignments_page(ui),
                            Page::Studio => self.studio_page(ui),
                            Page::Macros => self.macros_page(ui),
                            Page::Lab => self.lab_page(ui),
                        }
                        ui.add_space(8.);
                    });
            });
        self.finish_frame();
        self.question(ctx);
        if !matches!(self.dialog, Some(Question::Import)) {
            self.incoming = None;
        }
    }

    fn finish_frame(&mut self) {
        if self.auto && self.config.profiles != self.saved.profiles {
            self.stop_auto();
            self.notice = Some(Ok("Profil modifié. Changement automatique suspendu.".into()));
        }
        if self.bindings.active()
            && (self.config.rules != self.saved.rules
                || self.config.profiles != self.saved.profiles)
        {
            self.bindings.stop();
            self.notice = Some(Ok("Réglages modifiés. Affectations suspendues.".into()));
        }
        if self.page != Page::Assignments {
            self.map_ui.stop_detection();
        }
        if self.page != Page::Lab {
            self.lab = Default::default();
        }
        if self.software_auto && !self.bindings.active() {
            self.stop_auto();
        }
        self.check_session();
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let preview = std::env::args_os()
        .skip(1)
        .eq([std::ffi::OsStr::new("--preview-azerty")]);
    let Some(_instance) = tray::single_instance(preview) else {
        return Ok(());
    };
    #[cfg(not(test))]
    if !preview && std::env::args_os().nth(1).is_none() {
        updates::start_checks();
    }
    desktop::run(preview)
}

#[cfg(test)]
mod ui_tests;
