// Added by Gryt-chat in 2026: a glass material for backdrops.
// Ported from rust-glass (github.com/MasterKPG/rust-glass), Copyright (c) 2026 Mohammad Amara,
// used under Apache-2.0 (it is MIT OR Apache-2.0). The fields and presets follow its `Material`.

use crate::Hsla;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Glass over what is painted behind an element: blurred, bent at its curved edge, lit and shaded.
/// Lengths are in logical pixels. Start from a preset and change what you need.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BackdropGlass {
    /// How far the curved edge bends the backdrop towards the middle.
    pub refraction: f32,
    /// Width of the curved edge, measured inwards from the outline.
    pub depth: f32,
    /// Bend the other way, in a thin ring at the outline.
    pub outer_refraction: f32,
    /// Width of that ring.
    pub outer_depth: f32,
    /// Outward bend in a wider zone further in, like the shoulder of a drop.
    pub pinch: f32,
    /// Width of the pinch zone.
    pub pinch_width: f32,
    /// 0 bends evenly all round, 1 bends only sideways.
    pub sideways: f32,
    /// Separation of colours at the edge, as a fraction of the bend.
    pub dispersion: f32,
    /// 0 separates colours evenly round the outline, 1 only in the corners.
    pub corner_dispersion: f32,
    /// Blur radius of the backdrop.
    pub blur: f32,
    /// Magnification of the backdrop. 1 keeps its size.
    pub magnify: f32,
    /// The range the backdrop's brightness is mapped to on light glass, darkest then brightest.
    pub light_range: (f32, f32),
    /// The same on dark glass.
    pub dark_range: (f32, f32),
    /// Colour saturation of the backdrop. 1 keeps it.
    pub saturation: f32,
    /// Strength of the bright edge that catches the light.
    pub rim: f32,
    /// Width of that edge.
    pub rim_width: f32,
    /// Part of the bright edge that shows all round, wherever the light is.
    pub rim_base: f32,
    /// Strength of the thin dark line just inside the outline.
    pub dark_edge: f32,
    /// Light from the surroundings that spills onto the edge.
    pub light_spill: f32,
    /// Glow on the side facing away from the light.
    pub inner_glow: f32,
    /// Shade on the side facing the light.
    pub inner_shadow: f32,
    /// Opacity of the drop shadow.
    pub shadow: f32,
    /// Blur radius of the drop shadow.
    pub shadow_radius: f32,
    /// Downward offset of the drop shadow.
    pub shadow_y: f32,
    /// How much of the colour of the light through the glass the shadow carries, 0 to 1.
    pub shadow_tint: f32,
    /// Coloured glass. The alpha is the strength of the colour.
    pub tint: Option<Hsla>,
    /// How much the tint follows the brightness behind it. 0 is a flat fill.
    pub tint_follow: f32,
    /// 0 for light glass with dark labels, 1 for dark glass with light labels.
    pub darkness: f32,
}

impl BackdropGlass {
    /// Controls and bars, readable over any content.
    pub const REGULAR: BackdropGlass = BackdropGlass {
        refraction: 17.0,
        depth: 13.0,
        outer_refraction: 3.0,
        outer_depth: 4.0,
        pinch: 0.0,
        pinch_width: 20.0,
        sideways: 0.0,
        dispersion: 0.10,
        corner_dispersion: 0.0,
        blur: 4.2,
        magnify: 1.0,
        light_range: (0.62, 1.0),
        dark_range: (0.06, 0.52),
        saturation: 1.45,
        rim: 0.75,
        rim_width: 0.8,
        rim_base: 0.34,
        dark_edge: 0.22,
        light_spill: 0.18,
        inner_glow: 0.16,
        inner_shadow: 0.05,
        shadow: 0.16,
        shadow_radius: 16.0,
        shadow_y: 6.0,
        shadow_tint: 0.35,
        tint: None,
        tint_follow: 1.0,
        darkness: 0.0,
    };

    /// Clear glass that stays transparent, for controls over pictures and video.
    pub const CLEAR: BackdropGlass = BackdropGlass {
        refraction: 24.0,
        depth: 18.0,
        outer_refraction: 4.0,
        outer_depth: 4.0,
        dispersion: 0.20,
        blur: 0.5,
        light_range: (0.10, 1.0),
        dark_range: (0.04, 0.92),
        saturation: 1.25,
        rim: 0.85,
        inner_glow: 0.12,
        inner_shadow: 0.07,
        ..BackdropGlass::REGULAR
    };

    /// Menus, sheets, dialogs and panels: thicker, with a deeper shadow and softer light.
    pub const THICK: BackdropGlass = BackdropGlass {
        refraction: 34.0,
        depth: 26.0,
        outer_refraction: 4.0,
        outer_depth: 5.0,
        dispersion: 0.10,
        blur: 11.0,
        light_range: (0.68, 1.0),
        dark_range: (0.09, 0.44),
        saturation: 1.6,
        shadow: 0.26,
        shadow_radius: 34.0,
        shadow_y: 14.0,
        light_spill: 0.26,
        inner_glow: 0.10,
        ..BackdropGlass::REGULAR
    };

    /// The same glass, dark (1) or light (0).
    pub const fn with_darkness(mut self, darkness: f32) -> Self {
        self.darkness = darkness;
        self
    }
}
