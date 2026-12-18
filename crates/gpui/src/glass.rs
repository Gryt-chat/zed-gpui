// Added by Gryt-chat in 2026: liquid glass over a backdrop.
// Ported from glass-effect-webgpu (github.com/jeantimex/glass-effect-webgpu) by jeantimex, MIT licence.
// The fields, their defaults and the light and dark tints follow its `GlassParams` and glass theme.

use crate::{BackdropBlur, Hsla, Rgba, hsla};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The profile of the curved edge, from the outline inwards.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum GlassSurface {
    /// A quarter circle.
    #[default]
    ConvexCircle,
    /// A squircle, flatter on top.
    ConvexSquircle,
    /// Hollow, bending the other way.
    Concave,
    /// A raised lip that falls into a hollow.
    Lip,
}

/// Glass over what is painted behind an element: bent at its curved edge by refraction, blurred,
/// tinted and lit. Lengths are in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BackdropGlass {
    /// The profile of the curved edge.
    pub surface: GlassSurface,
    /// Width of the curved edge.
    pub bezel_width: f32,
    /// Thickness of the flat glass under the edge.
    pub thickness: f32,
    /// 1.5 for glass. Higher bends more.
    pub refractive_index: f32,
    /// Scales the bend.
    pub scale_ratio: f32,
    /// The largest bend, as a fraction of the edge width.
    pub max_displacement: f32,
    /// Magnifies (above 0) or shrinks (below 0) what is behind.
    pub magnify: f32,
    /// Blur of the backdrop. A tenth of it is the mip level read.
    pub blur: f32,
    /// How much of the blur shows over the sharp backdrop.
    pub blur_opacity: f32,
    /// Extra blur towards the edge, or in bands at the top and bottom.
    pub progressive_blur: f32,
    /// Puts the progressive blur in bands at the top and bottom rather than round the edge.
    pub progressive_bands: bool,
    /// The glass colour, its alpha the strength.
    pub tint: Hsla,
    /// Strength of the white light on the edge.
    pub specular_opacity: f32,
    /// Width of the lit edge.
    pub specular_width: f32,
    /// Softness of the lit edge past its width.
    pub specular_blur: f32,
    /// Direction of the light, in radians. Only edges facing it are lit.
    pub specular_angle: f32,
    /// Saturation of the backdrop under the lit edge.
    pub specular_saturation: f32,
    /// White light only, without the saturation.
    pub specular_layered: bool,
    /// Opacity of the drop shadow.
    pub shadow_opacity: f32,
    /// Softness of the drop shadow.
    pub shadow_blur: f32,
    /// Offset of the drop shadow to the right.
    pub shadow_offset_x: f32,
    /// Offset of the drop shadow downwards.
    pub shadow_offset_y: f32,
    /// Splits the colours where the edge bends the backdrop.
    pub chromatic: bool,
    /// How far the colours split, as a fraction of the bend.
    pub chromatic_strength: f32,
    /// Scales the split.
    pub chromatic_base: f32,
}

impl BackdropGlass {
    /// The tint of light glass.
    pub const LIGHT_TINT: Hsla = Hsla { h: 0., s: 0., l: 1., a: 1. };
    /// The tint of dark glass, #222222.
    pub const DARK_TINT: Hsla = Hsla { h: 0., s: 0., l: 0.133, a: 1. };

    /// The same glass with this colour, at this strength.
    pub fn tinted(mut self, color: Hsla, strength: f32) -> Self {
        self.tint = hsla(color.h, color.s, color.l, strength.clamp(0., 1.));
        self
    }
}

impl Default for BackdropGlass {
    fn default() -> Self {
        Self {
            surface: GlassSurface::ConvexCircle,
            bezel_width: 45.,
            thickness: 10.,
            refractive_index: 1.5,
            scale_ratio: 1.,
            max_displacement: 0.8,
            magnify: 0.,
            blur: 0.,
            blur_opacity: 1.,
            progressive_blur: 0.,
            progressive_bands: false,
            tint: hsla(0., 0., 1., 0.),
            specular_opacity: 0.8,
            specular_width: 2.,
            specular_blur: 2.,
            specular_angle: std::f32::consts::FRAC_PI_3,
            specular_saturation: 4.,
            specular_layered: false,
            shadow_opacity: 0.1,
            shadow_blur: 30.,
            shadow_offset_x: 0.,
            shadow_offset_y: 15.,
            chromatic: true,
            chromatic_strength: 0.2,
            chromatic_base: 0.4,
        }
    }
}

/// `BackdropGlassParams` in the renderers' shaders, field for field. Lengths are device pixels.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct BackdropGlassParams {
    pub bounds: [f32; 4],
    pub clip: [f32; 4],
    pub center: [f32; 2],
    pub half_size: [f32; 2],
    pub viewport: [f32; 2],
    pub radius: f32,
    pub ppp: f32,
    pub shape_reference: f32,
    pub bezel_pixels: f32,
    pub bezel_width: f32,
    pub thickness: f32,
    pub surface: f32,
    pub refractive_index: f32,
    pub scale_ratio: f32,
    pub max_displacement: f32,
    pub magnify: f32,
    pub blur: f32,
    pub blur_opacity: f32,
    pub progressive_blur: f32,
    pub progressive_bands: f32,
    pub tint: [f32; 4],
    pub specular_opacity: f32,
    pub specular_width: f32,
    pub specular_blur: f32,
    pub specular_angle: f32,
    pub specular_saturation: f32,
    pub specular_layered: f32,
    pub shadow_opacity: f32,
    pub shadow_blur: f32,
    pub shadow_offset: [f32; 2],
    pub chromatic: f32,
    pub chromatic_strength: f32,
    pub chromatic_base: f32,
    pub opacity: f32,
    pub max_lod: f32,
}

#[doc(hidden)]
pub fn backdrop_glass_params(blur: &BackdropBlur, m: &BackdropGlass, viewport: [f32; 2], levels: u32) -> BackdropGlassParams {
    let s = blur.scale_factor.max(0.01);
    let b = blur.bounds;
    let (w, h) = (b.size.width.0.max(0.5), b.size.height.0.max(0.5));
    let corner = blur.corner_radii;
    let shape_reference = w.min(h) * 0.5;
    let radius = corner.top_left.0.max(corner.top_right.0).max(corner.bottom_right.0).max(corner.bottom_left.0).min(shape_reference);
    let shadow = [m.shadow_offset_x * s, m.shadow_offset_y * s];
    let grow = if m.shadow_opacity > 0. { m.shadow_blur * s + shadow[0].abs().max(shadow[1].abs()) } else { 0. } + 1.;
    let tint = Rgba::from(m.tint);
    let clip = blur.content_mask.bounds;
    BackdropGlassParams {
        bounds: [b.origin.x.0 - grow, b.origin.y.0 - grow, b.origin.x.0 + w + grow, b.origin.y.0 + h + grow],
        clip: [
            clip.origin.x.0.max(0.),
            clip.origin.y.0.max(0.),
            (clip.origin.x.0 + clip.size.width.0).min(viewport[0]),
            (clip.origin.y.0 + clip.size.height.0).min(viewport[1]),
        ],
        center: [b.origin.x.0 + w * 0.5, b.origin.y.0 + h * 0.5],
        half_size: [w * 0.5, h * 0.5],
        viewport,
        radius,
        ppp: s,
        shape_reference,
        bezel_pixels: (m.bezel_width * s).min(shape_reference),
        bezel_width: m.bezel_width * s,
        thickness: m.thickness * s,
        surface: m.surface as u32 as f32,
        refractive_index: m.refractive_index.max(1.),
        scale_ratio: m.scale_ratio,
        max_displacement: m.max_displacement,
        magnify: m.magnify,
        blur: m.blur.max(0.),
        blur_opacity: m.blur_opacity,
        progressive_blur: m.progressive_blur.max(0.),
        progressive_bands: if m.progressive_bands { 1. } else { 0. },
        tint: [tint.r, tint.g, tint.b, tint.a],
        specular_opacity: m.specular_opacity,
        specular_width: m.specular_width,
        specular_blur: m.specular_blur,
        specular_angle: m.specular_angle,
        specular_saturation: m.specular_saturation,
        specular_layered: if m.specular_layered { 1. } else { 0. },
        shadow_opacity: m.shadow_opacity.clamp(0., 1.),
        shadow_blur: m.shadow_blur.max(1.) * s,
        shadow_offset: shadow,
        chromatic: if m.chromatic { 1. } else { 0. },
        chromatic_strength: m.chromatic_strength,
        chromatic_base: m.chromatic_base,
        opacity: blur.opacity,
        max_lod: levels.saturating_sub(1) as f32,
    }
}

/// The deepest mip the glass reads, and how far round its outline it reads the backdrop.
#[doc(hidden)]
pub fn backdrop_glass_reach(g: &BackdropGlassParams) -> (u32, f32) {
    let lod = ((g.blur + g.progressive_blur * 50.) * 0.1).ceil().clamp(0., g.max_lod) as u32;
    let magnify = g.magnify.abs() * g.half_size[0].max(g.half_size[1]);
    (lod, g.bezel_pixels + magnify + 4. * (1u32 << lod) as f32 + 2.)
}
