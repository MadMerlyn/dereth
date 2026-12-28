//! The item model a plugin's window shows (`ui.model`): the model the plugin windows' board
//! answers ([`dereth_plugin_ui::model`]), built into its own preview space, framed by its
//! bounding box and turned. It draws where the draw list marks it ([`DrawList::previews`]); the
//! space is let go of whenever no node in view shows it.

use std::sync::Arc;

use dereth_client_contract::overlay::{PreviewLight, PreviewSpace};
use dereth_client_runtime::present::Presentation;
use dereth_client_runtime::shell::Shell;
use dereth_plugin_api::model::ModelLook;
use dereth_plugin_ui::model::{self as board, Request};
use dereth_primitives::num::math;
use dereth_primitives::{DataId, Vec3};

use crate::draw::Rect;
use crate::runtime::Cx;

/// The lens: how much it takes in from top to bottom, radians.
const FOV: f32 = 0.6;
/// How far down the camera looks, degrees, so a model lying flat shows.
const PITCH: f32 = 22.0;
/// The room left round a model.
const MARGIN: f32 = 1.08;

/// How large a model is, once built: what keeps it framed the same as it turns.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Size {
    /// The radius of the upright cylinder round it, about its middle.
    radius: f32,
    /// Half its height.
    half_height: f32,
    /// How far round it starts, degrees: one longer away from the camera than across it starts
    /// side on.
    turned: f32,
}

/// The model built into the space now.
#[derive(Debug, Default)]
pub(crate) struct ModelPreview {
    built: Option<(ModelLook, Size)>,
}

/// Where the camera stands, to look down [`PITCH`] degrees at `middle` and take in a cylinder of
/// `size` whole in a box `aspect` times as wide as it is tall.
fn camera(middle: Vec3, size: (f32, f32), aspect: f32) -> Vec3 {
    let (radius, half_height) = size;
    let down = PITCH.to_radians();
    let (sin, cos) = (math::sinf(down), math::cosf(down));
    let half = math::tanf(FOV / 2.0);
    // The distance at which the farthest point of the rims just reaches the box's top or bottom
    // (at the front or back of the cylinder), and its side (anywhere round it).
    let mut distance =
        radius * math::hypotf(1.0 / (half * aspect.max(0.05)), cos) + half_height * sin;
    for y in [-radius, radius] {
        for z in [-half_height, half_height] {
            distance = distance.max((y * sin + z * cos).abs() / half - y * cos + z * sin);
        }
    }
    let distance = distance * MARGIN;
    Vec3::new(
        middle.x,
        middle.y - distance * cos,
        middle.z + distance * sin,
    )
}

fn objdesc(look: &ModelLook) -> dereth_animation::parts::ObjDesc {
    use dereth_animation::parts::{AnimPartChange, ObjDesc, PaletteRange, TextureMapChange};
    ObjDesc {
        part_changes: look
            .parts
            .iter()
            .map(|&(part, model)| AnimPartChange {
                part_index: u32::from(part),
                part_id: DataId(model),
            })
            .collect(),
        texture_changes: look
            .textures
            .iter()
            .map(|&(part, old, new)| TextureMapChange {
                part_index: u32::from(part),
                old_texture: DataId(old),
                new_texture: DataId(new),
            })
            .collect(),
        palette_id: DataId(look.palette),
        subpalettes: look
            .colors
            .iter()
            .map(|&(palette, offset, length)| PaletteRange {
                palette_set: DataId(palette),
                offset: u32::from(offset),
                length: u32::from(length),
            })
            .collect(),
    }
}

/// The whole pixels of `r`.
fn pixels(r: Rect) -> [i32; 4] {
    let px = |v: f32| dereth_primitives::num::to_i32(v.round());
    [px(r.x), px(r.y), px(r.w), px(r.h)]
}

impl ModelPreview {
    /// Forget what was built: another interface has had the preview spaces.
    pub(crate) fn forget(&mut self) {
        self.built = None;
    }

    /// Bring the space in line with the board for this frame, `full` the box the draw list marks
    /// for it (none while the node is waiting its turn) and `dt` the time passed. Outside the
    /// frame bracket.
    pub(crate) fn update<S: Shell>(&mut self, cx: &mut Cx<'_, S>, full: Option<Rect>, dt: f64) {
        let id = PreviewSpace::Model;
        let store = Arc::clone(cx.store());
        let store = &*store;
        let assets = Arc::clone(cx.anim_assets());
        let present = cx.present_mut();
        let Some(Request { look, heading }) = board::end_frame() else {
            if self.built.take().is_some() {
                present.preview_release(id);
            }
            return;
        };
        if present.preview_ensure(id, &assets) {
            self.built = None;
        }
        if self.built.as_ref().is_none_or(|(built, _)| *built != look) {
            // The last model's textures go before the next one's come.
            if self.built.take().is_some() {
                present.preview_release(id);
                present.preview_ensure(id, &assets);
            }
            let Some(size) = build(present, store, &look) else {
                tracing::warn!(target: "dereth_horizon", "a plugin's model {:08X} did not load", look.setup);
                present.preview_release(id);
                board::fail(&look);
                return;
            };
            self.built = Some((look, size));
        }
        let (Some((_, size)), Some(full)) = (self.built.as_ref(), full) else {
            return;
        };
        present.preview_set_heading(id, 0, (heading + size.turned).rem_euclid(360.0));
        present.preview_use_time(id, dt);
        let Some(bounds) = present.preview_object_bounding_box(id, 0, store) else {
            return;
        };
        let middle = Vec3::new(
            (bounds.min.x + bounds.max.x) / 2.0,
            (bounds.min.y + bounds.max.y) / 2.0,
            (bounds.min.z + bounds.max.z) / 2.0,
        );
        let at = camera(
            middle,
            (size.radius, size.half_height),
            full.w / full.h.max(1.0),
        );
        present.preview_set_fov(id, FOV);
        present.preview_set_camera_position(id, at);
        present.preview_set_camera_direction_degrees(id, Vec3::new(-PITCH, 0.0, 0.0));
        present.preview_set_window(id, Some(pixels(full)));
    }
}

/// Put `look` into the empty space, scaled to about a metre across; its size there, or `None`
/// when it does not load or draws nothing.
fn build<P: Presentation + ?Sized>(
    present: &mut P,
    store: &dereth_dat::RetailDatStore,
    look: &ModelLook,
) -> Option<Size> {
    use dereth_ui_screens::panels::inventory::paper_doll as pd;
    let id = PreviewSpace::Model;
    present.preview_set_light(
        id,
        PreviewLight::Directional,
        pd::LIGHT_INTENSITY,
        Vec3::new(
            pd::LIGHT_DIRECTION.0,
            pd::LIGHT_DIRECTION.1,
            pd::LIGHT_DIRECTION.2,
        ),
    );
    let added =
        present.preview_add_object_dressed(id, store, DataId(look.setup), Some(&objdesc(look)));
    if !matches!(added, Ok(Some(_))) {
        return None;
    }
    let extent = |present: &mut P, scale: f32| {
        present.preview_set_scale(id, 0, scale);
        let b = present.preview_object_bounding_box(id, 0, store)?;
        let half = (
            (b.max.x - b.min.x) / 2.0,
            (b.max.y - b.min.y) / 2.0,
            (b.max.z - b.min.z) / 2.0,
        );
        let largest = half.0.max(half.1).max(half.2);
        (largest.is_finite() && largest > 1e-6).then_some((half, largest))
    };
    // A ring and an axe alike are brought to one size, so neither is lost against the camera's
    // near plane.
    let (_, largest) = extent(present, look.scale)?;
    let (half, _) = extent(present, look.scale * 0.5 / largest)?;
    Some(Size {
        radius: math::hypotf(half.0, half.1),
        half_height: half.2,
        turned: if half.1 > half.0 { 90.0 } else { 0.0 },
    })
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (experimental Horizon interface)
    use super::{camera, math, FOV, PITCH};
    use dereth_primitives::Vec3;

    /// Whether every point of the cylinder's two rims lands inside the box, and how close the
    /// farthest one comes to its edge (1 is the edge).
    fn reach(size: (f32, f32), aspect: f32) -> f32 {
        let (radius, half) = size;
        let middle = Vec3::new(3.0, -2.0, 1.0);
        let eye = camera(middle, size, aspect);
        let down = PITCH.to_radians();
        let (sin, cos) = (math::sinf(down), math::cosf(down));
        let tan = math::tanf(FOV / 2.0);
        let mut far = 0.0_f32;
        for step in 0..72_u8 {
            let a = (f32::from(step) * 5.0).to_radians();
            let (ring_x, ring_y) = (radius * math::cosf(a), radius * math::sinf(a));
            for z in [-half, half] {
                let p = (
                    middle.x + ring_x - eye.x,
                    middle.y + ring_y - eye.y,
                    middle.z + z - eye.z,
                );
                let depth = p.1 * cos - p.2 * sin;
                let up = p.1 * sin + p.2 * cos;
                assert!(depth > 0.0);
                far = far
                    .max((up / (depth * tan)).abs())
                    .max((p.0 / (depth * tan * aspect)).abs());
            }
        }
        far
    }

    /// A flat thing, a tall thin one and a wide one are each held whole and fill the box well,
    /// in square, tall and wide boxes.
    #[test]
    fn every_shape_is_framed_whole_and_large() {
        for size in [(0.5, 0.01), (0.02, 0.5), (0.5, 0.5), (0.7, 0.05)] {
            for aspect in [1.0, 0.5, 2.0] {
                let far = reach(size, aspect);
                assert!(far <= 1.0, "{size:?} at {aspect} reaches {far}");
                assert!(far > 0.85, "{size:?} at {aspect} reaches only {far}");
            }
        }
    }
}
