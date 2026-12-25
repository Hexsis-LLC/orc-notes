//! A machine's full copies of its workspaces and its machine share, recorded
//! as it records them on connecting, and its ask to drop what they replace
//! (prune-old-work FR-001). `sync now` does both itself when a round is due;
//! here a test does each when it wants to, however few the changes.

use super::Env;
use orcnotes_core::sync::operation::{
    BODY_VERSION, Body, MachineInfo, Operation, Writer as WriterInfo,
};
use orcnotes_core::sync::settings::{self, Files};
use orcnotes_core::sync::{outbox, scope, snapshot};
use serde_json::{Value, json};
use std::io::{Read, Write};

/// Records a full copy of each of `env`'s own workspaces, then its machine
/// share, split into parts as any large operation is, and returns the ask
/// that names them.
pub fn record(env: &Env) -> Value {
    let writer = settings::writer(&Files::in_dir(&env.data))
        .unwrap()
        .expect("a connected machine");
    let mut store = orcnotes_core::Store::open(&env.data).unwrap();
    store.set_writer(Some(writer.clone()));
    store
        .write(|tx| {
            let own: Vec<(i64, String)> = tx
                .prepare("SELECT id, gid FROM workspaces WHERE received_at IS NULL ORDER BY id")?
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            let mut copies = Vec::new();
            for (id, gid) in own {
                let copy = Operation::WorkspaceSnapshot(body(&writer, snapshot::take(tx, id)?));
                let op = scope::new_gid();
                outbox::record_with_op(tx, Some(gid.clone()), copy, op.clone())?;
                copies.push((gid, op));
            }
            // A copy takes the place of the location and the group another
            // machine's copy holds, so both are sent again after it.
            tx.execute(
                "DELETE FROM sync_state WHERE key LIKE 'located:%' OR key LIKE 'grouped:%'",
                [],
            )?;
            let share = Operation::MachineSnapshot(body(&writer, snapshot::take_machine(tx)?));
            let share_op = scope::new_gid();
            outbox::record_with_op(tx, None, share, share_op.clone())?;
            outbox::split_oversized(tx, &writer.this.gid)?;
            let range = |op: &str| -> orcnotes_core::Result<Value> {
                let (first, last): (i64, i64) = tx.query_row(
                    "SELECT MIN(machine_seq), MAX(machine_seq) FROM sync_outbox
                      WHERE op = ?1 OR json_extract(envelope, '$.body.of') = ?1",
                    [op],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )?;
                Ok(json!({"first": first, "last": last}))
            };
            let mut asked = json!({"copies": [], "machine": range(&share_op)?});
            for (gid, op) in copies {
                let mut copy = range(&op)?;
                copy["workspace"] = json!(gid);
                asked["copies"].as_array_mut().expect("a list").push(copy);
            }
            Ok(asked)
        })
        .unwrap()
}

/// Asks `env`'s service to drop what the copies `asked` names replace, and
/// returns how many operations it dropped.
pub fn ask(env: &Env, asked: &Value) -> i64 {
    let answer = try_ask(env, asked);
    answer["dropped"]
        .as_i64()
        .unwrap_or_else(|| panic!("the ask was refused: {answer}"))
}

/// [`ask`], giving the whole answer, a refusal's too.
pub fn try_ask(env: &Env, asked: &Value) -> Value {
    let files = Files::in_dir(&env.data);
    let url = files.connection().unwrap().unwrap().service.url;
    let address = url.trim_start_matches("http://").trim_end_matches('/');
    let token = files.token().unwrap().unwrap();
    let body = asked.to_string();
    let mut stream = std::net::TcpStream::connect(address).unwrap();
    write!(
        stream,
        "POST /v1/replaced HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {token}\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let (_, json) = answer.split_once("\r\n\r\n").expect("a body");
    serde_json::from_str(json).unwrap_or_else(|error| panic!("{error}: {answer}"))
}

fn body<T>(writer: &scope::Writer, args: T) -> Body<T> {
    Body {
        scrubbed: None,
        v: BODY_VERSION,
        session: None,
        carry_out: Vec::new(),
        args,
        new: Default::default(),
        writer: WriterInfo {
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
    }
}
