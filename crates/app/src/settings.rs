//! Preferences remembered between lessons.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use teach_core::brush::BrushKind;
use teach_core::color::{rgb, Color};
use teach_ui::{Action, PanelKind};

pub const FILE: &str = "settings.json";

/// A shortcut that works in every app: Ctrl+Shift plus a key.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shortcut {
    pub key: char,
    pub action: Action,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub brush: BrushKind,
    pub sizes: BTreeMap<BrushKind, f32>,
    pub eraser_size: f32,
    pub text_size: f32,
    pub smoothing: f32,
    pub clean_shapes: bool,
    /// Copied pictures join the class summary.
    pub keep_copies: bool,
    pub color: Color,
    pub recent: Vec<Color>,
    pub hidden_from_share: bool,
    pub dark_board: bool,
    pub collapsed: bool,
    pub screen: usize,
    /// Top left corner of the toolbar, in screen pixels.
    pub toolbar: Option<(i32, i32)>,
    /// Panels the user keeps open, and where they were left.
    pub pinned: Vec<PanelKind>,
    pub panel_places: BTreeMap<PanelKind, (i32, i32)>,
    pub shortcuts: Vec<Shortcut>,
}

impl Default for Settings {
    fn default() -> Self {
        let shortcuts = [
            ('1', Action::Draw),
            ('2', Action::Zoom),
            ('3', Action::ToggleBoard),
            ('4', Action::PickColor),
            ('5', Action::Copy),
            ('6', Action::Save),
        ]
        .map(|(key, action)| Shortcut { key, action })
        .to_vec();
        Settings {
            brush: BrushKind::Pen,
            sizes: BTreeMap::new(),
            eraser_size: 36.0,
            text_size: 32.0,
            smoothing: 0.45,
            clean_shapes: true,
            keep_copies: true,
            color: rgb(229, 57, 53),
            recent: Vec::new(),
            hidden_from_share: true,
            dark_board: true,
            collapsed: false,
            screen: 0,
            toolbar: None,
            pinned: Vec::new(),
            panel_places: BTreeMap::new(),
            shortcuts,
        }
    }
}

impl Settings {
    /// Unreadable settings are replaced by the defaults, never fatal.
    pub fn parse(data: Option<Vec<u8>>) -> Settings {
        data.and_then(|d| serde_json::from_slice(&d).ok())
            .unwrap_or_default()
    }

    pub fn to_json(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).unwrap_or_default()
    }

    pub fn size_of(&self, brush: BrushKind) -> f32 {
        let spec = brush.spec();
        self.sizes
            .get(&brush)
            .copied()
            .unwrap_or(spec.default_size)
            .clamp(spec.sizes.0, spec.sizes.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_survive_damage() {
        let mut s = Settings::default();
        s.sizes.insert(BrushKind::Brush, 22.0);
        assert_eq!(Settings::parse(Some(s.to_json())), s);
        assert_eq!(
            Settings::parse(Some(b"{ not json".to_vec())),
            Settings::default()
        );
        // Files from older versions miss fields.
        let old = Settings::parse(Some(b"{\"smoothing\":0.9}".to_vec()));
        assert_eq!(old.smoothing, 0.9);
        assert_eq!(old.brush, BrushKind::Pen);
    }
}
