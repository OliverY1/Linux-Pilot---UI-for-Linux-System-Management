//! Follows package transactions that the helper started as transient systemd
//! units, and records their outcome in the operation job ledger.
//!
//! A transaction outlives the API: an upgrade of LinuxPilot itself restarts
//! the API and the helper while the unit keeps running. The job keeps the
//! unit's id, and [`resume`] follows it again after a restart.
use crate::{app::AppState, database, helper};
use linuxpilot_shared::{HelperRequest, HelperResponse, TransactionStatus, valid_transaction_id};
use sqlx::Row;
use std::time::Duration;

const POLL: Duration = Duration::from_secs(2);
/// How long the helper may stay unreachable (during an upgrade of LinuxPilot
/// itself) before the job is given up as failed.
const HELPER_GRACE: Duration = Duration::from_secs(15 * 60);
/// Consecutive answers that systemd no longer knows the unit (after a reboot).
const UNKNOWN_LIMIT: u32 = 3;

/// The transaction id in a helper response, if the operation started one.
pub fn started(response: &HelperResponse) -> Option<String> {
    response
        .data
        .as_ref()?
        .get("transaction")?
        .as_str()
        .filter(|id| valid_transaction_id(id))
        .map(str::to_string)
}

pub struct Tracked {
    pub job_id: String,
    pub transaction: String,
    pub actor: String,
    pub permission: String,
    pub target: String,
}

/// Records that a job's work continues in `transaction`, and follows it.
pub async fn track(s: &AppState, job: Tracked) {
    let _ = sqlx::query(
        "UPDATE operation_jobs SET status='running',code='started',message=?,transaction_id=? WHERE id=?",
    )
    .bind("The package transaction is running")
    .bind(&job.transaction)
    .bind(&job.job_id)
    .execute(&s.db)
    .await;
    s.publish_job(&job.job_id).await;
    tokio::spawn(follow(s.clone(), job));
}

/// Follows every transaction that was still running when the API stopped.
pub async fn resume(s: &AppState) {
    let rows = sqlx::query(
        "SELECT id,actor,permission,target,transaction_id FROM operation_jobs WHERE status='running' AND transaction_id IS NOT NULL",
    )
    .fetch_all(&s.db)
    .await
    .unwrap_or_default();
    for row in rows {
        let job = Tracked {
            job_id: row.get("id"),
            actor: row.get("actor"),
            permission: row.get("permission"),
            target: row.get("target"),
            transaction: row.get("transaction_id"),
        };
        tracing::info!(job = %job.job_id, transaction = %job.transaction, "following package transaction again");
        tokio::spawn(follow(s.clone(), job));
    }
}

/// Outcome of a finished transaction as stored in the job ledger.
pub fn outcome(status: &TransactionStatus) -> Option<(&'static str, &'static str, String)> {
    match status.state.as_str() {
        "succeeded" => Some((
            "succeeded",
            "completed",
            "The package transaction completed".into(),
        )),
        "failed" => Some((
            "failed",
            "transaction_failed",
            match status.exit_code {
                Some(code) => {
                    format!("The package transaction failed (exit status {code}); see its output")
                }
                None => "The package transaction failed; see its output".into(),
            },
        )),
        _ => None,
    }
}

async fn query(s: &AppState, id: &str, release: bool) -> Option<TransactionStatus> {
    let response = helper::call(
        s,
        HelperRequest::PackageTransaction {
            id: id.into(),
            release,
        },
    )
    .await
    .ok()?;
    serde_json::from_value(response.data?).ok()
}

async fn finish(s: &AppState, job: &Tracked, status: &str, code: &str, message: &str) {
    let _ =
        sqlx::query("UPDATE operation_jobs SET status=?,code=?,message=?,finished_at=? WHERE id=?")
            .bind(status)
            .bind(code)
            .bind(message)
            .bind(database::now())
            .bind(&job.job_id)
            .execute(&s.db)
            .await;
    let _ = s
        .audit(
            Some(&job.actor),
            &job.permission,
            &job.target,
            if status == "succeeded" {
                "success"
            } else {
                "denied_or_failed"
            },
        )
        .await;
    s.publish_job(&job.job_id).await;
}

async fn follow(s: AppState, job: Tracked) {
    let mut unreachable_since: Option<tokio::time::Instant> = None;
    let mut unknown = 0;
    let mut last_output = String::new();
    loop {
        tokio::time::sleep(POLL).await;
        let Some(status) = query(&s, &job.transaction, false).await else {
            let since = *unreachable_since.get_or_insert_with(tokio::time::Instant::now);
            if since.elapsed() > HELPER_GRACE {
                finish(
                    &s,
                    &job,
                    "failed",
                    "helper_unavailable",
                    "The helper stayed unreachable; check the transaction with journalctl",
                )
                .await;
                return;
            }
            continue;
        };
        unreachable_since = None;
        if status.output != last_output {
            last_output = status.output.clone();
            let _ = sqlx::query("UPDATE operation_jobs SET output=? WHERE id=?")
                .bind(&status.output)
                .bind(&job.job_id)
                .execute(&s.db)
                .await;
            s.publish_job(&job.job_id).await;
        }
        if let Some((state, code, message)) = outcome(&status) {
            finish(&s, &job, state, code, &message).await;
            // Unload the finished unit only after its result is stored.
            let _ = query(&s, &job.transaction, true).await;
            tracing::info!(job = %job.job_id, transaction = %job.transaction, state, "package transaction finished");
            return;
        }
        if status.state == "unknown" {
            unknown += 1;
            if unknown >= UNKNOWN_LIMIT {
                finish(
                    &s,
                    &job,
                    "failed",
                    "transaction_lost",
                    "systemd no longer knows this transaction, for example after a reboot. \
                     Check the installed packages and the system journal.",
                )
                .await;
                return;
            }
        } else {
            unknown = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_valid_transaction_ids_are_followed() {
        let response = |data| HelperResponse {
            ok: true,
            code: "completed".into(),
            message: String::new(),
            data: Some(data),
        };
        assert_eq!(
            started(&response(
                serde_json::json!({"transaction": "linuxpilot-apt-0123456789abcdef"})
            ))
            .as_deref(),
            Some("linuxpilot-apt-0123456789abcdef")
        );
        assert!(started(&response(serde_json::json!({"transaction": "ssh"}))).is_none());
        assert!(started(&response(serde_json::json!({"keys": []}))).is_none());
    }
    #[test]
    fn finished_states_map_to_job_outcomes() {
        let status = |state: &str, exit_code| TransactionStatus {
            state: state.into(),
            exit_code,
            output: String::new(),
        };
        assert_eq!(outcome(&status("running", None)), None);
        assert_eq!(outcome(&status("unknown", None)), None);
        assert_eq!(
            outcome(&status("succeeded", Some(0))).unwrap().0,
            "succeeded"
        );
        let (state, code, message) = outcome(&status("failed", Some(100))).unwrap();
        assert_eq!((state, code), ("failed", "transaction_failed"));
        assert!(message.contains("100"));
    }
}
