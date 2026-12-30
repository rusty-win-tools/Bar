use crate::model::{Edge, Settings};
use pulse_ui::egui::{Rect, pos2, vec2};

/// Signed physical pixels in Windows' virtual desktop, not egui points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Bounds {
    pub fn right(self) -> i32 {
        self.x + self.w
    }

    pub fn bottom(self) -> i32 {
        self.y + self.h
    }

    pub fn covers(self, screen: Self) -> bool {
        self.x <= screen.x + 1
            && self.y <= screen.y + 1
            && self.right() >= screen.right() - 1
            && self.bottom() >= screen.bottom() - 1
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Display {
    pub id: String,
    pub bounds: Bounds,
    pub work: Bounds,
    pub dpi: u32,
    pub primary: bool,
}

pub fn selected<'a>(displays: &'a [Display], settings: &Settings) -> Option<&'a Display> {
    displays
        .iter()
        .find(|d| Some(&d.id) == settings.display.as_ref())
        .or_else(|| displays.iter().find(|d| d.primary))
        .or_else(|| displays.first())
}

impl Display {
    pub fn scale(&self) -> f32 {
        self.dpi as f32 / 96.
    }

    pub fn name(&self) -> String {
        let id = self.id.trim_start_matches(r"\\.\DISPLAY");
        format!(
            "Display {id}{}",
            if self.primary { " · Primary" } else { "" }
        )
    }

    pub fn bar(&self, settings: &Settings, count: usize, retracted: bool) -> Bounds {
        let work = self.work;
        let scale = self.scale();
        let dims = Metrics::new(settings);
        let inset = if settings.retract { 2. } else { 6. };
        let pad = ((inset * scale).round() as i32).min(work.w.min(work.h) / 4);
        let vertical = settings.edge.vertical();
        let max = if vertical { work.h } else { work.w } - 2 * pad;
        let desired = dims.fixed() + (count as f32 * dims.task).max(3. * dims.step);
        let length = if settings.stretch {
            max
        } else {
            ((desired * scale).ceil() as i32).min(max)
        };
        let size = if retracted {
            7.
        } else {
            settings.size.points()
        };
        let thickness = ((size * scale).round() as i32).min(work.w.min(work.h) - 2 * pad);
        let (w, h) = if vertical {
            (thickness, length)
        } else {
            (length, thickness)
        };
        let x = match settings.edge {
            Edge::Left => work.x + pad,
            Edge::Right => work.right() - w - pad,
            _ => work.x + (work.w - w) / 2,
        };
        let y = match settings.edge {
            Edge::Top => work.y + pad,
            Edge::Bottom => work.bottom() - h - pad,
            _ => work.y + (work.h - h) / 2,
        };
        Bounds { x, y, w, h }
    }

    /// Anchor the flyout on the clicked button, opening *into* the work area.
    /// `anchor` is a fraction along the strip, so it survives a DPI change.
    pub fn popup(&self, edge: Edge, bar: Bounds, anchor: f32, points: [f32; 2]) -> Bounds {
        let s = self.scale();
        let gap = (6. * s).round() as i32;
        let mut room = self.work;
        match edge {
            Edge::Top => {
                room.h = room.bottom() - bar.bottom() - gap;
                room.y = bar.bottom() + gap;
            }
            Edge::Bottom => room.h = bar.y - gap - room.y,
            Edge::Left => {
                room.w = room.right() - bar.right() - gap;
                room.x = bar.right() + gap;
            }
            Edge::Right => room.w = bar.x - gap - room.x,
        }
        if room.w < 4 * gap || room.h < 4 * gap {
            room = self.work;
        }
        let w = ((points[0] * s).round() as i32).min(room.w - gap).max(1);
        let h = ((points[1] * s).round() as i32).min(room.h - gap).max(1);
        let along = |start: i32, length: i32, size: i32, min: i32, max: i32| {
            (start + (anchor * length as f32).round() as i32 - size / 2)
                .clamp(min + gap / 2, (max - size - gap / 2).max(min + gap / 2))
        };
        let x = match edge {
            Edge::Left => room.x,
            Edge::Right => room.right() - w,
            _ => along(bar.x, bar.w, w, room.x, room.right()),
        };
        let y = match edge {
            Edge::Top => room.y,
            Edge::Bottom => room.bottom() - h,
            _ => along(bar.y, bar.h, h, room.y, room.bottom()),
        };
        Bounds { x, y, w, h }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tile {
    Quick,
    Search,
    Group(usize),
    Add,
    More(usize),
    Clock,
    Settings,
    Exit,
}

pub struct Slot {
    pub tile: Tile,
    pub rect: Rect,
    pub anchor: f32,
}

const PAD: f32 = 4.;
const DIVIDER: f32 = 8.;

struct Metrics {
    step: f32,
    task: f32,
    clock: f32,
}

impl Metrics {
    fn new(settings: &Settings) -> Self {
        let step = settings.size.points() - 4.;
        let vertical = settings.edge.vertical();
        Self {
            step,
            task: if !vertical && settings.titles {
                step + 104.
            } else {
                step
            },
            clock: if vertical {
                step.max(48.)
            } else {
                76. + if settings.seconds { 20. } else { 0. }
                    + if settings.twelve_hour { 22. } else { 0. }
            },
        }
    }

    fn fixed(&self) -> f32 {
        2. * PAD + 4. * self.step + self.clock + 2. * DIVIDER
    }
}

pub fn slots(rect: Rect, settings: &Settings, count: usize, active: Option<usize>) -> Vec<Slot> {
    let vertical = settings.edge.vertical();
    let length = if vertical {
        rect.height()
    } else {
        rect.width()
    };
    let dims = Metrics::new(settings);
    let mut result = Vec::new();
    let mut add = |tile: Tile, start: f32, width: f32| {
        let center = start + width / 2.;
        let (pos, size) = if vertical {
            (
                pos2(rect.center().x, rect.top() + center),
                vec2(rect.width() - 6., width - 3.),
            )
        } else {
            (
                pos2(rect.left() + center, rect.center().y),
                vec2(width - 3., rect.height() - 6.),
            )
        };
        result.push(Slot {
            tile,
            rect: Rect::from_center_size(pos, size.max(vec2(1., 1.))),
            anchor: center / length.max(1.),
        });
    };
    let step = dims.step;
    if length < 3. * step + 2. * PAD {
        if length < 2. * step + 2. * PAD {
            add(Tile::Settings, 0., length);
        } else {
            add(Tile::Search, PAD, step);
            add(Tile::Settings, length - PAD - step, step);
        }
        return result;
    }
    let mut start = PAD;
    let mut end = length - PAD;
    if length >= dims.fixed() + step {
        add(Tile::Quick, start, step);
        start += step;
        end -= step;
        add(Tile::Exit, end, step);
    }
    add(Tile::Search, start, step);
    start += step;
    end -= step;
    add(Tile::Settings, end, step);
    if end - start >= dims.clock + step {
        end -= dims.clock;
        add(Tile::Clock, end, dims.clock);
    }
    let room = end - start;
    let available = (room - 2. * DIVIDER).max(step).min(room);
    if count == 0 {
        let width = if vertical { step } else { available.min(136.) };
        add(Tile::Add, (start + end - width) / 2., width);
        return result;
    }
    let task = if available >= dims.task + step || count == 1 && available >= dims.task {
        dims.task
    } else {
        step
    };
    let overflow = count as f32 * task > available + 0.01;
    let extra = if overflow { step } else { 0. };
    let visible = (((available - extra + 0.01) / task) as usize).min(count);
    let mut at = (start + end - visible as f32 * task - extra) / 2.;
    for i in 0..visible {
        // Keep the foreground task reachable even if all preceding slots are pins.
        let index = if i + 1 == visible {
            active.filter(|&n| n >= visible && n < count).unwrap_or(i)
        } else {
            i
        };
        add(Tile::Group(index), at, task);
        at += task;
    }
    if overflow {
        add(Tile::More(count - visible), at, step);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Size;

    fn secondary() -> Display {
        Display {
            id: "secondary".into(),
            primary: false,
            bounds: Bounds {
                x: -1920,
                y: -120,
                w: 1920,
                h: 1080,
            },
            work: Bounds {
                x: -1840,
                y: -120,
                w: 1840,
                h: 1000,
            },
            dpi: 144,
        }
    }

    #[test]
    fn every_edge_uses_scaled_work_area_and_keeps_popups_inside() {
        let d = secondary();
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            let settings = Settings {
                edge,
                stretch: true,
                ..Settings::default()
            };
            let bar = d.bar(&settings, 500, false);
            assert!(d.work.covers(bar));
            assert_eq!(if edge.vertical() { bar.w } else { bar.h }, 72);
            match edge {
                Edge::Top => assert_eq!(bar.y, d.work.y + 9),
                Edge::Bottom => assert_eq!(bar.bottom(), d.work.bottom() - 9),
                Edge::Left => assert_eq!(bar.x, d.work.x + 9),
                Edge::Right => assert_eq!(bar.right(), d.work.right() - 9),
            }
            for anchor in [0., 0.5, 1.] {
                let popup = d.popup(edge, bar, anchor, [462., 550.]);
                assert!(d.work.covers(popup));
                assert!(match edge {
                    Edge::Top => popup.y > bar.bottom(),
                    Edge::Bottom => popup.bottom() < bar.y,
                    Edge::Left => popup.x > bar.right(),
                    Edge::Right => popup.right() < bar.x,
                });
            }
        }
    }

    #[test]
    fn unplug_falls_back_to_primary_without_forgetting_saved_display() {
        let mut primary = secondary();
        primary.id = "main".into();
        primary.primary = true;
        let settings = Settings {
            display: Some("secondary".into()),
            ..Settings::default()
        };
        let displays = [secondary(), primary];
        assert_eq!(selected(&displays[1..], &settings), Some(&displays[1]));
        assert_eq!(selected(&displays, &settings), Some(&displays[0]));
        assert_eq!(
            selected(&displays, &Settings::default()),
            Some(&displays[1])
        );
        assert!(selected(&[], &settings).is_none());
    }

    #[test]
    fn fullscreen_excludes_maximized_and_other_displays() {
        let d = secondary();
        assert!(!d.work.covers(d.bounds));
        assert!(!Bounds { x: 0, ..d.bounds }.covers(d.bounds));
        assert!(
            Bounds {
                x: -1919,
                w: 1919,
                ..d.bounds
            }
            .covers(d.bounds)
        );
        assert!(
            Bounds {
                w: 3840,
                ..d.bounds
            }
            .covers(d.bounds)
        );
    }

    #[test]
    fn retraction_keeps_same_reachable_edge_and_length() {
        let d = secondary();
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            let settings = Settings {
                edge,
                retract: true,
                ..Settings::default()
            };
            let full = d.bar(&settings, 6, false);
            let rail = d.bar(&settings, 6, true);
            assert!(full.covers(rail));
            assert!(rail.w.min(rail.h) >= 7 && rail.w.min(rail.h) < full.w.min(full.h));
            assert_eq!(rail.w.max(rail.h), full.w.max(full.h));
        }
    }

    #[test]
    fn crowding_keeps_controls_distinct_and_the_active_task_reachable() {
        for size in [Size::Slim, Size::Regular, Size::Large] {
            for edge in [Edge::Left, Edge::Top] {
                let settings = Settings {
                    edge,
                    size,
                    titles: true,
                    seconds: true,
                    twelve_hour: true,
                    ..Settings::default()
                };
                for length in [205., 290., 415., 611.5, 1080., 1768.] {
                    let size = if edge.vertical() {
                        vec2(size.points(), length)
                    } else {
                        vec2(length, size.points())
                    };
                    let rect = Rect::from_min_size(pos2(3., 4.), size);
                    let list = slots(rect, &settings, 50, Some(46));
                    assert!(list.iter().any(|s| s.tile == Tile::Settings));
                    assert!(list.iter().any(|s| s.tile == Tile::Search));
                    for (i, slot) in list.iter().enumerate() {
                        assert!(rect.contains_rect(slot.rect));
                        assert!(
                            list[..i]
                                .iter()
                                .all(|other| !slot.rect.intersects(other.rect))
                        );
                    }
                    let visible = list
                        .iter()
                        .filter(|s| matches!(s.tile, Tile::Group(_)))
                        .count();
                    assert!(list.iter().any(|s| s.tile == Tile::More(50 - visible)));
                    if visible > 0 {
                        assert!(list.iter().any(|s| s.tile == Tile::Group(46)));
                    }
                    if length > 600. {
                        assert!(list.iter().any(|s| s.tile == Tile::Clock));
                        assert!(list.iter().any(|s| s.tile == Tile::Exit));
                    }
                }
            }
        }
    }

    #[test]
    fn compact_bar_grows_without_spurious_overflow_at_fractional_scales() {
        let mut d = secondary();
        d.dpi = 120;
        let settings = Settings {
            titles: true,
            ..Settings::default()
        };
        for count in 0..8 {
            let bar = d.bar(&settings, count, false);
            let rect =
                Rect::from_min_size(pos2(0., 0.), vec2(bar.w as f32, bar.h as f32) / d.scale());
            let items = slots(rect, &settings, count, None);
            assert_eq!(
                items
                    .iter()
                    .filter(|s| matches!(s.tile, Tile::Group(_)))
                    .count(),
                count
            );
            assert_eq!(items.iter().any(|s| s.tile == Tile::Add), count == 0);
            assert!(!items.iter().any(|s| matches!(s.tile, Tile::More(_))));
        }
    }
}
