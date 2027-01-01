//! Repeatable, off-screen timings. No window, native events, worker or HID.
use super::*;
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use rustsynapse::studio::Movement;
use std::time::Instant;

fn frame(t: &mut Harness, size: [usize; 2], tick: usize) -> FullOutput {
    let [w, h] = size;
    t.ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w as f32, h as f32))),
            time: Some(tick as f64 / 30.0),
            ..Default::default()
        },
        |ui| t.app.ui(ui),
    )
}

fn sample_mouse() -> Harness {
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
        brightness: Some(68),
        battery: Some(83),
        ..Default::default()
    }));
    t
}

#[test]
fn dpi_readback_never_uses_another_device_or_masks_a_restore_error() {
    let mut t = sample_mouse();
    let original = t.app.config.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    t.app.worker.events = rx;
    let xy = |app: &Control| {
        let r = app.reading(Device::Mouse).unwrap();
        (r.dpi, r.dpi_y)
    };
    tx.send(worker::Event::Dpi(0x7c, Ok((800, 800)))).unwrap();
    t.app.events();
    assert_eq!(xy(&t.app), (Some(1250), Some(1400)));
    assert!(matches!(t.app.notice, Some(Err(_))));
    tx.send(worker::Event::Dpi(0x7d, Err("Conflit DPI".into())))
        .unwrap();
    t.app.events();
    assert_eq!(xy(&t.app), (None, None));
    assert_eq!(t.app.notice, Some(Err("Conflit DPI".into())));
    tx.send(worker::Event::Dpi(0x7d, Ok((800, 900)))).unwrap();
    t.app.events();
    assert_eq!(xy(&t.app), (Some(800), Some(900)));
    assert_eq!(t.app.config, original);
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn dpi_comparison_uses_both_axes_and_never_promises_a_write() {
    let mut t = sample_mouse();
    for (x, y, hz, label) in [
        (800, None, 1000, "Lecture USB incomplète"),
        (800, Some(800), 1000, "Brouillon identique à la lecture USB"),
        (800, Some(850), 1000, "DPI différents"),
        (800, Some(800), 500, "Fréquence différente"),
        (850, Some(850), 500, "DPI et fréquence différents"),
    ] {
        t.app.state.as_mut().unwrap().devices[0] = Ok(Some(Reading {
            pid: 0x7d,
            dpi: Some(x),
            dpi_y: y,
            hz: Some(hz),
            ..Default::default()
        }));
        let out = frame(&mut t, [960, 635], 0);
        assert!(out.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(t)
            if t.galley.text() == label && s.clip_rect.expand(1.).contains_rect(t.visual_bounding_rect())
        )), "{label}");
    }
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn dpi_controls_remain_visible_at_windows_scales() {
    for scale in [1., 1.25, 1.5, 1.75, 2.] {
        let mut t = sample_mouse();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(960., 635.));
        let mut out = None;
        for _ in 0..3 {
            let mut input = RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            out = Some(t.ctx.run_ui(input, |ui| t.app.ui(ui)));
        }
        let out = out.unwrap();
        assert_eq!(out.pixels_per_point, scale);
        for label in [
            "DPI et fréquence différents",
            "Actualiser",
            "Enregistrer le profil",
            "Appliquer à la souris",
        ] {
            assert!(
                out.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(t)
                    if t.galley.text() == label && screen.contains_rect(t.visual_bounding_rect())
                        && s.clip_rect.expand(1.).contains_rect(t.visual_bounding_rect())
                )),
                "{scale}× {label}"
            );
        }
        assert!(t.jobs.try_recv().is_err());
    }
}

#[test]
#[ignore = "Render synthetic devices to target/validation-v1 without native windows or HID"]
fn render_mouse() {
    for [w, h] in [[960, 635], [1240, 800]] {
        render_example(sample_mouse(), "validation-v1", "dpi", [w, h]);
    }
}

fn sample_home() -> Harness {
    let mut t = connected();
    let state = t.app.state.as_mut().unwrap();
    state.devices[0] = Ok(Some(Reading {
        pid: 0x7d,
        dpi: Some(1600),
        dpi_y: Some(1600),
        hz: Some(1000),
        battery: Some(83),
        brightness: Some(70),
        effect: Some(rustsynapse::Effect::Static),
        rgb: Some([69, 232, 103]),
        ..Default::default()
    }));
    state.devices[1] = Ok(Some(Reading {
        pid: 0x2a6,
        brightness: Some(85),
        effect: Some(rustsynapse::Effect::WaveRight),
        ..Default::default()
    }));
    state.dock = Ok(Some(Reading {
        pid: 0x7e,
        brightness: Some(60),
        effect: Some(rustsynapse::Effect::Breathing),
        rgb: Some([60, 189, 255]),
        ..Default::default()
    }));
    t
}

#[test]
fn dashboard_keeps_devices_and_lighting_controls_in_view() {
    for size in [[960, 635], [1070, 710], [1240, 800], [1600, 950]] {
        let mut t = sample_home();
        let original = t.app.config.clone();
        let out = frame(&mut t, size, 0);
        for label in [
            "Huntsman V3 Pro",
            "DeathAdder V2 Pro",
            "Mouse Dock Chroma",
            "Éclairage synchronisé",
            "Appliquer la sélection",
            "Créer une macro",
            "Zone de test",
            "Outils",
        ] {
            assert!(
                out.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(t)
                    if t.galley.text() == label && !t.galley.elided
                    && s.clip_rect.expand(1.).contains_rect(t.visual_bounding_rect())
                )),
                "{size:?} {label}"
            );
        }
        assert_eq!(t.app.config, original);
        assert!(t.jobs.try_recv().is_err());
    }
}

#[test]
fn lighting_actions_fit_the_smallest_window() {
    let mut t = sample_home();
    for device in Device::ALL {
        t.app.page = Page::Device(device);
        let out = frame(&mut t, [960, 635], 0);
        for label in ["Appliquer", "Copier sur clavier et souris"] {
            assert!(out.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(t)
                if t.galley.text() == label && s.clip_rect.expand(1.).contains_rect(t.visual_bounding_rect())
            )), "{device:?} {label}");
        }
    }
    assert!(t.jobs.try_recv().is_err());
}

#[test]
#[ignore = "Render interface examples in memory with synthetic readings only"]
fn render_interface() {
    for size in [[960, 635], [1240, 800]] {
        for (page, name) in [
            (Page::Home, "accueil"),
            (Page::Device(Device::Keyboard), "clavier"),
            (Page::Studio, "studio"),
            (Page::Profiles, "profils"),
            (Page::Macros, "macros"),
            (Page::Assignments, "affectations"),
            (Page::Dock, "dock"),
            (Page::Device(Device::Mouse), "souris"),
        ] {
            let mut t = sample_home();
            t.app.page = page;
            render_example(t, "qualif-interface", name, size);
        }
        let mut t = connected();
        let s = t.app.state.as_mut().unwrap();
        s.inventory = Ok(vec![]);
        s.devices = [Ok(None), Ok(None)];
        s.dock = Ok(None);
        render_example(t, "qualif-interface", "sans-appareil", size);
    }
}

fn macro_editor(rules: &[(&str, &str)]) -> Harness {
    let mut t = sample_home();
    t.app.page = Page::Macros;
    for (name, body) in rules {
        t.app.config.rules.push(crate::shortcuts::Rule {
            name: (*name).into(),
            sequence: (*body).into(),
            ..Default::default()
        });
    }
    t.app.saved = t.app.config.clone();
    t
}

const SAMPLE_MACROS: &[(&str, &str)] = &[
    ("Copier et coller", "Ctrl+C, 150 ms, Ctrl+V"),
    ("Double clic", "Double clic"),
    ("Lecture ou pause", "Lecture / pause"),
    ("Sélectionner la ligne", "Début, Maj+Fin"),
];

#[test]
fn macro_creation_fits_without_changing_the_profile() {
    for size in [[960, 635], [1070, 710], [1240, 800], [1600, 950]] {
        let mut t = macro_editor(SAMPLE_MACROS);
        let before = t.app.config.clone();
        for (gallery, controls) in [
            (
                false,
                &[
                    "Touche",
                    "Souris",
                    "Pause",
                    "Texte",
                    "Média",
                    "Affecter",
                    "Parcourir les modèles",
                ][..],
            ),
            (
                true,
                &[
                    "Mes macros",
                    "Copier et coller",
                    "Annuler deux fois",
                    "Ajouter une macro",
                ][..],
            ),
        ] {
            if gallery {
                t.app.open_macro_gallery(&t.ctx);
            }
            let _ = frame(&mut t, size, 1);
            let out = frame(&mut t, size, 2);
            for label in controls {
                assert!(
                    out.shapes
                        .iter()
                        .any(|s| matches!(&s.shape, Shape::Text(text)
                            if text.galley.text().ends_with(label) && !text.galley.elided
                            && s.clip_rect.expand(1.).contains_rect(text.visual_bounding_rect())
                        )),
                    "{size:?} {label}"
                );
            }
            assert_eq!(t.app.config, before);
            assert!(!t.app.armed && !t.app.bindings.active());
            assert!(t.jobs.try_recv().is_err());
        }
    }
}

#[test]
#[ignore = "Rendu logiciel sur des profils fictifs, sans entrée ni fenêtre"]
fn render_macros() {
    for size in [[960, 635], [1240, 800]] {
        for (name, rules) in [
            ("modeles", &[][..]),
            ("brouillon", &[("Macro 1", "")][..]),
            ("editeur", SAMPLE_MACROS),
        ] {
            let t = macro_editor(rules);
            render_example(t, "qualif-macros", name, size);
        }
        render_example(sample_home(), "qualif-macros", "accueil", size);
    }
}

fn render_example(mut t: Harness, dir: &str, name: &str, [w, h]: [usize; 2]) {
    let folder = std::path::Path::new("target").join(dir);
    std::fs::create_dir_all(&folder).unwrap();
    let before = t.app.config.clone();
    let mut pixels = vec![0_u32; w * h];
    let mut renderer = desktop::Painter::default();
    for tick in 0..4 {
        let out = frame(&mut t, [w, h], tick);
        let scale = out.pixels_per_point;
        renderer.paint(
            &mut pixels,
            [w, h],
            u8::from(tick != 0),
            t.ctx.tessellate(out.shapes, scale),
            &out.textures_delta,
            scale,
        );
    }
    let picture = ::image::RgbImage::from_fn(w as u32, h as u32, |x, y| {
        let [b, g, r, _] = pixels[y as usize * w + x as usize].to_le_bytes();
        ::image::Rgb([r, g, b])
    });
    picture
        .save(folder.join(format!("{name}-{w}.png")))
        .unwrap();
    assert_eq!(t.app.config, before);
    assert!(t.jobs.try_recv().is_err());
}

#[test]
fn hidden_studio_sleeps_but_still_protects_unsaved_edits() {
    let mut t = connected();
    t.app.page = Page::Studio;
    t.app.motion.effect = Movement::Rainbow;
    t.app.config.current_mut().devices[0].dpi = 1250;
    t.app.waiting = true;
    let draft = t.app.config.clone();
    let hidden = |close| {
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1070., 710.))),
            ..Default::default()
        };
        let view = input.viewports.get_mut(&ViewportId::ROOT).unwrap();
        view.minimized = Some(true);
        if close {
            view.events.push(ViewportEvent::Close);
        }
        input
    };
    for _ in 0..5 {
        let _ = t.ctx.run_ui(hidden(false), |ui| t.app.ui(ui));
    }
    let idle = t.ctx.run_ui(hidden(false), |ui| t.app.ui(ui));
    assert!(
        idle.viewport_output[&ViewportId::ROOT].repaint_delay >= std::time::Duration::from_secs(1)
    );
    assert!(
        !idle
            .shapes
            .iter()
            .any(|s| matches!(s.shape, Shape::Text(_)))
    );
    let visible = t.frame(Vec::new(), false);
    assert!(
        visible
            .shapes
            .iter()
            .any(|s| matches!(s.shape, Shape::Text(_)))
    );
    let closing = t.ctx.run_ui(hidden(true), |ui| t.app.ui(ui));
    assert!(
        closing.viewport_output[&ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::CancelClose)
    );
    assert!(matches!(t.app.dialog, Some(Question::Close)));
    assert_eq!(t.app.config, draft);
    assert!(t.jobs.try_recv().is_err());
}

#[test]
#[ignore = "CPU benchmark, use --release --ignored --nocapture --test-threads=1"]
fn measure_frames() {
    for (name, page, effect) in [
        ("home", Page::Home, Movement::Still),
        ("mouse", Page::Device(Device::Mouse), Movement::Still),
        ("profiles", Page::Profiles, Movement::Still),
        ("studio", Page::Studio, Movement::Rainbow),
        ("keyboard", Page::Device(Device::Keyboard), Movement::Still),
    ] {
        let mut t = if name == "mouse" {
            sample_mouse()
        } else {
            connected()
        };
        t.app.page = page;
        t.app.motion.effect = effect;
        let [w, h] = [1240, 800];
        let mut pixels = vec![0_u32; w * h];
        let mut renderer = desktop::Painter::default();
        let mut times = Vec::new();
        for tick in 0..132 {
            let start = Instant::now();
            let out = frame(&mut t, [w, h], tick);
            let layout = start.elapsed();
            let ppp = out.pixels_per_point;
            let jobs = t.ctx.tessellate(out.shapes, ppp);
            let prepared = start.elapsed();
            renderer.paint(
                &mut pixels,
                [w, h],
                u8::from(tick != 0),
                jobs,
                &out.textures_delta,
                ppp,
            );
            let total = start.elapsed();
            std::hint::black_box(&pixels);
            if tick >= 12 {
                times.push([layout, prepared - layout, total - prepared, total]);
            }
        }
        for (i, phase) in ["ui", "tessellate", "raster", "total"].iter().enumerate() {
            times.sort_unstable_by_key(|row| row[i]);
            let us = |j: usize| times[j][i].as_micros();
            println!(
                "{name} {phase} us p50={} p95={} p99={} max={} over16.67ms={}",
                us(59),
                us(113),
                us(118),
                us(119),
                times
                    .iter()
                    .filter(|row| row[i].as_micros() > 16667)
                    .count()
            );
        }
        assert!(t.jobs.try_recv().is_err());
    }
}

#[test]
fn cached_frames_match_direct_render_pixel_for_pixel() {
    let mut t = connected();
    let mut direct = EguiSoftwareRender::new(ColorFieldOrder::Bgra).with_caching(false);
    let mut cached = desktop::Painter::default();
    let mut pixels = Vec::new();
    for tick in 0..28 {
        t.app.page = match tick {
            0..=4 | 25.. => Page::Home,
            5..=18 => Page::Studio,
            _ => Page::Device(Device::Keyboard),
        };
        t.app.motion.effect = Movement::Rainbow;
        if tick == 12 {
            t.app.notice = Some(Ok("Éclairage".into()));
        }
        let [w, h] = if tick < 15 { [960, 635] } else { [1070, 710] };
        let out = frame(&mut t, [w, h], tick);
        let scale = out.pixels_per_point;
        if tick == 20 {
            cached.suspend(&out.textures_delta, scale);
            direct.render_to_canvas(1, 1, &[], &out.textures_delta, scale);
            continue;
        }
        let jobs = t.ctx.tessellate(out.shapes, scale);
        let mut expected = vec![0_u32; w * h];
        direct.render(
            &mut BufferMutRef::new(bytemuck::cast_slice_mut(&mut expected), w, h),
            &jobs,
            &out.textures_delta,
            scale,
        );
        pixels.resize(w * h, 0);
        let age = u8::from(!matches!(tick, 0 | 4 | 11 | 15 | 21));
        if age == 0 {
            pixels.fill(0x12345678);
        }
        cached.paint(&mut pixels, [w, h], age, jobs, &out.textures_delta, scale);
        assert!(pixels == expected, "different pixels at frame {tick}");
    }
    assert!(t.jobs.try_recv().is_err());
}
