//! Machines on one sync service, each with its own checkout of one
//! repository, and the links between their workspaces (sync-service FR-064).

use super::Env;
use super::sync_service::SyncService;

const WHY: [&str; 2] = ["--reason", "They are one project."];
pub const SAID: [&str; 2] = ["--user-said", "Show them as one project."];

pub const ORIGIN: &str = "git@github.com:Acme/App.git";

pub fn set_origin(env: &Env, url: &str) {
    let config = format!("[remote \"origin\"]\n\turl = {url}\n");
    std::fs::write(env.repo.join(".git/config"), config).unwrap();
}

/// A machine named `name`, connected, with a checkout and no workspace.
pub fn checkout(service: &SyncService, name: &str, origin: Option<&str>) -> Env {
    let env = Env::new();
    if let Some(origin) = origin {
        set_origin(&env, origin);
    }
    connect(&env, service, name);
    env
}

/// A machine named `name` whose workspace `repo` holds the entry `e1`,
/// written before it connected.
pub fn working(service: &SyncService, name: &str, origin: Option<&str>) -> Env {
    let env = Env::new();
    if let Some(origin) = origin {
        set_origin(&env, origin);
    }
    env.ok(&["init"]);
    env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
    env.ack_pending("s1");
    let title = format!("Ship {name}'s parser");
    env.write(&[
        "entry",
        "add",
        &title,
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    connect(&env, service, name);
    env.ok(&["sync", "now"]);
    env
}

pub fn connect(env: &Env, service: &SyncService, name: &str) {
    let (_, token) = service.add_machine(name);
    connect_with(env, service, &token);
}

pub fn reconnect(env: &Env, service: &SyncService, id: &str) {
    connect_with(env, service, &service.new_token(id));
}

pub fn connect_with(env: &Env, service: &SyncService, token: &str) {
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        token,
        "--share-workspaces",
    ]);
}

/// Marks `env` unable to reach its service, so its writes wait unsent.
pub fn go_offline(env: &Env) {
    env.sql(&format!(
        "INSERT INTO sync_state (key, value) VALUES ('{}', '{}')
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        orcnotes_core::sync::outbox::SEND_FAILED_KEY,
        orcnotes_core::clock::now()
    ));
}

/// Lets `env` reach its service again.
pub fn go_online(env: &Env) {
    env.sql(&format!(
        "DELETE FROM sync_state WHERE key = '{}'",
        orcnotes_core::sync::outbox::SEND_FAILED_KEY
    ));
}

/// The pc's global ID, as `env` knows it.
pub fn pc_id(env: &Env) -> String {
    env.json(&["sync", "status"])["data"]["machines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|machine| machine["name"] == "pc")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Runs `workspace link` with `args` and `more`, as JSON.
pub fn link(env: &Env, args: &[&str], more: &[&str]) -> serde_json::Value {
    let all = [&["workspace", "link"], args, &WHY, more].concat();
    env.json(&all)
}

/// Links `env`'s workspace to the other machine's, with the user's words.
pub fn linked(env: &Env) {
    let done = link(env, &["repo"], &SAID);
    assert_eq!(done["ok"], true, "{done}");
}

/// [`linked`], naming the other machine.
pub fn linked_to(env: &Env, machine: &str) {
    let done = link(env, &["repo", "--machine", machine], &SAID);
    assert_eq!(done["ok"], true, "{done}");
}

/// The machines whose parts make up `env`'s project, or none when it isn't
/// linked.
pub fn machines(env: &Env) -> Vec<String> {
    env.json(&["workspace", "show"])["data"]["linked"]["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|part| part["machine"]["name"].as_str().unwrap().to_owned())
        .collect()
}

pub fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// Damages the database of `env`'s only copy of another machine.
pub fn break_copy(env: &Env) {
    let held = orcnotes::holders::Holdings::read(&env.data).unwrap();
    std::fs::write(held.copies[0].dir.join("orcnotes.db"), "not a database").unwrap();
}
