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
        ("profiles", Page::Profiles, Movement::Still),
        ("studio", Page::Studio, Movement::Rainbow),
        ("keyboard", Page::Device(Device::Keyboard), Movement::Still),
    ] {
        let mut t = connected();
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
