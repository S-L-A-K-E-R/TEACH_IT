//! What has been drawn, with undo and redo.

use crate::brush::BrushKind;
use crate::color::Color;
use crate::geom::{pt, Bounds, Point};
use crate::smoothing::InkPoint;
use crate::text;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Item {
    /// Freehand strokes (`curved`) and the outlines of clean shapes.
    Stroke {
        brush: BrushKind,
        color: Color,
        curved: bool,
        lines: Vec<Vec<InkPoint>>,
    },
    /// Removes the paint below it, like a real eraser.
    Erase { points: Vec<InkPoint> },
    Text {
        text: String,
        color: Color,
        size: f32,
        at: Point,
    },
}

impl Item {
    pub fn bounds(&self) -> Option<Bounds> {
        let around = |points: &mut dyn Iterator<Item = &InkPoint>, reach: &dyn Fn(f32) -> f32| {
            let mut r: f32 = 0.0;
            let b = Bounds::around(points.map(|q| {
                r = r.max(q.r);
                q.p
            }))?;
            Some(b.inflate(reach(r) + 1.0))
        };
        match self {
            Item::Stroke { brush, lines, .. } => {
                let spec = brush.spec();
                around(&mut lines.iter().flatten(), &|r| spec.reach(r))
            }
            Item::Erase { points } => around(&mut points.iter(), &|r| r),
            Item::Text { text, size, at, .. } => {
                let m = text::measure(text, *size);
                Some(
                    Bounds {
                        min: *at,
                        max: *at + pt(m.x, m.y),
                    }
                    .inflate(size * 0.3),
                )
            }
        }
    }
}

#[derive(Debug)]
enum Undone {
    Add(Item),
    Replace(Item),
    Clear,
}

#[derive(Debug)]
enum Done {
    Add,
    /// The item that was there before.
    Replace(Item),
    Clear(Vec<Item>),
}

/// An ordered list of items plus its history. Only items are saved to disk.
#[derive(Debug, Default)]
pub struct Document {
    items: Vec<Item>,
    done: Vec<Done>,
    undone: Vec<Undone>,
}

/// Which part of the picture an edit touched.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Area(Bounds),
    Everything,
}

impl Document {
    pub fn from_items(items: Vec<Item>) -> Document {
        Document {
            items,
            ..Default::default()
        }
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    pub fn add(&mut self, item: Item) {
        self.items.push(item);
        self.done.push(Done::Add);
        self.undone.clear();
    }

    /// Puts `item` in place of the last one. Undo brings the old one back.
    pub fn replace_last(&mut self, item: Item) -> Option<Change> {
        let old = self.items.pop()?;
        let change = change_between(&old, &item);
        self.items.push(item);
        self.done.push(Done::Replace(old));
        self.undone.clear();
        Some(change)
    }

    pub fn clear(&mut self) -> Option<Change> {
        if self.items.is_empty() {
            return None;
        }
        self.done.push(Done::Clear(std::mem::take(&mut self.items)));
        self.undone.clear();
        Some(Change::Everything)
    }

    pub fn undo(&mut self) -> Option<Change> {
        match self.done.pop()? {
            Done::Add => {
                let item = self.items.pop()?;
                let change = change_of(&item);
                self.undone.push(Undone::Add(item));
                Some(change)
            }
            Done::Replace(old) => {
                let new = self.items.pop()?;
                let change = change_between(&old, &new);
                self.items.push(old);
                self.undone.push(Undone::Replace(new));
                Some(change)
            }
            Done::Clear(items) => {
                self.items = items;
                self.undone.push(Undone::Clear);
                Some(Change::Everything)
            }
        }
    }

    pub fn redo(&mut self) -> Option<Change> {
        match self.undone.pop()? {
            Undone::Add(item) => {
                let change = change_of(&item);
                self.items.push(item);
                self.done.push(Done::Add);
                Some(change)
            }
            Undone::Replace(new) => {
                let old = self.items.pop()?;
                let change = change_between(&old, &new);
                self.items.push(new);
                self.done.push(Done::Replace(old));
                Some(change)
            }
            Undone::Clear => {
                self.done.push(Done::Clear(std::mem::take(&mut self.items)));
                Some(Change::Everything)
            }
        }
    }
}

fn change_of(item: &Item) -> Change {
    item.bounds().map_or(Change::Everything, Change::Area)
}

fn change_between(a: &Item, b: &Item) -> Change {
    match (a.bounds(), b.bounds()) {
        (Some(a), Some(b)) => {
            Bounds::around([a.min, a.max, b.min, b.max]).map_or(Change::Everything, Change::Area)
        }
        _ => Change::Everything,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dot(x: f32) -> Item {
        Item::Stroke {
            brush: BrushKind::Pen,
            color: Color::BLACK,
            curved: true,
            lines: vec![vec![InkPoint {
                p: pt(x, 0.0),
                r: 2.0,
            }]],
        }
    }

    #[test]
    fn undo_and_redo_including_clear() {
        let mut d = Document::default();
        d.add(dot(1.0));
        d.add(dot(2.0));
        d.clear();
        assert!(d.is_empty());
        d.undo();
        assert_eq!(d.items().len(), 2);
        d.undo();
        assert_eq!(d.items().len(), 1);
        d.redo();
        d.redo();
        assert!(d.is_empty());
        d.undo();
        d.add(dot(3.0));
        assert!(!d.can_redo());
        assert_eq!(d.items().len(), 3);
    }

    #[test]
    fn undoing_a_replacement_gives_the_original_back() {
        let mut d = Document::default();
        d.add(dot(1.0));
        d.replace_last(dot(9.0));
        d.undo();
        assert_eq!(d.items().len(), 1);
        assert!(d.items()[0].bounds().unwrap().max.x < 5.0);
        d.redo();
        assert!(d.items()[0].bounds().unwrap().max.x > 5.0);
        d.undo();
        d.undo();
        assert!(d.is_empty());
    }

    #[test]
    fn items_survive_saving() {
        let json = serde_json::to_string(&vec![dot(1.0)]).unwrap();
        let back: Vec<Item> = serde_json::from_str(&json).unwrap();
        assert_eq!(back.len(), 1);
    }
}
