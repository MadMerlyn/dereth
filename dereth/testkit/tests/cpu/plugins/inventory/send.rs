//! Inventory's sending by the trade window, its real `send.lua` run against a stand-in world of
//! two characters (`standin/`): the refusals, the batches, busy and Stop, the window changed after
//! an accept, and what another client's messages cannot do.

use dereth_testkit::plugins::{read_package, PluginRun};

use super::samples;

const STANDIN: &str = "test.inventory.standin";

/// The stand-in's package: its own files and the plugin's `send.lua`, in a folder of their own.
fn package() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("dereth-inventory-standin-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let own = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/cpu/plugins/inventory/standin");
    for name in ["plugin.toml", "main.lua", "world.lua"] {
        std::fs::copy(own.join(name), dir.join(name)).expect(name);
    }
    std::fs::copy(samples().join("inventory/send.lua"), dir.join("send.lua")).expect("send.lua");
    dir
}

/// Behaviour: none (experimental plugin: every case of the stand-in world holds).
#[test]
fn a_tag_is_sent_whole_or_not_at_all() {
    let dir = package();
    let mut run = PluginRun::new();
    run.load(read_package(&dir));
    run.scripted_world("Ayla", Vec::new());
    run.advance(1.0);
    let console = run.console(STANDIN);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        console
            .iter()
            .any(|l| l.starts_with("done ") && l.ends_with(", 0 failures")),
        "{console:#?}"
    );
}
