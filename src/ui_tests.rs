//! Exercise the real egui widgets with a disconnected channel in place of HID.
use std::sync::mpsc::Receiver;

use super::*;

mod performance;

struct Harness {
    app: Control,
    jobs: Receiver<Job>,
    ctx: Context,
}

#[test]
fn rustpilot_drafts_and_usb_confirmation() {
    use serde_json::json;
    let mut h = Harness::new();
    let app = &mut h.app;
    let before = app.config.clone();
    assert!(
        app.pilot(&h.ctx, "mouse.set", &json!({"dpi":1200,"typo":1}))
            .is_err()
    );
    assert!(
        app.pilot(&h.ctx, "mouse.set", &json!({"dpi":"1200"}))
            .is_err()
    );
    assert!(app.pilot(&h.ctx, "mouse.test.start", &json!({})).is_err());
    assert!(app.pilot(&h.ctx, "mouse.set", &json!({"dpi":50})).is_err());
    assert_eq!(app.config, before);
    app.pilot(&h.ctx, "profiles.duplicate", &json!({"name":"Lecture"}))
        .unwrap();
    app.pilot(&h.ctx, "mouse.set", &json!({"dpi":1250}))
        .unwrap();
    assert_eq!(
        app.pilot(&h.ctx, "profiles.get", &json!({})).unwrap()["devices"][0]["dpi"],
        1250
    );
    assert!(
        app.pilot(&h.ctx, "usb.apply", &json!({"scope":"performance"}))
            .is_err()
    );
    assert!(
        app.pilot(&h.ctx, "app.quit", &json!({"confirm":true}))
            .is_err()
    );
    assert!(h.jobs.try_recv().is_err());
    app.pilot(&h.ctx, "profiles.revert", &json!({"confirm":true}))
        .unwrap();
    assert_eq!(app.config, before);
    app.pilot(
        &h.ctx,
        "usb.apply",
        &json!({"scope":"performance","confirm":true}),
    )
    .unwrap();
    assert!(matches!(
        h.jobs.try_recv(),
        Ok(Job::Apply(_, Scope::Performance, _))
    ));
}

impl Harness {
    fn new() -> Self {
        let ctx = Context::default();
        setup(&ctx);
        let (worker, jobs) = Worker::isolated();
        let devices = [0x007d, 0x0292].map(|pid| {
            Ok(Some(Reading {
                pid,
                ..Default::default()
            }))
        });
        let app = Control {
            config: Config::default(),
            saved: Config::default(),
            load_error: None,
            import_first: false,
            state: Some(Box::new(Snapshot {
                devices,
                inventory: Ok(Vec::new()),
                dock: Ok(None),
                synapse: false,
            })),
            trial: Default::default(),
            measurement: Default::default(),
            live: Default::default(),
            energy: Default::default(),
            audit: Default::default(),
            worker,
            waiting: false,
            shortcuts: Shortcuts::default(),
            armed: false,
            auto: false,
            software_auto: false,
            resume_links: false,
            resume: None,
            tray: None,
            window_preferences: Default::default(),
            page: Page::Device(Device::Mouse),
            lab: Default::default(),
            sync: Default::default(),
            motion: Default::default(),
            indicating: false,
            streaming: false,
            stream_seconds: 300,
            section: Default::default(),
            editor: Default::default(),
            bindings: Default::default(),
            map_ui: Default::default(),
            incoming: None,
            onboard: Default::default(),
            analog: Default::default(),
            snaptap: Default::default(),
            notice: None,
            updates: Default::default(),
            dialog: None,
            exiting: false,
        };
        Self { app, jobs, ctx }
    }

    fn frame(&mut self, events: Vec<egui::Event>, close: bool) -> FullOutput {
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1070., 710.))),
            events,
            ..Default::default()
        };
        if close {
            input
                .viewports
                .get_mut(&ViewportId::ROOT)
                .unwrap()
                .events
                .push(ViewportEvent::Close);
        }
        self.ctx.run_ui(input, |ui| self.app.ui(ui))
    }

    fn click(&mut self, label: &str) {
        self.frame(vec![], false);
        let output = self.frame(vec![], false);
        let pos = output
            .shapes
            .iter()
            .rev()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == label => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing label: {label}"));
        assert!(
            (0.0..1070.).contains(&pos.x) && (0.0..710.).contains(&pos.y),
            "{label} at {pos}"
        );
        for pressed in [true, false] {
            self.frame(
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
                false,
            );
        }
    }
}

#[test]
fn no_hardware_job_before_confirmation() {
    let mut t = Harness::new();
    t.click("Performances");
    t.click("800");
    t.click("Appliquer à la souris");
    assert!(matches!(
        t.app.dialog,
        Some(Question::Write(Scope::Performance))
    ));
    t.click("Annuler");
    assert!(t.app.dialog.is_none());
    assert!(t.jobs.try_recv().is_err());
    t.click("Appliquer à la souris");
    t.click("Appliquer");
    let Job::Apply(profile, Scope::Performance, _) = t.jobs.try_recv().unwrap() else {
        panic!("unexpected scope")
    };
    assert_eq!(profile.settings(Device::Mouse).dpi, 800);
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn mouse_comparison_preserves_draft_profile_and_device_boundaries() {
    let mut t = connected();
    t.app.page = Page::Device(Device::Mouse);
    t.app.section = devices::Section::Performance;
    t.app.config.current_mut().devices[0].dpi = 800;
    t.app.saved.current_mut().devices[0].dpi = 1600;
    t.app.state.as_mut().unwrap().devices[0] = Ok(Some(Reading {
        pid: 0x7d,
        dpi: Some(1250),
        dpi_y: Some(1400),
        hz: Some(500),
        ..Default::default()
    }));
    let before = t.app.config.clone();
    for (width, height) in [(960., 635.), (1070., 710.), (1280., 800.), (1600., 950.)] {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(width, height));
        let output = t.ctx.run_ui(
            RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| t.app.ui(ui),
        );
        for label in [
            "Brouillon",
            "Profil local",
            "Dernière lecture USB",
            "1250 × 1400 DPI  ·  500 Hz",
            "Enregistrer le profil",
            "Appliquer à la souris",
        ] {
            let (clip, bounds) = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == label => {
                        Some((s.clip_rect, t.visual_bounding_rect()))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {label} at {width}"));
            assert!(
                screen.contains_rect(bounds) && clip.expand(1.).contains_rect(bounds),
                "{label} at {width}: {bounds:?} / {clip:?}"
            );
        }
    }
    assert_eq!(t.app.config, before);
    assert_eq!(t.app.saved.current().devices[0].dpi, 1600);
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn mouse_scroll_keeps_photo_size_and_both_actions_reachable() {
    let mut t = connected();
    t.app.page = Page::Device(Device::Mouse);
    t.app.section = devices::Section::Performance;
    t.app.config.current_mut().devices[0].dpi_y = Some(1200);
    t.app.state.as_mut().unwrap().devices[0] = Ok(Some(Reading {
        pid: 0x7d,
        warnings: vec!["Lecture partielle".into(); 5],
        ..Default::default()
    }));
    let before = t.app.config.clone();
    let mut extent = 0_f32;
    let mut expected = None;
    // Independent egui frames, no native window, mouse or USB worker.
    for fraction in [0., 0.25, 0.5, 0.75, 1., 1., 0.] {
        let offset = (fraction * extent).round();
        let output = t.ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960., 635.))),
                ..Default::default()
            },
            |ui| {
                let area = Rect::from_min_size(pos2(28., 144.), vec2(904., 430.));
                let mut pane = ui.new_child(UiBuilder::new().max_rect(area));
                let out = ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .vertical_scroll_offset(offset)
                    .show(&mut pane, |ui| {
                        ui.set_width(ui.available_width());
                        t.app.device_page(ui, Device::Mouse);
                        ui.add_space(8.);
                    });
                let maximum = out.content_size.y - out.inner_rect.height();
                if extent == 0. {
                    assert!(maximum > 50.);
                    extent = maximum;
                }
                assert!((extent - maximum).abs() < 1., "unstable height at {offset}");
            },
        );
        let photo = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Mesh(m)
                    if m.texture_id != TextureId::default() && m.calc_bounds().height() > 95. =>
                {
                    Some(m.calc_bounds())
                }
                _ => None,
            })
            .expect("mouse photo");
        let reference = expected.get_or_insert(photo);
        assert!((reference.height() - photo.height()).abs() < 1.);
        assert!((reference.top() - photo.top() - offset).abs() < 1.);
        if fraction == 1. {
            for name in ["Enregistrer le profil", "Appliquer à la souris"] {
                assert!(output.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(label)
                    if label.galley.text() == name && s.clip_rect.contains_rect(label.visual_bounding_rect()))),
                    "{name} missing or clipped");
            }
        }
    }
    assert_eq!(before, t.app.config);
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn keyboard_edit_and_duplicate_are_local() {
    let mut t = Harness::new();
    t.click(Device::Keyboard.name());
    t.click("Fixe");
    t.click("Respiration");
    t.click("Profils");
    t.click("+  Dupliquer");
    assert_eq!(t.app.config.profiles.len(), 2);
    assert_eq!(
        t.app
            .config
            .current()
            .settings(Device::Keyboard)
            .lighting
            .effect,
        rustsynapse::Effect::Breathing
    );
    assert_eq!(
        t.app
            .config
            .current()
            .settings(Device::Mouse)
            .lighting
            .effect,
        rustsynapse::Effect::Static
    );
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn adding_a_macro_does_not_arm_it_and_protects_unsaved_edits() {
    let mut t = Harness::new();
    t.click("Macros");
    t.click("+  Ajouter une macro");
    assert!(!t.app.armed);
    assert_eq!(t.app.config.rules.len(), 1);
    let output = t.frame(vec![], true);
    assert!(
        output.viewport_output[&ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::CancelClose)
    );
    t.click("Annuler");
    assert!(t.app.dialog.is_none());
    assert!(!t.app.exiting);
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn layers_remain_local_until_session_confirmation() {
    use assignments::Action;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_XBUTTON1;
    let mut t = Harness::new();
    t.click("Affectations");
    t.click("Choisir une action");
    t.click("Raccourci");
    t.click("Hypershift");
    t.click("Choisir une action");
    t.click("Multimédia");
    let b = &t.app.config.current().assignments;
    assert_eq!(b.get(VK_XBUTTON1, false), Action::Shortcut("Ctrl+C".into()));
    assert_eq!(
        b.get(VK_XBUTTON1, true),
        Action::Media(shortcuts::MEDIA[0].into())
    );
    t.click("Activer pour cette session");
    assert!(matches!(t.app.dialog, Some(Question::Bindings)));
    t.click("Annuler");
    assert!(!t.app.bindings.active());
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn empty_desktop_profile_keeps_consent_but_installs_nothing() {
    let mut t = Harness::new();
    t.app.config.duplicate();
    t.app.activate_bindings();
    t.app.select_profile(0);
    assert!(t.app.bindings.active());
    assert!(!t.app.bindings.listening());
    t.app.bindings.stop();
    t.app.select_profile(1);
    assert!(!t.app.bindings.active());
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn onboard_read_is_explicit_and_never_queues_a_write() {
    let mut t = Harness::new();
    t.click("Affectations");
    t.click("Mémoire embarquée");
    assert!(t.jobs.try_recv().is_err());
    t.click("Lire l’affectation");
    assert!(matches!(
        t.jobs.try_recv(),
        Ok(Job::Onboard(onboard::Request::Read(_)))
    ));
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn studio_respects_synapse_conflict() {
    let mut t = Harness::new();
    t.app.state.as_mut().unwrap().synapse = true;
    t.click("Chroma Studio");
    t.click("Appliquer la scène");
    assert!(t.app.dialog.is_none());
    assert!(t.jobs.try_recv().is_err());
    t.app.state.as_mut().unwrap().synapse = false;
    t.click("Appliquer la scène");
    assert!(matches!(t.app.dialog, Some(Question::Write(Scope::Studio))));
    t.click("Annuler");
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn macro_duplication_clears_the_trigger_and_both_layers_validate() {
    let mut t = Harness::new();
    t.click("Macros");
    t.click("+  Ajouter une macro");
    t.app.config.rules[0].trigger = "Ctrl+F9".into();
    t.app.config.rules[0].sequence = "F3, 120 ms, Molette bas".into();
    t.click("Options");
    t.click("Dupliquer");
    assert_eq!(t.app.config.rules.len(), 2);
    assert_eq!(
        t.app.config.rules[1].sequence,
        t.app.config.rules[0].sequence
    );
    assert!(t.app.config.rules[1].trigger.is_empty());
    t.click("Affectations");
    t.click("Choisir une action");
    t.click("Clic / roue");
    t.click("Hypershift");
    t.click("Choisir une action");
    t.click("Macro");
    t.app.config.validate().unwrap();
    let entries = &t.app.config.current().assignments.entries;
    assert_eq!(entries.len(), 2);
    assert_eq!(
        entries[0].action,
        assignments::Action::Shortcut("Clic gauche".into())
    );
    assert_eq!(
        entries[1].action,
        assignments::Action::Macro("Macro 1".into())
    );
    assert!(!t.app.bindings.active());
    assert!(!t.app.armed);
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn wheel_source_devices_and_microphone_are_inert_until_armed() {
    use assignments::Action;
    use commands::Command;
    let mut t = Harness::new();
    t.click("Affectations");
    t.click("Molette haut");
    t.click("Choisir une action");
    t.click("DPI");
    let selected = |t: &Harness| {
        t.app
            .config
            .current()
            .assignments
            .get(shortcuts::WHEEL_UP, false)
    };
    assert_eq!(selected(&t), Action::Command(Command::DpiUp));
    t.click("DPI");
    t.click("Éclairage");
    t.click("Éclairage");
    assert_eq!(
        selected(&t),
        Action::Command(Command::Lights("Bureau".into(), Device::Keyboard))
    );
    t.click("Micro");
    assert_eq!(selected(&t), Action::Command(Command::Microphone));
    t.click("Activer pour cette session");
    assert!(matches!(t.app.dialog, Some(Question::Bindings)));
    t.click("Annuler");
    assert!(!t.app.bindings.active());
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn imported_layout_never_arms_windows_or_writes_usb() {
    use assignments::{Action, Layer, Playback};
    use commands::Command;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    let mut t = Harness::new();
    let mut cfg = Config::default();
    cfg.rules.push(shortcuts::Rule {
        name: "Accent".into(),
        sequence: "Texte é".into(),
        trigger: String::new(),
    });
    cfg.rules.push(shortcuts::Rule {
        name: "Démo".into(),
        sequence: "Boucle 2, Macro Accent, Fin boucle".into(),
        trigger: "Ctrl+F8".into(),
    });
    cfg.folders.insert("Démo".into(), "Bureau".into());
    let b = &mut cfg.current_mut().assignments;
    b.layer = Layer::Side5;
    b.set(VK_XBUTTON1, true, Action::Macro("Démo".into()));
    b.entries[0].playback = Playback::Times(3);
    b.set(VK_F5, false, Action::Command(Command::Clutch(800)));
    b.set(
        VK_F6,
        false,
        Action::Command(Command::Site("https://example.com/".into())),
    );
    cfg.validate().unwrap();
    t.app.incoming = Some(serde_json::from_slice(&serde_json::to_vec(&cfg).unwrap()).unwrap());
    t.app.confirm(Question::Import, &t.ctx);
    assert_eq!(t.app.config, cfg);
    assert!(!t.app.auto && !t.app.armed && !t.app.bindings.active());
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn version_two_assignment_defaults_to_one_playback() {
    let b:assignments::Bindings=serde_json::from_str(r#"{"layer":"Side","gaming":false,"entries":[{"key":6,"shifted":true,"action":{"Shortcut":"Ctrl+C"}}]}"#).unwrap();
    assert_eq!(b.entries[0].playback, assignments::Playback::Once);
    b.validate_with_rules(&[]).unwrap();
}

fn connected() -> Harness {
    let mut t = Harness::new();
    t.app.page = Page::Home;
    let state = t.app.state.as_mut().unwrap();
    let devices = [0x007d, 0x02a6, 0x007e].map(|pid| rustsynapse::hardware::Detected {
        pid,
        name: rustsynapse::hardware::model_name(pid).to_owned(),
        count: 1,
        supported: true,
    });
    state.inventory = Ok(devices.to_vec());
    state.devices[1] = Ok(Some(Reading {
        pid: 0x02a6,
        ..Default::default()
    }));
    state.dock = Ok(Some(Reading {
        pid: 0x007e,
        ..Default::default()
    }));
    t
}

#[test]
fn studio_and_assignments_keep_the_product_and_primary_controls_in_view() {
    use rustsynapse::studio::{Motion, Movement};
    for (width, height) in [(960., 635.), (1070., 710.), (1240., 800.), (1600., 950.)] {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(width, height));
        let mut t = connected();
        let prior = t.app.config.clone();
        for (page, device, effect, labels) in [
            (
                Page::Studio,
                Device::Keyboard,
                Movement::Still,
                &["Scènes", "Appliquer la scène", "Remplir"][..],
            ),
            (
                Page::Studio,
                Device::Keyboard,
                Movement::Wave,
                &["Pause", "Lancer sur le clavier", "Modifier la scène fixe"][..],
            ),
            (
                Page::Studio,
                Device::Keyboard,
                Movement::Layers,
                &["Pause", "Modifier la scène fixe", "Fond"][..],
            ),
            (
                Page::Assignments,
                Device::Keyboard,
                Movement::Still,
                &["Autres touches", "Hypershift", "Standard"][..],
            ),
            (
                Page::Assignments,
                Device::Mouse,
                Movement::Still,
                &["Clic molette", "Molette haut", "Molette bas", "Bouton 5"][..],
            ),
        ] {
            t.app.page = page;
            t.app.map_ui.select_device(device);
            t.app.motion = Motion {
                effect,
                ..Default::default()
            };
            let mut draw = |time| {
                t.ctx.run_ui(
                    RawInput {
                        screen_rect: Some(screen),
                        time: Some(time),
                        ..Default::default()
                    },
                    |ui| t.app.ui(ui),
                )
            };
            draw(1.);
            draw(1.168);
            let frame = draw(1.351);
            let mut photo = false;
            for shape in &frame.shapes {
                if let Shape::Mesh(mesh) = &shape.shape
                    && mesh.texture_id != TextureId::default()
                {
                    let r = mesh.calc_bounds();
                    if r.width() > 90. && r.height() > 100. {
                        assert!(
                            shape.clip_rect.expand(1.).contains_rect(r),
                            "product {r:?} clipped at {width} {effect:?} {device:?}"
                        );
                        photo = true;
                    }
                }
            }
            assert!(photo, "missing product at {width} {effect:?} {device:?}");
            if device == Device::Keyboard {
                crate::product::keyboard::assert_native_legends(&frame);
            }
            for &label in labels {
                let (bounds, clip) = frame
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        Shape::Text(t) if t.galley.text() == label => {
                            Some((t.visual_bounding_rect(), s.clip_rect))
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing {label} at {width} {effect:?}"));
                assert!(
                    clip.expand(1.).contains_rect(bounds) && screen.contains_rect(bounds),
                    "{label} {bounds:?} outside {clip:?} at {width} {effect:?}"
                );
            }
            assert_eq!(t.app.config, prior);
            assert!(t.jobs.try_recv().is_err());
        }
    }
}

#[test]
fn layered_playback_needs_painted_motion_and_confirmation() {
    use rustsynapse::studio::{Motion, Movement};
    let mut t = connected();
    t.app.motion.effect = Movement::Layers;
    t.app.confirm(Question::Stream, &t.ctx);
    assert!(!t.app.streaming && t.jobs.try_recv().is_err());
    t.app.config.current_mut().scene.layers[0].motion = Some(Motion {
        effect: Movement::Radar,
        ..Default::default()
    });
    t.app.page = Page::Studio;
    t.frame(vec![], false);
    assert!(!t.app.streaming && t.jobs.try_recv().is_err());
    t.app.confirm(Question::Stream, &t.ctx);
    let Ok(Job::Stream(scene, motion, 0x02a6, 300)) = t.jobs.try_recv() else {
        panic!("missing layered animation")
    };
    assert_eq!(motion.effect, Movement::Layers);
    assert_eq!(*scene, t.app.config.current().scene);
}

#[test]
fn onboard_views_use_photos_without_requesting_hardware() {
    for keyboard in [false, true] {
        let mut t = connected();
        t.app.page = Page::Assignments;
        t.app.map_ui.hardware();
        if keyboard {
            t.app.onboard.prepare("Test".to_owned());
        }
        let before = t.app.config.clone();
        let output = t.frame(vec![], false);
        assert!(output.shapes.iter().any(|s| matches!(&s.shape,Shape::Mesh(mesh) if mesh.texture_id != TextureId::default() && mesh.calc_bounds().height()>150.)));
        if keyboard {
            crate::product::keyboard::assert_native_legends(&output);
        }
        assert_eq!(before, t.app.config);
        assert!(t.jobs.try_recv().is_err());
    }
}

#[test]
fn dashboard_sends_only_selected_lights_after_confirmation() {
    let mut t = connected();
    t.click("Souris");
    t.click("Fixe");
    t.click("Respiration");
    let old = t.app.config.clone();
    t.click("Appliquer la sélection");
    assert!(matches!(
        t.app.dialog,
        Some(Question::Write(Scope::Together([false, true, true])))
    ));
    t.click("Annuler");
    assert_eq!(t.app.config, old);
    assert!(t.jobs.try_recv().is_err());
    t.click("Appliquer la sélection");
    t.click("Appliquer");
    let Job::Apply(profile, scope, _) = t.jobs.try_recv().unwrap() else {
        panic!("unexpected job");
    };
    assert_eq!(scope.groups(Device::Mouse), (false, false));
    assert_eq!(scope.groups(Device::Keyboard), (true, false));
    assert!(scope.sends_dock(&profile));
    assert_eq!(profile.devices[0], old.current().devices[0]);
    assert_eq!(profile.dock.effect, rustsynapse::Effect::Breathing);
    assert_eq!(profile.dock, profile.devices[1].lighting);
    assert!(!profile.include_dock);
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn dashboard_keyboard_and_dock_do_not_write_on_navigation() {
    let mut t = connected();
    t.click("Huntsman V3 Pro");
    assert!(t.app.page == Page::Device(Device::Keyboard));
    t.click("Rapid Trigger");
    assert_eq!(t.app.section, devices::Section::Analog);
    assert!(t.jobs.try_recv().is_err());
    t.click("Lire la touche");
    assert!(matches!(
        t.jobs.try_recv(),
        Ok(Job::Analog(analog::Request::Read(_)))
    ));
    assert!(t.jobs.try_recv().is_err());
    let mut t = connected();
    t.click("Mouse Dock Chroma");
    t.click("Fixe");
    t.click("Spectre");
    t.click("Appliquer");
    assert!(matches!(t.app.dialog, Some(Question::Write(Scope::Dock))));
    t.click("Annuler");
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn animations_are_explicit_and_never_armed_by_preview() {
    let mut t = connected();
    t.click("Chroma Studio");
    t.app.motion.effect = rustsynapse::studio::Movement::Drift;
    let old = t.app.config.clone();
    t.click("Lancer sur le clavier");
    assert!(matches!(t.app.dialog, Some(Question::Stream)));
    t.click("Annuler");
    assert!(!t.app.streaming);
    assert!(t.jobs.try_recv().is_err());
    t.click("Lancer sur le clavier");
    t.click("30 s");
    t.click("Démarrer");
    assert!(t.app.streaming);
    assert!(matches!(
        t.jobs.try_recv(),
        Ok(Job::Stream(_, _, 0x02a6, 30))
    ));
    t.click("Arrêter l’animation");
    assert!(matches!(t.jobs.try_recv(), Ok(Job::StopStream)));
    assert_eq!(t.app.config, old);
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn legacy_dock_is_opt_in_and_invalid_effects_are_rejected() {
    let mut data = serde_json::to_value(Config::default()).unwrap();
    let old = data["profiles"][0].as_object_mut().unwrap();
    old.remove("dock");
    old.remove("include_dock");
    let mut cfg: Config = serde_json::from_value(data).unwrap();
    assert!(!Scope::Profile.sends_dock(cfg.current()));
    let p = cfg.current_mut();
    p.included = [false; 2];
    assert!(!p.sends_usb());
    p.include_dock = true;
    assert!(p.sends_usb() && Scope::Profile.sends_dock(p));
    p.dock.effect = rustsynapse::Effect::WaveRight;
    assert!(cfg.validate().is_err());
}

#[test]
fn snap_tap_requires_explicit_read() {
    let mut t = connected();
    t.click("Huntsman V3 Pro");
    t.click("Snap Tap");
    assert_eq!(t.app.section, devices::Section::SnapTap);
    assert!(t.jobs.try_recv().is_err());
    t.click("Lire la paire");
    assert!(matches!(
        t.jobs.try_recv(),
        Ok(Job::SnapTap(snaptap::Request::Read))
    ));
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn previewing_a_macro_is_local_and_never_arms_the_profile() {
    let mut t = connected();
    t.click("Macros");
    t.click("Copier et coller");
    let old = t.app.config.clone();
    t.click("Tester");
    assert!(matches!(t.app.page, Page::Lab));
    t.click("Simuler");
    assert_eq!(t.app.config, old);
    assert!(!t.app.armed && !t.app.bindings.active() && t.jobs.try_recv().is_err());
}
#[test]
fn home_test_and_sleeping_mouse_never_issue_automatic_writes() {
    let mut t = connected();
    t.app.state.as_mut().unwrap().devices[0] = Err("En veille".into());
    assert!(t.app.state.as_ref().unwrap().sleeping_receiver());
    t.click("Zone de test");
    assert!(matches!(t.app.page, Page::Lab));
    assert!(!t.app.armed && !t.app.bindings.active() && t.jobs.try_recv().is_err());
}

#[test]
fn copying_a_macro_to_a_physical_key_begins_with_a_read_only_dialog() {
    let mut t = connected();
    t.click("Macros");
    t.click("Copier et coller");
    t.click("Options");
    t.click("Affecter au Huntsman…");
    assert!(matches!(t.app.page, Page::Assignments));
    assert!(t.jobs.try_recv().is_err());
    t.click("Lire l’affectation");
    let Ok(Job::Onboard(onboard::Request::Read(target))) = t.jobs.try_recv() else {
        panic!("read expected")
    };
    assert_eq!(target.device, Device::Keyboard);
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn report_and_windows_switch_never_write_hardware() {
    let mut t = connected();
    t.click("Affectations");
    t.click("Mémoire embarquée");
    let before = t.app.config.clone();
    t.click("Relevé des 10 boutons");
    assert!(matches!(t.jobs.try_recv(), Ok(Job::MouseMap)));
    t.app.waiting = false;
    t.app.onboard.receive_map(Err("Souris en veille".into()));
    t.click("Configurer sous Windows");
    t.click("Détecter");
    assert!(t.app.map_ui.detecting());
    assert_eq!(t.app.config, before);
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn studio_recall_and_removal_stay_local_across_profile_changes() {
    use rustsynapse::studio::Movement;
    let mut t = connected();
    t.app.config.duplicate();
    t.click("Chroma Studio");
    t.app.motion.effect = Movement::Drift;
    t.app.stream_seconds = 30;
    t.click("Options");
    t.click("Mémoriser");
    let preset = t.app.config.current().animation.unwrap();
    assert_eq!(preset.stream_seconds, 30);
    t.click("Modifier la scène fixe");
    assert!(!t.app.motion.active());
    t.click("Options");
    t.click("Rappeler");
    assert_eq!(t.app.motion, preset.motion);
    t.app.select_profile(0);
    assert!(!t.app.motion.active());
    t.app.select_profile(1);
    assert_eq!(t.app.motion, preset.motion);
    assert_eq!(t.app.stream_seconds, 30);
    t.click("Options");
    t.click("Retirer l’animation");
    assert!(t.app.config.current().animation.is_none());
    assert!(!t.app.streaming && t.jobs.try_recv().is_err());
}

#[test]
fn indicator_needs_confirmation_and_stops_before_changing_profiles() {
    let mut t = connected();
    t.app.config.duplicate();
    let state = t.app.state.as_mut().unwrap();
    state.devices[0] = Ok(Some(Reading {
        pid: 0x007d,
        battery: Some(65),
        charging: Some(true),
        ..Default::default()
    }));
    let dock = state.dock.as_mut().unwrap().as_mut().unwrap();
    dock.brightness = Some(100);
    dock.effect = Some(rustsynapse::Effect::Spectrum);
    t.click("Mouse Dock Chroma");
    t.click("Activer l’indicateur");
    assert!(matches!(t.app.dialog, Some(Question::Indicator)));
    assert!(t.jobs.try_recv().is_err());
    t.click("Démarrer");
    assert!(matches!(
        t.jobs.try_recv(),
        Ok(Job::StartIndicator(_, 0x007d))
    ));
    t.app.select_profile(0);
    assert!(matches!(t.jobs.try_recv(), Ok(Job::StopIndicator)));
}

#[test]
fn mouse_macro_shortcut_begins_with_a_read_only_dialog() {
    let mut t = connected();
    t.app.state.as_mut().unwrap().devices[0] = Ok(Some(Reading {
        pid: 0x007d,
        ..Default::default()
    }));
    t.click("Macros");
    t.click("Copier et coller");
    t.click("Options");
    t.click("Affecter à la DeathAdder…");
    assert!(matches!(t.app.page, Page::Assignments));
    assert!(t.jobs.try_recv().is_err());
    t.click("Lire l’affectation");
    let Ok(Job::Onboard(onboard::Request::Read(target))) = t.jobs.try_recv() else {
        panic!("read expected")
    };
    assert_eq!(target.device, Device::Mouse);
    assert_eq!(target.id, 4);
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn sleep_is_opt_in_and_does_not_change_the_profile() {
    use serde_json::json;
    let mut t = connected();
    t.click("Veille");
    let app = &mut t.app;
    let original = app.config.clone();
    for req in [
        json!({"devices":[false,false,false],"confirm":true}),
        json!({"devices":[true,true,true],"confirm":false}),
    ] {
        assert!(app.pilot(&t.ctx, "power.test", &req).is_err());
    }
    assert!(
        app.pilot(
            &t.ctx,
            "power.start",
            &json!({"devices":[false,true,false],"display":false,"minutes":0,"confirm":true})
        )
        .is_err()
    );
    assert!(t.jobs.try_recv().is_err());
    app.pilot(
        &t.ctx,
        "power.start",
        &json!({"devices":[false,true,false],"display":true,"minutes":5,"confirm":true}),
    )
    .unwrap();
    assert!(matches!(
        t.jobs.try_recv(),
        Ok(Job::Power(energy::Command::Enable(_)))
    ));
    assert_eq!(app.config, original);
}

#[test]
fn hardware_reports_and_tests_require_separate_permissions() {
    use serde_json::json;
    let mut t = connected();
    let app = &mut t.app;
    let before = app.config.clone();
    for action in ["checks.analog", "checks.copy", "checks.meter"] {
        assert!(app.pilot(&t.ctx, action, &json!({})).is_err());
    }
    assert!(
        app.pilot(&t.ctx, "checks.sensor", &json!({"recover":true}))
            .is_err()
    );
    assert!(t.jobs.try_recv().is_err());
    app.pilot(&t.ctx, "checks.read", &json!({})).unwrap();
    assert!(matches!(
        t.jobs.try_recv(),
        Ok(Job::Check(checks::Check::Read))
    ));
    assert_eq!(
        app.pilot(&t.ctx, "checks.status", &json!({})).unwrap()["pending"],
        true
    );
    assert!(
        app.pilot(&t.ctx, "checks.meter", &json!({"confirm":true}))
            .is_err()
    );
    assert!(t.jobs.try_recv().is_err());
    assert_eq!(app.config, before);
}

#[test]
fn product_previews_match_known_hardware_keep_real_aspect_and_never_write() {
    for (width, height) in [(960., 635.), (1070., 710.), (1240., 800.), (1600., 950.)] {
        let mut t = connected();
        let initial = t.app.config.clone();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(width, height));
        for (page, section, ratio) in [
            (
                Page::Device(Device::Mouse),
                devices::Section::Lighting,
                0.58 / 0.98,
            ),
            (
                Page::Device(Device::Mouse),
                devices::Section::Performance,
                0.58 / 0.98,
            ),
            (
                Page::Device(Device::Mouse),
                devices::Section::Advanced,
                0.58 / 0.98,
            ),
            (
                Page::Device(Device::Keyboard),
                devices::Section::Lighting,
                2048. / 640.,
            ),
            (
                Page::Device(Device::Keyboard),
                devices::Section::Advanced,
                2048. / 640.,
            ),
            (Page::Dock, devices::Section::Lighting, 0.49 / 0.415),
        ] {
            t.app.page = page;
            t.app.section = section;
            let f = t.ctx.run_ui(
                RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| t.app.ui(ui),
            );
            let bounds = f
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    Shape::Mesh(m)
                        if m.texture_id != TextureId::default()
                            && m.calc_bounds().height() > 95. =>
                    {
                        let r = m.calc_bounds();
                        assert!(
                            screen.contains_rect(r) && s.clip_rect.expand(0.1).contains_rect(r)
                        );
                        Some(r)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert!(
                bounds
                    .iter()
                    .any(|r| (r.aspect_ratio() - ratio).abs() < 0.01),
                "{width} {section:?} {ratio} {bounds:?}"
            );
        }
        assert_eq!(initial, t.app.config);
        assert!(t.jobs.try_recv().is_err());
    }
}

#[test]
fn sleeping_receiver_keeps_its_picture_without_borrowing_another_model() {
    let mut t = connected();
    let mouse = Some(Device::Mouse);
    let keyboard = Some(Device::Keyboard);
    assert_eq!(t.app.photo_pid(keyboard), Some(0x2a6));
    t.app.state.as_mut().unwrap().devices[0] = Ok(None);
    assert_eq!(t.app.photo_pid(mouse), Some(0x7d));
    t.app.state.as_mut().unwrap().devices[1] = Ok(None);
    assert_eq!(t.app.photo_pid(keyboard), Some(0x2a6));
    let items = t.app.state.as_mut().unwrap().inventory.as_mut().unwrap();
    let mut other = items[1].clone();
    other.pid = 0x290;
    items.push(other);
    assert!(t.app.photo_pid(keyboard).is_none());
    t.app.state.as_mut().unwrap().devices[1] = Ok(Some(Reading {
        pid: 0x292,
        ..Default::default()
    }));
    assert_eq!(t.app.photo_pid(keyboard), Some(0x292));
    t.app.state.as_mut().unwrap().devices[1] = Ok(Some(Reading {
        pid: 0xfffe,
        ..Default::default()
    }));
    assert_eq!(t.app.photo_pid(keyboard), None);
    assert_eq!(t.app.photo_pid(None), Some(0x7e));
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn profiles_and_diagnostics_draw_the_three_real_thumbnails() {
    for page in [Page::Profiles, Page::Diagnostics, Page::Home] {
        let mut t = connected();
        t.app.page = page;
        let f = t.ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1400., 960.))),
                ..Default::default()
            },
            |ui| t.app.ui(ui),
        );
        let photos = f
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Mesh(m)
                    if m.texture_id != TextureId::default()
                        && m.calc_bounds().top() >= 60. // Exclude the navigation logo.
                        && m.calc_bounds().height() > 15. =>
                {
                    Some(m.texture_id)
                }
                _ => None,
            })
            .collect::<std::collections::HashSet<_>>();
        assert!(photos.len() >= 3, "only {} device photos", photos.len());
        assert!(t.jobs.try_recv().is_err());
    }
}
