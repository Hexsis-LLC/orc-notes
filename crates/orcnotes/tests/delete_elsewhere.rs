//! Which machines a person's `workspace delete` of a name is for, over every
//! combination of what this machine and two others say of the name
//! (agent-paper-cuts FR-022; review rounds 2 and 3 of #419).

use orcnotes::holders::{Elsewhere, Machine, Naming, Other, Unsure};

mod given_every_state_of_this_machine_and_two_others {
    use super::*;

    /// This machine never had the name, had it, or has it now; each other
    /// machine is listed or leftover, in each of the six states.
    fn setup() -> Vec<(Naming, [Other; 2])> {
        let mut all = Vec::new();
        for here in [Naming::Never, formerly("here"), Naming::Now] {
            for ana in states("ana") {
                for mac in states("mac") {
                    all.push((here.clone(), [ana.clone(), mac]));
                }
            }
        }
        all
    }

    fn states(name: &str) -> Vec<Other> {
        let namings = [
            Naming::Now,
            formerly(name),
            Naming::Never,
            Naming::Rebuilding,
            Naming::Unread(why(name)),
            Naming::NoCopy,
        ];
        let each = |listed| {
            namings.clone().map(|naming| Other {
                machine: machine(name),
                listed,
                naming,
            })
        };
        [each(true), each(false)].concat()
    }

    #[test]
    fn then_there_are_432_combinations() {
        assert_eq!(setup().len(), 432);
    }

    #[test]
    fn when_a_delete_looks_for_the_name_then_each_answer_is_the_rules() {
        let wrong: Vec<String> = setup()
            .into_iter()
            .filter_map(|(here, others)| {
                let expected = expected(&here, &others);
                let picked = Elsewhere::pick(&here, others.to_vec());
                (picked != expected)
                    .then(|| format!("{here:?}, {others:?}:\n  {picked:?}\n  not {expected:?}"))
            })
            .collect();
        assert!(wrong.is_empty(), "{}: {}", wrong.len(), wrong.join("\n"));
    }
}

/// The rule's answer, from its sentences: each state of another machine has
/// a rank, and the machines of the best rank there is are the answer. Beside
/// a holder, which only the first rank is among listed machines, go those of
/// the second, the listed ones that can't say.
fn expected(here: &Naming, others: &[Other; 2]) -> Elsewhere {
    if *here == Naming::Now {
        return Elsewhere::Nowhere;
    }
    let rank = |other: &Other| match (other.listed, &other.naming) {
        (true, Naming::Now) => 1,
        (true, Naming::Rebuilding | Naming::Unread(_) | Naming::NoCopy) => 2,
        (true, Naming::Formerly(_)) => 3,
        (false, Naming::Now) => 4,
        (false, Naming::Formerly(_)) => 5,
        (_, Naming::Never) => 6,
        (false, Naming::Rebuilding | Naming::Unread(_) | Naming::NoCopy) => 6,
    };
    let of = |wanted: i32| -> Vec<&Other> {
        let ranked = others.iter().filter(|other| rank(other) == wanted);
        ranked.collect()
    };
    let machines = |others: Vec<&Other>| -> Vec<Machine> {
        others.iter().map(|other| other.machine.clone()).collect()
    };
    let that = |naming: Naming| -> Vec<Machine> {
        let mut cant_say = of(2);
        cant_say.retain(|other| other.naming == naming);
        machines(cant_say)
    };
    let unsure = Unsure {
        rebuilding: that(Naming::Rebuilding),
        unread: ["ana", "mac"]
            .into_iter()
            .flat_map(|name| that(Naming::Unread(why(name))))
            .map(|machine| (machine.clone(), why(&machine.name)))
            .collect(),
        no_copy: that(Naming::NoCopy),
    };
    match others.iter().map(rank).min().unwrap() {
        best @ (1 | 4) => Elsewhere::Now {
            on: machines(of(best)),
            unsure: if best == 1 { unsure } else { Unsure::default() },
        },
        2 => Elsewhere::Unknown(unsure),
        best @ (3 | 5) => Elsewhere::Formerly(
            machines(of(best))
                .into_iter()
                .map(|machine| (machine.clone(), now(&machine.name)))
                .collect(),
        ),
        _ => Elsewhere::Nowhere,
    }
}

fn machine(name: &str) -> Machine {
    Machine {
        id: format!("id-{name}"),
        name: name.to_owned(),
    }
}

/// The name a renamed workspace has now on the machine `name`.
fn now(name: &str) -> String {
    format!("app-{name}")
}

fn formerly(name: &str) -> Naming {
    Naming::Formerly(now(name))
}

/// Why the copy of the machine `name` can't be read.
fn why(name: &str) -> String {
    format!("{name}'s copy is newer")
}
