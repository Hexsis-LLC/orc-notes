//! Reads .github/workflows/release.yml as text, for the tests that check what
//! it says (release_workflow.rs) and those that run its steps (release_run.rs).

use std::path::Path;

pub fn read(path: &str) -> String {
    std::fs::read_to_string(Path::new(super::ROOT).join(path)).unwrap()
}

pub fn workflow() -> String {
    read(".github/workflows/release.yml")
}

/// The text of the job `name`, up to the next job.
pub fn job(name: &str) -> String {
    let text = workflow();
    let jobs = text.split_once("\njobs:\n").unwrap().1;
    let start = jobs.find(&format!("  {name}:\n")).unwrap();
    let mut lines = jobs[start..].lines();
    let mut found = format!("{}\n", lines.next().unwrap());
    for line in lines {
        let next_job = line.starts_with("  ") && !line.starts_with("   ") && line.ends_with(':');
        if next_job {
            break;
        }
        found.push_str(line);
        found.push('\n');
    }
    found
}

/// One step of a job.
#[derive(Debug, Default)]
pub struct Step {
    pub name: String,
    pub uses: String,
    /// Its `if:`, empty when it has none.
    pub condition: String,
    /// Its own `env:`, in order.
    pub env: Vec<(String, String)>,
    /// Its commands, empty when it uses an action.
    pub run: String,
}

/// The keys of a job, and of a step, that the tests either read or have no
/// need to. Any other fails the test that reads the job: `continue-on-error`,
/// for one, would let a run go on past a refusal.
const JOB_KEYS: [&str; 9] = [
    "name",
    "needs",
    "if",
    "environment",
    "runs-on",
    "timeout-minutes",
    "permissions",
    "env",
    "steps",
];
const STEP_KEYS_NOT_READ: [&str; 3] = ["id", "with", "timeout-minutes"];

/// The steps of the job `name`, in order. A step that only repeats another
/// job's, such as `- *checkout`, is named for its alias.
pub fn steps(name: &str) -> Vec<Step> {
    steps_in(&job(name))
}

/// The steps in the text of a job.
pub fn steps_in(job: &str) -> Vec<Step> {
    for line in job.lines() {
        if let Some(key) = line.strip_prefix("    ")
            && !key.starts_with([' ', '#'])
        {
            let key = key.split(':').next().unwrap();
            assert!(
                JOB_KEYS.contains(&key),
                "the tests don't know a job's {key}"
            );
        }
    }
    let mut found: Vec<Step> = Vec::new();
    let mut block = "";
    for line in job.split_once("\n    steps:\n").unwrap().1.lines() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        let mut text = line;
        if let Some(first) = line.strip_prefix("      - ") {
            found.push(Step::default());
            block = "";
            if first.starts_with('*') {
                found.last_mut().unwrap().name = first.to_owned();
                continue;
            }
            if first.starts_with('&') {
                continue;
            }
            text = first;
        } else if let Some(key) = line.strip_prefix("        ")
            && !key.starts_with(' ')
        {
            block = "";
            text = key;
        }
        let step = found.last_mut().unwrap();
        match block {
            "run" => {
                step.run
                    .push_str(line.strip_prefix("          ").unwrap_or(""));
                step.run.push('\n');
                continue;
            }
            "env" => {
                let (name, value) = line.trim().split_once(": ").unwrap();
                step.env.push((name.to_owned(), value.to_owned()));
                continue;
            }
            "other" => continue,
            _ => {}
        }
        match text.split_once(':').map(|(key, value)| (key, value.trim())) {
            Some(("name", value)) => step.name = value.to_owned(),
            Some(("uses", value)) => step.uses = value.to_owned(),
            Some(("if", value)) => step.condition = value.to_owned(),
            Some(("run", "|")) => block = "run",
            Some(("run", value)) => step.run = format!("{value}\n"),
            Some(("env", "")) => block = "env",
            Some((key, value)) if STEP_KEYS_NOT_READ.contains(&key) => {
                if value.is_empty() {
                    block = "other";
                }
            }
            _ if text.is_empty() => {}
            _ => panic!("the tests don't know a step's `{text}`"),
        }
    }
    found
}
