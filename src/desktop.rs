//! One native Windows viewport, painted directly into a software bitmap on demand.
use crate::{Control, studio_ui::keyboard_preview::KeyboardPreview, theme};
use egui::{Context, ViewportBuilder, ViewportCommand, ViewportEvent, ViewportId};
mod paint;
pub(crate) use paint::Painter;
use std::{error::Error, num::NonZeroU32, rc::Rc, time::Instant};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalPosition,
    event::{DeviceEvent, DeviceId, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, OwnedDisplayHandle},
    platform::windows::{Color, DeviceIdExtWindows, WindowAttributesExtWindows},
    window::{Window, WindowId},
};

type AppResult<T = ()> = Result<T, Box<dyn Error>>;

pub fn run(preview: bool) -> AppResult {
    let event_loop = EventLoop::<Instant>::with_user_event().build()?;
    let proxy = event_loop.create_proxy();
    let ctx = Context::default();
    ctx.set_request_repaint_callback(move |req| {
        if let Some(when) = Instant::now().checked_add(req.delay) {
            let _ = proxy.send_event(when);
        }
    });
    let mut desktop = Desktop {
        preview,
        view: None,
        ctx,
        display: softbuffer::Context::new(event_loop.owned_display_handle())?,
        deadline: None,
        error: None,
    };
    event_loop.run_app(&mut desktop)?;
    desktop.error.map_or(Ok(()), Err)
}

struct Desktop {
    preview: bool,
    view: Option<View>,
    ctx: Context,
    display: softbuffer::Context<OwnedDisplayHandle>,
    deadline: Option<Instant>,
    error: Option<Box<dyn Error>>,
}

// Preview has no Control, worker, hotkeys, tray callbacks, or profile store.
enum Workspace {
    Session(Box<Control>),
    Preview(Box<KeyboardPreview>),
}

struct View {
    pilot: crate::rustpilot::Server,
    workspace: Workspace,
    input: egui_winit::State,
    surface: softbuffer::Surface<OwnedDisplayHandle, Rc<Window>>,
    window: Rc<Window>,
    renderer: Painter,
    closing: bool,
    next_wake_check: Instant,
}

impl Desktop {
    fn open(&mut self, events: &ActiveEventLoop) -> AppResult {
        let mut size = [1240.0_f32, 800.0];
        if let Some(monitor) = events.primary_monitor() {
            let area = monitor.size().to_logical::<f32>(monitor.scale_factor());
            size[0] = (area.width - 32.).clamp(960., 1240.);
            size[1] = (area.height - 98.).clamp(635., 800.);
        }
        let builder = ViewportBuilder::default()
            .with_title(if self.preview {
                concat!(
                    "RustSynapse ",
                    env!("CARGO_PKG_VERSION"),
                    " · Aperçu AZERTY"
                )
            } else {
                "RustSynapse"
            })
            .with_inner_size(size)
            .with_min_inner_size([960., 635.])
            .with_icon(crate::icon::data(64));
        // Both the main window and the AZERTY preview own their title bar colors.
        let native = |c: egui::Color32| Color::from_rgb(c.r(), c.g(), c.b());
        let attributes = egui_winit::create_winit_window_attributes(&self.ctx, builder.clone())
            .with_theme(Some(winit::window::Theme::Dark))
            .with_title_background_color(Some(native(theme::BG)))
            .with_title_text_color(native(theme::TEXT))
            .with_border_color(Some(native(theme::LINE)));
        let window = Rc::new(events.create_window(attributes)?);
        egui_winit::apply_viewport_builder_to_window(&self.ctx, &window, &builder);
        if let Some(monitor) = window.current_monitor() {
            let origin = monitor.position();
            let area = monitor.size();
            let size = window.outer_size();
            window.set_outer_position(PhysicalPosition::new(
                origin.x + (area.width.saturating_sub(size.width) / 2) as i32,
                origin.y + (area.height.saturating_sub(size.height) / 2) as i32,
            ));
        }
        let surface = softbuffer::Surface::new(&self.display, window.clone())?;
        let input = egui_winit::State::new(
            self.ctx.clone(),
            ViewportId::ROOT,
            window.as_ref(),
            Some(window.scale_factor() as f32),
            window.theme(),
            None,
        );
        window.request_redraw();
        self.view = Some(View {
            pilot: {
                let ctx = self.ctx.clone();
                let channel = if self.preview {
                    "rustsynapse-preview"
                } else {
                    "rustsynapse"
                };
                crate::rustpilot::start(channel, move || ctx.request_repaint())
            },
            workspace: if self.preview {
                theme::setup(&self.ctx);
                Workspace::Preview(Box::default())
            } else {
                Workspace::Session(Box::new(Control::new(&self.ctx)))
            },
            input,
            surface,
            window,
            renderer: Painter::default(),
            closing: false,
            next_wake_check: Instant::now(),
        });
        Ok(())
    }

    fn redraw(&mut self, events: &ActiveEventLoop) {
        self.deadline = None;
        if let Some(view) = &mut self.view
            && let Err(err) = view.frame(&self.ctx, events)
        {
            self.error = Some(err);
            events.exit();
        }
    }
}

impl ApplicationHandler<Instant> for Desktop {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.view.is_none()
            && let Err(err) = self.open(events)
        {
            self.error = Some(err);
            events.exit();
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, when: Instant) {
        self.deadline = Some(self.deadline.map_or(when, |old| old.min(when)));
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        events.set_control_flow(ControlFlow::Wait);
        let (Some(when), Some(view)) = (self.deadline, &self.view) else {
            return;
        };
        if when > Instant::now() {
            events.set_control_flow(ControlFlow::WaitUntil(when));
        } else if view.background() {
            // Windows need not deliver WM_PAINT to a hidden window. Still
            // consume tray commands and worker results without drawing pixels.
            self.redraw(events);
        } else {
            self.deadline = None;
            view.window.request_redraw();
        }
    }

    // winit registers DeviceEvents::WhenFocused. Never request background input.
    fn device_event(&mut self, _events: &ActiveEventLoop, device: DeviceId, event: DeviceEvent) {
        use crate::lab::source::{TestControl, product};
        let Some(view) = self.view.as_mut() else {
            return;
        };
        let Workspace::Session(control) = &mut view.workspace else {
            return;
        };
        if matches!(event, DeviceEvent::Removed) {
            control.measurement.disconnected(device);
        }
        if control.trial.active() {
            if view.window.has_focus() {
                control.trial.signal(
                    || device.persistent_identifier().as_deref().and_then(product),
                    &event,
                );
            }
            return;
        }
        if control.measurement.collecting()
            && let DeviceEvent::MouseMotion { delta } = &event
            && view.window.has_focus()
        {
            control.measurement.motion(
                device,
                || device.persistent_identifier().as_deref().and_then(product),
                *delta,
            );
        }
        let signal = (control.page == crate::Page::Lab
            && control.dialog.is_none()
            && control.lab.accepts_input())
        .then(|| TestControl::from_event(&event))
        .flatten();
        let wake = matches!(
            event,
            DeviceEvent::MouseMotion { .. }
                | DeviceEvent::Button { .. }
                | DeviceEvent::MouseWheel { .. }
        ) && !control.waiting
            && !control.streaming
            && Instant::now() >= view.next_wake_check
            && control
                .state
                .as_ref()
                .is_some_and(|s| s.sleeping_receiver());
        if (signal.is_none() && !wake) || !view.window.has_focus() {
            return;
        }
        let source = device.persistent_identifier();
        if let Some(button) = signal {
            control.lab.signal = Some(button.identify(source.as_deref()));
            view.window.request_redraw();
        }
        // A sleeping receiver remains listed by Windows. Refresh immediately
        // on its first movement, with a throttle even for unrelated mice.
        if wake {
            view.next_wake_check = Instant::now() + std::time::Duration::from_secs(2);
            if source.as_deref().and_then(product) == Some(0x007d) {
                control.waiting = control.send(crate::Job::Scan);
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(view) = self.view.as_mut() else {
            return;
        };
        if view.window.id() != id || events.exiting() {
            return;
        }
        if matches!(
            event,
            WindowEvent::Focused(false) | WindowEvent::CloseRequested
        ) && let Workspace::Session(control) = &mut view.workspace
        {
            control.measurement.lost_focus();
        }
        match event {
            WindowEvent::Destroyed => events.exit(),
            WindowEvent::CloseRequested => {
                // Only a native close can hide the session. Explicit Quit,
                // updates and preview closures keep their normal exit path.
                // An onboard test must handle Close and restore the device.
                if let Workspace::Session(control) = &view.workspace
                    && !view.closing
                    && !control.exiting
                    && !control.trial.active()
                    && control
                        .window_preferences
                        .hide_on_close(control.tray.as_ref().is_some_and(crate::tray::available))
                {
                    if view.window.is_visible() == Some(true) {
                        // A second launch may have restored this HWND outside winit.
                        view.window.set_visible(true);
                        view.window.set_visible(false);
                        self.deadline = Some(Instant::now());
                    }
                    return;
                }
                view.closing = true;
                self.redraw(events);
            }
            WindowEvent::RedrawRequested => self.redraw(events),
            _ => {
                if view.input.on_window_event(&view.window, &event).repaint {
                    if view.background() {
                        self.deadline = Some(Instant::now());
                    } else {
                        view.window.request_redraw();
                    }
                }
            }
        }
    }
}

impl View {
    fn background(&self) -> bool {
        self.window.is_visible() == Some(false) || self.window.is_minimized() == Some(true)
    }

    fn frame(&mut self, ctx: &Context, events: &ActiveEventLoop) -> AppResult {
        let mut raw = self.input.take_egui_input(&self.window);
        let info = raw.viewports.entry(ViewportId::ROOT).or_default();
        egui_winit::update_viewport_info(info, ctx, &self.window, ctx.cumulative_frame_nr() == 0);
        // A window hidden in the tray is not necessarily minimized by Windows.
        let background = self.background();
        if background {
            info.minimized = Some(true);
        }
        let requested = std::mem::take(&mut self.closing);
        if requested {
            info.events.push(ViewportEvent::Close);
        }
        let output = ctx.run_ui(raw, |ui| match &mut self.workspace {
            Workspace::Session(control) => {
                self.pilot
                    .poll(|action, args| control.pilot(ctx, action, args));
                control.ui(ui);
                control.check_measurement_context();
            }
            Workspace::Preview(preview) => {
                self.pilot.poll(|action, args| {
                    preview.status(
                        action,
                        args,
                        self.window.is_visible() == Some(true)
                            && self.window.is_minimized() != Some(true),
                        self.window.has_focus(),
                    )
                });
                if !background {
                    preview.ui(ui);
                }
            }
        });
        self.input
            .handle_platform_output(&self.window, output.platform_output);

        // Both the title bar and a Close command (tray, confirmation button)
        // must pass through the same unsaved-changes check before exiting.
        let commands = &output.viewport_output[&ViewportId::ROOT].commands;
        let cancelled = commands.contains(&ViewportCommand::CancelClose);
        if requested && !cancelled {
            events.exit();
            return Ok(());
        }
        for command in commands {
            match command {
                ViewportCommand::Close if !cancelled => {
                    self.closing = true;
                    ctx.request_repaint();
                }
                ViewportCommand::Visible(value) => self.window.set_visible(*value),
                ViewportCommand::Minimized(value) => self.window.set_minimized(*value),
                ViewportCommand::Focus => self.window.focus_window(),
                _ => {}
            }
        }
        if requested && cancelled && self.background() {
            self.window.set_visible(true);
            self.window.set_minimized(false);
            self.window.focus_window();
        }

        let size = self.window.inner_size();
        let ppp = output.pixels_per_point;
        let hidden = self.background();
        if background && !hidden {
            // A tray command just restored us. Layout was skipped for this
            // frame, so wait for fresh viewport input before presenting.
            self.window.request_redraw();
        }
        if size.width == 0 || size.height == 0 || background || hidden {
            // Release the full-size GDI bitmap but retain egui's font atlas
            // and keep applying incremental texture updates while minimized.
            self.surface.resize(NonZeroU32::MIN, NonZeroU32::MIN)?;
            self.renderer.suspend(&output.textures_delta, ppp);
            return Ok(());
        }
        self.surface
            .resize(size.width.try_into()?, size.height.try_into()?)?;
        let shapes = ctx.tessellate(output.shapes, ppp);
        let mut buffer = self.surface.buffer_mut()?;
        let age = buffer.age();
        self.renderer.paint(
            &mut buffer,
            [size.width as usize, size.height as usize],
            age,
            shapes,
            &output.textures_delta,
            ppp,
        );
        buffer.present()?;
        if let Workspace::Preview(preview) = &mut self.workspace {
            preview.mark_presented();
        }
        Ok(())
    }
}
