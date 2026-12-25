//! Which other workspaces a **Part** is linked to, and the **Group** that
//! makes ([ADR 0031](../../../../docs/adr/0031-shared-workspaces-from-parts.md),
//! sync-service FR-053, FR-054).
//!
//! Each part keeps its own [`Membership`], which only its machine writes:
//! the workspaces it linked to, and the ties other parts made to it that it
//! ended by unlinking, all by global ID. A group is every part connected by
//! a tie that stands ([`members`]), worked out from the parts whenever it's
//! read, so machines never agree on anything and it comes out the same in
//! whatever order the parts arrive.
//!
//! A membership is kept in `sync_state` under `group:<workspace global ID>`,
//! in this machine's database for its own parts and in each read-only copy
//! for that machine's, so it needs no schema step and a database at 0.7.0's
//! schema reads as before.

use crate::error::Result;
use crate::sync::operation::{self, Body, MachineInfo, New, Operation, Ref, WorkspaceGroup};
use crate::sync::scope;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The start of the `sync_state` key of a part's [`Membership`].
const KEY: &str = "group:";

/// The `sync_state` key of the membership of the workspace with global ID
/// `gid`.
pub fn key(gid: &str) -> String {
    format!("{KEY}{gid}")
}

/// The `sync_state` key of what this machine last recorded for sending of
/// the membership of its own workspace with global ID `gid`.
pub fn sent_key(gid: &str) -> String {
    format!("grouped:{gid}")
}

/// One part's link to another workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tie {
    /// The other workspace's global ID.
    pub workspace: String,
    /// Its name when the tie was made, for people.
    pub was: String,
    /// The count, in the part that made the tie, of the change that made
    /// it: a later link of the same two has a higher one.
    pub at: i64,
}

/// One change of a part's membership, with why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub at: i64,
    /// Whether it linked, or unlinked.
    pub linked: bool,
    /// The workspaces it linked to, or left, by name.
    pub with: Vec<String>,
    pub reason: String,
    /// The owner's words, when both sides held work.
    pub user_said: Option<String>,
    pub written_at: String,
}

/// One entry marked as merged into another, both by global ID, by an agent
/// on the machine whose part keeps the mark (FR-065).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    /// The duplicate, or the original of an adopted entry.
    pub entry: Ref,
    /// The entry that's kept.
    pub into: Ref,
    /// The duplicate's version when it was merged: one that changed since,
    /// and isn't finished, shows again.
    pub version: i64,
    /// Whether `into` was made from `entry` to carry it on.
    #[serde(default)]
    pub adopted: bool,
    pub reason: String,
    pub written_at: String,
    /// Why the mark was taken back, and when; it says nothing any more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undone: Option<Undone>,
}

/// A mark taken back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Undone {
    pub reason: String,
    pub written_at: String,
}

/// What a part says of the workspaces it's linked to. Only its own machine
/// changes it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Membership {
    /// How many times it changed.
    pub count: i64,
    /// The workspaces this part linked to.
    pub ties: Vec<Tie>,
    /// The ties other parts made to this one that it ended, each with that
    /// part's `at`. A tie made after it stands again.
    pub ended: Vec<Tie>,
    /// Every change, oldest first.
    pub changes: Vec<Change>,
    /// The entries this machine marked as merged into others, one mark for
    /// each entry. They count only while their parts are linked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merged: Vec<Mark>,
}

impl Membership {
    /// Links this part to each of `others`, by global ID and name, replacing
    /// an earlier tie to the same one.
    pub fn link(&mut self, others: &[(String, String)], why: Why<'_>) {
        self.count += 1;
        for (gid, name) in others {
            self.ties.retain(|tie| &tie.workspace != gid);
            self.ties.push(Tie {
                workspace: gid.clone(),
                was: name.clone(),
                at: self.count,
            });
        }
        self.changed(true, others.iter().map(|(_, name)| name.clone()), why);
    }

    /// Takes this part, `gid`, out of the group it shares with `others`, by
    /// global ID and name: drops its own ties, and ends each one the parts
    /// in `held` made to it.
    pub fn unlink(
        &mut self,
        gid: &str,
        others: &[(String, String)],
        held: &BTreeMap<String, Membership>,
        why: Why<'_>,
    ) {
        self.count += 1;
        self.ties.clear();
        for (other, membership) in held {
            for tie in membership.ties.iter().filter(|tie| tie.workspace == gid) {
                self.ended.retain(|ended| &ended.workspace != other);
                self.ended.push(Tie {
                    workspace: other.clone(),
                    was: others
                        .iter()
                        .find(|(gid, _)| gid == other)
                        .map(|(_, name)| name.clone())
                        .unwrap_or_default(),
                    at: tie.at,
                });
            }
        }
        self.changed(false, others.iter().map(|(_, name)| name.clone()), why);
    }

    /// Keeps `mark`, in place of an earlier one on the same entry.
    pub fn merge(&mut self, mark: Mark) {
        self.merged
            .retain(|other| other.entry.gid != mark.entry.gid);
        self.merged.push(mark);
    }

    /// Takes back the mark on the entry `gid`, keeping why; `false` when
    /// this part has none that stands.
    pub fn unmerge(&mut self, gid: &str, reason: &str, written_at: &str) -> bool {
        let standing = self
            .merged
            .iter_mut()
            .find(|mark| mark.entry.gid == gid && mark.undone.is_none());
        let Some(mark) = standing else {
            return false;
        };
        mark.undone = Some(Undone {
            reason: reason.to_owned(),
            written_at: written_at.to_owned(),
        });
        true
    }

    /// Whether this part ended the tie the part `other` made at `at`.
    fn ends(&self, other: &str, at: i64) -> bool {
        self.ended
            .iter()
            .any(|ended| ended.workspace == other && ended.at >= at)
    }

    fn changed(&mut self, linked: bool, with: impl Iterator<Item = String>, why: Why<'_>) {
        self.changes.push(Change {
            at: self.count,
            linked,
            with: with.collect(),
            reason: why.reason.to_owned(),
            user_said: why.user_said.map(str::to_owned),
            written_at: why.written_at.to_owned(),
        });
    }
}

/// Why a membership changes, and when.
#[derive(Debug, Clone, Copy)]
pub struct Why<'a> {
    pub reason: &'a str,
    pub user_said: Option<&'a str>,
    pub written_at: &'a str,
}

/// Every workspace in the group of the workspace `gid`, itself included, by
/// global ID, from the memberships of the parts held here. A workspace that
/// a part here is tied to is a member before its own part arrives.
pub fn members(gid: &str, held: &BTreeMap<String, Membership>) -> BTreeSet<String> {
    let mut found = BTreeSet::from([gid.to_owned()]);
    let mut next = vec![gid.to_owned()];
    while let Some(one) = next.pop() {
        for (from, membership) in held {
            for tie in &membership.ties {
                let other = match (from == &one, tie.workspace == one) {
                    (true, _) => &tie.workspace,
                    (_, true) => from,
                    _ => continue,
                };
                let ended = held
                    .get(&tie.workspace)
                    .is_some_and(|to| to.ends(from, tie.at));
                if !ended && found.insert(other.clone()) {
                    next.push(other.clone());
                }
            }
        }
    }
    found
}

/// The membership of the workspace `gid` in the database `conn` reads, or
/// an empty one for a workspace that was never linked.
pub fn read(conn: &Connection, gid: &str) -> Result<Membership> {
    let text: Option<String> = conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [key(gid)],
            |row| row.get(0),
        )
        .optional()?;
    Ok(match text {
        Some(text) => serde_json::from_str(&text)?,
        None => Membership::default(),
    })
}

/// Keeps `membership` as that of the workspace `gid`.
pub fn write(conn: &Connection, gid: &str, membership: &Membership) -> Result<()> {
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [key(gid), serde_json::to_string(membership)?],
    )?;
    Ok(())
}

/// An entry a [`Mark`] names, as the database that holds it has it.
#[derive(Debug, Clone)]
pub struct Marked {
    pub gid: String,
    pub id: String,
    pub title: String,
    pub version: i64,
    pub finished: bool,
    pub needs_human: bool,
}

/// The live entries of `workspace` among `gids`.
pub fn entries_by_gid(
    conn: &Connection,
    workspace: &crate::workspace::Workspace,
    gids: &[&str],
) -> Result<Vec<Marked>> {
    let mut stmt = conn.prepare(
        "SELECT e.gid, e.number, e.title, e.version, st.status_group = 'done', st.needs_human
           FROM entries e JOIN sessions s ON s.id = e.session_id
                JOIN statuses st ON st.id = e.status_id
          WHERE e.gid = ?1 AND e.workspace_id = ?2
            AND e.deleted_at IS NULL AND s.deleted_at IS NULL",
    )?;
    let mut found = Vec::new();
    for gid in gids {
        let one = stmt
            .query_row(rusqlite::params![gid, workspace.id], |row| {
                Ok(Marked {
                    gid: row.get(0)?,
                    id: crate::version::entry_id(row.get(1)?),
                    title: row.get(2)?,
                    version: row.get(3)?,
                    finished: row.get(4)?,
                    needs_human: row.get(5)?,
                })
            })
            .optional()?;
        found.extend(one);
    }
    Ok(found)
}

/// Records a `workspace.group`, in the write in progress, for each of this
/// machine's own workspaces whose links differ from what it last recorded,
/// as [`crate::sync::locate::record_unlocated`] does for locations: so a
/// link made offline is sent later, and one made on another service, or
/// before a fresh connect, follows the workspace's new snapshot. A workspace
/// never linked records nothing.
pub fn record_unsent(tx: &Connection) -> Result<()> {
    let Some(writer) = scope::writer() else {
        return Ok(());
    };
    let mut stmt = tx.prepare(
        "SELECT w.gid, w.name, w.remote_url FROM workspaces w
          WHERE w.received_at IS NULL
            AND EXISTS (SELECT 1 FROM sync_state s WHERE s.key = 'group:' || w.gid)
          ORDER BY w.id",
    )?;
    let linked: Vec<(String, String, Option<String>)> = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (gid, name, remote) in linked {
        let membership = read(tx, &gid)?;
        let value = serde_json::to_string(&(&membership, &remote))?;
        let recorded: Option<String> = tx
            .query_row(
                "SELECT value FROM sync_state WHERE key = ?1",
                [sent_key(&gid)],
                |row| row.get(0),
            )
            .optional()?;
        if recorded.as_deref() == Some(value.as_str()) {
            continue;
        }
        let body = Body {
            v: operation::BODY_VERSION,
            session: None,
            carry_out: Vec::new(),
            scrubbed: None,
            args: WorkspaceGroup {
                workspace: Ref {
                    gid: gid.clone(),
                    was: name,
                },
                membership,
                remote,
            },
            new: New::default(),
            writer: operation::Writer {
                name: writer.this.name.clone(),
                slot: writer.this.slot,
                known: writer
                    .known
                    .iter()
                    .map(|machine| MachineInfo {
                        id: machine.gid.clone(),
                        name: machine.name.clone(),
                        slot: machine.slot,
                    })
                    .collect(),
            },
            expect: Default::default(),
            effects: Default::default(),
        };
        crate::sync::outbox::record_with_op(
            tx,
            Some(gid.clone()),
            Operation::WorkspaceGroup(body),
            scope::new_gid(),
        )?;
        tx.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [sent_key(&gid), value],
        )?;
    }
    Ok(())
}

/// Keeps what another machine says its part is linked to, in its copy. One
/// for a workspace the copy doesn't hold changes nothing, as a location
/// does.
pub fn apply(tx: &Connection, said: &WorkspaceGroup) -> Result<()> {
    let gid = &said.workspace.gid;
    let held = tx.execute(
        "UPDATE workspaces SET remote_url = COALESCE(?2, remote_url) WHERE gid = ?1",
        rusqlite::params![gid, said.remote],
    )?;
    if held == 0 {
        return Ok(());
    }
    write(tx, gid, &said.membership)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHY: Why<'static> = Why {
        reason: "One project.",
        user_said: None,
        written_at: "2026-12-25T00:00:00Z",
    };

    fn to(gids: &[&str]) -> Vec<(String, String)> {
        gids.iter()
            .map(|gid| ((*gid).to_owned(), "repo".to_owned()))
            .collect()
    }

    fn group(gid: &str, held: &BTreeMap<String, Membership>) -> Vec<String> {
        members(gid, held).into_iter().collect()
    }

    mod given_a_third_part_linked_to_both_of_a_group {
        use super::*;

        fn setup() -> BTreeMap<String, Membership> {
            let mut held: BTreeMap<String, Membership> = ["a", "b", "c"]
                .map(|gid| (gid.to_owned(), Membership::default()))
                .into();
            held.get_mut("b").unwrap().link(&to(&["a"]), WHY);
            held.get_mut("c").unwrap().link(&to(&["a", "b"]), WHY);
            held
        }

        fn unlink(held: &mut BTreeMap<String, Membership>, gid: &str) {
            let seen = held.clone();
            held.get_mut(gid)
                .unwrap()
                .unlink(gid, &to(&["b", "c"]), &seen, WHY);
        }

        #[test]
        fn then_each_part_finds_all_three() {
            let held = setup();
            for gid in ["a", "b", "c"] {
                assert_eq!(group(gid, &held), ["a", "b", "c"], "from {gid}");
            }
        }

        #[test]
        fn when_the_part_that_made_no_tie_unlinks_then_it_is_alone_and_the_others_stay() {
            let mut held = setup();
            unlink(&mut held, "a");
            assert_eq!(
                (group("a", &held), group("b", &held)),
                (vec!["a".to_owned()], vec!["b".to_owned(), "c".to_owned()])
            );
        }

        #[test]
        fn when_a_part_that_unlinked_is_linked_to_again_then_all_three_are_one_group() {
            let mut held = setup();
            unlink(&mut held, "a");
            held.get_mut("b").unwrap().link(&to(&["a"]), WHY);
            assert_eq!(group("c", &held), ["a", "b", "c"]);
        }

        #[test]
        fn when_a_part_that_unlinked_links_again_then_all_three_are_one_group() {
            let mut held = setup();
            unlink(&mut held, "a");
            held.get_mut("a").unwrap().link(&to(&["b", "c"]), WHY);
            assert_eq!(group("c", &held), ["a", "b", "c"]);
        }
    }

    #[test]
    fn given_a_tie_to_a_part_not_here_yet_then_it_counts_as_a_member() {
        let mut one = Membership::default();
        one.link(&to(&["b"]), WHY);
        assert_eq!(
            group("a", &BTreeMap::from([("a".to_owned(), one)])),
            ["a", "b"]
        );
    }
}
