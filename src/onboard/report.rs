//! Comparison is entirely local. A report never becomes an editable snapshot.
use super::*;

impl Editor {
    pub(crate) fn receive_map(&mut self, result: Result<Box<mouse_map::Report>, String>) {
        self.pending = false;
        self.reset();
        self.mouse_report = None;
        match result {
            Ok(report) => self.mouse_report = Some(*report),
            Err(reason) => self.error = Some(reason),
        }
    }
}

impl Control {
    pub(super) fn request_mouse_report(&mut self) {
        self.onboard.reset();
        self.waiting = self.send(Job::MouseMap);
        self.onboard.pending = self.waiting;
    }

    pub(super) fn windows_source(&mut self, target: Target) {
        self.notice = Some(
            self.map_ui
                .select_windows(target, &self.config.current().assignments)
                .map(|()| {
                    format!(
                        "{} · {} sous Windows. Choisis une action pour ce profil.",
                        target.label(),
                        layer(target.shifted)
                    )
                }),
        );
    }

    pub(super) fn mouse_report_page(&mut self, ui: &mut Ui, mut report: mouse_map::Report) {
        let mut back = false;
        let mut reload = false;
        let mut source = None;
        let mut memory = None;
        panel().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui|{
                back = ui.link("Retour aux boutons").clicked();
                ui.separator();
                let link = if report.pid == 0x007d { "HyperSpeed" } else { "USB" };
                ui.label(title(format!("DeathAdder V2 Pro    /    {link}    /    Mémoire {}",report.slot),17.));
                ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                    reload = ui.add_enabled(!self.waiting,Button::new("Relire")).clicked();
                    ui.menu_button("Options",|ui|{
                        if ui.button("Copier le relevé JSON").on_hover_text("Sans numéro de série ni historique").clicked(){
                            self.notice = Some(report.export_json().map(|text|{
                                ui.ctx().copy_text(text);
                                "Relevé copié.".into()
                            }));
                            ui.close();
                        }
                        if ui.add_enabled(!report.has_reference || report.changed > 0,Button::new("Mémoriser comme référence")).on_hover_text("Enregistrer ce relevé sur ce PC. Les références antérieures sont conservées.").clicked(){
                            self.notice = Some(Config::path().and_then(|path| mouse_map::save(&report,&path.with_file_name("affectations"))).map(|updated|{
                                report = updated;
                                "Référence de comparaison enregistrée sur ce PC.".into()
                            }));
                            ui.close();
                        }
                    });
                });
            });
            ui.add_space(6.);
            ui.label(hint(&report.summary));
            if report.ambiguous != 0 {
                ui.colored_label(GOLD,"Les couches signalées ne sont pas confirmées. Aucune écriture en mémoire.");
            }
            ui.add_space(8.);
            let column=((ui.available_width()-66.)/4.).max(133.);
            Grid::new("mouse-map-rows").striped(true).spacing([20.,4.]).min_col_width(column).max_col_width(column).show(ui,|ui|{
                for label in ["COMMANDE", "STANDARD", "HYPERSHIFT", "COUCHES"] {ui.label(cap(label));}
                ui.end_row();
                for row in &report.entries {
                    if matches!(row.id,3..=5|9|10) {
                        if ui.link(&row.label).on_hover_text("Configurer cette commande sous Windows").clicked(){
                            source = Some(Target{device:Device::Mouse, id:row.id, shifted:self.onboard.shifted});
                        }
                    } else {ui.label(&row.label);}
                    for (shifted,value) in [(false,&row.standard),(true,&row.shifted)] {
                        let label = if row.changed {RichText::new(value).color(GOLD)}else{RichText::new(value)};
                        let response = if row.layers_verified && !self.waiting && sources(Device::Mouse).iter().any(|&(id,_)| id==row.id) {
                            let response=ui.add(Label::new(label).sense(Sense::click()))
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(format!("Relire et configurer en mémoire · {} · {}",row.label,layer(shifted)));
                            if response.hovered(){ui.painter().hline(response.rect.x_range(),response.rect.bottom(),Stroke::new(1.0_f32,ACCENT));}
                            if response.clicked(){ memory=Some(Target{device:Device::Mouse,id:row.id,shifted}); }
                            response
                        }else{ui.label(label)};
                        if let Some(old) = &row.previous {response.on_hover_text(format!("Référence · {old}"));}
                    }
                    if row.layers_verified {ui.colored_label(SUCCESS, "Confirmées");}
                    else {ui.colored_label(GOLD, "Incertaines");}
                    ui.end_row();
                }
            });
            ui.add_space(10.);
            if report.ambiguous==0{
                ui.label(hint("Clique sur une action pour la modifier en mémoire. Les deux clics principaux sont protégés."));
            }
            ui.label(hint(format!("Le nom du bouton ouvre l’affectation Windows · {}.", layer(self.onboard.shifted))));
        });
        if reload {
            self.request_mouse_report();
        } else if let Some(target) = memory {
            self.onboard.reset();
            self.onboard.keyboard = false;
            self.onboard.id = target.id;
            self.onboard.shifted = target.shifted;
            self.waiting = self.send(Job::Onboard(Request::Read(target)));
            self.onboard.pending = self.waiting;
        } else if let Some(target) = source {
            self.windows_source(target);
            if matches!(self.notice, Some(Err(_))) {
                self.onboard.mouse_report = Some(report);
            }
        } else if !back {
            self.onboard.mouse_report = Some(report);
        }
    }
}
