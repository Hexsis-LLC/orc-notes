//! The output contract (ADR 0004): readable text by default, one JSON
//! envelope with `--json`, due instructions and notices beside the result.
//! In text, notices print on standard output as `notice:` lines before the
//! command's output, never on standard error.

use ornotes_core::instruction::Instruction;
use ornotes_core::{Error, ErrorCode};
use serde_json::{Value, json};
use std::io::Write;
use std::process::ExitCode;

/// A command's successful result.
#[derive(Debug)]
pub struct Output {
    pub data: Value,
    pub text: String,
    pub instructions: Vec<Instruction>,
}

impl Output {
    pub fn new(data: Value, text: impl Into<String>) -> Output {
        Output {
            data,
            text: text.into(),
            instructions: Vec::new(),
        }
    }

    pub fn with_instructions(mut self, instructions: Vec<Instruction>) -> Output {
        self.instructions = instructions;
        self
    }
}

/// A command's failure, which may still carry due instructions, as a refused
/// session close does.
#[derive(Debug)]
pub struct Failure {
    pub error: Error,
    pub instructions: Vec<Instruction>,
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Failure {
            error,
            instructions: Vec::new(),
        }
    }
}

pub type CommandResult = Result<Output, Failure>;

/// Prints a result and returns the exit code: 0 on success, 1 on failure.
pub fn emit(result: CommandResult, json: bool, notices: &[String]) -> ExitCode {
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    match result {
        Ok(output) => {
            if json {
                let envelope = json!({
                    "ok": true,
                    "data": output.data,
                    "instructions": output.instructions,
                    "notices": notices,
                });
                let _ = writeln!(out, "{envelope}");
            } else {
                print_notices(&mut out, notices);
                if !output.text.is_empty() {
                    let _ = writeln!(out, "{}", output.text.trim_end());
                }
                print_instructions(&mut out, &output.instructions);
            }
            ExitCode::SUCCESS
        }
        Err(failure) => {
            if json {
                let _ = writeln!(
                    out,
                    "{}",
                    error_envelope(&failure.error, &failure.instructions, notices)
                );
            } else {
                print_notices(&mut out, notices);
                let _ = out.flush();
                eprintln!("error: {}", failure.error.message);
                if let Some(details) = &failure.error.details {
                    for line in detail_lines(details) {
                        eprintln!("  {line}");
                    }
                }
                print_instructions(&mut out, &failure.instructions);
            }
            ExitCode::from(1)
        }
    }
}

/// The JSON error envelope.
pub fn error_envelope(error: &Error, instructions: &[Instruction], notices: &[String]) -> Value {
    json!({
        "ok": false,
        "error": {
            "code": error.code.as_str(),
            "message": error.message,
            "details": error.details,
        },
        "instructions": instructions,
        "notices": notices,
    })
}

/// Prints a usage error and returns exit code 2.
pub fn usage_error(message: &str, json: bool) -> ExitCode {
    if json {
        let error = Error::new(ErrorCode::Usage, message.trim().to_owned());
        println!("{}", error_envelope(&error, &[], &[]));
    } else {
        eprint!("{message}");
    }
    ExitCode::from(2)
}

fn print_notices(out: &mut impl Write, notices: &[String]) {
    for notice in notices {
        let _ = writeln!(out, "notice: {notice}");
    }
}

fn print_instructions(out: &mut impl Write, instructions: &[Instruction]) {
    if instructions.is_empty() {
        return;
    }
    let _ = writeln!(out, "\nInstructions due:");
    for instruction in instructions {
        let _ = writeln!(out, "{}", instruction_line(instruction));
    }
}

/// One instruction as a text line: `- [<layer>, <cadence>] <text> (<id>)`.
pub fn instruction_line(instruction: &Instruction) -> String {
    format!(
        "- [{}, {}] {} ({})",
        instruction.layer_label(),
        instruction.cadence,
        instruction.text,
        instruction.id
    )
}

fn detail_lines(details: &Value) -> Vec<String> {
    let Some(object) = details.as_object() else {
        return vec![details.to_string()];
    };
    let mut lines = Vec::new();
    for (key, value) in object {
        match value {
            Value::Array(items) if items.iter().all(Value::is_object) => {
                for item in items {
                    let id = item.get("id").and_then(Value::as_str).unwrap_or("");
                    let title = item.get("title").and_then(Value::as_str).unwrap_or("");
                    lines.push(format!("{key}: {id} {title}"));
                }
            }
            Value::Array(items) => {
                let joined: Vec<String> = items
                    .iter()
                    .map(|item| {
                        item.as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| item.to_string())
                    })
                    .collect();
                lines.push(format!("{key}: {}", joined.join(", ")));
            }
            Value::String(text) => lines.push(format!("{key}: {text}")),
            other => lines.push(format!("{key}: {other}")),
        }
    }
    lines
}

/// Serializes a value for `data`.
pub fn to_value(value: impl serde::Serialize) -> Value {
    serde_json::to_value(value).expect("command data always serializes")
}
