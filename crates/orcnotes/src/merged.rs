//! Consolidating two linked projects (sync-service FR-065): which entries
//! the parts of a **Group** mark as merged into others, and so what a joined
//! list shows.
//!
//! An agent marks a duplicate as merged into the entry that's kept
//! (`orcnotes entry merge`, `entry adopt`), in its own part
//! ([`orcnotes_core::sync::group::Mark`]). [`Merges`] works out from every
//! part's marks what each comes to. Work is never hidden: a duplicate shows
//! again once it changed unfinished after it was merged, and entries merged
//! into each other all show. Marks say nothing once their parts aren't
//! linked, so the CLI and the app read them only through
//! [`Group::merges`].

use crate::commands::entry::entry_output;
use crate::group::{Group, Groups, Part};
use crate::holders::{Holder, Holdings, Machine};
use crate::output::Output;
use orcnotes_core::Result;
use orcnotes_core::entry::Entry;
use orcnotes_core::fog::FogItem;
use orcnotes_core::reference::Target;
use orcnotes_core::sync::group::Mark;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// An entry a mark names, as its part has it now.
#[derive(Debug, Clone)]
struct Seen {
    /// Its part's place in [`Group::parts`].
    part: usize,
    id: String,
    title: String,
    version: i64,
    finished: bool,
    needs_human: bool,
}

/// The one mark that counts for a duplicate.
#[derive(Debug, Clone)]
struct Standing {
    mark: Mark,
    by: Option<Machine>,
    /// Whether the duplicate changed, unfinished, after it was merged.
    changed: bool,
}

/// What a group's marks come to.
#[derive(Debug, Clone, Default)]
pub struct Merges {
    parts: Vec<Part>,
    entries: BTreeMap<String, Seen>,
    standing: BTreeMap<String, Standing>,
    /// Each entry the marks name, by its part's place and its short ID.
    named: BTreeMap<(usize, String), String>,
}

impl Group {
    /// What the marks of every part come to.
    pub fn merges(&self) -> Result<Merges> {
        let mut merges = Merges {
            parts: self.parts.clone(),
            ..Merges::default()
        };
        if self.marks.is_empty() {
            return Ok(merges);
        }
        let mut wanted: Vec<&str> = self
            .marks
            .iter()
            .flat_map(|(_, mark)| [mark.entry.gid.as_str(), mark.into.gid.as_str()])
            .collect();
        wanted.sort_unstable();
        wanted.dedup();
        for (at, part) in self.parts.iter().enumerate() {
            let found = part.read(|tx, workspace| {
                orcnotes_core::sync::group::entries_by_gid(tx, workspace, &wanted)
            });
            // A part that can't be read now shows none of its entries.
            for one in found.unwrap_or_default() {
                merges.named.insert((at, one.id.clone()), one.gid.clone());
                merges.entries.insert(
                    one.gid,
                    Seen {
                        part: at,
                        id: one.id,
                        title: one.title,
                        version: one.version,
                        finished: one.finished,
                        needs_human: one.needs_human,
                    },
                );
            }
        }
        for (by, mark) in &self.marks {
            let (Some(entry), true) = (
                merges.entries.get(&mark.entry.gid),
                merges.entries.contains_key(&mark.into.gid),
            ) else {
                continue;
            };
            let standing = Standing {
                mark: mark.clone(),
                by: by.clone(),
                changed: entry.version != mark.version && !entry.finished,
            };
            // Of several, the one that saw the latest version counts, then
            // the earliest written.
            let order = |mark: &Mark| {
                (
                    std::cmp::Reverse(mark.version),
                    mark.written_at.clone(),
                    mark.into.gid.clone(),
                )
            };
            match merges.standing.get(&mark.entry.gid) {
                Some(other) if order(&other.mark) <= order(mark) => {}
                _ => {
                    merges.standing.insert(mark.entry.gid.clone(), standing);
                }
            }
        }
        Ok(merges)
    }
}

impl Merges {
    /// The next entry along from `gid`, or `None` when a list shows it.
    fn next(&self, gid: &str) -> Option<&str> {
        let into = |gid: &str| {
            self.standing
                .get(gid)
                .filter(|standing| !standing.changed)
                .map(|standing| standing.mark.into.gid.as_str())
        };
        let first = into(gid)?;
        // Entries merged into each other all show.
        let mut at = first;
        for _ in 0..self.standing.len() {
            if at == gid {
                return None;
            }
            match into(at) {
                Some(next) => at = next,
                None => break,
            }
        }
        Some(first)
    }

    /// The entry a list shows in place of `gid`, itself when it shows.
    fn shown<'a>(&'a self, gid: &'a str) -> &'a str {
        let mut at = gid;
        for _ in 0..=self.standing.len() {
            match self.next(at) {
                Some(next) => at = next,
                None => break,
            }
        }
        at
    }

    fn place(&self, part: &Part) -> Option<usize> {
        self.parts.iter().position(|other| other.gid == part.gid)
    }

    fn gid(&self, part: &Part, id: &str) -> Option<&str> {
        self.named
            .get(&(self.place(part)?, id.to_owned()))
            .map(String::as_str)
    }

    fn reference_of(&self, gid: &str) -> Option<String> {
        let entry = self.entries.get(gid)?;
        Some(self.parts[entry.part].reference(Target::Entry(entry.id.clone())))
    }

    /// The reference of the entry kept in place of `part`'s entry `id`, or
    /// `None` when `id` itself shows in lists.
    pub fn kept(&self, part: &Part, id: &str) -> Option<String> {
        let gid = self.gid(part, id)?;
        let shown = self.shown(gid);
        (shown != gid).then(|| self.reference_of(shown)).flatten()
    }

    /// Whether `part`'s entry `id` is finished and left out of lists, as one
    /// merged into another: what it blocked no longer waits for it.
    pub fn finished_away(&self, part: &Part, id: &str) -> bool {
        self.gid(part, id).is_some_and(|gid| {
            self.next(gid).is_some() && self.entries.get(gid).is_some_and(|entry| entry.finished)
        })
    }

    /// The entry a list shows in place of `part`'s entry `id`, with where it
    /// is, or `None` when `id` itself shows.
    pub fn kept_entry(&self, part: &Part, id: &str) -> Option<Value> {
        let gid = self.gid(part, id)?;
        let shown = self.shown(gid);
        (shown != gid).then(|| self.located(shown)).flatten()
    }

    /// How many of `part`'s entries that wait on the person a list leaves
    /// out.
    pub fn waiting_left_out(&self, part: &Part) -> i64 {
        let place = self.place(part);
        self.entries
            .iter()
            .filter(|(gid, entry)| {
                entry.needs_human && Some(entry.part) == place && self.next(gid).is_some()
            })
            .map(|_| 1)
            .sum()
    }

    /// The entry `gid`: whose it is, where, and its title.
    fn located(&self, gid: &str) -> Option<Value> {
        let entry = self.entries.get(gid)?;
        let part = &self.parts[entry.part];
        Some(json!({
            "entry": entry.id,
            "machine": part.machine,
            "workspace": part.workspace.name,
            "read_only": !part.is_here(),
            "reference": part.reference(Target::Entry(entry.id.clone())),
            "title": entry.title,
        }))
    }

    /// `located` with what `standing`, a merge it's one side of, says.
    fn with_merge(mut located: Value, standing: &Standing) -> Value {
        located["adopted"] = json!(standing.mark.adopted);
        located["reason"] = json!(standing.mark.reason);
        located["merged_by"] = json!(standing.by);
        located["merged_at"] = json!(standing.mark.written_at);
        located["changed_since"] = json!(standing.changed);
        located
    }

    /// What `part`'s entry `id` is linked to, as a reader follows it: the
    /// kept entry for one that was merged, by its short ID when it's in the
    /// same part.
    pub fn follow(&self, part: &Part, id: &str) -> String {
        let shown = self.gid(part, id).map(|gid| self.shown(gid));
        match shown.and_then(|shown| self.entries.get(shown)) {
            Some(entry) if Some(entry.part) == self.place(part) => entry.id.clone(),
            Some(entry) => self.parts[entry.part].reference(Target::Entry(entry.id.clone())),
            None => id.to_owned(),
        }
    }

    /// The entries merged into `part`'s entry `id`, through others too, each
    /// with its machine, its reference, and why.
    pub fn merged_into(&self, part: &Part, id: &str) -> Vec<Value> {
        let Some(gid) = self.gid(part, id) else {
            return Vec::new();
        };
        self.standing
            .iter()
            .filter(|(from, standing)| {
                standing.mark.into.gid == gid || (from.as_str() != gid && self.shown(from) == gid)
            })
            .filter_map(|(from, standing)| Some(Self::with_merge(self.located(from)?, standing)))
            .collect()
    }

    /// What `part`'s own entry `id` was merged into, by whom, why, and
    /// whether it changed since; `None` for one that wasn't.
    pub fn mark_on(&self, part: &Part, id: &str) -> Option<Value> {
        let standing = self.standing.get(self.gid(part, id)?)?;
        Some(Self::with_merge(
            self.located(&standing.mark.into.gid)?,
            standing,
        ))
    }

    /// Each unfinished entry of `part` that another machine's mark hides, by
    /// ID, with what it was merged into.
    pub fn merged_by_others(&self, part: &Part) -> Vec<(String, Value)> {
        self.standing
            .iter()
            .filter(|(gid, standing)| standing.by != part.machine && self.next(gid).is_some())
            .filter_map(|(gid, _)| self.entries.get(gid))
            .filter(|entry| Some(entry.part) == self.place(part) && !entry.finished)
            .filter_map(|entry| Some((entry.id.clone(), self.mark_on(part, &entry.id)?)))
            .collect()
    }

    /// `entry` of `part` as `entry show` shows it: its links followed to the
    /// kept entries, what was merged into it, and what it was merged into.
    pub fn shown_entry(
        &self,
        part: &Part,
        mut entry: Entry,
        deleted: &[String],
        fog: &[FogItem],
    ) -> Output {
        for id in entry
            .parent
            .iter_mut()
            .chain(&mut entry.blocked_by)
            .chain(&mut entry.related_to)
        {
            *id = self.follow(part, id);
        }
        let mut output = entry_output(&entry, deleted, fog);
        let mut added = String::new();
        let merged = self.merged_into(part, &entry.id);
        for one in &merged {
            added.push_str(&format!(
                "\n  {} {}  {}  ({}{})",
                if one["adopted"] == true {
                    "carries on"
                } else {
                    "merged into it:"
                },
                one["reference"].as_str().unwrap_or_default(),
                one["title"].as_str().unwrap_or_default(),
                one["reason"].as_str().unwrap_or_default(),
                if one["changed_since"] == true {
                    "; changed since, so it's listed again"
                } else {
                    ""
                },
            ));
        }
        let mark = self.mark_on(part, &entry.id);
        if let Some(mark) = &mark {
            added.push_str(&format!(
                "\n  {}merged into {}  {}  by {} ({})",
                if mark["changed_since"] == true {
                    "changed since it was "
                } else {
                    ""
                },
                mark["reference"].as_str().unwrap_or_default(),
                mark["title"].as_str().unwrap_or_default(),
                mark["merged_by"]["name"].as_str().unwrap_or("this machine"),
                mark["reason"].as_str().unwrap_or_default(),
            ));
        }
        // After the lines every entry has, before its next step and body.
        let end = output
            .text
            .match_indices('\n')
            .nth(4)
            .map_or(output.text.len(), |(at, _)| at);
        output.text.insert_str(end, &added);
        if !merged.is_empty() {
            output.data["entry"]["merged"] = json!(merged);
        }
        if let Some(mark) = mark {
            output.data["entry"]["merged_into"] = mark;
        }
        output
    }

    /// Adds to a listed entry's JSON what was merged into it (`merged`) and
    /// what it was merged into (`merged_into`), each only when there is
    /// some, and returns the same as a line's end, for text.
    pub fn describe(&self, part: &Part, id: &str, item: &mut Value) -> String {
        let mut text = String::new();
        let merged = self.merged_into(part, id);
        if !merged.is_empty() {
            let references: Vec<&str> = merged
                .iter()
                .filter_map(|one| one["reference"].as_str())
                .collect();
            text.push_str(&format!("  with {} merged into it", references.join(", ")));
            item["merged"] = json!(merged);
        }
        if let Some(into) = self.mark_on(part, id) {
            let reference = into["reference"].as_str().unwrap_or_default();
            text.push_str(&if into["changed_since"] == true {
                format!("  changed since it was merged into {reference}")
            } else {
                format!("  merged into {reference}")
            });
            item["merged_into"] = into;
        }
        text
    }
}

/// The merges of the group that the workspace `name`, held by `holder`, is
/// in, and its part there; `None` for one that isn't linked.
pub fn of(held: &Holdings, holder: &Holder, name: &str) -> Result<Option<(Merges, Part)>> {
    let groups = Groups::read(held)?;
    let Some(group) = groups.of(holder, name) else {
        return Ok(None);
    };
    let part = group.parts.iter().find(|part| part.holder == *holder);
    Ok(match part {
        Some(part) => Some((group.merges()?, part.clone())),
        None => None,
    })
}
