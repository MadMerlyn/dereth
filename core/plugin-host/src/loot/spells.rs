//! The spells on an item that change a figure a loot profile reads as buffed, and by how much:
//! as each spell's own description in the game's spell table says.

/// The figure a spell changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Figure {
    /// Max damage, in points.
    Damage,
    /// Armor level, in points.
    Armor,
    /// Elemental damage against monsters, a share.
    Elemental,
    /// Attack bonus, a share.
    Attack,
    /// Melee defense bonus, a share.
    Defense,
    /// Mana conversion, which a spell multiplies.
    Mana,
}
/// Each spell by its number: the figure it changes and the amount, or for mana conversion the
/// factor. A harmful spell's amount is negative, its factor under 1.
#[rustfmt::skip]
pub(super) const SPELLS: &[(u32, Figure, f64)] = &[
    (35, Figure::Damage, 2.0), // Aura of Blood Drinker Self I
    (36, Figure::Damage, -2.0), // Blood Loather I
    (51, Figure::Armor, 20.0), // Impenetrability I
    (1469, Figure::Mana, 0.9), // Hermetic Void I
    (1470, Figure::Mana, 0.8), // Hermetic Void II
    (1471, Figure::Mana, 0.7), // Hermetic Void III
    (1472, Figure::Mana, 0.6), // Hermetic Void IV
    (1473, Figure::Mana, 0.5), // Hermetic Void V
    (1474, Figure::Mana, 0.4), // Hermetic Void VI
    (1475, Figure::Mana, 1.1), // Aura of Hermetic Link Self I
    (1476, Figure::Mana, 1.2), // Aura of Hermetic Link Self II
    (1477, Figure::Mana, 1.3), // Aura of Hermetic Link Self III
    (1478, Figure::Mana, 1.4), // Aura of Hermetic Link Self IV
    (1479, Figure::Mana, 1.5), // Aura of Hermetic Link Self V
    (1480, Figure::Mana, 1.6), // Aura of Hermetic Link Self VI
    (1482, Figure::Armor, 50.0), // Impenetrability II
    (1483, Figure::Armor, 75.0), // Impenetrability III
    (1484, Figure::Armor, 100.0), // Impenetrability IV
    (1485, Figure::Armor, 150.0), // Impenetrability V
    (1486, Figure::Armor, 200.0), // Impenetrability VI
    (1487, Figure::Armor, -20.0), // Brittlemail I
    (1488, Figure::Armor, -50.0), // Brittlemail II
    (1489, Figure::Armor, -75.0), // Brittlemail III
    (1490, Figure::Armor, -100.0), // Brittlemail IV
    (1491, Figure::Armor, -150.0), // Brittlemail V
    (1492, Figure::Armor, -200.0), // Brittlemail VI
    (1587, Figure::Attack, 0.025), // Aura of Heart Seeker Self I
    (1588, Figure::Attack, 0.05), // Aura of Heart Seeker Self II
    (1589, Figure::Attack, 0.075), // Aura of Heart Seeker Self III
    (1590, Figure::Attack, 0.1), // Aura of Heart Seeker Self IV
    (1591, Figure::Attack, 0.125), // Aura of Heart Seeker Self V
    (1592, Figure::Attack, 0.15), // Aura of Heart Seeker Self VI
    (1593, Figure::Attack, -0.025), // Turn Blade I
    (1594, Figure::Attack, -0.05), // Turn Blade II
    (1595, Figure::Attack, -0.075), // Turn Blade III
    (1596, Figure::Attack, -0.1), // Turn Blade IV
    (1597, Figure::Attack, -0.125), // Turn Blade V
    (1598, Figure::Attack, -0.15), // Turn Blade VI
    (1599, Figure::Defense, 0.03), // Aura of Defender Self I
    (1601, Figure::Defense, 0.05), // Aura of Defender Self II
    (1602, Figure::Defense, 0.075), // Aura of Defender Self III
    (1603, Figure::Defense, 0.1), // Aura of Defender Self IV
    (1604, Figure::Defense, 0.13), // Aura of Defender Self V
    (1605, Figure::Defense, 0.15), // Aura of Defender Self VI
    (1606, Figure::Defense, -0.03), // Lure Blade I
    (1607, Figure::Defense, -0.05), // Lure Blade II
    (1608, Figure::Defense, -0.075), // Lure Blade III
    (1609, Figure::Defense, -0.1), // Lure Blade IV
    (1610, Figure::Defense, -0.13), // Lure Blade V
    (1611, Figure::Defense, -0.15), // Lure Blade VI
    (1612, Figure::Damage, 4.0), // Aura of Blood Drinker Self II
    (1613, Figure::Damage, 8.0), // Aura of Blood Drinker Self III
    (1614, Figure::Damage, 12.0), // Aura of Blood Drinker Self IV
    (1615, Figure::Damage, 16.0), // Aura of Blood Drinker Self V
    (1616, Figure::Damage, 20.0), // Aura of Blood Drinker Self VI
    (1617, Figure::Damage, -4.0), // Blood Loather II
    (1618, Figure::Damage, -8.0), // Blood Loather III
    (1619, Figure::Damage, -12.0), // Blood Loather IV
    (1620, Figure::Damage, -16.0), // Blood Loather V
    (1621, Figure::Damage, -20.0), // Blood Loather VI
    (1994, Figure::Damage, 25.0), // Aura of Wound Twister
    (1996, Figure::Attack, 0.1), // Aura of Soul Hunter
    (2015, Figure::Armor, 220.0), // Aerfalle's Ward
    (2096, Figure::Damage, 22.0), // Aura of Infected Caress
    (2097, Figure::Damage, -22.0), // Pacification
    (2100, Figure::Armor, -220.0), // Tattercoat
    (2101, Figure::Defense, 0.17), // Aura of Cragstone's Will
    (2106, Figure::Attack, 0.17), // Aura of Elysa's Sight
    (2107, Figure::Mana, 0.3), // Cabalistic Ostracism
    (2108, Figure::Armor, 220.0), // Brogard's Defiance
    (2112, Figure::Defense, -0.17), // Wi's Folly
    (2117, Figure::Mana, 1.7), // Aura of Mystic's Blessing
    (2118, Figure::Attack, -0.17), // Clouded Motives
    (2349, Figure::Armor, 170.0), // Hieromancer's Ward
    (2411, Figure::Damage, 30.0), // Discipline
    (2437, Figure::Attack, 0.05), // Greater Rockslide
    (2438, Figure::Attack, 0.01), // Lesser Rockslide
    (2439, Figure::Attack, 0.03), // Rockslide
    (2452, Figure::Damage, 4.0), // Greater Thorns
    (2453, Figure::Damage, 2.0), // Lesser Thorns
    (2454, Figure::Damage, 3.0), // Thorns
    (2486, Figure::Damage, 2.0), // Blood Thirst
    (2487, Figure::Damage, 2.0), // Spirit Strike
    (2586, Figure::Damage, 4.0), // Major Blood Thirst
    (2588, Figure::Defense, 0.05), // Major Defender
    (2591, Figure::Attack, 0.05), // Major Heart Thirst
    (2592, Figure::Armor, 40.0), // Major Impenetrability
    (2598, Figure::Damage, 2.0), // Minor Blood Thirst
    (2600, Figure::Defense, 0.03), // Minor Defender
    (2603, Figure::Attack, 0.03), // Minor Heart Thirst
    (2604, Figure::Armor, 20.0), // Minor Impenetrability
    (2948, Figure::Armor, 220.0), // Hieromancer's Great Ward
    (2964, Figure::Defense, 0.18), // Aura of Hunter's Mark
    (2965, Figure::Mana, 1.8), // Aura of Murderous Intent
    (3092, Figure::Armor, 180.0), // Lesser Skin of the Fiazhat
    (3093, Figure::Armor, 205.0), // Minor Skin of the Fiazhat
    (3094, Figure::Armor, 225.0), // Skin of the Fiazhat
    (3199, Figure::Mana, 1.1), // Minor Hermetic Link
    (3200, Figure::Mana, 1.2), // Major Hermetic Link
    (3201, Figure::Mana, 1.05), // Feeble Hermetic Link
    (3202, Figure::Mana, 1.15), // Moderate Hermetic Link
    (3250, Figure::Elemental, 0.03), // Major Spirit Thirst
    (3251, Figure::Elemental, 0.01), // Minor Spirit Thirst
    (3252, Figure::Elemental, 0.02), // Spirit Thirst
    (3253, Figure::Elemental, 0.01), // Aura of Spirit Drinker Self I
    (3254, Figure::Elemental, 0.02), // Aura of Spirit Drinker Self II
    (3255, Figure::Elemental, 0.03), // Aura of Spirit Drinker Self III
    (3256, Figure::Elemental, 0.04), // Aura of Spirit Drinker Self IV
    (3257, Figure::Elemental, 0.05), // Aura of Spirit Drinker Self V
    (3258, Figure::Elemental, 0.06), // Aura of Spirit Drinker Self VI
    (3259, Figure::Elemental, 0.07), // Aura of Infected Spirit Caress
    (3260, Figure::Elemental, -0.01), // Spirit Loather I
    (3261, Figure::Elemental, -0.02), // Spirit Loather II
    (3262, Figure::Elemental, -0.03), // Spirit Loather III
    (3263, Figure::Elemental, -0.04), // Spirit Loather IV
    (3264, Figure::Elemental, -0.05), // Spirit Loather V
    (3265, Figure::Elemental, -0.06), // Spirit Loather VI
    (3266, Figure::Elemental, -0.07), // Spirit Pacification
    (3688, Figure::Damage, 50.0), // Prodigal Blood Drinker
    (3699, Figure::Defense, 0.25), // Prodigal Defender
    (3708, Figure::Attack, 0.25), // Prodigal Heart Seeker
    (3709, Figure::Mana, 2.0), // Prodigal Hermetic Link
    (3710, Figure::Armor, 1000.0), // Prodigal Impenetrability
    (3735, Figure::Elemental, 0.15), // Prodigal Spirit Drinker
    (3827, Figure::Armor, 500.0), // Lunnum's Embrace
    (3828, Figure::Damage, 3.0), // Rage of Grael
    (3960, Figure::Damage, 60.0), // Authority
    (3961, Figure::Defense, 0.6), // Defense of the Just
    (3980, Figure::Armor, 240.0), // Impenetrability Incantation
    (3984, Figure::Attack, 0.04), // Mukkir's Ferocity
    (3985, Figure::Defense, 0.04), // Mukkir Sense
    (4062, Figure::Armor, 500.0), // Empyrean Aegis
    (4132, Figure::Damage, 30.0), // Spectral Blood Drinker
    (4217, Figure::Armor, 300.0), // Gourd Guard
    (4395, Figure::Damage, 24.0), // Aura of Incantation of Blood Drinker Self
    (4396, Figure::Damage, -24.0), // Incantation of Blood Loather
    (4399, Figure::Armor, -300.0), // Incantation of Brittlemail
    (4400, Figure::Defense, 0.2), // Aura of Incantation of Defender Self
    (4405, Figure::Attack, 0.2), // Aura of Incantation of Heart Seeker Self
    (4406, Figure::Mana, 0.2), // Incantation of Hermetic Void
    (4407, Figure::Armor, 240.0), // Incantation of Impenetrability
    (4411, Figure::Defense, -0.2), // Incantation of Lure Blade
    (4414, Figure::Elemental, 0.08), // Aura of Incantation of Spirit Drinker Self
    (4415, Figure::Elemental, -0.08), // Incantation of Spirit Loather
    (4418, Figure::Mana, 1.8), // Aura of Incantation of Hermetic Link Self
    (4419, Figure::Attack, -0.2), // Incantation of Turn Blade
    (4661, Figure::Damage, 7.0), // Epic Blood Thirst
    (4663, Figure::Defense, 0.07), // Epic Defender
    (4666, Figure::Attack, 0.07), // Epic Heart Thirst
    (4667, Figure::Armor, 60.0), // Epic Impenetrability
    (4670, Figure::Elemental, 0.05), // Epic Spirit Thirst
    (5009, Figure::Armor, 400.0), // Aerfalle's Greater Ward
    (5182, Figure::Elemental, 0.08), // Aura of Incantation of Spirit Drinker
    (5183, Figure::Damage, 24.0), // Aura of Incantation of Blood Drinker Self
    (5982, Figure::Mana, 1.1), // Aura of Hermetic Link Other I
    (5983, Figure::Mana, 1.2), // Aura of Hermetic Link Other II
    (5984, Figure::Mana, 1.3), // Aura of Hermetic Link Other III
    (5985, Figure::Mana, 1.4), // Aura of Hermetic Link Other IV
    (5986, Figure::Mana, 1.5), // Aura of Hermetic Link Other V
    (5987, Figure::Mana, 1.6), // Aura of Hermetic Link Other VI
    (5988, Figure::Mana, 1.7), // Aura of Hermetic Link Other VII
    (5989, Figure::Mana, 1.8), // Aura of Incantation of Hermetic Link Other
    (5990, Figure::Damage, 2.0), // Aura of Blood Drinker Other I
    (5991, Figure::Damage, 4.0), // Aura of Blood Drinker Other II
    (5992, Figure::Damage, 8.0), // Aura of Blood Drinker Other III
    (5993, Figure::Damage, 12.0), // Aura of Blood Drinker Other IV
    (5994, Figure::Damage, 16.0), // Aura of Blood Drinker Other V
    (5995, Figure::Damage, 20.0), // Aura of Blood Drinker Other VI
    (5996, Figure::Damage, 22.0), // Aura of Blood Drinker Other VII
    (5997, Figure::Damage, 24.0), // Aura of Incantation of Blood Drinker Other
    (5998, Figure::Damage, 22.0), // Aura of Incantation of Blood Drinker Other
    (5999, Figure::Defense, 0.03), // Aura of Defender Other I
    (6000, Figure::Defense, 0.05), // Aura of Defender Other II
    (6001, Figure::Defense, 0.075), // Aura of Defender Other III
    (6002, Figure::Defense, 0.1), // Aura of Defender Other IV
    (6003, Figure::Defense, 0.13), // Aura of Defender Other V
    (6004, Figure::Defense, 0.15), // Aura of Defender Other VI
    (6005, Figure::Defense, 0.17), // Aura of Defender Other VII
    (6006, Figure::Defense, 0.17), // Aura of Incantation of Defender Other
    (6007, Figure::Attack, 0.025), // Aura of Heart Seeker Other I
    (6008, Figure::Attack, 0.05), // Aura of Heart Seeker Other II
    (6009, Figure::Attack, 0.075), // Aura of Heart Seeker Other III
    (6010, Figure::Attack, 0.1), // Aura of Heart Seeker Other IV
    (6011, Figure::Attack, 0.125), // Aura of Heart Seeker Other V
    (6012, Figure::Attack, 0.15), // Aura of Heart Seeker Other VI
    (6013, Figure::Attack, 0.17), // Aura of Heart Seeker Other VII
    (6014, Figure::Attack, 0.2), // Aura of Incantation of Heart Seeker Other
    (6015, Figure::Elemental, 0.01), // Aura of Spirit Drinker Other I
    (6016, Figure::Elemental, 0.02), // Aura of Spirit Drinker Other II
    (6017, Figure::Elemental, 0.03), // Aura of Spirit Drinker Other III
    (6018, Figure::Elemental, 0.04), // Aura of Spirit Drinker Other IV
    (6019, Figure::Elemental, 0.05), // Aura of Spirit Drinker Other V
    (6020, Figure::Elemental, 0.06), // Aura of Spirit Drinker Other VI
    (6021, Figure::Elemental, 0.07), // Aura of Spirit Drinker Other VII
    (6022, Figure::Elemental, 0.08), // Aura of Incantation of Spirit Drinker Other
    (6023, Figure::Elemental, 0.07), // Aura of Incantation of Spirit Drinker Other
    (6035, Figure::Elemental, 0.01), // Spirit of Izexi
    (6086, Figure::Mana, 1.25), // Epic Hermetic Link
    (6087, Figure::Mana, 1.3), // Legendary Hermetic Link
    (6089, Figure::Damage, 10.0), // Legendary Blood Thirst
    (6091, Figure::Defense, 0.09), // Legendary Defender
    (6094, Figure::Attack, 0.09), // Legendary Heart Thirst
    (6095, Figure::Armor, 80.0), // Legendary Impenetrability
    (6098, Figure::Elemental, 0.07), // Legendary Spirit Thirst
];

/// The cantrips, the only spells of an item's own that a buffed figure counts: what each adds.
/// Mana conversion's factors are added like any amount, as loot profiles expect.
pub(super) const CANTRIPS: &[u32] = &[
    2598, 2586, 4661, 6089, // Blood Thirst
    2604, 2592, 4667, 6095, // Impenetrability
    3251, 3250, 4670, 6098, // Spirit Thirst
    2603, 2591, 4666, 6094, // Heart Thirst
    2600, 2588, 4663, 6091, 3985, // Defender and Mukkir Sense
    3201, 3199, 3202, 3200, 6086, 6087, // Hermetic Link
];
