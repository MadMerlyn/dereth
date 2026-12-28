//! Looks compared over made-up palettes: the same armour in two dyes, near misses, a coat against
//! leggings, several pieces under one name, and nothing to compare.

use dereth_client_model::{Weenie, World};
use dereth_primitives::ObjectId;
use dereth_protocol::types::Subpalette;

use super::{areas, difference, Area, By, Cache, Looks, Piece, DEFAULT_WITHIN};
use crate::gamedata::PluginGameData;
use crate::loot::{Character, Profile};

const GOLD: u32 = 0x0400_0001;
const BROWN: u32 = 0x0400_0002;
const BLUE: u32 = 0x0400_0003;
const GREEN: u32 = 0x0400_0004;
/// Gold a shade off: a twin the default takes.
const NEAR_GOLD: u32 = 0x0400_0005;
/// Gold two shades off: close to see, but past the default.
const PALE_GOLD: u32 = 0x0400_0006;

/// Palettes of one color each, darker over the first half.
#[derive(Debug)]
struct Palettes;

impl PluginGameData for Palettes {
    fn read_cell(&self, _: u32) -> Option<Vec<u8>> {
        None
    }

    fn read_portal(&self, id: u32) -> Option<Vec<u8>> {
        let rgb: u32 = match id {
            GOLD => 0xD2_94_07,
            BROWN => 0x5C_1F_05,
            BLUE => 0x24_4D_A4,
            GREEN => 0x21_4A_18,
            NEAR_GOLD => 0xD0_92_0A,
            PALE_GOLD => 0xC0_88_18,
            _ => return None,
        };
        let mut bytes = id.to_le_bytes().to_vec();
        bytes.extend(2048_u32.to_le_bytes());
        for i in 0..2048 {
            let shade = if i < 1024 {
                (rgb >> 1) & 0x7F_7F_7F
            } else {
                rgb
            };
            bytes.extend((0xFF00_0000 | shade).to_le_bytes());
        }
        Some(bytes)
    }
}

/// An item of `world` dyed as `dyes` say: (first entry, entries, palette).
fn dyed(world: &mut World, id: u32, name: &str, dyes: &[(u32, u32, u32)]) -> ObjectId {
    let id = ObjectId(id);
    let mut w = Weenie::new(id);
    w.pwd.name = name.into();
    w.palettes = dyes
        .iter()
        .map(|&(offset, count, sub_id)| Subpalette {
            sub_id,
            offset: u8::try_from(offset / 8).unwrap(),
            num_colors: u8::try_from(count / 8).unwrap(),
        })
        .collect();
    world.tables.weenies.insert(id, w);
    id
}

fn coat(world: &mut World, id: u32, main: u32, trim: u32) -> ObjectId {
    let dyes = [(640, 96, main), (1728, 192, main), (576, 64, trim)];
    dyed(world, id, "Amuli Coat", &dyes)
}

fn leggings(world: &mut World, id: u32, main: u32, trim: u32) -> ObjectId {
    let dyes = [(1088, 128, main), (1216, 64, trim)];
    dyed(world, id, "Amuli Leggings", &dyes)
}

fn saved(world: &World, name: &str, items: &[ObjectId]) -> Looks {
    let mut looks = Looks::default();
    for &id in items {
        looks.save(
            name,
            Piece {
                name: world.weenie(id).unwrap().pwd.name.clone(),
                areas: areas(world, id),
            },
        );
    }
    looks
}

fn far(looks: &Looks, world: &World, name: &str, item: ObjectId) -> Option<(f64, By)> {
    looks.distance(
        &mut Cache::default(),
        &Palettes,
        0.0,
        name,
        &areas(world, item),
    )
}

#[test]
fn the_same_armour_is_taken_in_its_own_dyes_or_near_twins_and_no_others() {
    let mut w = World::new();
    let gsa = coat(&mut w, 1, GOLD, BROWN);
    let looks = saved(&w, "GSA", &[gsa]);
    let same = coat(&mut w, 2, GOLD, BROWN);
    assert_eq!(far(&looks, &w, "gsa", same), Some((0.0, By::Areas)));

    let near = coat(&mut w, 3, NEAR_GOLD, BROWN);
    let (d, _) = far(&looks, &w, "GSA", near).unwrap();
    assert!(d > 0.0 && d <= DEFAULT_WITHIN, "a near twin: {d}");

    let miss = coat(&mut w, 4, PALE_GOLD, BROWN);
    let (d, _) = far(&looks, &w, "GSA", miss).unwrap();
    assert!(d > DEFAULT_WITHIN, "a near miss: {d}");

    let blue = coat(&mut w, 5, BLUE, BROWN);
    assert!(far(&looks, &w, "GSA", blue).unwrap().0 > 20.0);
    // One area out is enough: each is compared with the same area.
    let other_trim = coat(&mut w, 6, GOLD, GREEN);
    assert!(far(&looks, &w, "GSA", other_trim).unwrap().0 > DEFAULT_WITHIN);
}

#[test]
fn leggings_are_compared_with_a_coat_by_their_main_colours() {
    let mut w = World::new();
    let gsa = coat(&mut w, 1, GOLD, BROWN);
    let looks = saved(&w, "GSA", &[gsa]);
    let legs = leggings(&mut w, 2, GOLD, BROWN);
    assert_eq!(far(&looks, &w, "GSA", legs), Some((0.0, By::MainColours)));
    // Which of the two covers more does not matter.
    let turned = leggings(&mut w, 3, BROWN, GOLD);
    assert_eq!(far(&looks, &w, "GSA", turned).unwrap().0, 0.0);
    // Either side having a main colour the other lacks is a difference.
    let plain = leggings(&mut w, 4, GOLD, GOLD);
    assert!(far(&looks, &w, "GSA", plain).unwrap().0 > 20.0);
    let odd = leggings(&mut w, 5, GOLD, BLUE);
    assert!(far(&looks, &w, "GSA", odd).unwrap().0 > 20.0);
}

#[test]
fn any_piece_saved_under_a_name_can_match() {
    let mut w = World::new();
    let one = coat(&mut w, 1, GOLD, BROWN);
    let two = coat(&mut w, 2, BLUE, GREEN);
    let looks = saved(&w, "Favourites", &[one, two, two]);
    assert_eq!(looks.0[0].pieces.len(), 2, "the same dyes are saved once");
    let blue = coat(&mut w, 3, BLUE, GREEN);
    assert_eq!(far(&looks, &w, "Favourites", blue).unwrap().0, 0.0);
}

#[test]
fn an_unsaved_look_and_an_item_without_dyes_match_nothing() {
    let mut w = World::new();
    let gsa = coat(&mut w, 1, GOLD, BROWN);
    let plain = dyed(&mut w, 2, "Pyreal", &[]);
    let looks = saved(&w, "GSA", &[gsa]);
    assert_eq!(far(&looks, &w, "Nobody", gsa), None);
    assert_eq!(far(&looks, &w, "GSA", plain), None);
    assert!(areas(&w, plain).is_empty());
}

#[test]
fn a_rule_takes_by_its_look_without_asking_for_an_appraisal() {
    let p = Profile::read(
        "keep \"Amuli that looks like GSA\"\n    name ~ \"^Amuli (Coat|Leggings)$\"\n    \
         looks like \"GSA\"\n",
    )
    .unwrap();
    assert_eq!(p.look_names(), ["GSA"]);
    assert_eq!(p.rules[0].conditions()[1], "looks like \"GSA\" (within 5)");
    let mut w = World::new();
    let item = coat(&mut w, 1, GOLD, BROWN);
    let mut ch = Character::default();
    for (distance, taken) in [(None, false), (Some(5.0), true), (Some(5.1), false)] {
        ch.looks.clear();
        if let Some(d) = distance {
            ch.looks.insert("gsa".into(), d);
        }
        assert_eq!(p.classify(&w, &ch, item).is_some(), taken, "{distance:?}");
        assert!(!p.needs_appraisal(&w, &ch, item), "{distance:?}");
    }
    let wider = Profile::read("keep \"w\"\n    looks like \"GSA\" within 10\n").unwrap();
    assert!(wider.classify(&w, &ch, item).is_some());
}

#[test]
fn the_looks_file_reads_back_as_it_was_written() {
    let mut w = World::new();
    let gsa = coat(&mut w, 1, GOLD, BROWN);
    let looks = saved(&w, "Greater Shadow", &[gsa]);
    let mut cache = Cache::default();
    let text = looks.write(|a| cache.colour(&Palettes, 0.0, a));
    assert!(text.contains("look \"Greater Shadow\""), "{text}");
    assert!(
        text.contains("area 1728 192 04000001 D29407"),
        "the colour is written for the reader: {text}"
    );
    assert_eq!(Looks::read(&text), looks);
    let mut less = looks.clone();
    assert!(less.remove("greater shadow"));
    assert!(!less.remove("greater shadow"));
    let area = Area {
        offset: 0,
        count: 8,
        palette: 0x0400_0099,
    };
    assert_eq!(cache.colour(&Palettes, 0.0, area), None, "no such palette");
    assert_eq!(difference([1, 2, 3], [1, 2, 3]), 0.0);
}

#[test]
fn a_saved_look_of_an_item_compares_as_the_item_does() {
    let mut world = World::default();
    let gold = coat(&mut world, 1, GOLD, BROWN);
    let pale = coat(&mut world, 2, PALE_GOLD, BROWN);
    let stored = |w: &World, id| {
        let mut look = dereth_plugin_api::model::ModelLook {
            setup: 0x0200_0001,
            scale: 1.0,
            ..Default::default()
        };
        look.colors = w
            .weenie(id)
            .unwrap()
            .palettes
            .iter()
            .map(|s| (s.sub_id, s.offset, s.num_colors))
            .collect();
        super::areas_of(&look)
    };
    assert_eq!(stored(&world, gold), areas(&world, gold));
    let mut cache = Cache::default();
    let mut how =
        |a: &[Area], b: &[Area], how| super::match_colours(&mut cache, &Palettes, 0.0, a, b, how);
    let live = how(&areas(&world, pale), &areas(&world, gold), super::How::Same);
    let saved = how(
        &stored(&world, pale),
        &stored(&world, gold),
        super::How::Same,
    );
    assert_eq!(live, saved);
    assert!(live.unwrap().0 > DEFAULT_WITHIN);
}

#[test]
fn a_piece_with_one_of_the_colours_shares_it_but_is_not_the_same() {
    let mut world = World::default();
    let worn = coat(&mut world, 1, GOLD, BROWN);
    let other = coat(&mut world, 2, BLUE, BROWN);
    let (worn, other) = (areas(&world, worn), areas(&world, other));
    let mut cache = Cache::default();
    let mut how = |how| super::match_colours(&mut cache, &Palettes, 0.0, &other, &worn, how);
    let (same, colour) = how(super::How::Same).unwrap();
    assert!(same > DEFAULT_WITHIN && colour.is_none(), "{same}");
    let (shares, colour) = how(super::How::Shares).unwrap();
    // Brown, halved as the palettes are below entry 1024, over the trim's area.
    assert_eq!((shares, colour), (0.0, Some([0x2E, 0x0F, 0x02])));
}

#[test]
fn an_item_with_no_dyes_matches_nothing() {
    let mut world = World::default();
    let coat = coat(&mut world, 1, GOLD, BROWN);
    let plain = areas(&world, coat);
    let mut cache = Cache::default();
    for how in [super::How::Same, super::How::Shares] {
        assert_eq!(
            super::match_colours(&mut cache, &Palettes, 0.0, &[], &plain, how),
            None
        );
    }
}

#[test]
fn an_items_model_is_its_shape_and_dyes_and_nothing_where_the_shape_is_unknown() {
    let mut world = World::default();
    let id = coat(&mut world, 1, GOLD, BROWN);
    assert_eq!(super::model(&world, id), None);
    let w = world.tables.weenies.get_mut(id).unwrap();
    w.model.setup = 0x0200_0001;
    w.model.scale = 1.5;
    let look = super::model(&world, id).expect("a model");
    assert_eq!((look.setup, look.colors.len()), (0x0200_0001, 3));
    assert_eq!(super::areas_of(&look), areas(&world, id));
    assert_eq!(super::model(&world, ObjectId(99)), None);
}
