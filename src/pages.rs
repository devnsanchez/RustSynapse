use crate::{
    Control, Page, Question, devices::Section, profiles::MAX_PROFILES, theme::*, tray, worker::Job,
};
use egui::*;
use rustsynapse::Device;

fn profile_matches(p: &crate::profiles::Profile, query: &str) -> bool {
    query.is_empty()
        || p.name.to_lowercase().contains(query)
        || p.exe.to_lowercase().contains(query)
}

#[cfg(test)]
#[test]
fn profile_menu_and_library_find_names_and_linked_programs() {
    let mut config = crate::Config::default();
    let p = config.current_mut();
    p.name = "Édition".into();
    p.exe = "Photo.exe, Vidéo.exe".into();
    for query in ["", "éd", "photo", "vidéo.exe"] {
        assert!(profile_matches(p, query));
    }
    assert!(!profile_matches(p, "bureau"));
}

fn tab(
    ui: &mut Ui,
    icon: &str,
    name: &str,
    width: f32,
    selected: bool,
    status: Option<&str>,
) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(width, 40.), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, name));
    let p = ui.painter();
    selection(ui, &resp, selected, true);
    let color = if selected || resp.hovered() {
        TEXT
    } else {
        MUTED
    };
    let font = bold(14.);
    let text = p.layout_no_wrap(name.into(), font, color);
    let offset = (width - text.size().x - 25.) / 2.;
    p.text(
        r.left_center() + vec2(offset, 0.),
        Align2::LEFT_CENTER,
        icon,
        glyph(17.),
        if selected { ACCENT } else { color },
    );
    p.galley(
        r.left_center() + vec2(offset + 25., -text.size().y * 0.5),
        text,
        color,
    );
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if let Some(tip) = status {
        p.circle_filled(r.right_top() + vec2(-8., 10.), 3., SUCCESS);
        resp.on_hover_text(tip).clicked()
    } else {
        resp.clicked()
    }
}

fn utility(ui: &mut Ui, icon: &str, tip: &str, selected: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(37., 36.), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, tip));
    selection(ui, &resp, selected, true);
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        icon,
        glyph(17.),
        if selected { ACCENT } else { TEXT },
    );
    resp.on_hover_text(tip)
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
}

impl Control {
    pub fn navigation(&mut self, root: &mut Ui) {
        Panel::top("navigation")
            .exact_size(60.)
            .frame(
                Frame::new()
                    .fill(RAIL)
                    .inner_margin(Margin::symmetric(19, 0)),
            )
            .show_inside(root, |ui| {
                ui.horizontal_centered(|ui| {
                    let wide = ui.available_width() >= 1030.;
                    let tabs = [
                        (Page::Home, "\u{E80F}", "Accueil", 99., None),
                        (
                            Page::Macros,
                            "\u{E945}",
                            "Macros",
                            98.,
                            self.armed.then_some("Raccourcis globaux actifs"),
                        ),
                        (
                            Page::Assignments,
                            "\u{E8F1}",
                            "Affectations",
                            127.,
                            self.bindings.active().then_some("Affectations actives"),
                        ),
                        (
                            Page::Studio,
                            "\u{E790}",
                            "Chroma Studio",
                            147.,
                            self.streaming.then_some("Animation en cours"),
                        ),
                        (
                            Page::Profiles,
                            "\u{E8B7}",
                            "Profils",
                            91.,
                            self.auto.then_some("Changement automatique actif"),
                        ),
                    ];
                    let padding = if wide { 14. } else { 0. };
                    ui.spacing_mut().item_spacing.x = 2.;
                    let group_width = tabs.iter().map(|t| t.3 + padding + 2.).sum::<f32>();
                    let spacing = ((ui.available_width() - group_width) / 2.).clamp(160., 326.);
                    let (r, brand) = ui.allocate_exact_size(vec2(spacing, 60.), Sense::click());
                    brand.widget_info(|| {
                        WidgetInfo::labeled(WidgetType::Button, true, "RustSynapse · Accueil")
                    });
                    halo(
                        ui.painter(),
                        Rect::from_center_size(r.left_center() + vec2(19., 0.), Vec2::splat(56.)),
                        SUCCESS.gamma_multiply(0.13),
                    );
                    logo(
                        ui.painter(),
                        Rect::from_center_size(r.left_center() + vec2(19., 0.), Vec2::splat(32.)),
                    );
                    ui.painter().text(
                        r.left_center() + vec2(46., -1.),
                        Align2::LEFT_CENTER,
                        "RustSynapse",
                        display(if wide { 21. } else { 18. }),
                        TEXT,
                    );
                    focus_ring(ui, &brand);
                    if brand
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("Accueil")
                        .clicked()
                    {
                        self.page = Page::Home;
                    }
                    for (page, icon, name, size, status) in tabs {
                        let selected = self.page == page
                            || (page == Page::Home
                                && matches!(self.page, Page::Device(_) | Page::Dock));
                        if tab(ui, icon, name, size + padding, selected, status) {
                            self.page = page;
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.tray.is_some()
                            && utility(
                                ui,
                                "\u{E921}",
                                "Réduire et garder les commandes actives",
                                false,
                            )
                        {
                            tray::minimize(ui.ctx());
                        }
                        if utility(ui, "\u{E72C}", "Actualiser les appareils", self.waiting)
                            && !self.waiting
                        {
                            self.notice = None;
                            self.waiting = self.send(Job::Scan);
                        }
                        self.tools_menu(ui);
                    });
                });
            });
    }

    fn tools_menu(&mut self, ui: &mut Ui) {
        let (r, response) = ui.allocate_exact_size(vec2(90., 36.), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Outils"));
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        let menu = Popup::menu(&response).align(RectAlign::BOTTOM_END);
        let selected = menu.is_open() || matches!(self.page, Page::Lab | Page::Diagnostics);
        selection(ui, &response, selected, true);
        let color = if selected { ACCENT } else { TEXT };
        ui.painter().text(
            r.left_center() + vec2(15., 0.),
            Align2::LEFT_CENTER,
            "Outils",
            bold(14.),
            color,
        );
        ui.painter().text(
            r.right_center() - vec2(18., 0.),
            Align2::CENTER_CENTER,
            "\u{E70D}",
            glyph(11.),
            color,
        );
        menu.show(|ui| {
            ui.set_width(234.);
            ui.label(cap("PÉRIPHÉRIQUES"));
            let keyboard = Page::Device(Device::Keyboard);
            let mouse = Page::Device(Device::Mouse);
            let huntsman = self
                .reading(Device::Keyboard)
                .is_some_and(|r| r.pid == 0x02a6);
            for (page, section, label) in [
                (keyboard, Section::Lighting, "Clavier"),
                (keyboard, Section::Analog, "Clavier · Rapid Trigger"),
                (mouse, Section::Lighting, "Souris"),
                (mouse, Section::Performance, "Souris · DPI et fréquence"),
                (Page::Dock, Section::Lighting, "Dock"),
            ] {
                if section == Section::Analog && !huntsman {
                    continue;
                }
                if ui
                    .selectable_label(self.page == page && self.section == section, label)
                    .clicked()
                {
                    self.page = page;
                    self.section = section;
                    ui.close();
                }
            }
            ui.separator();
            ui.label(cap("VÉRIFICATIONS"));
            if ui
                .selectable_label(self.page == Page::Lab, "Zone de test")
                .clicked()
            {
                if self.page != Page::Lab {
                    self.open_lab(None);
                }
                ui.close();
            }
            if ui
                .selectable_label(
                    self.page == Page::Diagnostics,
                    "Diagnostic des périphériques",
                )
                .clicked()
            {
                self.page = Page::Diagnostics;
                ui.close();
            }
        });
    }

    fn profile_menu(&mut self, ui: &mut Ui) {
        let mut selected = self.config.selected;
        let filter_id = ui.id().with("profile_lookup");
        let mut filter = ui
            .data_mut(|d| d.remove_temp::<String>(filter_id))
            .unwrap_or_default();
        let response = ComboBox::from_id_salt("profile")
            .height(330.)
            .width(174.)
            .selected_text(self.config.current().name.as_str())
            .truncate()
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                ui.set_width(234.);
                if self.config.profiles.len() > 5 {
                    ui.add(
                        TextEdit::singleline(&mut filter)
                            .id(filter_id)
                            .hint_text("Profil ou programme…")
                            .char_limit(64)
                            .desired_width(f32::INFINITY)
                            .margin(Margin::symmetric(8, 6)),
                    );
                }
                let query = filter.trim().to_lowercase();
                ScrollArea::vertical().max_height(190.).show(ui, |ui| {
                    let mut found = false;
                    for (i, p) in self.config.profiles.iter().enumerate() {
                        if !profile_matches(p, &query) {
                            continue;
                        }
                        found = true;
                        if ui.selectable_value(&mut selected, i, &p.name).clicked() {
                            ui.close();
                        }
                    }
                    if !found {
                        ui.label(hint("Aucun profil trouvé."));
                        if ui.link("Effacer la recherche").clicked() {
                            filter.clear();
                        }
                    }
                });
                ui.separator();
                if ui.link("Gérer les profils").clicked() {
                    self.page = Page::Profiles;
                    ui.close();
                }
            });
        if response.inner.is_some() && !filter.is_empty() {
            ui.data_mut(|d| d.insert_temp(filter_id, filter));
        }
        self.select_profile(selected);
    }

    pub fn topbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if matches!(self.page, Page::Device(_) | Page::Dock) {
                if utility(ui, "\u{E72B}", "Tous les périphériques", false) {
                    self.page = Page::Home;
                }
                for (page, label) in [
                    (Page::Device(Device::Mouse), "Souris"),
                    (Page::Device(Device::Keyboard), "Clavier"),
                    (Page::Dock, "Dock"),
                ] {
                    let device = match page {
                        Page::Device(d) => Some(d),
                        _ => None,
                    };
                    let response = choice(ui, label, self.page == page, 87.);
                    let clicked = response.clicked();
                    if let Some(pid) = self.photo_pid(device) {
                        response.on_hover_ui(|ui| crate::product::original(ui, pid));
                    }
                    if clicked {
                        self.page = page;
                        self.section = Default::default();
                    }
                }
            } else {
                let name = match self.page {
                    Page::Home => "Mes périphériques",
                    Page::Diagnostics => "Diagnostic",
                    Page::Lab => "Zone de test",
                    Page::Assignments => "Affectations",
                    Page::Macros => "Macros",
                    Page::Studio => "Chroma Studio",
                    Page::Profiles => "Profils",
                    _ => unreachable!(),
                };
                if self.page == Page::Lab && utility(ui, "\u{E72B}", "Revenir", false) {
                    self.page = self.lab.back.unwrap_or(Page::Home);
                }
                ui.label(title(
                    name,
                    if ui.available_width() > 1000. {
                        27.
                    } else {
                        24.
                    },
                ));
                if self.page == Page::Home
                    && let Some(s) = &self.state
                    && let Ok(items) = &s.inventory
                {
                    let n: usize = items.iter().map(|d| d.count).sum();
                    if n > 0 {
                        ui.add_space(3.);
                        ui.label(
                            RichText::new(format!("{n} détecté{}", if n > 1 { "s" } else { "" }))
                                .font(bold(13.))
                                .color(ACCENT),
                        );
                    }
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let dirty = self.config != self.saved;
                let on_device = matches!(self.page, Page::Device(_) | Page::Dock);
                let beside_dpi = self.page == Page::Device(Device::Mouse)
                    && self.section == crate::devices::Section::Performance
                    && !self.measurement.visible();
                if !beside_dpi {
                    let label = if on_device {
                        "Enregistrer le profil"
                    } else {
                        "Enregistrer"
                    };
                    if btn(ui, label, dirty && !on_device)
                        .on_hover_text("Enregistrer les profils et les macros sur ce PC   Ctrl+S")
                        .clicked()
                    {
                        self.save_local();
                    }
                }
                if dirty && !beside_dpi {
                    if ui.available_width() > 412.
                        || matches!(self.page, Page::Macros | Page::Profiles | Page::Lab)
                    {
                        ui.label(RichText::new("Non enregistré").color(GOLD).font(bold(13.)))
                            .on_hover_text("Enregistrer les modifications avec Ctrl+S");
                    } else {
                        let (r, response) = ui.allocate_exact_size(vec2(16., 28.), Sense::hover());
                        ui.painter().circle_filled(r.center(), 4., GOLD);
                        response.on_hover_text("Modifications non enregistrées");
                    }
                }
                if !matches!(self.page, Page::Macros | Page::Profiles | Page::Lab) {
                    self.profile_menu(ui);
                    ui.label(cap("PROFIL"));
                }
            });
        });
    }

    pub fn footer(&mut self, root: &mut Ui) {
        Panel::bottom("status")
            .frame(Frame::new().fill(RAIL).inner_margin(Margin::symmetric(27, 8)))
            .show_inside(root, |ui| {
                ui.horizontal_wrapped(|ui| {
                    self.updates.menu(ui, &mut self.notice);
                    ui.separator();
                    if self.streaming {
                        ui.colored_label(ACCENT,format!("Studio   /   {}",self.motion.label()));
                        if btn(ui,"Arrêter l’animation",false).clicked(){self.stop_stream();}
                    }
                    if let Some(e) = &self.load_error {
                        ui.colored_label(RED, e);
                    } else if let Some(msg) = &self.notice {
                        let (c, text) = match msg {
                            Ok(m) => (SUCCESS, m),
                            Err(m) => (RED, m),
                        };
                        let dismiss = ui.small_button("×").on_hover_text("Masquer").clicked();
                        ui.label(RichText::new(text).size(14.).color(c));
                        if dismiss {
                            self.notice = None;
                        }
                    } else if self.waiting {
                        ui.spinner();
                        ui.label(hint("Communication USB en cours…"));
                    } else if self.synapse() {
                        ui.label(RichText::new("\u{E946}").font(glyph(15.)).color(GOLD));
                        ui.label(hint(
                            "Synapse est actif. Ferme-le avant d’appliquer des \
                        réglages pour éviter les conflits.",
                        ));
                    } else {
                        ui.label(hint(match self.page {
                            Page::Lab => "Essai local   •   Aucune modification du profil ou de la mémoire des appareils.",
                            Page::Home if self.state.as_ref().is_some_and(|s| s.inventory.as_ref().is_ok_and(Vec::is_empty)) => "Détection automatique active. Les appareils apparaîtront dès leur connexion.",
                            Page::Home => "Détection automatique active. Sélectionne un appareil pour le configurer.",
                            Page::Diagnostics => "Le diagnostic ne modifie aucun réglage.",
                            Page::Assignments => "Les affectations Windows et les commandes en mémoire embarquée se règlent séparément.",
                            Page::Macros => "Laisse le raccourci vide pour déclencher la macro uniquement depuis une affectation.",
                            Page::Profiles => "Enregistrer conserve ta bibliothèque sur ce PC.",
                            Page::Studio => "Options regroupe la vue et le profil. L’envoi au clavier demande confirmation.",
                            _ => "Le bouton Appliquer envoie les réglages au périphérique.",
                        }));
                    }
                });
            });
    }

    fn profile_options(&mut self, ui: &mut Ui) {
        ui.label(cap("PROFIL SÉLECTIONNÉ"));
        if ui
            .add_enabled(!self.auto, Button::new("Copier les valeurs lues"))
            .on_hover_text("Copier dans ce profil les derniers réglages lus sur les appareils.")
            .on_disabled_hover_text("Désactive d’abord le changement automatique.")
            .clicked()
        {
            ui.close();
            let mut n = 0;
            if let Some(state) = &self.state {
                if let Some(r) = state.dock() {
                    self.config.current_mut().import_dock(r);
                    n += 1;
                }
                for d in Device::ALL {
                    if let Some(r) = state.get(d) {
                        self.config.current_mut().import(d, r);
                        n += 1;
                    }
                }
            }
            self.notice = Some(match n {
                0 => Err("Aucun appareil disponible.".into()),
                1 => Ok("Réglages copiés depuis un appareil.".into()),
                _ => Ok(format!("Réglages copiés depuis {n} appareils.")),
            });
        }
        let reason = if self.auto {
            Some("Désactive d’abord le changement automatique.")
        } else if self.config.profiles.len() == 1 {
            Some("La bibliothèque doit contenir au moins un profil.")
        } else if self.config.referenced() {
            Some("Une affectation d’un autre profil utilise encore celui-ci.")
        } else {
            None
        };
        if ui
            .add_enabled(
                reason.is_none(),
                Button::new(RichText::new("Retirer").color(RED)),
            )
            .on_disabled_hover_text(reason.unwrap_or_default())
            .clicked()
        {
            ui.close();
            self.dialog = Some(Question::Delete);
        }
        ui.separator();
        ui.label(cap("BIBLIOTHÈQUE"));
        if ui.button("Importer une bibliothèque").clicked() {
            ui.close();
            match crate::transfer::import_library() {
                Ok(Some(c)) => {
                    self.incoming = Some(c);
                    self.dialog = Some(Question::Import);
                }
                Err(e) => self.notice = Some(Err(e)),
                _ => {}
            }
        }
        if ui.button("Exporter la bibliothèque").clicked() {
            ui.close();
            match crate::transfer::export_library(&self.config) {
                Ok(true) => {
                    self.notice = Some(Ok(
                        "Profils, affectations, scènes et macros exportés.".into()
                    ))
                }
                Err(e) => self.notice = Some(Err(e)),
                _ => {}
            }
        }
        if ui
            .button("Version précédente")
            .on_hover_text(
                "Récupérer la bibliothèque conservée avant le dernier enregistrement distinct.",
            )
            .clicked()
        {
            ui.close();
            match crate::Config::previous() {
                Ok(previous) => {
                    self.incoming = Some(previous);
                    self.dialog = Some(Question::Import);
                }
                Err(e) => self.notice = Some(Err(e)),
            }
        }
    }

    pub fn profiles_page(&mut self, ui: &mut Ui) {
        let sidebar = (ui.available_width() * 0.25).clamp(224., 292.);
        let height = 406.;
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(sidebar, 0.), Layout::top_down(Align::Min), |ui| {
                panel().fill(RAIL).inner_margin(Margin::same(14)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(height);
                    let count = self.config.profiles.len();
                    ui.horizontal(|ui| {
                        ui.label(cap("BIBLIOTHÈQUE"));
                        ui.label(hint(count.to_string()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let options = ui
                                .add(Button::new(RichText::new("\u{E712}").font(glyph(16.))).frame(false))
                                .on_hover_text("Options du profil et de la bibliothèque");
                            Popup::menu(&options).show(|ui| self.profile_options(ui));
                        });
                    });
                    let id = ui.id().with("profiles");
                    let mut filter = ui
                        .data_mut(|d| d.remove_temp::<String>(id.with("filter")))
                        .unwrap_or_default();
                    ui.add(
                        TextEdit::singleline(&mut filter)
                            .hint_text("Rechercher…")
                            .char_limit(64)
                            .desired_width(f32::INFINITY)
                            .margin(Margin::symmetric(10, 8)),
                    )
                    .on_hover_text("Filtrer par nom de profil ou de programme");
                    let query = filter.trim().to_lowercase();
                    let mut selected = self.config.selected;
                    let previous = ui.data_mut(|d| d.get_temp::<usize>(id));
                    ui.add_space(3.);
                    ScrollArea::vertical()
                        .id_salt("profiles_list")
                        .max_height(height - 155.)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.;
                            let mut found = false;
                            for (i, p) in self.config.profiles.iter().enumerate() {
                                if !profile_matches(p, &query) {
                                    continue;
                                }
                                found = true;
                                let active = i == self.config.selected;
                                let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 57.), Sense::click());
                                let paint = ui.painter();
                                selection(ui, &response, active, false);
                                if active && previous != Some(i) {
                                    response.scroll_to_me(None);
                                }
                                let color = if active { ACCENT } else { TEXT };
                                paint.text(
                                    r.left_center() + vec2(21., 0.),
                                    Align2::CENTER_CENTER,
                                    if p.desktop { "\u{E80F}" } else { "\u{E8B7}" },
                                    glyph(16.),
                                    if active { ACCENT } else { MUTED },
                                );
                                let text =
                                    paint.with_clip_rect(Rect::from_min_max(r.min + vec2(39., 0.), r.max - vec2(8., 0.)));
                                let name = if p.name.trim().is_empty() { "Sans nom" } else { &p.name };
                                text.text(r.min + vec2(39., 9.), Align2::LEFT_TOP, name, bold(15.), color);
                                let summary = match p.apps().count() {
                                    0 if p.desktop => "Retour au bureau".to_string(),
                                    0 => "Sélection manuelle".into(),
                                    1 => p.exe.trim().to_owned(),
                                    n => format!("{n} programmes liés"),
                                };
                                text.text(
                                    r.min + vec2(39., 30.),
                                    Align2::LEFT_TOP,
                                    summary,
                                    FontId::proportional(13.),
                                    MUTED,
                                );
                                if response
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(name)
                                    .clicked()
                                {
                                    selected = i;
                                }
                            }
                            if !found {
                                ui.label(hint("Aucun profil trouvé."));
                                if ui.link("Effacer la recherche").clicked() {
                                    filter.clear();
                                }
                            }
                        });
                    ui.data_mut(|d| d.insert_temp(id, self.config.selected));
                    self.select_profile(selected);
                    ui.add_space(6.);
                    if ui
                        .add_enabled_ui(count < MAX_PROFILES && !self.auto, |ui| {
                            let width = ui.available_width();
                            choice(ui, "+  Dupliquer", true, width)
                        })
                        .inner
                        .on_hover_text("Créer une copie de ce profil sans ses programmes liés.")
                        .on_disabled_hover_text(if self.auto {
                            "Désactive d’abord le changement automatique."
                        } else {
                            "Bibliothèque pleine."
                        })
                        .clicked()
                    {
                        self.bindings.stop();
                        self.stop_stream();
                        self.stop_indicator();
                        self.config.duplicate();
                        self.recall_animation();
                        self.editor = Default::default();
                        filter.clear();
                    }
                    ui.data_mut(|d| d.insert_temp(id.with("filter"), filter));
                });
            });
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 0.), Layout::top_down(Align::Min), |ui| {
                panel().inner_margin(Margin::symmetric(18, 14)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(height);
                    let selected = self.config.selected;
                    ui.horizontal(|ui| {
                        let p = self.config.current();
                        let mut name = p.name.clone();
                        let can_apply = !self.waiting
                            && p.sends_usb()
                            && (!p.include_dock || self.dock().is_some())
                            && Device::ALL
                                .iter()
                                .all(|&d| !p.included[d as usize] || self.reading(d).is_some());
                        let disabled = if self.waiting {
                            "Communication en cours."
                        } else if !p.sends_usb() {
                            "Coche un appareil pour lui envoyer ses réglages."
                        } else {
                            "Branche les appareils cochés ou décoche les appareils absents."
                        };
                        let width = ui.available_width() - 181.;
                        if ui
                            .add_enabled(
                                !self.auto,
                                TextEdit::singleline(&mut name)
                                    .id_salt(("profile_name", selected))
                                    .font(bold(20.))
                                    .hint_text("Nom du profil")
                                    .char_limit(32)
                                    .desired_width(width)
                                    .margin(Margin::symmetric(10, 5)),
                            )
                            .on_hover_text("Renommer le profil")
                            .changed()
                            && let Err(e) = self.config.rename_profile(name)
                        {
                            self.notice = Some(Err(e));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add_enabled_ui(can_apply, |ui| btn(ui, "Appliquer le profil", true))
                                .inner
                                .on_disabled_hover_text(disabled)
                                .clicked()
                            {
                                self.dialog = Some(Question::Write(crate::Scope::Profile));
                            }
                        });
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(cap("PÉRIPHÉRIQUES"));
                        ui.label(hint("Coche ceux qui recevront les réglages du profil."));
                    });
                    ui.add_enabled_ui(!self.auto, |ui| {
                        let photos=[Some(Device::Mouse),Some(Device::Keyboard),None].map(|d|self.photo_pid(d));
                        let p = self.config.current_mut();
                        let mouse = p.settings(Device::Mouse);
                        let keyboard = p.settings(Device::Keyboard);
                        let performance = crate::advanced::performance_summary(&mouse);
                        let [include_mouse, include_keyboard] = &mut p.included;
                        for (device, label, included, lighting) in [
                            (Some(Device::Mouse), "Souris", include_mouse, mouse.lighting),
                            (Some(Device::Keyboard), "Clavier", include_keyboard, keyboard.lighting),
                            (None, "Dock", &mut p.include_dock, p.dock),
                        ] {
                            ui.horizontal(|ui| {
                                ui.allocate_ui_with_layout(vec2(137., 29.), Layout::left_to_right(Align::Center), |ui| {
                                    let pid=photos[device.map_or(2,|d|d as usize)];
                                    crate::product::thumbnail(ui,pid,vec2(41.,26.));
                                    ui.checkbox(included, label);
                                });
                                ui.add_enabled_ui(*included, |ui| {
                                    let studio = device == Some(Device::Keyboard) && p.use_studio;
                                    let (swatch, _) = ui.allocate_exact_size(Vec2::splat(14.), Sense::hover());
                                    if lighting.effect.uses_color() && !studio {
                                        let [r, g, b] = lighting.rgb;
                                        ui.painter().circle_filled(swatch.center(), 6., Color32::from_rgb(r, g, b));
                                    } else {
                                        ui.painter().circle_stroke(swatch.center(), 5., Stroke::new(1.5_f32, MUTED));
                                    }
                                    if !studio {
                                        ui.label(hint(format!(
                                            "{}  ·  {} %",
                                            crate::devices::effect_name(lighting.effect),
                                            lighting.brightness
                                        )))
                                        .on_hover_text(crate::devices::effect_summary(lighting));
                                    }
                                    if device == Some(Device::Mouse) {
                                        ui.label(hint(performance.trim_start_matches("Souris · ")));
                                    } else if device == Some(Device::Keyboard) {
                                        ui.checkbox(&mut p.use_studio, "Utiliser la scène Studio")
                                            .on_hover_text("Utiliser les couleurs par touche de Chroma Studio.");
                                    }
                                });
                            });
                        }
                    });
                    ui.separator();
                    let count = self.config.profiles.iter().filter(|p| !p.exe.trim().is_empty()).count();
                    ui.horizontal(|ui| {
                        ui.label(title("Changement automatique", 18.));
                        ui.label(hint(match count {
                            0 => "Aucun profil lié".into(),
                            1 => "1 profil lié".into(),
                            n => format!("{n} profils liés"),
                        }));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add_enabled_ui(self.auto || count > 0, |ui| {
                                    btn(
                                        ui,
                                        if self.auto {
                                            "Désactiver"
                                        } else {
                                            "Activer pour cette session"
                                        },
                                        self.auto,
                                    )
                                })
                                .inner
                                .on_disabled_hover_text("Lie d’abord un programme à un profil.")
                                .clicked()
                            {
                                if self.auto {
                                    self.stop_auto();
                                    self.notice = Some(Ok("Changement automatique désactivé.".into()));
                                } else {
                                    self.dialog = Some(Question::Auto);
                                }
                            }
                        });
                    });
                    ui.label(hint(if self.software_auto {
                        "Les affectations suivent le programme. Aucun réglage USB automatique. Désactiver annule aussi leur reprise."
                    } else if self.auto {
                        "Actif pour cette session. Désactive le changement automatique pour modifier un profil."
                    } else if !self.config.current().sends_usb() {
                        "Sans appareil coché, seules les affectations déjà activées suivent le programme au premier plan."
                    } else {
                        "Ce profil s’applique quand un programme lié passe au premier plan."
                    }));
                    ui.add_enabled_ui(!self.auto, |ui| {
                        let p = self.config.current_mut();
                        ui.horizontal(|ui| {
                            let width = ui.available_width() - 145.;
                            ui.add(
                                TextEdit::singleline(&mut p.exe)
                                    .id_salt(("profile_exe", selected))
                                    .hint_text("jeu.exe, editeur.exe")
                                    .desired_width(width)
                                    .margin(Margin::symmetric(10, 8)),
                            )
                            .on_hover_text("Sépare les noms de fichiers .exe par des virgules. Seuls les noms sont conservés.");
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if btn(ui, "Parcourir…", false).clicked() {
                                    match crate::transfer::game_exe() {
                                        Ok(Some(exe)) => {
                                            if !p.apps().any(|a| a == exe.to_lowercase()) {
                                                if !p.exe.trim().is_empty() {
                                                    p.exe.push_str(", ");
                                                }
                                                p.exe.push_str(&exe);
                                            }
                                        }
                                        Err(e) => self.notice = Some(Err(e)),
                                        _ => {}
                                    }
                                }
                            });
                        });
                        let mut desktop = p.desktop;
                        if ui
                            .checkbox(&mut desktop, "Revenir à ce profil en quittant un programme lié")
                            .changed()
                        {
                            for (i, p) in self.config.profiles.iter_mut().enumerate() {
                                p.desktop = desktop && i == selected;
                            }
                        }
                    });
                });
            });
        });
        ui.add_space(7.);
        ui.horizontal_wrapped(|ui| {
            self.session_controls(ui);
            ui.separator();
            if let Some(result) = crate::startup::control(ui) {
                self.notice = Some(result);
            }
            if let Some(result) = self.window_preferences.control(ui, self.tray.is_some()) {
                self.notice = Some(result);
            }
            self.updates.button(ui, &mut self.notice);
        });
    }
}
