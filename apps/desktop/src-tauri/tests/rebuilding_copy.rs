//! A copy being rebuilt shows as such on Other machines, never dropped
//! silently (review round 3 of #132, M1).

mod support;

use orcnotes_desktop::commands;
use support::seeded;

const MACHINE: &str = "0193a1b2-0000-7000-8000-0000000000d1";

#[test]
fn given_a_copy_being_rebuilt_when_other_machines_are_read_then_it_is_named_as_rebuilding() {
    let seeded = seeded();
    let dir = orcnotes::copies::copy_dir(seeded.dir.path(), MACHINE);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(orcnotes::copies::REBUILDING), b"").unwrap();

    let machines = commands::other_machines(&seeded.state).unwrap();

    assert_eq!(
        (
            &machines["machines"][0]["id"],
            &machines["machines"][0]["rebuilding"]
        ),
        (&serde_json::json!(MACHINE), &serde_json::json!(true))
    );
}
