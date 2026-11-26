// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

//! The Tasks extension of MCP 2026-07-28 (`io.modelcontextprotocol/tasks`)
//! over the server's own background tasks: a client that declares it gets a
//! task back from a `tools/call` that started one, and polls it with
//! `tasks/get`. Only polling; `notifications/tasks` is not sent.

use serde_json::{json, Value};

use crate::tasks::{TaskInfo, TaskState};

pub const EXTENSION: &str = "io.modelcontextprotocol/tasks";

/// `Missing Required Client Capability`.
pub const MISSING_CAPABILITY: i32 = -32021;

/// Whether the request declares the extension in its client capabilities.
pub fn declared(params: &Value) -> bool {
    params
        .pointer("/_meta/io.modelcontextprotocol~1clientCapabilities/extensions")
        .and_then(|e| e.get(EXTENSION))
        .is_some_and(Value::is_object)
}

pub fn required() -> Value {
    json!({ "requiredCapabilities": { "extensions": { EXTENSION: {} } } })
}

/// `failed` is for JSON-RPC errors only: a run that failed or could not run
/// is a completed call whose result is an error.
pub fn status(state: TaskState) -> &'static str {
    match state {
        TaskState::Queued | TaskState::Running => "working",
        TaskState::Passed | TaskState::Failed | TaskState::Error => "completed",
        TaskState::Stopped => "cancelled",
    }
}

/// The extension's view of a task, under its extension id `id`.
pub fn task(id: &str, info: &TaskInfo, now_ms: u64) -> Value {
    let mut t = json!({
        "taskId": id,
        "status": status(info.state),
        "createdAt": iso(info.started_at_ms),
        "lastUpdatedAt": iso(info.finished_at_ms.unwrap_or(now_ms)),
        "ttlMs": null,
        "pollIntervalMs": 2000,
    });
    if let Some(e) = &info.error {
        t["statusMessage"] = e.as_str().into();
    }
    t
}

/// A task id no one else can guess: 128 random bits.
pub fn new_id() -> std::io::Result<String> {
    use std::io::Read;
    let mut b = [0u8; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut b)?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// Milliseconds since the epoch as ISO 8601 UTC.
pub fn iso(ms: u64) -> String {
    let secs = ms / 1000;
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60,
        ms % 1000
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_iso_8601_utc() {
        assert_eq!(iso(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso(951_782_400_123), "2000-02-29T00:00:00.123Z");
        assert_eq!(iso(1_795_659_188_317), "2026-11-26T02:13:08.317Z");
    }

    #[test]
    fn a_run_that_failed_is_a_completed_call() {
        assert_eq!(status(TaskState::Running), "working");
        assert_eq!(status(TaskState::Failed), "completed");
        assert_eq!(status(TaskState::Error), "completed");
        assert_eq!(status(TaskState::Stopped), "cancelled");
    }

    #[test]
    fn the_capability_is_read_from_the_request_meta() {
        let with = json!({ "_meta": { "io.modelcontextprotocol/clientCapabilities":
            { "extensions": { EXTENSION: {} } } } });
        assert!(declared(&with));
        assert!(!declared(&json!({ "_meta": {} })));
        assert_ne!(new_id().unwrap(), new_id().unwrap());
        assert_eq!(new_id().unwrap().len(), 32);
    }
}
