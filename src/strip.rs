use crate::{
    Event, View, align_popup,
    layout::{self, Bounds, Display, Slot, Tile},
    model::{Action, Edge, Group, Settings},
    panel::Page,
    popup_builder,
};
use pulse_ui::{bold, egui::*, symbol};
use std::time::{Duration, Instant};

pub struct Hint {
    id: Id,
    anchor: f32,
    title: String,
    detail: String,
}

#[derive(Default)]
pub struct Hover(Option<(Id, Instant)>);

impl Hover {
    pub fn show(
        &mut self,
        ctx: &Context,
        view: View<'_>,
        hint: Option<Hint>,
        edge: Edge,
        display: &Display,
        bar: Bounds,
    ) {
        let Some(hint) = hint else {
            self.0 = None;
            return;
        };
        if self.0.is_none_or(|(id, _)| hint.id != id) {
            self.0 = Some((hint.id, Instant::now()));
        }
        let delay = Duration::from_millis(450).saturating_sub(self.0.unwrap().1.elapsed());
        if !delay.is_zero() {
            ctx.request_repaint_after(delay);
            return;
        }
        let t = view.t;
        let target = display.popup(edge, bar, hint.anchor, [316., 60.]);
        let builder = popup_builder(display, target)
            .with_active(false)
            .with_drag_and_drop(false)
            .with_mouse_passthrough(true);
        ctx.show_viewport_immediate(ViewportId::from_hash_of("hint"), builder, |ctx, _| {
            align_popup(ctx, target);
            CentralPanel::default()
                .frame(Frame::NONE.fill(t.panel).stroke(Stroke::new(1_f32, t.line)))
                .show(ctx, |ui| {
                    let r = ui.max_rect().shrink2(vec2(12., 6.));
                    let mut top = r;
                    top.max.y = r.center().y;
                    let mut bottom = r;
                    bottom.min.y = r.center().y;
                    pulse_ui::text(ui, top, &hint.title, bold(15.), t.ink, Align::Min);
                    pulse_ui::text(
                        ui,
                        bottom,
                        &hint.detail,
                        FontId::proportional(13.),
                        t.sub,
                        Align::Min,
                    );
                });
        });
    }
}

#[derive(Default)]
pub struct Output {
    pub event: Event,
    pub anchor: f32,
    pub hint: Option<Hint>,
}

struct DragPin(usize);

pub fn render(ctx: &Context, view: View<'_>, settings: &Settings, retracted: bool) -> Output {
    let t = view.t;
    let mut out = Output::default();
    CentralPanel::default()
        .frame(Frame::NONE.fill(t.panel))
        .show(ctx, |ui| {
            let rect = ui.max_rect();
            let active = view.groups.iter().position(Group::active);
            let vertical = settings.edge.vertical();
            let p = ui.painter();
            p.rect_stroke(rect, 7, Stroke::new(1_f32, t.line), StrokeKind::Inside);
            if retracted || rect.width().min(rect.height()) < 16. {
                let size = if vertical {
                    vec2(3., 54.)
                } else {
                    vec2(54., 3.)
                };
                p.rect_filled(Rect::from_center_size(rect.center(), size), 2, t.accent);
                return;
            }
            if ui.input(|i| !i.raw.hovered_files.is_empty()) {
                p.rect_filled(rect.shrink(3.), 6, t.hover);
                if vertical {
                    p.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        "\u{e718}",
                        symbol(22.),
                        t.accent,
                    );
                } else {
                    pulse_ui::text(
                        ui,
                        rect,
                        "Drop an .exe or .lnk to review this pin",
                        bold(15.),
                        t.accent,
                        Align::Center,
                    );
                }
                return;
            }
            let slots = layout::slots(rect, settings, view.groups.len(), active);
            let full = slots.iter().any(|slot| slot.tile == Tile::Quick);
            for slot in slots {
                let task = match slot.tile {
                    Tile::Group(i) => Some(&view.groups[i]),
                    _ => None,
                };
                let id = match task {
                    Some(g) => Id::new(("task", &g.key)),
                    None => Id::new(("tool", slot.tile)),
                };
                let pin = task.and_then(|g| g.pin);
                let sense = if pin.is_some() {
                    Sense::click_and_drag()
                } else {
                    Sense::click()
                };
                let response = ui
                    .interact(slot.rect, id, sense)
                    .on_hover_cursor(CursorIcon::PointingHand);
                let (title, detail) = describe(slot.tile, view, settings);
                response.widget_info(|| {
                    WidgetInfo::labeled(
                        WidgetType::Button,
                        !view.busy,
                        format!("{title}. {detail}"),
                    )
                });
                let mut target = false;
                if let Some(index) = pin {
                    response.dnd_set_drag_payload(DragPin(index));
                    target = response
                        .dnd_hover_payload::<DragPin>()
                        .is_some_and(|from| from.0 != index);
                    if let Some(from) = response.dnd_release_payload::<DragPin>() {
                        out.event = Event::Move(from.0, index);
                    }
                }
                let selected = task.is_some_and(Group::active);
                let over = response.hovered() || response.has_focus();
                let hover =
                    ctx.animate_bool_with_time(id.with("hover"), over || response.dragged(), 0.1);
                if full && matches!(slot.tile, Tile::Search | Tile::Clock) {
                    let before = slot.tile == Tile::Clock;
                    let r = slot.rect;
                    let (center, size) = if vertical {
                        let y = if before {
                            r.top() - 5.
                        } else {
                            r.bottom() + 5.
                        };
                        (pos2(r.center().x, y), vec2(20., 1.))
                    } else {
                        let x = if before {
                            r.left() - 5.
                        } else {
                            r.right() + 5.
                        };
                        (pos2(x, r.center().y), vec2(1., 20.))
                    };
                    p.rect_filled(Rect::from_center_size(center, size), 1, t.line);
                }
                if target || selected || hover > 0. {
                    let fill = if target || selected {
                        t.hover
                    } else {
                        t.panel.lerp_to_gamma(t.surface, hover)
                    };
                    let fill = if response.is_pointer_button_down_on() {
                        fill.lerp_to_gamma(t.accent, 0.18)
                    } else if selected {
                        fill.lerp_to_gamma(t.accent, 0.12 * hover)
                    } else {
                        fill
                    };
                    p.rect_filled(slot.rect, 8, fill);
                }
                if response.has_focus() || target {
                    p.rect_stroke(
                        slot.rect,
                        8,
                        Stroke::new(1.5_f32, t.accent),
                        StrokeKind::Inside,
                    );
                }
                if let Some(group) = task {
                    task_tile(ui, view, settings.edge, &slot, group);
                } else {
                    tool_tile(ui, view, settings, &slot, over);
                }
                if response.hovered() && !response.dragged() {
                    out.hint = Some(Hint {
                        id,
                        anchor: slot.anchor,
                        title,
                        detail,
                    });
                }
                if response.secondary_clicked() || response.middle_clicked() || response.clicked() {
                    out.anchor = slot.anchor;
                    if let Some(group) = task {
                        if response.secondary_clicked() {
                            out.event = Event::Act(Action::Details(group.key.clone()));
                        } else if response.middle_clicked() {
                            if let Some(index) = group.pin {
                                out.event = Event::Act(Action::Launch(index));
                            }
                        } else {
                            out.event = Event::Act(group.primary());
                        }
                    } else if response.secondary_clicked() && slot.tile == Tile::Settings {
                        out.event = Event::Toggle(Page::Profiles);
                    } else if response.clicked() {
                        out.event = Event::Toggle(match slot.tile {
                            Tile::Quick | Tile::Clock => Page::Quick,
                            Tile::More(_) | Tile::Search => Page::Windows(None),
                            Tile::Add => Page::Pins,
                            Tile::Settings => Page::Settings,
                            Tile::Exit => Page::Exit,
                            Tile::Group(_) => unreachable!(),
                        });
                    }
                }
            }
        });
    out
}

fn describe(tile: Tile, view: View<'_>, settings: &Settings) -> (String, String) {
    match tile {
        Tile::Quick => ("Rusty Bar".into(), "Quick folders and calendar".into()),
        Tile::Search => (
            "Find a window".into(),
            "Search all windows and pinned apps".into(),
        ),
        Tile::Add => ("Pin an app".into(), "Choose a trusted .exe or .lnk".into()),
        Tile::More(n) => (
            format!("{n} more apps"),
            "Show every window and pinned app".into(),
        ),
        Tile::Clock => (
            view.clock.long_date(),
            view.clock.time(settings.twelve_hour, true),
        ),
        Tile::Settings => (
            settings.active_profile.as_ref().map_or_else(
                || "Bar settings".into(),
                |name| format!("Bar settings · {name}"),
            ),
            "Right-click to switch profiles".into(),
        ),
        Tile::Exit => (
            "Exit Rusty Bar".into(),
            "Close this bar, not your apps".into(),
        ),
        Tile::Group(i) => {
            let g = &view.groups[i];
            let detail = match g.windows.as_slice() {
                [] => "Open pinned app  ·  Drag to reorder".into(),
                [w] => {
                    let verb = if w.active {
                        "Minimize"
                    } else if w.minimized {
                        "Restore"
                    } else {
                        "Switch"
                    };
                    format!("{verb}  ·  Right-click for options")
                }
                many => format!("Choose from {} windows", many.len()),
            };
            let title = match g.windows.as_slice() {
                [w] => w.title.clone(),
                _ => g.name.clone(),
            };
            (title, detail)
        }
    }
}

fn task_tile(ui: &Ui, view: View<'_>, edge: Edge, slot: &Slot, group: &Group) {
    let r = slot.rect;
    let t = view.t;
    let p = ui.painter();
    let side = (r.width().min(r.height()) * 0.66).round();
    let label = !edge.vertical() && r.width() > 90.;
    let mut center = r.center();
    if label {
        center.x = r.left() + 8. + side / 2.;
    }
    let icon = Rect::from_center_size(center, Vec2::splat(side));
    view.icon(p, group, icon);
    if label {
        let mut text = r.shrink2(vec2(6., 2.));
        text.min.x = icon.right() + 9.;
        let name = match group.windows.as_slice() {
            [w] => &w.title,
            _ => &group.name,
        };
        pulse_ui::text(ui, text, name, bold(13.), t.ink, Align::Min);
    }
    if group.windows.len() > 1 {
        let center = pos2(icon.right() - 2., icon.top() + 3.);
        let n = if group.windows.len() > 9 {
            "9+".into()
        } else {
            group.windows.len().to_string()
        };
        p.circle_filled(center, 8., t.panel);
        p.circle_filled(center, 7., t.accent);
        p.text(center, Align2::CENTER_CENTER, n, bold(10.), t.contrast);
    }
    if !group.windows.is_empty() {
        let active = group.active();
        let minimized = group.windows.iter().all(|w| w.minimized);
        let length = if active {
            19.
        } else if minimized {
            3.
        } else {
            7.
        };
        let color = if active {
            t.accent
        } else if minimized {
            t.sub.gamma_multiply(0.65)
        } else {
            t.sub
        };
        let center = match edge {
            Edge::Top => pos2(r.center().x, r.bottom() - 1.5),
            Edge::Bottom => pos2(r.center().x, r.top() + 1.5),
            Edge::Left => pos2(r.right() - 1.5, r.center().y),
            Edge::Right => pos2(r.left() + 1.5, r.center().y),
        };
        let size = if edge.vertical() {
            vec2(3., length)
        } else {
            vec2(length, 3.)
        };
        p.rect_filled(Rect::from_center_size(center, size), 2, color);
    }
}

fn tool_tile(ui: &Ui, view: View<'_>, settings: &Settings, slot: &Slot, over: bool) {
    let r = slot.rect;
    let t = view.t;
    let p = ui.painter();
    let c = r.center();
    let color = if over { t.accent } else { t.ink };
    match slot.tile {
        Tile::Quick => {
            let side = r.width().min(r.height()).min(36.) - 2.;
            view.image(p, view.mark, Rect::from_center_size(c, Vec2::splat(side)));
        }
        Tile::Clock => {
            let vertical = settings.edge.vertical();
            let time = view
                .clock
                .time(settings.twelve_hour, settings.seconds && !vertical);
            let (digits, suffix) = time.split_once(' ').unwrap_or((&time, ""));
            let two_lines = vertical || r.height() >= 40.;
            if two_lines {
                let mut line = r;
                line.max.y = c.y + 2.;
                let mut date = r;
                date.min.y = c.y - 2.;
                let short = view.clock.short_date();
                pulse_ui::text(
                    ui,
                    line,
                    if vertical { digits } else { &time },
                    bold(if vertical { 12. } else { 15. }),
                    color,
                    Align::Center,
                );
                pulse_ui::text(
                    ui,
                    date,
                    if vertical && !suffix.is_empty() {
                        suffix
                    } else {
                        &short
                    },
                    FontId::proportional(if vertical { 10. } else { 12. }),
                    t.sub,
                    Align::Center,
                );
            } else {
                pulse_ui::text(ui, r, &time, bold(14.), color, Align::Center);
            }
        }
        Tile::More(n) => {
            p.text(
                c,
                Align2::CENTER_CENTER,
                if n <= 99 {
                    format!("+{n}")
                } else {
                    "99+".into()
                },
                bold(13.),
                t.accent,
            );
        }
        Tile::Add if r.width() >= 90. => {
            p.rect_filled(r.shrink(3.), 7, t.hover);
            p.text(c, Align2::CENTER_CENTER, "+  Pin apps", bold(14.), t.accent);
        }
        Tile::Settings if view.busy => {
            Spinner::new().size(18.).color(t.accent).paint_at(ui, r);
        }
        _ => {
            let (glyph, ink) = match slot.tile {
                Tile::Search => ("\u{e721}", color),
                Tile::Add => ("\u{e710}", t.accent),
                Tile::Settings => ("\u{e713}", color),
                Tile::Exit => ("\u{e711}", if over { t.danger } else { t.sub }),
                _ => unreachable!(),
            };
            p.text(c, Align2::CENTER_CENTER, glyph, symbol(17.), ink);
            if slot.tile == Tile::Settings && view.warning.is_some() {
                p.circle_filled(pos2(r.right() - 7., r.top() + 7.), 4., t.warning);
            }
        }
    }
}
