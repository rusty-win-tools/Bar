use crate::model::Settings;
use serde::Serialize;

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "kind")]
pub enum Tile {
    Quick,
    Search,
    Group { index: usize },
    Add,
    More { hidden: usize },
    Clock,
    Settings,
    Exit,
}

#[derive(Serialize)]
pub struct Slot {
    #[serde(flatten)]
    pub tile: Tile,
    pub start: f32,
    pub length: f32,
}

const PAD: f32 = 4.;
const GAP: f32 = 8.;

pub struct Metrics {
    step: f32,
    task: f32,
    clock: f32,
}

impl Metrics {
    pub fn new(settings: &Settings) -> Self {
        let step = settings.size.points() - 4.;
        let vertical = settings.edge.vertical();
        let task = if !vertical && settings.titles {
            step + 104.
        } else {
            step
        };
        let clock = if vertical {
            step.max(48.)
        } else {
            76. + if settings.twelve_hour { 22. } else { 0. }
                + if settings.seconds { 20. } else { 0. }
        };
        Self { step, task, clock }
    }

    fn fixed(&self) -> f32 {
        PAD * 2. + GAP * 2. + self.step * 4. + self.clock
    }

    pub fn desired(&self, count: usize) -> f32 {
        self.fixed() + (self.task * count as f32).max(self.step * 3.)
    }

    // Keep the gear, then search, reachable as the work area shrinks. Place
    // in DIPs along either axis; the outer AppWindow uses physical pixels.
    pub fn slots(&self, length: f32, count: usize, active: Option<usize>) -> Vec<Slot> {
        let step = self.step;
        let mut slots = vec![];
        let mut add = |tile, start, length| {
            slots.push(Slot {
                tile,
                start,
                length,
            })
        };
        if length < 2. * step + 2. * PAD {
            add(Tile::Settings, 0., length.max(1.));
            return slots;
        }
        let mut start = PAD;
        let mut end = length - PAD;
        if length >= self.fixed() + step {
            add(Tile::Quick, start, step);
            start += step;
            end -= step;
            add(Tile::Exit, end, step);
        }
        add(Tile::Search, start, step);
        start += step;
        end -= step;
        add(Tile::Settings, end, step);
        if end - start < step {
            return slots;
        }
        if end - start >= self.clock + step {
            end -= self.clock;
            add(Tile::Clock, end, self.clock);
        }
        let room = (end - start - 2. * GAP).max(step);
        if count == 0 {
            add(Tile::Add, (start + end - step) / 2., step);
            return slots;
        }
        let task = if room >= self.task + step || (count == 1 && room >= self.task) {
            self.task
        } else {
            step
        };
        let more = if (count as f32) * task > room + 0.01 {
            step
        } else {
            0.
        };
        let visible = (((room - more + 0.01) / task) as usize).min(count);
        let mut next = (start + end - visible as f32 * task - more) / 2.;
        for i in 0..visible {
            let index = if i + 1 == visible {
                active.filter(|x| (visible..count).contains(x)).unwrap_or(i)
            } else {
                i
            };
            add(Tile::Group { index }, next, task);
            next += task;
        }
        if visible < count {
            add(
                Tile::More {
                    hidden: count - visible,
                },
                next,
                step,
            );
        }
        slots
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Edge, Size};

    #[test]
    fn narrow_bars_preserve_settings_search_and_foreground_task_without_overlap() {
        for size in [Size::Slim, Size::Regular, Size::Large] {
            for edge in [Edge::Left, Edge::Top] {
                let metrics = Metrics::new(&Settings {
                    size,
                    edge,
                    titles: true,
                    seconds: true,
                    twelve_hour: true,
                    ..Default::default()
                });
                for length in [50., 129., 239., 435., 709.5, 1620.] {
                    let items = metrics.slots(length, 47, Some(43));
                    assert!(items.iter().any(|s| s.tile == Tile::Settings));
                    if length >= 129. {
                        assert!(items.iter().any(|s| s.tile == Tile::Search));
                    }
                    for (index, s) in items.iter().enumerate() {
                        assert!(s.start >= 0. && s.start + s.length <= length);
                        assert!(items[..index].iter().all(|other| {
                            other.start >= s.start + s.length
                                || s.start >= other.start + other.length
                        }));
                    }
                    let visible = items
                        .iter()
                        .filter(|s| matches!(s.tile, Tile::Group { .. }))
                        .count();
                    if visible > 0 {
                        assert!(items.iter().any(|s| s.tile == Tile::Group { index: 43 }));
                        assert!(items.iter().any(|s| s.tile
                            == Tile::More {
                                hidden: 47 - visible
                            }));
                    }
                    if length > 600. {
                        assert!(items.iter().any(|s| s.tile == Tile::Clock));
                        assert!(items.iter().any(|s| s.tile == Tile::Exit));
                    }
                }
            }
        }
    }

    #[test]
    fn compact_length_fits_each_task_when_scaled_and_offers_add_when_empty() {
        let metrics = Metrics::new(&Settings {
            titles: true,
            twelve_hour: true,
            ..Default::default()
        });
        for count in 0..8 {
            let length = (metrics.desired(count) * 1.25).ceil() / 1.25;
            let items = metrics.slots(length, count, None);
            assert_eq!(
                items
                    .iter()
                    .filter(|s| matches!(s.tile, Tile::Group { .. }))
                    .count(),
                count
            );
            assert_eq!(items.iter().any(|s| s.tile == Tile::Add), count == 0);
        }
    }
}
