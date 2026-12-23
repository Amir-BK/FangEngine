// worldgen::trees - tree-style.js: which kind of tree stands at a point (treeKind) and its proportions (treeStyle, for plain
// pine / leafy / autumn trees; apple trees and the desert and swamp species are not ported).

use crate::hash::{mixed, unit};

pub const TREE_BASE_HEIGHT: f64 = 120.0;
pub const PINE: i32 = 0;
pub const LEAFY: i32 = 1;
pub const AUTUMN: i32 = 2;

const FOREST_LEAFY: f64 = 0.15;
const OPEN_LEAFY: f64 = 0.5;
const AUTUMN_SHARE: f64 = 1.0 / 6.0;

// 'pine', 'leafy' or 'autumn' by a hash of the position: a forest chunk (heightScale > 1) stays mostly pine.
pub fn tree_kind(x: f64, y: f64, height_scale: f64) -> i32 {
    let limit = if height_scale > 1.0 { FOREST_LEAFY } else { OPEN_LEAFY };
    if mixed(x, y, 5) >= limit {
        return PINE;
    }
    if mixed(x, y, 6) < AUTUMN_SHARE {
        return AUTUMN;
    }
    LEAFY
}

// Leafy tree blobs [dx, dy, z, radius, tone] for a tree of height ~116, scaled by height / 116.
pub const LEAFY_BLOBS: [[f64; 5]; 4] = [[0.0, 0.0, 78.0, 40.0, 1.0], [-24.0, 10.0, 62.0, 28.0, 0.0], [22.0, -12.0, 64.0, 30.0, 0.0], [6.0, 20.0, 92.0, 24.0, 1.0]];

#[derive(Clone, Copy)]
pub struct TreeStyle {
    pub kind: i32,
    pub height: f64,
    pub trunk_h: f64,
    pub trunk_r: f64,
    pub canopy_r: f64,
    pub layer_h: f64, // the cone height of the pine layers
    pub layer_r: [f64; 3],
    pub layer_z: [f64; 3],
    pub tint: f64,
    pub blobs: [[f64; 5]; 4], // x, y, z, radius, tone (scaled)
}

// treeStyle(x, y, heightScale) for a plain tree.
pub fn tree_style(x: f64, y: f64, height_scale: f64) -> TreeStyle {
    tree_style_of(x, y, height_scale, tree_kind(x, y, height_scale))
}

// The same proportions for a tree whose kind is given (one an edit file places), not drawn from the hash of its place.
pub fn tree_style_of(x: f64, y: f64, height_scale: f64, kind: i32) -> TreeStyle {
    let height = TREE_BASE_HEIGHT * height_scale * (0.75 + 0.5 * unit(x, y, 1));
    let trunk_h = height * (if kind == PINE { 0.28 } else { 0.42 });
    let k = height / 116.0;
    let mut blobs = [[0.0f64; 5]; 4];
    if kind != PINE {
        for i in 0..4 {
            blobs[i] = [LEAFY_BLOBS[i][0] * k, LEAFY_BLOBS[i][1] * k, LEAFY_BLOBS[i][2] * k, LEAFY_BLOBS[i][3] * k, LEAFY_BLOBS[i][4]];
        }
    }
    let trunk_r = 5.0 + 4.0 * unit(x, y, 2);
    let canopy_r = height * (0.26 + 0.1 * unit(x, y, 3));
    let h = (height - trunk_h) * 0.5;
    let z0 = trunk_h * 0.6;
    let step = (height - trunk_h) * 0.28;
    let z1 = z0 + step;
    let z2 = z1 + step;
    TreeStyle {
        kind: kind,
        height: height,
        trunk_h: trunk_h,
        trunk_r: trunk_r,
        canopy_r: canopy_r,
        layer_h: h,
        layer_r: [canopy_r, canopy_r * 0.72, canopy_r * 0.45],
        layer_z: [z0, z1, z2],
        tint: 0.8 + 0.4 * unit(x, y, 4),
        blobs: blobs,
    }
}
