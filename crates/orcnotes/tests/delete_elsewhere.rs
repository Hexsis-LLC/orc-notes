//! Which machines a person's `workspace delete` of a name is for, over every
//! combination of what this machine and two others say of the name
//! (agent-paper-cuts FR-022; review round 2 of #419).

use orcnotes::holders::{Elsewhere, Machine, Naming, Other};

mod given_every_state_of_this_machine_and_two_others {
    use super::*;

    /// This machine never had the name, had it, or has it now; each other
    /// machine is listed or leftover, in each of the five states.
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
    fn then_there_are_300_combinations() {
        assert_eq!(setup().len(), 300);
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
/// a rank, and the machines of the best rank there is are the answer.
fn expected(here: &Naming, others: &[Other; 2]) -> Elsewhere {
    if *here == Naming::Now {
        return Elsewhere::Nowhere;
    }
    let rank = |other: &Other| match (other.listed, &other.naming) {
        (true, Naming::Now) => 1,
        (true, Naming::Rebuilding | Naming::Unread(_)) => 2,
        (true, Naming::Formerly(_)) => 3,
        (false, Naming::Now) => 4,
        (false, Naming::Formerly(_)) => 5,
        (_, Naming::Never) | (false, Naming::Rebuilding | Naming::Unread(_)) => 6,
    };
    let best = others.iter().map(rank).min().unwrap();
    let names = ["ana", "mac"];
    let of = |wanted: fn(&Naming) -> bool| -> Vec<&str> {
        let chosen = |i: &usize| rank(&others[*i]) == best && wanted(&others[*i].naming);
        (0..2).filter(chosen).map(|i| names[i]).collect()
    };
    let machines = |names: Vec<&str>| names.into_iter().map(machine).collect();
    match best {
        1 | 4 => Elsewhere::Now(machines(of(|_| true))),
        2 => Elsewhere::Unknown {
            rebuilding: machines(of(|naming| *naming == Naming::Rebuilding)),
            unread: of(|naming| *naming != Naming::Rebuilding)
                .into_iter()
                .map(|name| (machine(name), why(name)))
                .collect(),
        },
        3 | 5 => Elsewhere::Formerly(
            of(|_| true)
                .into_iter()
                .map(|name| (machine(name), now(name)))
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
