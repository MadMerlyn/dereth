//! Figures "as buffed": the item's own figure from its appraisal, without what the enchantments on
//! it now add, with what its own cantrips will add. Written from a description of how VTank's
//! looter behaves.
//!
//! An appraisal marks an enchantment in its spell list with the high bit; the rest are the item's
//! own spells.

use dereth_client_model::World;
use dereth_primitives::ObjectId;

use super::spells::{Figure, CANTRIPS, SPELLS};
use crate::reads::{self, FLOAT_EXTRA, INT_EXTRA};

/// Max damage.
pub(super) const MAX_DAMAGE: u32 = INT_EXTRA + 34;
/// Armor level.
pub(super) const ARMOR_LEVEL: u32 = 28;
/// Elemental damage against monsters.
pub(super) const ELEMENTAL: u32 = 152;
/// Attack bonus.
pub(super) const ATTACK: u32 = FLOAT_EXTRA + 12;
/// Melee defense bonus.
pub(super) const DEFENSE: u32 = 29;
/// Mana conversion.
pub(super) const MANA: u32 = 144;

const VARIANCE: u32 = FLOAT_EXTRA + 11;
pub(super) const DAMAGE_BONUS: u32 = FLOAT_EXTRA + 14;
const ELEMENTAL_BONUS: u32 = 204;
const RATINGS: [u32; 8] = [370, 371, 372, 373, 374, 375, 376, 379];
const ENCHANTMENT: u32 = 0x8000_0000;

/// `raw` changed by the item's spells that change `figure`.
fn changed(world: &World, item: ObjectId, figure: Figure, raw: f64) -> f64 {
    let of = |spell: u32| {
        SPELLS
            .iter()
            .find(|(id, f, _)| *id == spell && *f == figure)
            .map(|(_, _, amount)| *amount)
    };
    let mut value = raw;
    let spells = reads::spells(world, item);
    for s in spells.iter().filter(|s| **s & ENCHANTMENT != 0) {
        if let Some(amount) = of(s & !ENCHANTMENT) {
            if figure == Figure::Mana {
                value /= amount;
            } else {
                value -= amount;
            }
        }
    }
    for s in spells.iter().filter(|s| CANTRIPS.contains(s)) {
        value += of(*s).unwrap_or(0.0);
    }
    value
}

/// A whole number figure as buffed, 0 where the item has none.
#[allow(clippy::cast_precision_loss)]
pub(super) fn int(world: &World, item: ObjectId, key: u32) -> f64 {
    let raw = reads::int(world, item, key).unwrap_or(0) as f64;
    match key {
        MAX_DAMAGE => changed(world, item, Figure::Damage, raw),
        ARMOR_LEVEL => changed(world, item, Figure::Armor, raw),
        _ => raw,
    }
}

/// A fraction figure as buffed, 0 where the item has none.
pub(super) fn float(world: &World, item: ObjectId, key: u32) -> f64 {
    let raw = reads::float(world, item, key).unwrap_or(0.0);
    let figure = match key {
        ELEMENTAL => Figure::Elemental,
        ATTACK => Figure::Attack,
        DEFENSE => Figure::Defense,
        MANA => Figure::Mana,
        _ => return raw,
    };
    changed(world, item, figure, raw)
}

/// A missile weapon's damage as buffed, -1 where one of its three figures is missing.
pub(super) fn missile_damage(world: &World, item: ObjectId) -> f64 {
    let (Some(_), Some(bonus), Some(elemental)) = (
        reads::int(world, item, MAX_DAMAGE),
        reads::float(world, item, DAMAGE_BONUS),
        reads::int(world, item, ELEMENTAL_BONUS),
    ) else {
        return -1.0;
    };
    #[allow(clippy::cast_precision_loss)]
    let elemental = elemental as f64;
    int(world, item, MAX_DAMAGE) + (bonus - 1.0) * 100.0 / 3.0 + elemental
}

/// The middle of a weapon's least and most damage, the most as buffed.
pub(super) fn middle_damage(world: &World, item: ObjectId) -> f64 {
    let variance = reads::float(world, item, VARIANCE).unwrap_or(0.0);
    int(world, item, MAX_DAMAGE) * (2.0 - variance) / 2.0
}

/// The item's ratings together, -1 where it has none.
pub(super) fn total_ratings(world: &World, item: ObjectId) -> f64 {
    let ratings: Vec<i64> = RATINGS
        .iter()
        .filter_map(|&k| reads::int(world, item, k))
        .collect();
    if ratings.is_empty() {
        return -1.0;
    }
    #[allow(clippy::cast_precision_loss)]
    let total = ratings.iter().sum::<i64>() as f64;
    total
}
