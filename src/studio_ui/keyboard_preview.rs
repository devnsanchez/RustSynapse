//! The standalone preview uses the same keyboard renderer and scene editor
//! as the main window. The only scene it owns is an in-memory sample.
use super::{Board, Editor, Model, Scene, keyboard};
use crate::{mapping::visual::tab, theme::*};
use egui::*;
use serde_json::{Value, json};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Page {
    #[default]
    Keyboard,
    Photo,
    Studio,
}

impl Page {
    fn label(self) -> &'static str {
        match self {
            Self::Keyboard => "Clavier",
            Self::Photo => {
                if Model::Huntsman.detail_photo() {
                    "Photo réelle"
                } else {
                    "Vue détaillée"
                }
            }
            Self::Studio => "Chroma Studio",
        }
    }
}

pub(crate) struct KeyboardPreview {
    page: Page,
    presented: Option<Page>,
    editor: Editor,
    scene: Scene,
}

impl Default for KeyboardPreview {
    fn default() -> Self {
        Self {
            page: Page::default(),
            presented: None,
            editor: Editor {
                local_only: true,
                model: Model::Huntsman,
                ..Default::default()
            },
            scene: Scene::default(),
        }
    }
}

impl KeyboardPreview {
    pub(crate) fn mark_presented(&mut self) {
        self.presented = Some(self.page);
    }

    pub(crate) fn status(
        &self,
        action: &str,
        args: &Value,
        visible: bool,
        focused: bool,
    ) -> Result<Value, String> {
        if action != "preview.status" || !args.as_object().is_some_and(|a| a.is_empty()) {
            return Err("Seule la lecture de l’état de l’aperçu est disponible.".into());
        }
        Ok(json!({
            "app":"rustsynapse","mode":"preview","online":true,"pid":std::process::id(),
            "version":env!("CARGO_PKG_VERSION"),"ready":self.presented.is_some(),
            "page":self.presented.map(Page::label),"visible":visible,"focused":focused,
            "model":"Huntsman V3 Pro","layout":"AZERTY FR","profile_access":false,"usb_access":false
        }))
    }

    pub(crate) fn ui(&mut self, root: &mut Ui) {
        CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(30,18))).show_inside(root, |ui| {
            ui.horizontal(|ui|{
                let (r,_)=ui.allocate_exact_size(Vec2::splat(35.),Sense::hover());
                logo(ui.painter(),r);
                ui.add_space(4.);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y=1.;
                    ui.label(cap("RUSTSYNAPSE    /    AZERTY FR").color(ACCENT));
                    ui.label(title("Huntsman V3 Pro",23.));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    for page in [Page::Studio,Page::Photo,Page::Keyboard] {
                        if tab(ui,page.label(),page==self.page).clicked() {
                            self.page=page;
                        }
                    }
                });
            });
            ui.add_space(6.);
            ui.separator();
            ui.add_space(7.);
            let height = (ui.available_height()-44.).max(1.);
            ui.allocate_ui_with_layout(vec2(ui.available_width(),height),Layout::top_down(Align::Min),|ui|{
                ui.set_min_height(height);
                match self.page {
                    Page::Keyboard => {
                        // Keep the original legends and wrist rest. The keyboard's
                        // interactive crop is aligned to the top of this same PNG.
                        let (area,_)=ui.allocate_exact_size(ui.available_size(), Sense::hover());
                        let picture=crate::product::photo(ui.painter(),area,0x02a6);
                        if picture.is_positive() {
                            let case=Rect::from_min_size(picture.min,vec2(picture.width(),picture.width()/Model::Huntsman.aspect()));
                            let board=Board::fit(Model::Huntsman,case);
                            for key in keyboard(false) {
                                let rect=board.key(&key);
                                let response=ui.interact(rect,ui.id().with(key.index),Sense::hover());
                                if response.hovered() {
                                    crate::analog::switch_outline(ui,rect,crate::analog::SwitchMark::Plain,true);
                                    response.on_hover_text(format!("Touche {}",key.label));
                                }
                            }
                        }
                    }
                    Page::Photo => {
                        ui.vertical_centered(|ui|Model::Huntsman.original(ui));
                    }
                    Page::Studio => {
                        ScrollArea::vertical().max_height(height).auto_shrink([false,false]).show(ui,|ui|{
                            self.editor.draw(ui,&mut self.scene,0);
                        });
                    }
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(cap("APERÇU").color(ACCENT));
                ui.label(hint("Les essais restent dans cette fenêtre. Ton profil et tes périphériques sont préservés."));
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_reports_only_presented_frames_and_rejects_live_commands() {
        let mut p = KeyboardPreview::default();
        let status =
            |p: &KeyboardPreview| p.status("preview.status", &json!({}), true, false).unwrap();
        assert_eq!(status(&p)["ready"], false);
        for action in [
            "profiles.save",
            "usb.apply",
            "app.quit",
            "profiles.get",
            "preview.open",
        ] {
            assert!(p.status(action, &json!({}), true, false).is_err());
        }
        assert!(
            p.status("preview.status", &json!({"write":true}), true, false)
                .is_err()
        );
        p.mark_presented();
        assert_eq!(status(&p)["page"], "Clavier");
        assert!(p.editor.local_only);
    }

    #[test]
    fn preview_contains_both_azerty_images_and_the_real_studio() {
        let ctx = Context::default();
        crate::theme::setup(&ctx);
        let mut p = KeyboardPreview::default();
        for size in [vec2(960., 635.), vec2(1240., 800.)] {
            let screen = Rect::from_min_size(Pos2::ZERO, size);
            for page in [Page::Keyboard, Page::Photo, Page::Studio] {
                p.page = page;
                let mut render = || {
                    ctx.run_ui(
                        RawInput {
                            screen_rect: Some(screen),
                            ..Default::default()
                        },
                        |ui| p.ui(ui),
                    )
                };
                render();
                let frame = render();
                let ratio = match page {
                    Page::Keyboard => 2048. / 1031.,
                    Page::Photo => 1200. / 904.,
                    Page::Studio => {
                        crate::product::keyboard::assert_native_legends(&frame);
                        Model::Huntsman.aspect()
                    }
                };
                assert!(frame.shapes.iter().any(|s|matches!(&s.shape,Shape::Mesh(m) if m.texture_id!=TextureId::default() && m.calc_bounds().height()>150. && (m.calc_bounds().aspect_ratio()-ratio).abs()<0.01 && s.clip_rect.expand(1.).contains_rect(m.calc_bounds()) && screen.contains_rect(m.calc_bounds()))),"missing {} at {size:?}",page.label());
                for label in ["Clavier", Page::Photo.label(), "Chroma Studio", "APERÇU"] {
                    assert!(frame.shapes.iter().any(|s|matches!(&s.shape,Shape::Text(t) if t.galley.text()==label && screen.contains_rect(t.visual_bounding_rect()))),"missing {label} at {size:?}");
                }
            }
        }
    }
}
