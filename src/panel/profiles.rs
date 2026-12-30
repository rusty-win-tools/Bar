use super::{appearance_controls, display_name};
use crate::{
    Event, View,
    model::{ACCENTS, Appearance, Edge, MAX_PROFILE_NAME, MAX_PROFILES, Profile, Settings},
};
use anyhow::Result;
use pulse_ui::{Palette, bold, egui::*, primary, section, small, text};

#[derive(Default)]
pub(super) struct Profiles {
    page: Page,
    entered: bool,
}

#[derive(Default)]
enum Page {
    #[default]
    List,
    Switch(String),
    Edit(Editor),
}

struct Editor {
    original: Option<String>,
    draft: Profile,
    apply: bool,
    removing: bool,
}

impl Editor {
    fn from_live(settings: &Settings, original: Option<String>) -> Self {
        Self {
            draft: Profile {
                name: original.clone().unwrap_or_default(),
                appearance: settings.appearance(),
            },
            original,
            apply: true,
            removing: false,
        }
    }
}

impl Profiles {
    pub(super) fn back(&mut self) -> bool {
        match &mut self.page {
            Page::List => return false,
            Page::Edit(editor) if editor.removing => editor.removing = false,
            _ => self.page = Page::List,
        }
        self.entered = false;
        true
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        view: View<'_>,
        settings: &mut Settings,
    ) -> Result<Event> {
        let first = !std::mem::replace(&mut self.entered, true);
        match &mut self.page {
            Page::List => {
                if let Some(page) = switcher(ui, view, settings, first) {
                    // Don't silently replace a live layout that has no saved copy.
                    if let Page::Switch(name) = &page {
                        let live = settings.appearance();
                        if settings.profiles.iter().any(|p| p.appearance == live) {
                            settings.apply_profile(name)?;
                            return Ok(Event::Close);
                        }
                    }
                    self.page = page;
                    self.entered = false;
                }
            }
            Page::Switch(name) => {
                if let Some(switch) = confirm(ui, view.t, name, false, first) {
                    if switch {
                        settings.apply_profile(name)?;
                        return Ok(Event::Close);
                    }
                    self.back();
                }
            }
            Page::Edit(editor) => {
                if editor.removing
                    && let Some(name) = &editor.original
                {
                    if let Some(remove) = confirm(ui, view.t, name, true, first) {
                        if remove {
                            settings.remove_profile(name)?;
                            *self = Self::default();
                        } else {
                            self.back();
                        }
                    }
                } else {
                    match edit(ui, view, settings, editor, first) {
                        EditAction::Save => {
                            settings.save_profile(
                                editor.original.as_deref(),
                                editor.draft.clone(),
                                editor.apply,
                            )?;
                            self.back();
                        }
                        EditAction::Cancel => {
                            self.back();
                        }
                        EditAction::Remove => {
                            editor.removing = true;
                            self.entered = false;
                        }
                        EditAction::None => {}
                    }
                }
            }
        }
        if !self.entered {
            ui.ctx().request_repaint();
        }
        Ok(Event::None)
    }
}

pub(super) fn link(ui: &mut Ui, view: View<'_>, settings: &Settings) -> Response {
    let detail = match settings.active() {
        Some(p) if p.appearance == settings.appearance() => format!("Active · {}", p.name),
        Some(p) => format!("Modified · {} · Update or save a copy", p.name),
        None => "Save or switch layouts without changing pins".into(),
    };
    pulse_ui::item(ui, view.t, "Profiles   ›", &detail, false)
        .on_hover_text(format!("{detail}\nOpen Profiles · Ctrl+L"))
}

fn card_id(name: &str) -> Id {
    Id::new(("switch profile", name))
}

fn switcher(ui: &mut Ui, view: View<'_>, settings: &Settings, first: bool) -> Option<Page> {
    let live = settings.appearance();
    let modified = settings.active().filter(|p| p.appearance != live);
    let sticky = ui.available_height() >= 270. && ui.available_width() >= 300.;
    let mut next = None;
    if sticky {
        next = toolbar(ui, view.t, settings, modified, first);
    }
    ScrollArea::vertical()
        .id_salt("profiles")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if !sticky {
                next = toolbar(ui, view.t, settings, modified, first);
            }
            if settings.profiles.is_empty() {
                card(ui, view, "Current bar", &live, State::Preview, ui.available_width());
                ui.label(section("A layout for every setup"));
                ui.label("Save this bar as Desk, then create a second profile for presentations. Each keeps its own display, placement and appearance. Pins stay shared.");
            } else if let Some(page) = choices(ui, view, settings, modified, first) {
                next = Some(page);
            }
        });
    next
}

fn toolbar(
    ui: &mut Ui,
    t: Palette,
    settings: &Settings,
    modified: Option<&Profile>,
    first: bool,
) -> Option<Page> {
    let mut next = None;
    let full = settings.profiles.len() == MAX_PROFILES;
    ui.horizontal_wrapped(|ui| {
        let save = ui
            .add_enabled_ui(!full, |ui| primary(ui, t, "Save current…"))
            .inner
            .on_hover_text("New profile from the live bar · Ctrl+S");
        if first && settings.profiles.is_empty() {
            save.request_focus();
        }
        if !full && (save.clicked() || ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::S))) {
            next = Some(Page::Edit(Editor::from_live(settings, None)));
        }
        if let Some(profile) = modified
            && ui
                .button("Update…")
                .on_hover_text(format!("Review changes to {}", profile.name))
                .clicked()
        {
            next = Some(Page::Edit(Editor::from_live(
                settings,
                Some(profile.name.clone()),
            )));
        }
    });
    if full {
        ui.label(small(
            t,
            format!(
                "All {MAX_PROFILES} slots are full. Update a profile or remove one to make room."
            ),
        ));
    }
    if let Some(profile) = modified {
        ui.add(
            Label::new(small(
                t,
                format!(
                    "The live bar differs from {}. Update it or save a copy.",
                    profile.name
                ),
            ))
            .wrap(),
        );
    }
    if !settings.profiles.is_empty() {
        ui.label(small(
            t,
            "Click to switch  ·  ↑ ↓ and Enter  ·  Pins stay shared",
        ));
    }
    next
}

fn choices(
    ui: &mut Ui,
    view: View<'_>,
    settings: &Settings,
    modified: Option<&Profile>,
    first: bool,
) -> Option<Page> {
    let mut next = None;
    let profiles = &settings.profiles;
    let mut focus = first.then(|| settings.active().unwrap_or(&profiles[0]));
    if let Some(index) = profiles
        .iter()
        .position(|p| ui.memory(|m| m.has_focus(card_id(&p.name))))
    {
        let (down, up) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
            )
        });
        if down || up {
            ui.memory_mut(|m| m.move_focus(FocusDirection::None));
            let count = profiles.len();
            focus = Some(&profiles[(index + if down { 1 } else { count - 1 }) % count]);
        }
    }
    for profile in profiles {
        let state = if modified == Some(profile) {
            State::Modified
        } else if settings.active_profile.as_ref() == Some(&profile.name) {
            State::Active
        } else {
            State::Available
        };
        let width = ui.available_width();
        let inline = width >= 260.;
        let card_width = if inline { width - 62. } else { width };
        let layout = if inline {
            Layout::left_to_right(Align::Center)
        } else {
            Layout::top_down(Align::Min)
        };
        ui.push_id(&profile.name, |ui| {
            ui.allocate_ui_with_layout(vec2(width, card_height(card_width)), layout, |ui| {
                let response = card(
                    ui,
                    view,
                    &profile.name,
                    &profile.appearance,
                    state,
                    card_width,
                );
                if focus == Some(profile) {
                    response.request_focus();
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    next = Some(Page::Switch(profile.name.clone()));
                }
                if ui
                    .add_sized([54., 36.], Button::new("Edit"))
                    .on_hover_text("Rename, customize or remove this profile")
                    .clicked()
                {
                    next = Some(Page::Edit(Editor {
                        original: Some(profile.name.clone()),
                        draft: profile.clone(),
                        apply: state == State::Active,
                        removing: false,
                    }));
                }
            });
        });
    }
    next
}

enum EditAction {
    Save,
    Cancel,
    Remove,
    None,
}

fn edit(
    ui: &mut Ui,
    view: View<'_>,
    settings: &Settings,
    editor: &mut Editor,
    first: bool,
) -> EditAction {
    let sticky = ui.available_height() >= 300. && ui.available_width() >= 330.;
    let heading = if let Some(original) = &editor.original {
        format!("Edit · {original}")
    } else {
        "New profile".to_owned()
    };
    let preview = |ui: &mut Ui, editor: &Editor| {
        card(
            ui,
            view,
            &heading,
            &editor.draft.appearance,
            State::Preview,
            ui.available_width(),
        );
    };
    let mut scroll = ScrollArea::vertical()
        .id_salt(("edit profile", &editor.original))
        .auto_shrink([false, false]);
    if sticky {
        preview(ui, editor);
        scroll = scroll.max_height(ui.available_height() - 50.);
    }
    let mut action = EditAction::None;
    let mut submit = ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::S));
    scroll.show(ui, |ui| {
        if !sticky {
            preview(ui, editor);
        }
        ui.label(small(view.t, "Profile name"));
        let id = ui.make_persistent_id(("name", &editor.original));
        if first {
            ui.memory_mut(|m| m.request_focus(id));
        }
        submit |= ui.memory(|m| m.has_focus(id))
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        let name = ui.add(
            TextEdit::singleline(&mut editor.draft.name)
                .id(id)
                .char_limit(MAX_PROFILE_NAME)
                .desired_width(f32::INFINITY)
                .hint_text("Desk or Presentation"),
        );
        if first {
            name.scroll_to_me(None);
        }
        if let Err(e) = settings.check_profile(editor.original.as_deref(), &editor.draft)
            && (!editor.draft.name.is_empty() || submit)
        {
            ui.label(RichText::new(e.to_string()).color(view.t.danger));
        }
        ui.checkbox(&mut editor.apply, "Use on Bar after saving");
        if !sticky {
            action = edit_actions(ui, view.t, settings, editor, submit);
        }
        if editor.original.is_some() && ui.button("Copy settings from live bar").clicked() {
            editor.draft.appearance = settings.appearance();
        }
        ui.separator();
        appearance_controls(ui, view, &mut editor.draft.appearance);
    });
    if sticky {
        action = edit_actions(ui, view.t, settings, editor, submit);
    }
    action
}

fn edit_actions(
    ui: &mut Ui,
    t: Palette,
    settings: &Settings,
    editor: &Editor,
    submit: bool,
) -> EditAction {
    ui.horizontal_wrapped(|ui| {
        let valid = settings
            .check_profile(editor.original.as_deref(), &editor.draft)
            .is_ok();
        let label = if editor.apply {
            "Save & apply"
        } else {
            "Save profile"
        };
        let save = ui
            .add_enabled_ui(valid, |ui| primary(ui, t, label))
            .inner
            .on_hover_text("Save · Ctrl+S");
        if valid && (save.clicked() || submit) {
            return EditAction::Save;
        }
        if ui.button("Cancel").clicked() {
            return EditAction::Cancel;
        }
        if editor.original.is_some()
            && ui
                .button(RichText::new("Remove…").color(t.danger))
                .clicked()
        {
            return EditAction::Remove;
        }
        EditAction::None
    })
    .inner
}

fn confirm(ui: &mut Ui, t: Palette, name: &str, remove: bool, first: bool) -> Option<bool> {
    let (title, detail, action) = if remove {
        (
            format!("Remove “{name}”?"),
            "Only this saved profile will be removed. Your current bar, pins and windows will stay as they are.",
            RichText::new("Remove profile").color(t.danger),
        )
    } else {
        (
            format!("Switch to “{name}”?"),
            "Your current layout isn’t saved in a profile. Switching will replace it. Cancel to save or update it first.",
            RichText::new("Switch anyway"),
        )
    };
    ScrollArea::vertical()
        .id_salt(("confirm profile", remove, name))
        .show(ui, |ui| {
            ui.add(Label::new(section(title)).wrap());
            ui.label(detail);
            ui.horizontal_wrapped(|ui| {
                let cancel = ui.button("Cancel");
                if first {
                    cancel.request_focus();
                }
                if cancel.clicked() {
                    Some(false)
                } else if ui.button(action).clicked() {
                    Some(true)
                } else {
                    None
                }
            })
            .inner
        })
        .inner
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Preview,
    Active,
    Modified,
    Available,
}

fn card_height(width: f32) -> f32 {
    if width < 275. { 98. } else { 80. }
}

fn card(
    ui: &mut Ui,
    view: View<'_>,
    name: &str,
    a: &Appearance,
    state: State,
    width: f32,
) -> Response {
    let t = view.t;
    let narrow = width < 275.;
    let (id, rect) = ui.allocate_space(vec2(width, card_height(width)));
    let response = if state == State::Preview {
        ui.interact(rect, id, Sense::hover())
    } else {
        ui.interact(rect, card_id(name), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
    };
    let active = matches!(state, State::Active | State::Modified);
    let offline = a
        .display
        .as_ref()
        .is_some_and(|id| !view.desktop.displays.iter().any(|d| d.id == *id));
    let mut screen = a
        .display
        .as_deref()
        .map(display_name)
        .unwrap_or_else(|| "Primary".into());
    if offline {
        screen.push_str(" offline");
    }
    let placement = format!("{:?} · {:?} · {screen}", a.edge, a.size);
    let theme = if a.light { "Light" } else { "Dark" };
    let time = view
        .clock
        .time(a.twelve_hour, a.seconds && !a.edge.vertical());
    let appearance = format!("{theme} · {} · {time}", ACCENTS[a.accent]);
    let status = match state {
        State::Active => "Active",
        State::Modified => "Modified",
        State::Available => "Switch",
        State::Preview => "Preview",
    };
    let extent = if a.stretch { "Stretched" } else { "Centered" };
    let windows = if a.only_here {
        "This display only"
    } else {
        "All displays"
    };
    let retract = if a.retract { "Retracts" } else { "Stays open" };
    let label =
        format!("{name} · {status}\n{placement}\n{appearance}\n{extent} · {windows} · {retract}");
    if state != State::Preview {
        response.widget_info(|| {
            WidgetInfo::selected(WidgetType::SelectableLabel, true, active, &label)
        });
    }
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let over = response.has_focus() || response.hovered() && state != State::Preview;
        let fill = if active {
            t.hover
        } else if over {
            t.surface
        } else {
            t.panel
        };
        p.rect_filled(rect, 9, fill);
        if over || active {
            p.rect_stroke(
                rect,
                9,
                Stroke::new(if over { 1.5_f32 } else { 1. }, t.accent),
                StrokeKind::Inside,
            );
        }
        let inset = rect.shrink(10.);
        let size = if narrow {
            vec2(54., 36.)
        } else {
            vec2(82., 55.)
        };
        let monitor = Rect::from_min_size(inset.min, size);
        miniature(p, monitor, a);
        let left = monitor.right() + 10.;
        let line = |x, y, right| {
            Rect::from_min_max(pos2(x, inset.top() + y), pos2(right, inset.top() + y + 20.))
        };
        let right = inset.right();
        let show_status = active || narrow;
        let title_end = if !narrow && show_status {
            right - 65.
        } else {
            right
        };
        text(
            ui,
            line(left, 0., title_end),
            name,
            bold(15.),
            t.ink,
            Align::Min,
        );
        if show_status {
            let (x, y) = if narrow {
                (left, 18.)
            } else {
                (right - 60., 0.)
            };
            text(
                ui,
                line(x, y, right),
                status,
                bold(13.),
                t.accent,
                Align::Min,
            );
        }
        let (x, y) = if narrow {
            (inset.left(), 39.)
        } else {
            (left, 21.)
        };
        let color = if offline { t.warning } else { t.sub };
        text(
            ui,
            line(x, y, right),
            &placement,
            FontId::proportional(13.),
            color,
            Align::Min,
        );
        text(
            ui,
            line(x, y + 19., right),
            &appearance,
            FontId::proportional(13.),
            t.sub,
            Align::Min,
        );
    }
    response.on_hover_text(label)
}

fn miniature(p: &Painter, rect: Rect, a: &Appearance) {
    let palette = Palette::new(a.light, "Bar");
    let accent = palette.series[a.accent];
    p.rect_filled(rect, 5, palette.base.lerp_to_gamma(accent, 0.14));
    p.rect_stroke(
        rect,
        5,
        Stroke::new(1_f32, palette.line),
        StrokeKind::Inside,
    );
    let mock = Rect::from_center_size(rect.center(), rect.size() * 0.44);
    p.rect_filled(mock, 2, palette.panel);
    p.rect_filled(
        Rect::from_min_size(mock.min, vec2(mock.width(), 3.)),
        1,
        palette.line,
    );
    let screen = rect.shrink(3.);
    let vertical = a.edge.vertical();
    let along = if vertical {
        screen.height()
    } else {
        screen.width()
    };
    let length = if a.stretch { along } else { along * 0.68 };
    let thickness = a.size.points() * rect.height() / 300.;
    let inset = thickness / 2.;
    let center = match a.edge {
        Edge::Top => screen.center_top() + vec2(0., inset),
        Edge::Bottom => screen.center_bottom() - vec2(0., inset),
        Edge::Left => screen.left_center() + vec2(inset, 0.),
        Edge::Right => screen.right_center() - vec2(inset, 0.),
    };
    let axes = |x, y| if vertical { vec2(y, x) } else { vec2(x, y) };
    p.rect_filled(
        Rect::from_center_size(center, axes(length, thickness)),
        2,
        accent,
    );
    let side = (thickness * 0.48).min(length * 0.16);
    for offset in [-0.25, 0., 0.25] {
        let width = if a.titles && !vertical {
            length * 0.16
        } else {
            side
        };
        let icon = Rect::from_center_size(center + axes(length * offset, 0.), axes(width, side));
        p.rect_filled(icon, 1, palette.contrast);
    }
}
