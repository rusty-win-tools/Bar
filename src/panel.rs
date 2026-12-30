mod profiles;

use crate::{
    Event, View, align_popup,
    layout::{Bounds, Display},
    model::{self, Action, Appearance, Edge, Intent, Key as AppKey, Pin, Settings, Size},
    pins::{Folder, Job},
    popup_builder,
};
use pulse_ui::{Palette, bold, egui::*, glyph_button, primary, section, small};
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Page {
    Windows(Option<AppKey>),
    Pins,
    #[default]
    Quick,
    Profiles,
    Settings,
    Exit,
}

#[derive(Default)]
pub struct Panel {
    pub open: bool,
    pub anchor: f32,
    page: Page,
    focus: bool,
    had_focus: bool,
    focus_search: bool,
    query: String,
    selected: usize,
    preview: Option<Pin>,
    remove: Option<AppKey>,
    profiles: profiles::Profiles,
    problem: Option<String>,
}

impl Panel {
    pub fn close(&mut self) {
        *self = Self::default();
    }

    pub fn toggle(&mut self, page: Page, anchor: f32) {
        if self.open && self.page == page && self.preview.is_none() && self.remove.is_none() {
            self.close();
        } else {
            self.goto(page);
            self.anchor = anchor;
            self.refocus();
        }
    }

    fn goto(&mut self, page: Page) {
        self.focus_search = matches!(page, Page::Windows(_));
        self.query.clear();
        self.selected = 0;
        self.preview = None;
        self.remove = None;
        self.profiles = profiles::Profiles::default();
        self.problem = None;
        self.page = page;
    }

    pub fn refocus(&mut self) {
        self.open = true;
        self.focus = true;
        self.had_focus = false;
    }

    pub fn review(&mut self, pin: Pin) {
        self.goto(Page::Pins);
        self.preview = Some(pin);
        self.refocus();
    }

    pub fn error(&mut self, error: String) {
        if !self.open {
            self.goto(Page::Pins);
            self.anchor = 0.5;
        }
        self.problem = Some(error);
        self.refocus();
    }

    pub fn dropped(&mut self, paths: &[PathBuf]) -> Event {
        self.goto(Page::Pins);
        self.anchor = 0.5;
        self.refocus();
        match paths {
            [path] => Event::Start(Job::Inspect(path.clone())),
            _ => {
                self.problem = Some("Drop one trusted .exe or .lnk at a time.".into());
                Event::None
            }
        }
    }

    pub fn render(
        &mut self,
        ctx: &Context,
        view: View<'_>,
        settings: &mut Settings,
        display: &Display,
        bar: Bounds,
    ) -> Event {
        let target = display.popup(settings.edge, bar, self.anchor, [462., 550.]);
        let builder = popup_builder(display, target)
            .with_active(true)
            .with_drag_and_drop(true);
        ctx.show_viewport_immediate(ViewportId::from_hash_of("panel"), builder, |ctx, _| {
            align_popup(ctx, target);
            if self.focus {
                ctx.send_viewport_cmd(ViewportCommand::Focus);
                self.focus = false;
            }
            let (focused, close) = ctx.input(|i| {
                (
                    i.viewport().focused.unwrap_or(i.focused),
                    i.viewport().close_requested(),
                )
            });
            if !view.busy && (close || self.had_focus && !focused) {
                return Event::Close;
            }
            self.had_focus |= focused;
            if !view.busy {
                let paths = pulse_ui::dropped(ctx);
                if !paths.is_empty() {
                    return self.dropped(&paths);
                }
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                    if !self.query.is_empty() {
                        self.query.clear();
                        self.selected = 0;
                        self.focus_search = true;
                    } else if self.page != Page::Profiles || !self.profiles.back() {
                        return Event::Close;
                    }
                }
                for (key, page) in [
                    (Key::F, Page::Windows(None)),
                    (Key::P, Page::Pins),
                    (Key::K, Page::Quick),
                    (Key::L, Page::Profiles),
                    (Key::Comma, Page::Settings),
                ] {
                    if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, key)) {
                        self.goto(page);
                    }
                }
            }
            self.contents(ctx, view, settings)
        })
    }

    fn contents(&mut self, ctx: &Context, view: View<'_>, settings: &mut Settings) -> Event {
        let t = view.t;
        let mut event = Event::None;
        CentralPanel::default()
            .frame(
                Frame::NONE
                    .fill(t.base)
                    .stroke(Stroke::new(1_f32, t.line))
                    .inner_margin(14),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = vec2(6., 7.);
                ui.spacing_mut().button_padding = vec2(9., 5.);
                ui.horizontal(|ui| {
                    let (mark, _) = ui.allocate_exact_size(Vec2::splat(31.), Sense::hover());
                    view.image(ui.painter(), view.mark, mark);
                    ui.label(section("Rusty Bar"));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if glyph_button(ui, "\u{e711}", "Dismiss  ·  Esc").clicked() {
                            event = Event::Close;
                        }
                        if !view.busy
                            && ui.available_width() > 90.
                            && ui.button(RichText::new("Exit Bar").color(t.sub)).clicked()
                        {
                            self.goto(Page::Exit);
                        }
                    });
                });
                if view.busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Waiting for Windows…");
                    });
                    return;
                }
                ui.horizontal_wrapped(|ui| {
                    for (label, page, key) in [
                        ("Windows", Page::Windows(None), "Ctrl+F"),
                        ("Pins", Page::Pins, "Ctrl+P"),
                        ("Quick", Page::Quick, "Ctrl+K"),
                        ("Profiles", Page::Profiles, "Ctrl+L"),
                        ("Settings", Page::Settings, "Ctrl+,"),
                    ] {
                        let active = self.page == page
                            || matches!((&self.page, &page), (Page::Windows(_), Page::Windows(_)));
                        if ui
                            .selectable_label(active, label)
                            .on_hover_text(key)
                            .clicked()
                        {
                            self.goto(page);
                        }
                    }
                });
                ui.separator();
                if let Some(warning) = view.warning {
                    ui.add(Label::new(RichText::new(warning).color(t.warning).size(13.)).wrap());
                }
                if let Some(problem) = &self.problem {
                    let mut clear = false;
                    ui.horizontal(|ui| {
                        clear = ui.small_button("OK").clicked();
                        ui.add(Label::new(RichText::new(problem).color(t.danger)).wrap());
                    });
                    if clear {
                        self.problem = None;
                    }
                }
                if matches!(event, Event::Close) {
                    return;
                }
                if let Page::Windows(key) = self.page.clone() {
                    event = self.windows(ui, view, key);
                } else if self.page == Page::Profiles {
                    match self.profiles.show(ui, view, settings) {
                        Ok(action) => event = action,
                        Err(e) => self.problem = Some(e.to_string()),
                    }
                } else {
                    ScrollArea::vertical()
                        .id_salt(("page", std::mem::discriminant(&self.page)))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            event = match self.page {
                                Page::Pins => self.pins(ui, view, settings),
                                Page::Quick => quick(ui, view, settings),
                                Page::Settings => preferences(ui, view, settings),
                                Page::Exit => exit(ui, t),
                                Page::Windows(_) | Page::Profiles => unreachable!(),
                            };
                        });
                }
            });
        event
    }

    fn windows(&mut self, ui: &mut Ui, view: View<'_>, filter: Option<AppKey>) -> Event {
        let t = view.t;
        let mut event = Event::None;
        if let Some(key) = &filter {
            let group = view.groups.iter().find(|g| g.key == *key);
            ui.horizontal(|ui| {
                if glyph_button(ui, "\u{e72b}", "All windows").clicked() {
                    self.goto(Page::Windows(None));
                }
                if let Some(g) = group {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(i) = g.pin {
                            if ui.button("Open new").clicked() {
                                event = Event::Act(Action::Launch(i));
                            }
                            if ui.button("Unpin").clicked() {
                                self.goto(Page::Pins);
                                self.remove = Some(g.key.clone());
                            }
                        } else if matches!(g.key, AppKey::App(_))
                            && let Some(path) = g.windows.first().and_then(|w| w.path.as_ref())
                            && ui.button("Pin app").clicked()
                        {
                            event = Event::Start(Job::Inspect(path.clone()));
                        }
                        ui.add(Label::new(section(&g.name)).truncate());
                    });
                } else {
                    ui.label("No windows left in this group");
                }
            });
        }
        let id = Id::new("find a window");
        if self.focus_search {
            ui.memory_mut(|m| m.request_focus(id));
            self.focus_search = false;
        }
        let focus = ui.memory(|m| m.has_focus(id));
        let (next, prev, enter) = if focus {
            ui.input_mut(|i| {
                (
                    i.consume_key(Modifiers::NONE, Key::ArrowDown),
                    i.consume_key(Modifiers::NONE, Key::ArrowUp),
                    i.consume_key(Modifiers::NONE, Key::Enter),
                )
            })
        } else {
            (false, false, false)
        };
        if next || prev {
            // Egui also schedules spatial focus navigation before the first
            // frame in which the text edit can lock its arrow keys.
            ui.memory_mut(|m| m.move_focus(FocusDirection::None));
        }
        let search = ui.add(
            TextEdit::singleline(&mut self.query)
                .id(id)
                .char_limit(256)
                .hint_text("Find a title or app…")
                .margin(Margin::symmetric(11, 7))
                .desired_width(f32::INFINITY),
        );
        if search.changed() {
            self.selected = 0;
        }
        let hits = model::search(view.groups, filter.as_ref(), &self.query);
        if hits.is_empty() {
            let empty = view.groups.is_empty();
            ui.label(if empty {
                "No open windows or pins on this bar."
            } else {
                "No matching windows or pins."
            });
            if ui
                .button(if empty {
                    "Pin an app"
                } else {
                    "Show all windows"
                })
                .clicked()
            {
                self.goto(if empty {
                    Page::Pins
                } else {
                    Page::Windows(None)
                });
            }
            return event;
        }
        self.selected = self.selected.min(hits.len() - 1);
        if next {
            self.selected = (self.selected + 1) % hits.len();
        } else if prev {
            self.selected = (self.selected + hits.len() - 1) % hits.len();
        }
        if enter {
            return Event::Act(hits[self.selected].action(view.groups));
        }
        ui.label(small(
            t,
            format!(
                "{} results   ·   ↑ ↓ to choose   ·   Enter to open",
                hits.len()
            ),
        ));
        let details = filter.is_some();
        ScrollArea::vertical()
            .id_salt(("results", filter))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (i, hit) in hits.iter().copied().enumerate() {
                    let g = &view.groups[hit.group];
                    let window = hit.window.map(|index| &g.windows[index]);
                    let selected = search.has_focus() && i == self.selected;
                    ui.push_id((&g.key, window.map(|w| w.id)), |ui| {
                        ui.horizontal(|ui| {
                            let (title, detail) = if let Some(w) = window {
                                let status = if w.minimized {
                                    "Minimized"
                                } else if w.active {
                                    "Active"
                                } else {
                                    "Open"
                                };
                                let display = w.display.trim_start_matches(r"\\.\DISPLAY");
                                (
                                    w.title.as_str(),
                                    format!("{}  ·  Display {display}  ·  {status}", g.name),
                                )
                            } else {
                                (g.name.as_str(), "Pinned app  ·  Click to launch".into())
                            };
                            let can_minimize = window.is_some_and(|w| !w.minimized);
                            let space = if details {
                                if can_minimize { 42. } else { 0. }
                            } else if can_minimize {
                                84.
                            } else {
                                42.
                            };
                            let response =
                                entry(ui, view, hit.group, title, &detail, space, selected);
                            if response.clicked() {
                                event = Event::Act(hit.action(view.groups));
                            }
                            if selected && (next || prev || search.changed()) {
                                response.scroll_to_me(None);
                            }
                            if let Some(w) = window
                                && can_minimize
                                && glyph_button(ui, "\u{e921}", "Minimize this window").clicked()
                            {
                                event = Event::Act(Action::Window(w.id, Intent::Minimize));
                            }
                            if !details
                                && (glyph_button(ui, "\u{e712}", "App and pin options").clicked()
                                    || response.secondary_clicked())
                            {
                                self.goto(Page::Windows(Some(g.key.clone())));
                            }
                        });
                    });
                }
            });
        event
    }

    fn pins(&mut self, ui: &mut Ui, view: View<'_>, settings: &mut Settings) -> Event {
        let t = view.t;
        if let Some(pin) = self.preview.as_mut() {
            ui.label(section("Review this pin"));
            ui.label(small(t, "Name on the bar"));
            ui.add(
                TextEdit::singleline(&mut pin.name)
                    .char_limit(120)
                    .desired_width(f32::INFINITY),
            );
            ui.label(small(t, "Application to launch"));
            ui.add(
                Label::new(pin.path.display().to_string())
                    .wrap()
                    .selectable(true),
            );
            ui.label("Only pin applications you trust. Bar saves this executable, not a shortcut or command line.");
            let confirm = ui
                .horizontal(|ui| {
                    let add = primary(ui, t, "Pin app").clicked();
                    let cancel = ui.button("Cancel").clicked();
                    (add, cancel)
                })
                .inner;
            if confirm.0 {
                pin.name = pin.name.trim().to_owned();
                match settings.add(pin.clone()) {
                    Ok(()) => self.goto(Page::Pins),
                    Err(e) => self.problem = Some(e.to_string()),
                }
            } else if confirm.1 {
                self.goto(Page::Pins);
            }
            return Event::None;
        }
        if let Some(key) = self.remove.as_ref() {
            if let Some(index) = view
                .groups
                .iter()
                .find(|g| g.key == *key)
                .and_then(|g| g.pin)
                && let Some(pin) = settings.pins.get(index)
            {
                ui.label(section(format!("Unpin {}?", pin.name)));
                ui.add(Label::new(small(t, pin.path.display().to_string())).wrap());
                ui.label("This only removes the button from Bar. Your files and running windows won’t change.");
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        self.remove = None;
                    }
                    if ui.button(RichText::new("Unpin").color(t.danger)).clicked() {
                        settings.pins.remove(index);
                        self.remove = None;
                    }
                });
            } else {
                self.remove = None;
            }
            return Event::None;
        }
        let mut event = Event::None;
        ui.horizontal_wrapped(|ui| {
            if primary(ui, t, "Choose app…").clicked() {
                event = Event::Start(Job::Choose);
            }
            ui.label(small(t, "Or drop a local .exe or .lnk on Bar"));
        });
        if settings.pins.is_empty() {
            ui.add_space(6.);
            pulse_ui::empty(
                ui,
                t,
                "\u{e718}",
                "Keep your apps close",
                "Right-click a running app to pin it, or choose its executable or a shortcut without arguments.",
            );
        } else {
            ui.label(small(
                t,
                "Click to launch. Drag pins on the bar or use the arrows here.",
            ));
        }
        for (i, pin) in settings.pins.iter().enumerate() {
            ui.push_id(&pin.path, |ui| {
                ui.horizontal(|ui| {
                    if entry(
                        ui,
                        view,
                        i,
                        &pin.name,
                        &pin.path.display().to_string(),
                        126.,
                        false,
                    )
                    .clicked()
                    {
                        event = Event::Act(Action::Launch(i));
                    }
                    if ui
                        .add_enabled_ui(i > 0, |ui| glyph_button(ui, "\u{e70e}", "Move earlier"))
                        .inner
                        .clicked()
                    {
                        event = Event::Move(i, i - 1);
                    }
                    if ui
                        .add_enabled_ui(i + 1 < settings.pins.len(), |ui| {
                            glyph_button(ui, "\u{e70d}", "Move later")
                        })
                        .inner
                        .clicked()
                    {
                        event = Event::Move(i, i + 1);
                    }
                    if glyph_button(ui, "\u{e77a}", "Unpin").clicked() {
                        self.remove = view.groups.get(i).map(|g| g.key.clone());
                    }
                });
            });
        }
        event
    }
}

fn entry(
    ui: &mut Ui,
    view: View<'_>,
    group: usize,
    title: &str,
    detail: &str,
    controls: f32,
    selected: bool,
) -> Response {
    let t = view.t;
    let (rect, r) = ui.allocate_exact_size(
        vec2((ui.available_width() - controls).max(44.), 56.),
        Sense::click(),
    );
    r.widget_info(|| {
        WidgetInfo::selected(
            WidgetType::SelectableLabel,
            true,
            selected,
            format!("{title}. {detail}"),
        )
    });
    if ui.is_rect_visible(rect) {
        let over = r.hovered() || r.has_focus();
        let fill = if selected {
            t.hover
        } else if over {
            t.surface
        } else {
            t.panel
        };
        ui.painter().rect_filled(rect, 8, fill);
        if selected || r.has_focus() {
            ui.painter()
                .rect_stroke(rect, 8, Stroke::new(1_f32, t.accent), StrokeKind::Inside);
        }
        let icon =
            Rect::from_center_size(pos2(rect.left() + 24., rect.center().y), Vec2::splat(28.));
        if let Some(group) = view.groups.get(group) {
            view.icon(ui.painter(), group, icon);
        }
        let line = |dy| {
            Rect::from_min_size(
                rect.min + vec2(46., dy),
                vec2((rect.width() - 52.).max(1.), 22.),
            )
        };
        pulse_ui::text(ui, line(5.), title, bold(15.), t.ink, Align::Min);
        pulse_ui::text(
            ui,
            line(28.),
            detail,
            FontId::proportional(13.),
            t.sub,
            Align::Min,
        );
    }
    r.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(format!("{title}\n{detail}"))
}

fn quick(ui: &mut Ui, view: View<'_>, settings: &Settings) -> Event {
    let t = view.t;
    let mut event = Event::None;
    ui.horizontal_wrapped(|ui| {
        ui.heading(view.clock.time(settings.twelve_hour, true));
        ui.label(small(t, view.clock.long_date()));
    });
    ui.add_space(5.);
    ui.label(section("Quick folders"));
    ui.horizontal_wrapped(|ui| {
        for (label, folder) in [
            ("Home", Folder::Home),
            ("Downloads", Folder::Downloads),
            ("Documents", Folder::Documents),
            ("Desktop", Folder::Desktop),
            ("Pictures", Folder::Pictures),
        ] {
            if ui.button(label).clicked() {
                event = Event::Start(Job::Folder(folder));
            }
        }
    });
    ui.add_space(7.);
    let (offset, days, today) = view.clock.calendar();
    let rows = (days + offset).div_ceil(7) + 1;
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), 32. * rows as f32 + 12.),
        Sense::hover(),
    );
    let p = ui.painter();
    p.rect_filled(rect, 10, t.panel);
    let cell = |day: u16| {
        rect.left_top()
            + vec2(
                (f32::from(day % 7) + 0.5) * rect.width() / 7.,
                22. + 32. * f32::from(day / 7),
            )
    };
    for (i, day) in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
        .iter()
        .enumerate()
    {
        p.text(cell(i as u16), Align2::CENTER_CENTER, day, bold(13.), t.sub);
    }
    for d in 1..=days {
        let center = cell(d + 6 + offset);
        let ink = if d == today {
            p.circle_filled(center, 14., t.accent);
            t.contrast
        } else {
            t.ink
        };
        p.text(center, Align2::CENTER_CENTER, d, bold(14.), ink);
    }
    event
}

fn preferences(ui: &mut Ui, view: View<'_>, settings: &mut Settings) -> Event {
    if profiles::link(ui, view, settings).clicked() {
        return Event::Toggle(Page::Profiles);
    }
    let mut live = settings.appearance();
    appearance_controls(ui, view, &mut live);
    settings.set_appearance(live);
    ui.separator();
    ui.label(small(
        view.t,
        "Ctrl+F  Windows    Ctrl+P  Pins    Ctrl+K  Quick    Ctrl+L  Profiles    Ctrl+,  Settings",
    ));
    if ui.button("Exit Bar…").clicked() {
        return Event::Toggle(Page::Exit);
    }
    Event::None
}

fn appearance_controls(ui: &mut Ui, view: View<'_>, settings: &mut Appearance) {
    let t = view.t;
    let displays = &view.desktop.displays;
    ui.label(section("Placement"));
    let current = displays
        .iter()
        .find(|d| Some(&d.id) == settings.display.as_ref());
    let title = current
        .map(Display::name)
        .or_else(|| {
            settings
                .display
                .as_deref()
                .map(|id| format!("{} · Offline", display_name(id)))
        })
        .unwrap_or_else(|| "Follow primary display".into());
    ComboBox::from_id_salt("monitor")
        .width(ui.available_width() - 3.)
        .selected_text(title)
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut settings.display, None, "Follow primary display");
            for d in displays {
                let label = format!(
                    "{} · {} × {} · {:.0}%",
                    d.name(),
                    d.bounds.w,
                    d.bounds.h,
                    d.scale() * 100.
                );
                ui.selectable_value(&mut settings.display, Some(d.id.clone()), label);
            }
        });
    if settings.display.is_some() && current.is_none() {
        ui.label(
            RichText::new("Saved display unavailable. Using the primary display for now.")
                .color(t.warning),
        );
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(small(t, "Edge"));
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            ui.selectable_value(&mut settings.edge, edge, format!("{edge:?}"));
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(small(t, "Size"));
        for size in [Size::Slim, Size::Regular, Size::Large] {
            ui.selectable_value(&mut settings.size, size, format!("{size:?}"));
        }
    });
    ui.checkbox(&mut settings.only_here, "Only windows on this display");
    ui.checkbox(&mut settings.stretch, "Stretch across the edge");
    ui.checkbox(
        &mut settings.retract,
        "Retract to a thin strip after one second",
    );
    ui.label(small(
        t,
        "Hover to reveal. Bar overlays the work area and steps behind full-screen apps.",
    ));
    ui.separator();
    ui.label(section("Appearance"));
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut settings.light, false, "Dark");
        ui.selectable_value(&mut settings.light, true, "Light");
        for (i, (color, name)) in t.series.iter().zip(model::ACCENTS).enumerate() {
            let (r, response) = ui.allocate_exact_size(Vec2::splat(28.), Sense::click());
            response.widget_info(|| {
                WidgetInfo::selected(WidgetType::RadioButton, true, settings.accent == i, name)
            });
            if response.clicked() {
                settings.accent = i;
            }
            if response.hovered() || response.has_focus() || i == settings.accent {
                ui.painter()
                    .circle_stroke(r.center(), 13., Stroke::new(1.5_f32, t.ink));
            }
            ui.painter().circle_filled(r.center(), 9., *color);
            response.on_hover_text(name);
        }
    });
    ui.add_enabled(
        !settings.edge.vertical(),
        Checkbox::new(&mut settings.titles, "Window titles on horizontal bars"),
    );
    ui.checkbox(&mut settings.twelve_hour, "12-hour clock");
    ui.add_enabled(
        !settings.edge.vertical(),
        Checkbox::new(&mut settings.seconds, "Seconds on horizontal bars"),
    );
}

fn display_name(id: &str) -> String {
    format!("Display {}", id.trim_start_matches(r"\\.\DISPLAY"))
}

fn exit(ui: &mut Ui, t: Palette) -> Event {
    ui.label(section("Exit Rusty Bar?"));
    ui.label(
        "Your windows and the Windows taskbar stay as they are. Start Bar again to bring it back.",
    );
    ui.horizontal(|ui| {
        if primary(ui, t, "Keep running").clicked() {
            Event::Close
        } else if ui
            .button(RichText::new("Exit Bar").color(t.danger))
            .clicked()
        {
            Event::Exit
        } else {
            Event::None
        }
    })
    .inner
}
