//! Draws Horizon to a picture with no game, no server and no graphics device, for whoever makes a
//! skin: the HUD over a dark ground, with the windows named open.
//!
//! `cargo run -p dereth-horizon --example skin_preview -- OUT.png [SKIN_FOLDER|-] [ICON.png|-]
//! [WINDOW ...] [--phosphor] [--magic] [--tall-log]`

use std::path::Path;
use std::sync::Arc;

use dereth_horizon::art::Art;
use dereth_horizon::draw::{DrawList, Quad, Rect};
use dereth_horizon::options::HorizonOptions;
use dereth_horizon::pieces::{decode_png, Pieces};
use dereth_horizon::ui::game::{
    Blip, BlipKind, ChatLine, Effect, GameState, Relation, Shortcut, Target, Vital,
};
use dereth_horizon::ui::input::InputFrame;
use dereth_horizon::ui::panels::WindowId;
use dereth_horizon::ui::HorizonUi;
use dereth_primitives::ObjectId;

const SCREEN: (u32, u32) = (2560, 1440);

fn state() -> GameState {
    let vital = |current, max| Vital { current, max };
    let blip = |id, dx, dy, kind| Blip {
        id: ObjectId(id),
        dx,
        dy,
        kind,
        colour: 0,
        shape: 0,
        name: String::new(),
    };
    let line = |chat_type, text: &str| ChatLine {
        chat_type,
        text: text.into(),
        window: 0,
    };
    GameState {
        in_world: true,
        connected: true,
        name: "Tester".into(),
        level: 12,
        health: vital(82, 110),
        stamina: vital(140, 160),
        mana: vital(45, 120),
        total_xp: 1_400_000,
        unassigned_xp: 42_318,
        xp_this: Some(1_000_000),
        xp_next: Some(1_800_000),
        burden: Some(0.6),
        combat_mode: 2,
        power: Some(0.55),
        ping_ms: Some(48.0),
        fps: Some(120.0),
        local_time: Some("8:43 PM".into()),
        zone: "Holtburg".into(),
        coords: Some((42.1, 33.6)),
        radar_range: 75.0,
        heading: 30.0,
        camera_heading: 30.0,
        target: Some(Target {
            id: ObjectId(9),
            name: "Drudge Skulker".into(),
            relation: Relation::Hostile,
            health: Some(0.65),
            level: Some(8),
            ..Target::default()
        }),
        effects: vec![
            Effect {
                spell: 1,
                name: "Strength Self I".into(),
                ac_icon: 1,
                harmful: false,
                remaining: Some(900.0),
            },
            Effect {
                spell: 2,
                name: "Frailty Other I".into(),
                ac_icon: 1,
                harmful: true,
                remaining: Some(60.0),
            },
        ],
        blips: vec![
            blip(1, 20.0, 30.0, BlipKind::Creature),
            blip(2, -30.0, 12.0, BlipKind::Creature),
            blip(3, -10.0, -25.0, BlipKind::Npc),
            blip(4, 35.0, -20.0, BlipKind::Player),
            blip(5, 5.0, 50.0, BlipKind::Portal),
        ],
        shortcuts: [0, 1, 2, 5]
            .into_iter()
            .map(|index| Shortcut {
                index,
                name: "Gem".into(),
                object: None,
                spell: Some(index + 1),
                ac_icon: Some(1),
                cooldown: None,
                look: None,
            })
            .collect(),
        new_chat: vec![
            line(0, "Welcome to Asheron's Call"),
            line(2, "Shopkeeper Renald says, \"Fine wares, traveler!\""),
            line(3, "Tester II tells you, \"on my way\""),
            line(19, "[Fellowship] Tester II says, \"drudges at the bridge\""),
            line(7, "You cast Strength Self I and it succeeds."),
            line(
                6,
                "Drudge Skulker hits you for 6 points of slashing damage!",
            ),
            line(13, "You are now level 12!"),
            line(26, "You are too busy to do that!"),
        ],
        ..GameState::default()
    }
}

fn byte(v: f32) -> u8 {
    u8::try_from(dereth_primitives::num::to_i32(v.round()).clamp(0, 255)).unwrap_or(0)
}

/// `quad` over `out`, each screen pixel from the nearest texel, or the mean of those under it.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn draw(out: &mut [u8], art: &Art, quad: &Quad) {
    let picture = quad.tex.and_then(|t| art.image(t));
    if quad.tex.is_some() && picture.is_none() {
        return;
    }
    let screen = Rect::new(0.0, 0.0, SCREEN.0 as f32, SCREEN.1 as f32);
    let d = Rect::new(
        quad.dst.x.round(),
        quad.dst.y.round(),
        (quad.dst.right().round() - quad.dst.x.round()).max(1.0),
        (quad.dst.bottom().round() - quad.dst.y.round()).max(1.0),
    );
    let mut reach = d;
    if quad.turn != 0.0 {
        let r = dereth_primitives::num::math::hypotf(d.w, d.h) / 2.0;
        reach = Rect::new(d.x + d.w / 2.0 - r, d.y + d.h / 2.0 - r, 2.0 * r, 2.0 * r);
    }
    let Some(area) = reach
        .intersect(&quad.clip.unwrap_or(screen))
        .and_then(|r| r.intersect(&screen))
    else {
        return;
    };
    let tint = [
        quad.colour & 255,
        (quad.colour >> 8) & 255,
        (quad.colour >> 16) & 255,
        quad.colour >> 24,
    ]
    .map(|c| c as f32 / 255.0);
    let (sin, cos) = dereth_primitives::num::math::sin_cosf(quad.turn);
    let (sx, sy) = (quad.src.w / d.w, quad.src.h / d.h);
    for y in area.y.round() as u32..area.bottom().round() as u32 {
        for x in area.x.round() as u32..area.right().round() as u32 {
            let (mut u, mut v) = (x as f32 + 0.5 - d.x, y as f32 + 0.5 - d.y);
            if quad.turn != 0.0 {
                let (cx, cy) = (u - d.w / 2.0, v - d.h / 2.0);
                u = cx * cos + cy * sin + d.w / 2.0;
                v = cy * cos - cx * sin + d.h / 2.0;
                if u < 0.0 || v < 0.0 || u >= d.w || v >= d.h {
                    continue;
                }
            }
            let texel = picture.as_ref().map_or([255.0; 4], |im| {
                let from = |at: f32, step: f32, start: f32, len: u32| {
                    let lo = start + (at - 0.5) * step;
                    let hi = (lo + step).max(lo + 1.0);
                    let mid = (start + at * step) as u32;
                    if step <= 1.0 {
                        (mid.min(len - 1), mid.min(len - 1) + 1)
                    } else {
                        ((lo as u32).min(len - 1), (hi.ceil() as u32).min(len))
                    }
                };
                let (x0, x1) = from(u, sx, quad.src.x, im.width);
                let (y0, y1) = from(v, sy, quad.src.y, im.height);
                let mut sum = [0.0_f32; 4];
                for ty in y0..y1 {
                    for tx in x0..x1 {
                        let p = im.pixel(tx, ty).map(f32::from);
                        for c in 0..3 {
                            sum[c] += p[c] * p[3];
                        }
                        sum[3] += p[3];
                    }
                }
                let a = sum[3].max(0.001);
                let n = ((x1 - x0) * (y1 - y0)).max(1) as f32;
                [sum[0] / a, sum[1] / a, sum[2] / a, sum[3] / n]
            });
            let a = texel[3] / 255.0 * tint[3];
            let at = ((y * SCREEN.0 + x) * 3) as usize;
            for c in 0..3 {
                let under = f32::from(out[at + 2 - c]);
                out[at + 2 - c] = byte(under + (texel[c] * tint[c] - under) * a);
            }
        }
    }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let given = |i: usize| args.get(i).filter(|a| *a != "-");
    let out = given(0).ok_or("the picture to write is missing")?;
    let mut pieces = Pieces::built_in().ok_or("this build carries no art")?;
    if let Some(dir) = given(1) {
        let (skinned, left_out) = dereth_horizon::skin::over(&pieces, Path::new(dir));
        for why in left_out {
            eprintln!("left out: {why}");
        }
        pieces = skinned;
    }
    let art = Arc::new(Art::new(Arc::new(pieces)));
    if let Some(icon) = given(2) {
        let bytes = std::fs::read(icon).map_err(|e| e.to_string())?;
        let picture = decode_png(&bytes)?;
        // Kept as the picture the game's data has for every icon of the state above.
        art.cached("ac:00000001", || Some(picture));
    }
    let asked = |flag: &str| args.iter().any(|a| a == flag);
    let mut chat_sizes = [None; 5];
    if asked("--tall-log") {
        chat_sizes[0] = Some((480.0, 700.0));
    }
    let options = HorizonOptions {
        console: asked("--phosphor"),
        chat_sizes,
        ..HorizonOptions::default()
    };
    let mut ui = HorizonUi::new(art.clone(), options);
    for name in args.iter().skip(3).filter(|a| !a.starts_with("--")) {
        let id = WindowId::ALL
            .into_iter()
            .find(|id| format!("{id:?}").eq_ignore_ascii_case(name))
            .ok_or_else(|| format!("no window is called {name}"))?;
        ui.windows.open(id, -1.0);
    }
    let (mut list, mut input) = (DrawList::default(), InputFrame::default());
    let mut state = state();
    if asked("--magic") {
        state.combat_mode = 8;
    }
    #[allow(clippy::cast_precision_loss)]
    let screen = (SCREEN.0 as f32, SCREEN.1 as f32);
    // Long enough for what fades and slides in to have come to rest.
    for _ in 0..90 {
        ui.frame(&mut list, screen, 1.0 / 60.0, &state, &mut input);
        input.next_frame();
        state.new_chat.clear();
    }
    let mut pixels = [28, 34, 38].repeat((SCREEN.0 * SCREEN.1) as usize);
    for quad in &list.quads {
        draw(&mut pixels, &art, quad);
    }
    let file = std::fs::File::create(out).map_err(|e| e.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), SCREEN.0, SCREEN.1);
    encoder.set_color(png::ColorType::Rgb);
    encoder
        .write_header()
        .and_then(|mut w| w.write_image_data(&pixels))
        .map_err(|e| e.to_string())
}
