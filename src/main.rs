#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clock;
mod icons;
mod layout;
mod model;
mod native;
mod panel;
mod pins;
mod strip;
#[cfg(test)]
mod tests;

use clock::Clock;
use icons::Icons;
use layout::{Bounds, Display};
use model::{Action, Group, Settings};
use native::{Desktop, Watcher};
use panel::{Page, Panel};
use pins::{Job, Outcome, Pending};
use pulse_ui::{Palette, Shell, eframe, egui::*};
use std::time::{Duration, Instant};

fn main() {
    pulse_ui::run("Bar", Bar::new);
}

#[derive(Default)]
enum Event {
    #[default]
    None,
    Toggle(Page),
    Act(Action),
    Move(usize, usize),
    Start(Job),
    Close,
    Exit,
}

#[derive(Clone, Copy)]
struct View<'a> {
    t: Palette,
    mark: &'a TextureHandle,
    icons: Option<&'a Icons>,
    groups: &'a [Group],
    desktop: &'a Desktop,
    clock: &'a Clock,
    warning: Option<&'a str>,
    busy: bool,
}

impl View<'_> {
    fn image(self, painter: &Painter, texture: &TextureHandle, rect: Rect) {
        painter.image(
            texture.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
    }

    fn icon(self, painter: &Painter, group: &Group, rect: Rect) {
        if let Some(texture) = self.icons.and_then(|icons| icons.get(&group.key)) {
            self.image(painter, texture, rect);
        } else {
            let first = group.name.chars().next().unwrap_or('?');
            let ink = self.t.series[first as usize % self.t.series.len()];
            painter.rect_filled(rect, 6, self.t.panel.lerp_to_gamma(ink, 0.18));
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                first.to_uppercase().to_string(),
                pulse_ui::bold(rect.height() * 0.62),
                ink,
            );
        }
    }
}

struct Bar {
    shell: Shell,
    hwnd: isize,
    settings: Settings,
    load_error: Option<String>,
    save_error: Option<String>,
    desktop_error: Option<String>,
    setup_error: Option<String>,
    watcher: Option<Watcher>,
    desktop: Desktop,
    groups: Vec<Group>,
    mark: TextureHandle,
    icons: Option<Icons>,
    panel: Panel,
    hover: strip::Hover,
    last_use: Instant,
    pending: Option<Pending>,
}

impl Bar {
    fn new(cc: &eframe::CreationContext<'_>, shell: Shell) -> Self {
        let ctx = &cc.egui_ctx;
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let (settings, load_error) = match Settings::load(&shell.dir.join("settings.json")) {
            Ok(settings) => (settings, None),
            Err(error) => (
                Settings::default(),
                Some(format!(
                    "{error:#}. Changes are session-only. Repair or rename settings.json, then restart Bar."
                )),
            ),
        };
        let icon = pulse_ui::app_icon("Bar");
        let mark = ctx.load_texture(
            "Bar",
            ColorImage::from_rgba_unmultiplied([64, 64], &icon.rgba),
            TextureOptions::LINEAR,
        );
        let mut setup_error = None;
        let watcher = Watcher::start(ctx)
            .map_err(|e| {
                setup_error = Some(format!("Cannot monitor open windows: {e}"));
            })
            .ok();
        let icons = Icons::start(ctx)
            .map_err(|e| {
                setup_error = Some(format!("Cannot read app icons: {e}"));
            })
            .ok();
        let mut bar = Self {
            shell,
            hwnd: pulse_ui::native::window(cc),
            settings,
            load_error,
            save_error: None,
            setup_error,
            desktop_error: None,
            desktop: Desktop {
                displays: native::displays().unwrap_or_default(),
                ..Desktop::default()
            },
            watcher,
            groups: Vec::new(),
            mark,
            icons,
            panel: Panel::default(),
            hover: strip::Hover::default(),
            last_use: Instant::now(),
            pending: None,
        };
        bar.theme(ctx);
        bar.regroup();
        bar
    }

    fn theme(&mut self, ctx: &Context) {
        let mut t = Palette::new(self.settings.light, "Bar");
        t.accent = t.series[self.settings.accent];
        t.hover = t.panel.lerp_to_gamma(t.accent, 0.14);
        t.apply(ctx, self.settings.light);
        self.shell.t = t;
    }

    fn regroup(&mut self) {
        let here = layout::selected(&self.desktop.displays, &self.settings)
            .map(|d| d.id.as_str())
            .unwrap_or_default();
        self.groups = model::groups(&self.settings, &self.desktop.windows, here, &self.groups);
        if let Some(icons) = &mut self.icons {
            icons.sync(&self.groups, &self.settings);
        }
    }

    fn receive(&mut self, ctx: &Context) {
        if let Some(update) = self.watcher.as_ref().and_then(|w| w.latest.take()) {
            match update {
                Ok(desktop) => {
                    self.desktop = desktop;
                    self.desktop_error = None;
                    self.regroup();
                }
                Err(e) => {
                    self.desktop_error = Some(e);
                    self.desktop.fullscreen = None;
                }
            }
        }
        if let Some(icons) = &mut self.icons {
            icons.receive(ctx);
        }
        if let Some(result) = self.pending.as_ref().and_then(|job| job.take()) {
            self.pending = None;
            match result {
                Ok(Outcome::Preview(pin)) => self.panel.review(pin),
                Ok(Outcome::Cancelled) => self.panel.refocus(),
                Ok(Outcome::Opened) => self.panel.close(),
                Err(error) => self.panel.error(format!("{error:#}")),
            }
            if let Some(watcher) = &self.watcher {
                watcher.refresh();
            }
        }
    }

    fn handle(&mut self, ctx: &Context, event: Event, anchor: f32) {
        if matches!(event, Event::None) || self.pending.is_some() {
            return;
        }
        self.last_use = Instant::now();
        ctx.request_repaint();
        match event {
            Event::Toggle(page) => self.panel.toggle(page, anchor),
            Event::Act(Action::Details(key)) => self.panel.toggle(Page::Windows(Some(key)), anchor),
            Event::Act(Action::Launch(i)) => {
                self.start(ctx, Job::Launch(self.settings.pins[i].path.clone()));
            }
            Event::Act(Action::Window(id, intent)) => {
                match native::act(id, intent) {
                    Ok(()) => self.panel.close(),
                    Err(e) => {
                        if !self.panel.open {
                            self.panel.toggle(Page::Windows(None), anchor);
                        }
                        self.panel.error(format!("{e:#}"));
                    }
                }
                if let Some(watcher) = &self.watcher {
                    watcher.refresh();
                }
            }
            Event::Move(from, to) => self.settings.move_pin(from, to),
            Event::Start(job) => self.start(ctx, job),
            Event::Close => self.panel.close(),
            Event::Exit => ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close),
            Event::None => {}
        }
    }

    fn start(&mut self, ctx: &Context, job: Job) {
        match job.start(ctx, self.hwnd) {
            Ok(pending) => self.pending = Some(pending),
            Err(error) => self
                .panel
                .error(format!("Cannot start this action: {error:#}")),
        }
    }

    fn changed(&mut self, ctx: &Context, before: Settings) {
        if before == self.settings {
            return;
        }
        if before.light != self.settings.light || before.accent != self.settings.accent {
            self.theme(ctx);
        }
        self.regroup();
        if self.load_error.is_none() {
            self.save_error = self
                .settings
                .save(&self.shell.dir.join("settings.json"))
                .err()
                .map(|e| format!("Changes aren’t saved: {e:#}"));
        }
        ctx.request_repaint();
    }

    fn retracted(&mut self, ctx: &Context) -> bool {
        let engaged = self.panel.open
            || self.pending.is_some()
            || ctx.input(|i| {
                i.pointer.latest_pos().is_some()
                    || i.pointer.any_down()
                    || !i.raw.hovered_files.is_empty()
            });
        if !self.settings.retract || engaged {
            self.last_use = Instant::now();
            return false;
        }
        let delay = Duration::from_millis(1000).saturating_sub(self.last_use.elapsed());
        if !delay.is_zero() {
            ctx.request_repaint_after(delay);
        }
        delay.is_zero()
    }
}

impl eframe::App for Bar {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.receive(ctx);
        let before = self.settings.clone();
        let Some(display) = layout::selected(&self.desktop.displays, &self.settings) else {
            CentralPanel::default().show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Exit Bar").clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                    ui.label("Looking for an available display…");
                });
            });
            return;
        };
        let display = display.clone();
        let fullscreen = self
            .desktop
            .fullscreen
            .is_some_and(|b| b.covers(display.bounds));
        if fullscreen {
            self.panel.close();
        }
        let retracted = self.retracted(ctx);
        let bar = display.bar(&self.settings, self.groups.len(), retracted);
        let placement_error = native::place_strip(self.hwnd, bar, fullscreen)
            .err()
            .map(|e| format!("Cannot position the bar: {e:#}"));
        let clock = Clock::now();
        let view = View {
            t: self.shell.t,
            mark: &self.mark,
            icons: self.icons.as_ref(),
            groups: &self.groups,
            desktop: &self.desktop,
            clock: &clock,
            warning: self
                .load_error
                .as_ref()
                .or(self.save_error.as_ref())
                .or(self.setup_error.as_ref())
                .or(self.desktop_error.as_ref())
                .or(placement_error.as_ref())
                .map(String::as_str),
            busy: self.pending.is_some(),
        };
        let mut output = strip::render(ctx, view, &self.settings, retracted);
        let dropped = pulse_ui::dropped(ctx);
        if !dropped.is_empty() && !view.busy {
            output.event = self.panel.dropped(&dropped);
        }
        if self.panel.open {
            let event = self
                .panel
                .render(ctx, view, &mut self.settings, &display, bar);
            if matches!(output.event, Event::None) {
                output.event = event;
                output.anchor = self.panel.anchor;
            }
        }
        let hint = if self.panel.open || fullscreen || view.busy {
            None
        } else {
            output.hint
        };
        self.hover
            .show(ctx, view, hint, self.settings.edge, &display, bar);
        self.handle(ctx, output.event, output.anchor);
        self.changed(ctx, before);
        // Keep the clock current even when the window list is unchanged.
        ctx.request_repaint_after(clock.until_next_second());
    }
}

fn popup_builder(display: &Display, target: Bounds) -> ViewportBuilder {
    let scale = display.scale();
    ViewportBuilder::default()
        .with_title("Rusty Bar")
        .with_decorations(false)
        .with_always_on_top()
        .with_resizable(false)
        .with_minimize_button(false)
        .with_maximize_button(false)
        .with_taskbar(false)
        .with_position([target.x as f32 / scale, target.y as f32 / scale])
        .with_inner_size([target.w as f32 / scale, target.h as f32 / scale])
}

// Windows may initially assign a popup the primary display's scale. Reconcile
// positions with the actual viewport scale after crossing a DPI boundary.
fn align_popup(ctx: &Context, target: Bounds) {
    let scale = ctx.pixels_per_point();
    if let Some(actual) = ctx.input(|i| i.viewport().outer_rect) {
        let origin = pos2(target.x as f32, target.y as f32) / scale;
        if actual.min.distance(origin) * scale > 1.5 {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(origin));
        }
        let size = vec2(target.w as f32, target.h as f32) / scale;
        if (actual.size() - size).length() * scale > 1.5 {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
        }
    }
}
