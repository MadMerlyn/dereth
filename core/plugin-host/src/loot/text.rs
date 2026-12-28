//! Loot profiles written to be read and edited by hand. A profile is read this way when it does
//! not start as a `.utl` file does; both make the same rules.
//!
//! ```text
//! # Rules are tried from the top; the first whose conditions all hold decides.
//! keep "Gems of great value"
//!     class = Gem
//!     value >= 30000
//!
//! salvage "Salvage Black Garnet"
//!     material = Black Garnet
//! ```

use super::{
    buffed, work_ranges, LootAction, Patterns, Profile, ReadError, Req, Rule, SalvageCombine,
    WorkRange,
};
use crate::reads::{class_name, FLOAT_EXTRA, INT_EXTRA};

/// The game's materials, by number from 1.
const MATERIALS: [&str; 77] = [
    "Ceramic",
    "Porcelain",
    "Cloth",
    "Linen",
    "Satin",
    "Silk",
    "Velvet",
    "Wool",
    "Gem",
    "Agate",
    "Amber",
    "Amethyst",
    "Aquamarine",
    "Azurite",
    "Black Garnet",
    "Black Opal",
    "Bloodstone",
    "Carnelian",
    "Citrine",
    "Diamond",
    "Emerald",
    "Fire Opal",
    "Green Garnet",
    "Green Jade",
    "Hematite",
    "Imperial Topaz",
    "Jet",
    "Lapis Lazuli",
    "Lavender Jade",
    "Malachite",
    "Moonstone",
    "Onyx",
    "Opal",
    "Peridot",
    "Red Garnet",
    "Red Jade",
    "Rose Quartz",
    "Ruby",
    "Sapphire",
    "Smokey Quartz",
    "Sunstone",
    "Tiger Eye",
    "Tourmaline",
    "Turquoise",
    "White Jade",
    "White Quartz",
    "White Sapphire",
    "Yellow Garnet",
    "Yellow Topaz",
    "Zircon",
    "Ivory",
    "Leather",
    "Armoredillo Hide",
    "Gromnie Hide",
    "Reed Shark Hide",
    "Metal",
    "Brass",
    "Bronze",
    "Copper",
    "Gold",
    "Iron",
    "Pyreal",
    "Silver",
    "Steel",
    "Stone",
    "Alabaster",
    "Granite",
    "Marble",
    "Obsidian",
    "Sandstone",
    "Serpentine",
    "Wood",
    "Ebony",
    "Mahogany",
    "Oak",
    "Pine",
    "Teak",
];

/// The whole-number figures a condition names in words.
const NUMBERS: [(&str, u32); 16] = [
    ("value", 19),
    ("burden", 5),
    ("level", 25),
    ("armor level", 28),
    ("spellcraft", 106),
    ("current mana", 107),
    ("mana", 108),
    ("arcane lore", 109),
    ("material", 131),
    ("wield requirement", 158),
    ("wield skill", 159),
    ("wield difficulty", 160),
    ("slots", INT_EXTRA + 14),
    ("weapon skill", INT_EXTRA + 32),
    // A weapon's damage comes in the appraisal's weapon figures. The first name is the one a
    // rule reads back under.
    ("max damage", INT_EXTRA + 34),
    ("damage", INT_EXTRA + 34),
];

/// The figures with a fraction a condition names in words. The attack and damage bonus are the
/// appraisal's weapon figures: its property tables do not carry them.
const FRACTIONS: [(&str, u32); 4] = [
    ("workmanship", FLOAT_EXTRA + 9),
    ("melee defense", 29),
    ("attack bonus", buffed::ATTACK),
    ("damage bonus", buffed::DAMAGE_BONUS),
];

/// The figures read as buffed, at least: the name, whether it is a whole number, and its key.
const BUFFED: [(&str, bool, u32); 6] = [
    ("buffed max damage", true, buffed::MAX_DAMAGE),
    ("buffed armor level", true, buffed::ARMOR_LEVEL),
    ("buffed melee defense", false, buffed::DEFENSE),
    ("buffed attack bonus", false, buffed::ATTACK),
    ("buffed elemental damage", false, buffed::ELEMENTAL),
    ("buffed mana conversion", false, buffed::MANA),
];

/// The name a condition knows a whole number figure by.
pub(super) fn number_name(key: u32) -> Option<&'static str> {
    NUMBERS.iter().find(|(_, k)| *k == key).map(|(n, _)| *n)
}

/// The name a condition knows a fraction figure by.
pub(super) fn fraction_name(key: u32) -> Option<&'static str> {
    FRACTIONS.iter().find(|(_, k)| *k == key).map(|(n, _)| *n)
}

/// The name a condition knows a figure read as buffed by.
pub(super) fn buffed_name(whole: bool, key: u32) -> Option<&'static str> {
    BUFFED
        .iter()
        .find(|(_, w, k)| *w == whole && *k == key)
        .map(|(n, ..)| *n)
}

/// A name as it is compared: without case or spaces.
fn plain(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn material(s: &str) -> Result<i64, String> {
    let wanted = plain(s);
    if let Some(n) = (1_i64..).zip(MATERIALS).find(|(_, m)| plain(m) == wanted) {
        return Ok(n.0);
    }
    s.parse().map_err(|_| format!("{s:?} is not a material"))
}

fn class(s: &str) -> Result<u32, String> {
    let wanted = plain(s);
    (0_u32..)
        .map_while(|n| class_name(n).map(|name| (n, name)))
        .find(|(_, name)| plain(name) == wanted)
        .map(|(n, _)| n)
        .ok_or_else(|| format!("{s:?} is not an object class"))
}

/// A whole number: `30000`, `30,000`, or `0x200000`.
fn whole(s: &str) -> Result<i64, String> {
    let s = s.trim().replace([',', '_'], "");
    s.strip_prefix("0x")
        .map_or_else(|| s.parse(), |hex| i64::from_str_radix(hex, 16))
        .map_err(|_| format!("{s:?} is not a whole number"))
}

fn fraction(s: &str) -> Result<f64, String> {
    s.trim()
        .parse()
        .map_err(|_| format!("{s:?} is not a number"))
}

fn unquote(s: &str) -> &str {
    let s = s.trim();
    s.strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(s)
}

/// The condition one indented line states; `None` for `always`, which every item meets.
fn condition(line: &str, cache: &mut Patterns) -> Result<Option<Req>, String> {
    let unknown = || format!("{line:?} is not a condition");
    match line {
        "always" => return Ok(None),
        "disabled" => return Ok(Some(Req::Disabled(true))),
        "unsupported" => return Ok(Some(Req::Unsupported(None))),
        _ => {}
    }
    if let Some(rest) = line.strip_prefix("looks like ") {
        let (name, within) = match rest.rsplit_once(" within ") {
            Some((name, within)) => (name, fraction(within)?),
            None => (rest, crate::looks::DEFAULT_WITHIN),
        };
        let name = unquote(name);
        if name.is_empty() {
            return Err(unknown());
        }
        return Ok(Some(Req::Look(name.to_owned(), within)));
    }
    // Patterns, which may hold any character, are read before the operators are looked for.
    if let Some(rest) = line.strip_prefix("spells ~ ") {
        let (patterns, count) = rest.rsplit_once(">=").ok_or_else(unknown)?;
        let (does, not) = match patterns.split_once(" !~ ") {
            Some((does, not)) => (does, Some(cache.get(unquote(not)))),
            None => (patterns, None),
        };
        return Ok(Some(Req::SpellMatch(
            cache.get(unquote(does)),
            not,
            whole(count)?,
        )));
    }
    if let Some((field, text)) = line.split_once('~') {
        let (field, rx) = (field.trim(), cache.get(unquote(text)));
        return Ok(Some(match field {
            "spell" => Req::SpellName(rx),
            "name" => Req::StringValue(rx, 1),
            _ => {
                let key = field.strip_prefix("text ").ok_or_else(unknown)?;
                let key = u32::try_from(whole(key)?).map_err(|_| unknown())?;
                Req::StringValue(rx, key)
            }
        }));
    }
    if let Some(rest) = line.strip_prefix("base skill ") {
        let (skill, range) = rest.trim().split_once(' ').ok_or_else(unknown)?;
        let (low, high) = range.split_once('-').ok_or_else(unknown)?;
        let skill = u32::try_from(whole(skill)?).map_err(|_| unknown())?;
        return Ok(Some(Req::BaseSkill(skill, whole(low)?, whole(high)?)));
    }
    let (field, op, value) = [">=", "<=", "!=", "=", " has "]
        .iter()
        .find_map(|op| {
            let (f, v) = line.split_once(op)?;
            Some((f.trim().to_ascii_lowercase(), op.trim(), v.trim()))
        })
        .ok_or_else(unknown)?;
    let key = |s: &str| u32::try_from(whole(s)?).map_err(|_| unknown());
    match (field.as_str(), op) {
        ("class", "=") => return Ok(Some(Req::Class(class(value)?))),
        ("material", "=") => return Ok(Some(Req::IntEq(material(value)?, 131))),
        ("material", "!=") => return Ok(Some(Req::IntNe(material(value)?, 131))),
        ("spells", ">=") => return Ok(Some(Req::SpellCount(whole(value)?))),
        ("least damage", ">=") => return Ok(Some(Req::MinDamage(fraction(value)?))),
        ("pack slots", ">=") => return Ok(Some(Req::PackSlotsGe(whole(value)?))),
        ("character level", ">=") => return Ok(Some(Req::LevelGe(whole(value)?))),
        ("character level", "<=") => return Ok(Some(Req::LevelLe(whole(value)?))),
        ("missile damage", ">=") => return Ok(Some(Req::MissileDamage(fraction(value)?))),
        ("middle damage", ">=") => return Ok(Some(Req::MiddleDamage(fraction(value)?))),
        ("total ratings", ">=") => return Ok(Some(Req::Ratings(fraction(value)?))),
        _ => {}
    }
    if let Some(&(_, whole_number, k)) = BUFFED.iter().find(|(n, ..)| *n == field) {
        if op != ">=" {
            return Err(format!("{field} is compared with >="));
        }
        let v = fraction(value)?;
        return Ok(Some(if whole_number {
            Req::BuffedInt(v, k)
        } else {
            Req::BuffedFloat(v, k)
        }));
    }
    if let (Some(area), "=") = (field.strip_prefix("palette "), op) {
        let area = usize::try_from(whole(area)?).map_err(|_| unknown())?;
        let palette = u32::try_from(whole(value)? & 0x00FF_FFFF).map_err(|_| unknown())?;
        return Ok(Some(Req::SlotPalette(area, palette)));
    }
    if let Some(skill) = field.strip_prefix("skill ") {
        return match op {
            ">=" => Ok(Some(Req::SkillGe(whole(value)?, key(skill)?))),
            _ => Err(unknown()),
        };
    }
    let named = |table: &[(&str, u32)]| table.iter().find(|(n, _)| *n == field).map(|(_, k)| *k);
    let fraction_key = match field.strip_prefix("fraction ") {
        Some(k) => Some(key(k)?),
        None => named(&FRACTIONS),
    };
    if let Some(k) = fraction_key {
        return match op {
            ">=" => Ok(Some(Req::FloatGe(fraction(value)?, k))),
            "<=" => Ok(Some(Req::FloatLe(fraction(value)?, k))),
            _ => Err(format!("{field} is compared with >= or <=")),
        };
    }
    let k = match field.strip_prefix("number ") {
        Some(k) => key(k)?,
        None => named(&NUMBERS).ok_or_else(|| format!("{field:?} is not a figure of an item"))?,
    };
    let v = whole(value)?;
    Ok(Some(match op {
        ">=" => Req::IntGe(v, k),
        "<=" => Req::IntLe(v, k),
        "=" => Req::IntEq(v, k),
        "!=" => Req::IntNe(v, k),
        _ => Req::IntFlag(v, k),
    }))
}

/// The rule a line that is not indented opens: its action, then its name.
fn heading(line: &str, number: usize) -> Result<Rule, String> {
    let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
    let mut rest = rest.trim();
    let action = match word.to_ascii_lowercase().as_str() {
        "keep" => LootAction::Keep,
        "salvage" => LootAction::Salvage,
        "sell" => LootAction::Sell,
        "read" => LootAction::Read,
        "skip" => LootAction::NoLoot,
        "user1" => LootAction::User(1),
        "user2" => LootAction::User(2),
        "user3" => LootAction::User(3),
        "user4" => LootAction::User(4),
        "user5" => LootAction::User(5),
        "keep-up-to" => {
            let (count, name) = rest.split_once(' ').unwrap_or((rest, ""));
            rest = name;
            let count = i32::try_from(whole(count)?).unwrap_or(i32::MAX);
            LootAction::KeepUpTo(count)
        }
        _ => {
            return Err(format!(
                "{word:?} is not an action (keep, salvage, sell, read, skip, keep-up-to N); a \
                 condition is indented"
            ))
        }
    };
    let name = unquote(rest);
    Ok(Rule {
        name: if name.is_empty() {
            format!("rule {number}")
        } else {
            name.to_owned()
        },
        action,
        reqs: Vec::new(),
    })
}

/// `combine 1-6, 7` sets the workmanship ranges bags combine within; `combine Steel: 1-10` those
/// of one material.
fn combine(into: &mut SalvageCombine, rest: &str) -> Result<(), String> {
    let (name, ranges) = match rest.split_once(':') {
        Some((name, ranges)) => (Some(material(name.trim())?), ranges),
        None => (None, rest),
    };
    let ranges: Vec<WorkRange> = work_ranges(ranges);
    if ranges.is_empty() {
        return Err(format!("{rest:?} holds no workmanship range"));
    }
    match name {
        Some(material) => into.materials.push((material, ranges)),
        None => into.default = ranges,
    }
    Ok(())
}

/// Read a profile written as text.
pub(super) fn read(text: &str) -> Result<Profile, ReadError> {
    let mut rules: Vec<Rule> = Vec::new();
    let mut patterns = Patterns::default();
    let mut salvage_combine: Option<SalvageCombine> = None;
    // The line of the last rule's heading, and whether a condition has followed it.
    let mut open: Option<(usize, bool)> = None;
    let at = |line: usize, why: String| ReadError(format!("{why} (line {line})"));
    let empty = |open: Option<(usize, bool)>| match open {
        Some((line, false)) => Err(at(
            line,
            "the rule has no conditions (write `always` to take everything)".into(),
        )),
        _ => Ok(()),
    };
    for (i, raw) in text.lines().enumerate() {
        let number = i + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if raw.starts_with([' ', '\t']) {
            let (Some(rule), Some((_, filled))) = (rules.last_mut(), open.as_mut()) else {
                return Err(at(number, "a condition with no rule above it".into()));
            };
            rule.reqs
                .extend(condition(line, &mut patterns).map_err(|e| at(number, e))?);
            *filled = true;
        } else if let Some(rest) = line.strip_prefix("combine ") {
            combine(salvage_combine.get_or_insert_with(Default::default), rest)
                .map_err(|e| at(number, e))?;
        } else {
            empty(open)?;
            rules.push(heading(line, rules.len() + 1).map_err(|e| at(number, e))?);
            open = Some((number, false));
        }
    }
    empty(open)?;
    if rules.is_empty() {
        return Err(ReadError("it has no rules".into()));
    }
    Ok(Profile::new(rules, salvage_combine))
}
