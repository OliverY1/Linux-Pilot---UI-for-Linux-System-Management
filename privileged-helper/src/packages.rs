//! APT package transactions.
//!
//! The helper's own service is sandboxed: it has a reduced capability set and
//! no new privileges. That is right for account and file operations, but
//! package maintainer scripts need an ordinary root environment. The helper
//! therefore never runs `apt-get` itself. It simulates the transaction, checks
//! the plan, and asks systemd to run one fixed command line as a transient
//! unit, `linuxpilot-apt-<16 hex digits>.service`. The unit does not depend on
//! the helper or the API. A transaction that upgrades LinuxPilot itself, and so
//! restarts both, still runs to the end; the API picks up its result again.
use crate::authorization::Policy;
use linuxpilot_shared::{PackageAction, TransactionStatus, valid_transaction_id};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    process::Stdio,
    time::Duration,
};
use tokio::{io::AsyncReadExt, process::Command};

const APT_GET: &str = "/usr/bin/apt-get";
const DPKG: &str = "/usr/bin/dpkg";
const SYSTEMD_RUN: &str = "/usr/bin/systemd-run";
const SYSTEMCTL: &str = "/usr/bin/systemctl";
const JOURNALCTL: &str = "/usr/bin/journalctl";
/// The part of a transaction's output the helper returns.
pub const MAX_OUTPUT: usize = 16 * 1024;

/// Packages no transaction may remove, in addition to the policy's list.
pub use linuxpilot_shared::PROTECTED_PACKAGES as PROTECTED;

/// What a simulation says the transaction will do.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Packages removed or purged, as APT names them.
    pub removals: Vec<String>,
    /// Packages installed, upgraded, removed or purged.
    pub changes: usize,
}

/// Reads `apt-get -s` output: `Inst`, `Remv` and `Purg` lines.
pub fn parse_simulation(output: &str) -> Plan {
    let mut plan = Plan::default();
    for line in output.lines() {
        let mut words = line.split_whitespace();
        match (words.next(), words.next()) {
            (Some("Inst"), Some(_)) => plan.changes += 1,
            (Some("Remv" | "Purg"), Some(name)) => {
                plan.changes += 1;
                if !plan.removals.iter().any(|r| r == name) {
                    plan.removals.push(name.to_string());
                }
            }
            _ => {}
        }
    }
    plan
}

/// A package name without its architecture qualifier.
fn base(name: &str) -> &str {
    name.split(':').next().unwrap_or(name)
}

pub fn is_protected(name: &str, policy: &Policy) -> bool {
    let name = base(name);
    PROTECTED.contains(&name) || policy.protected_packages.iter().any(|p| base(p) == name)
}

/// Refuses a plan that removes a protected package, or any package the
/// administrator did not approve. For `remove` and `purge` the named packages
/// count as approved; every other removal must have been in the preview.
pub fn check_plan(
    plan: &Plan,
    action: PackageAction,
    packages: &[String],
    allow_removals: &[String],
    policy: &Policy,
) -> anyhow::Result<()> {
    let named = matches!(action, PackageAction::Remove | PackageAction::Purge);
    for name in packages.iter().filter(|_| named) {
        anyhow::ensure!(
            !is_protected(name, policy),
            "{} is protected and cannot be removed through LinuxPilot",
            base(name)
        );
    }
    let mut approved: HashSet<&str> = allow_removals.iter().map(|p| base(p)).collect();
    if named {
        approved.extend(packages.iter().map(|p| base(p)));
    }
    for removal in &plan.removals {
        let name = base(removal);
        anyhow::ensure!(
            !is_protected(name, policy),
            "The transaction would remove {name}, which is protected. Nothing was changed."
        );
        anyhow::ensure!(
            approved.contains(name),
            "The transaction would also remove {name}, which was not in the preview you \
             confirmed. Nothing was changed; preview it again."
        );
    }
    Ok(())
}

fn apt_verb(action: PackageAction) -> &'static str {
    match action {
        PackageAction::Refresh => "update",
        PackageAction::Upgrade => "upgrade",
        PackageAction::Install => "install",
        PackageAction::Remove => "remove",
        PackageAction::Purge => "purge",
        PackageAction::Repair => "configure",
    }
}

/// The `apt-get -s` command line that plans a transaction, or `None` when
/// the action changes no packages that could be checked in advance.
pub fn simulation_args(action: PackageAction, packages: &[String]) -> Option<Vec<String>> {
    if matches!(action, PackageAction::Refresh | PackageAction::Repair) {
        return None;
    }
    let mut args: Vec<String> = ["-s", "-q", "-o", "Debug::NoLocking=true", apt_verb(action)]
        .map(String::from)
        .into();
    if action.names_packages() {
        args.push("--".into());
        args.extend(packages.iter().cloned());
    }
    Some(args)
}

/// The fixed command that carries out a transaction. Never options from the
/// request: only the action chooses the verb, and package names follow `--`.
/// `no_remove` makes APT abort instead of removing anything, for transactions
/// whose plan removed nothing, so a plan that changes before the run cannot
/// remove packages that nobody saw.
pub fn transaction_command(
    action: PackageAction,
    packages: &[String],
    no_remove: bool,
) -> (&'static str, Vec<String>) {
    if action == PackageAction::Repair {
        return (
            DPKG,
            ["--force-confdef", "--force-confold", "--configure", "-a"]
                .map(String::from)
                .into(),
        );
    }
    if action == PackageAction::Refresh {
        return (APT_GET, ["-q", "update"].map(String::from).into());
    }
    let mut args: Vec<String> = [
        "-y",
        "-q",
        "-o",
        "DPkg::Lock::Timeout=300",
        // Plain output: no progress bars written for a terminal.
        "-o",
        "Dpkg::Use-Pty=0",
        // Keep locally changed configuration files; never ask.
        "-o",
        "Dpkg::Options::=--force-confdef",
        "-o",
        "Dpkg::Options::=--force-confold",
    ]
    .map(String::from)
    .into();
    if no_remove {
        args.push("--no-remove".into());
    }
    args.push(apt_verb(action).into());
    if action.names_packages() {
        args.push("--".into());
        args.extend(packages.iter().cloned());
    }
    (APT_GET, args)
}

/// `systemd-run` arguments that start `program args` as the transient unit `id`.
pub fn transient_unit_args(
    id: &str,
    action: PackageAction,
    program: &str,
    args: &[String],
) -> Vec<String> {
    let mut run: Vec<String> = vec![
        format!("--unit={id}"),
        format!(
            "--description=LinuxPilot package transaction ({})",
            action.as_str()
        ),
        // Keep the result until the API has recorded it.
        "--property=RemainAfterExit=yes".into(),
        "--property=StandardInput=null".into(),
        "--property=StandardOutput=journal".into(),
        "--property=StandardError=journal".into(),
        "--setenv=DEBIAN_FRONTEND=noninteractive".into(),
        "--setenv=APT_LISTCHANGES_FRONTEND=none".into(),
        "--setenv=NEEDRESTART_MODE=l".into(),
        "--setenv=LC_ALL=C".into(),
        "--setenv=PATH=/usr/sbin:/usr/bin:/sbin:/bin".into(),
        "--no-block".into(),
        "--quiet".into(),
        "--".into(),
        program.into(),
    ];
    run.extend(args.iter().cloned());
    run
}

/// Whether `systemctl list-units` output shows a package transaction that is
/// still running.
pub fn any_running(list_units: &str) -> bool {
    list_units.lines().any(|line| {
        let fields: Vec<_> = line.split_whitespace().collect();
        match fields.as_slice() {
            [unit, _load, active, sub, ..] if unit.starts_with("linuxpilot-apt-") => {
                matches!(*active, "activating" | "deactivating" | "reloading")
                    || (*active == "active" && *sub != "exited")
            }
            _ => false,
        }
    })
}

/// Maps `systemctl show` properties to a transaction state and exit code.
pub fn classify(show: &str) -> (&'static str, Option<i32>) {
    let props: HashMap<_, _> = show.lines().filter_map(|l| l.split_once('=')).collect();
    let get = |k: &str| props.get(k).copied().unwrap_or("");
    let code = get("ExecMainStatus").parse::<i32>().ok();
    if get("LoadState") != "loaded" {
        return ("unknown", None);
    }
    match (get("ActiveState"), get("SubState")) {
        ("activating" | "deactivating" | "reloading", _) => ("running", None),
        ("active", "exited") if get("Result") == "success" && code == Some(0) => {
            ("succeeded", code)
        }
        ("active", "exited") | ("failed", _) => ("failed", code),
        ("active", _) => ("running", None),
        _ => ("unknown", code),
    }
}

/// The end of `text`, at most `max` bytes, cut at a character boundary.
pub fn tail(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut start = text.len() - max;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    &text[start..]
}

struct Captured {
    success: bool,
    stdout: String,
    stderr: String,
}

/// Runs a fixed tool with a clean environment and no shell, and returns its
/// bounded output.
async fn capture(program: &str, args: &[String], limit: Duration) -> anyhow::Result<Captured> {
    let mut child = Command::new(program)
        .args(args)
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let mut stdout = child.stdout.take().expect("piped stdout");
    let mut stderr = child.stderr.take().expect("piped stderr");
    let run = async {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let mut stdout = (&mut stdout).take(4 * 1024 * 1024);
        let mut stderr = (&mut stderr).take(64 * 1024);
        let (read_out, read_err) =
            tokio::join!(stdout.read_to_end(&mut out), stderr.read_to_end(&mut err),);
        read_out?;
        read_err?;
        let status = child.wait().await?;
        anyhow::Ok(Captured {
            success: status.success(),
            stdout: String::from_utf8_lossy(&out).into_owned(),
            stderr: String::from_utf8_lossy(&err).into_owned(),
        })
    };
    tokio::time::timeout(limit, run)
        .await
        .map_err(|_| anyhow::anyhow!("{program} did not finish in time"))?
}

/// The first APT error line, for messages shown to the administrator.
fn apt_error(stderr: &str) -> String {
    stderr
        .lines()
        .find_map(|l| l.strip_prefix("E: "))
        .map(|l| tail(l.trim(), 300).to_string())
        .unwrap_or_else(|| "APT reported an error; see the system journal".into())
}

fn ensure_tool(path: &str) -> anyhow::Result<()> {
    anyhow::ensure!(
        Path::new(path).is_file(),
        "{path} is not installed; package management needs APT and systemd"
    );
    Ok(())
}

async fn running_transaction() -> anyhow::Result<bool> {
    let list = capture(
        SYSTEMCTL,
        &[
            "list-units".into(),
            "--all".into(),
            "--plain".into(),
            "--no-legend".into(),
            "--no-pager".into(),
            "linuxpilot-apt-*.service".into(),
        ],
        Duration::from_secs(5),
    )
    .await?;
    Ok(any_running(&list.stdout))
}

/// Plans, checks and starts a transaction. Returns its id and plan.
pub async fn start(
    action: PackageAction,
    packages: &[String],
    allow_removals: &[String],
    policy: &Policy,
) -> anyhow::Result<serde_json::Value> {
    anyhow::ensure!(
        policy.package_management,
        "Package management is turned off in the helper policy"
    );
    for tool in [APT_GET, DPKG, SYSTEMD_RUN, SYSTEMCTL] {
        ensure_tool(tool)?;
    }
    anyhow::ensure!(
        !running_transaction().await?,
        "Another package transaction is still running; wait for it to finish"
    );
    let plan = match simulation_args(action, packages) {
        Some(args) => {
            // The API waits 35 seconds for the helper; planning must fit in that.
            let simulated = capture(APT_GET, &args, Duration::from_secs(20)).await?;
            anyhow::ensure!(
                simulated.success,
                "APT cannot plan this transaction: {}",
                apt_error(&simulated.stderr)
            );
            let plan = parse_simulation(&simulated.stdout);
            check_plan(&plan, action, packages, allow_removals, policy)?;
            plan
        }
        None => Plan::default(),
    };
    let no_remove = plan.removals.is_empty();
    let (program, args) = transaction_command(action, packages, no_remove);
    let id = format!("linuxpilot-apt-{}", &crate::sessions::random_token()?[..16]);
    let started = capture(
        SYSTEMD_RUN,
        &transient_unit_args(&id, action, program, &args),
        Duration::from_secs(5),
    )
    .await?;
    anyhow::ensure!(
        started.success,
        "systemd could not start the package transaction: {}",
        tail(started.stderr.trim(), 300)
    );
    tracing::info!(transaction = %id, action = action.as_str(), "package transaction started");
    Ok(serde_json::json!({
        "transaction": id,
        "removals": plan.removals,
        "changes": plan.changes,
    }))
}

/// The state and recent output of a transaction. With `release`, a finished
/// transaction's unit is stopped and unloaded; its journal output remains.
pub async fn status(id: &str, release: bool) -> anyhow::Result<TransactionStatus> {
    anyhow::ensure!(valid_transaction_id(id), "Invalid package transaction id");
    let unit = format!("{id}.service");
    let show = capture(
        SYSTEMCTL,
        &[
            "show".into(),
            "--property=LoadState,ActiveState,SubState,Result,ExecMainStatus".into(),
            "--".into(),
            unit.clone(),
        ],
        Duration::from_secs(10),
    )
    .await?;
    let (state, exit_code) = classify(&show.stdout);
    let journal = capture(
        JOURNALCTL,
        &[
            format!("--unit={unit}"),
            "--output=cat".into(),
            "--no-pager".into(),
            "--quiet".into(),
            "--lines=2000".into(),
        ],
        Duration::from_secs(10),
    )
    .await
    .map(|j| j.stdout)
    .unwrap_or_default();
    if release && matches!(state, "succeeded" | "failed") {
        for verb in ["stop", "reset-failed"] {
            let _ = capture(
                SYSTEMCTL,
                &[verb.into(), "--".into(), unit.clone()],
                Duration::from_secs(10),
            )
            .await;
        }
    }
    Ok(TransactionStatus {
        state: state.into(),
        exit_code,
        output: tail(&journal, MAX_OUTPUT).to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }
    fn policy() -> Policy {
        crate::authorization::test_policy(991, "/srv/linuxpilot/files".into())
    }
    const SIMULATION: &str = "\
NOTE: This is only a simulation!
Reading package lists...
Remv hello [2.10-3]
Purg cowsay [3.03+dfsg2-8]
Inst sl (5.02-1 Debian:12.5/stable [arm64])
Conf sl (5.02-1 Debian:12.5/stable [arm64])
";

    #[test]
    fn simulation_lists_removals_and_changes() {
        let plan = parse_simulation(SIMULATION);
        assert_eq!(plan.removals, ["hello", "cowsay"]);
        assert_eq!(plan.changes, 3);
        assert_eq!(
            parse_simulation("0 upgraded, 0 newly installed"),
            Plan::default()
        );
    }

    #[test]
    fn plans_with_unapproved_or_protected_removals_are_refused() {
        let p = policy();
        let plan = parse_simulation(SIMULATION);
        // Removing hello removes cowsay too: approved only if it was previewed.
        assert!(check_plan(&plan, PackageAction::Remove, &names(&["hello"]), &[], &p).is_err());
        assert!(
            check_plan(
                &plan,
                PackageAction::Remove,
                &names(&["hello"]),
                &names(&["cowsay"]),
                &p
            )
            .is_ok()
        );
        // An install may not remove anything that was not shown.
        assert!(check_plan(&plan, PackageAction::Install, &names(&["sl"]), &[], &p).is_err());
        // Protected packages: built in, from the policy, and with an architecture.
        let sudo = Plan {
            removals: names(&["sudo"]),
            changes: 1,
        };
        assert!(
            check_plan(
                &sudo,
                PackageAction::Remove,
                &names(&["sudo"]),
                &names(&["sudo"]),
                &p
            )
            .is_err()
        );
        assert!(is_protected("libc6:arm64", &p));
        assert!(is_protected("nginx", &p), "policy protected_packages");
        assert!(!is_protected("hello", &p));
        assert!(
            check_plan(
                &Plan::default(),
                PackageAction::Purge,
                &names(&["openssh-server"]),
                &[],
                &p
            )
            .is_err()
        );
    }

    #[test]
    fn commands_are_fixed_and_names_follow_a_separator() {
        let (program, args) = transaction_command(PackageAction::Install, &names(&["hello"]), true);
        assert_eq!(program, APT_GET);
        assert!(args.contains(&"--no-remove".to_string()));
        let dashdash = args.iter().position(|a| a == "--").unwrap();
        assert_eq!(args[dashdash - 1], "install");
        assert_eq!(&args[dashdash + 1..], ["hello"]);
        assert!(!args.iter().any(|a| a.contains("allow-remove-essential")));

        let (_, args) = transaction_command(PackageAction::Remove, &names(&["hello"]), false);
        assert!(!args.contains(&"--no-remove".to_string()));
        assert_eq!(
            transaction_command(PackageAction::Repair, &[], true),
            (
                DPKG,
                names(&["--force-confdef", "--force-confold", "--configure", "-a"])
            )
        );
        assert_eq!(
            transaction_command(PackageAction::Refresh, &[], true).1,
            ["-q", "update"]
        );
        assert_eq!(
            simulation_args(PackageAction::Purge, &names(&["hello"])).unwrap(),
            names(&[
                "-s",
                "-q",
                "-o",
                "Debug::NoLocking=true",
                "purge",
                "--",
                "hello"
            ])
        );
        assert!(simulation_args(PackageAction::Refresh, &[]).is_none());

        let run = transient_unit_args(
            "linuxpilot-apt-0123456789abcdef",
            PackageAction::Install,
            APT_GET,
            &names(&["install", "--", "hello"]),
        );
        assert_eq!(run[0], "--unit=linuxpilot-apt-0123456789abcdef");
        let program_at = run.iter().position(|a| a == APT_GET).unwrap();
        assert_eq!(run[program_at - 1], "--");
        assert!(run.contains(&"--setenv=DEBIAN_FRONTEND=noninteractive".to_string()));
    }

    #[test]
    fn unit_states_map_to_transaction_states() {
        let show = |active: &str, sub: &str, result: &str, code: &str| {
            format!(
                "LoadState=loaded\nActiveState={active}\nSubState={sub}\nResult={result}\nExecMainStatus={code}\n"
            )
        };
        assert_eq!(
            classify(&show("active", "running", "success", "0")).0,
            "running"
        );
        assert_eq!(
            classify(&show("activating", "start", "success", "0")).0,
            "running"
        );
        assert_eq!(
            classify(&show("active", "exited", "success", "0")),
            ("succeeded", Some(0))
        );
        assert_eq!(
            classify(&show("failed", "failed", "exit-code", "100")),
            ("failed", Some(100))
        );
        assert_eq!(
            classify("LoadState=not-found\nActiveState=inactive\n").0,
            "unknown"
        );

        let list = "\
linuxpilot-apt-0123456789abcdef.service loaded active exited LinuxPilot package transaction (install)
linuxpilot-apt-fedcba9876543210.service loaded failed failed LinuxPilot package transaction (remove)
";
        assert!(!any_running(list));
        assert!(any_running(
            "linuxpilot-apt-0123456789abcdef.service loaded active running LinuxPilot\n"
        ));
        assert!(!any_running("ssh.service loaded active running OpenSSH\n"));
    }

    #[test]
    fn output_is_cut_at_a_character_boundary() {
        let text = format!("{}ö-end", "a".repeat(10));
        assert_eq!(tail(&text, 5), "-end");
        assert_eq!(tail("short", 100), "short");
        assert_eq!(
            apt_error("W: warning\nE: Unable to locate package nope\n"),
            "Unable to locate package nope"
        );
    }
}
