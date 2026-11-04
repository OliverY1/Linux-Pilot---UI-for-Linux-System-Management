use crate::error::{ApiError, ApiResult};
use serde_json::{Value, json};
use std::process::Stdio;
use tokio::{io::AsyncReadExt, process::Command};
/// Fixed executable/argument invocations only. Output, time and stderr are bounded.
pub async fn command(path: &str, args: &[&str]) -> ApiResult<String> {
    static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(8);
    let _slot = tokio::time::timeout(std::time::Duration::from_secs(2), SLOTS.acquire())
        .await
        .map_err(|_| ApiError::unsupported("OS query capacity is busy; try again"))?
        .map_err(|_| ApiError::unsupported("OS query capacity unavailable"))?;
    if !std::path::Path::new(path).is_file() {
        return Err(ApiError::unsupported(format!(
            "Required OS tool {path} is not installed"
        )));
    }
    let mut child = Command::new(path)
        .args(args)
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    let out = child.stdout.take().unwrap();
    let result=tokio::time::timeout(std::time::Duration::from_secs(15),async {
        let mut bytes=Vec::new();out.take(4*1024*1024+1).read_to_end(&mut bytes).await?;
        if bytes.len()>4*1024*1024 {let _=child.kill().await;return Err(ApiError::bad("OS output exceeds the 4 MiB limit"));}
        let status=child.wait().await?;
        if !status.success() {return Err(ApiError::unsupported("OS tool could not complete the query. It may require an installed service or additional read permissions."));}
        Ok(String::from_utf8_lossy(&bytes).to_string())
    }).await;
    result.unwrap_or_else(|_| Err(ApiError::unsupported("OS query timed out")))
}
pub async fn users() -> ApiResult<Value> {
    let data = tokio::fs::read_to_string("/etc/passwd").await?;
    Ok(json!(data.lines().filter_map(|l|{let p:Vec<_>=l.split(':').collect();if p.len()!=7{return None;}let uid=p[2].parse::<u32>().ok()?;Some(json!({"name":p[0],"uid":uid,"gid":p[3].parse::<u32>().ok(),"description":p[4],"home":p[5],"shell":p[6],"system":uid<1000||uid==65534,"password_status":"requires privileged inspection"}))}).collect::<Vec<_>>()))
}
pub async fn groups() -> ApiResult<Value> {
    let data = tokio::fs::read_to_string("/etc/group").await?;
    Ok(json!(data.lines().filter_map(|l|{let p:Vec<_>=l.split(':').collect();if p.len()!=4{return None;}Some(json!({"name":p[0],"gid":p[2].parse::<u32>().ok(),"members":p[3].split(',').filter(|v|!v.is_empty()).collect::<Vec<_>>()}))}).collect::<Vec<_>>()))
}
pub async fn network() -> ApiResult<Value> {
    let address = command("/usr/sbin/ip", &["-j", "address", "show"])
        .await
        .map_err(|_| ApiError::unsupported("iproute2 is required for network inspection"))?;
    let routes = command("/usr/sbin/ip", &["-j", "route", "show", "table", "all"]).await?;
    let listeners = command("/usr/bin/ss", &["-H", "-lntu"]).await;
    let dns = tokio::fs::read_to_string("/etc/resolv.conf")
        .await
        .unwrap_or_default();
    Ok(
        json!({"interfaces":serde_json::from_str::<Value>(&address).unwrap_or(json!([])),"routes":serde_json::from_str::<Value>(&routes).unwrap_or(json!([])),"dns":dns,"listeners":listeners.unwrap_or_else(|_|"Socket inventory unavailable".into()),"configuration":{"supported":false,"reason":"Network changes require a tested connection rollback adapter"}}),
    )
}
pub async fn storage() -> ApiResult<Value> {
    let data = command(
        "/usr/bin/lsblk",
        &[
            "--json",
            "--bytes",
            "--output",
            "NAME,TYPE,SIZE,FSTYPE,MOUNTPOINTS,MODEL,RO",
        ],
    )
    .await?;
    Ok(
        json!({"devices":serde_json::from_str::<Value>(&data).unwrap_or(json!({})),"swap":tokio::fs::read_to_string("/proc/swaps").await.unwrap_or_default(),"raid":tokio::fs::read_to_string("/proc/mdstat").await.unwrap_or_default(),"mutation":{"supported":false,"reason":"Mount and device mutation are not enabled"}}),
    )
}
pub async fn packages(search: &str) -> ApiResult<Value> {
    let data = command(
        "/usr/bin/dpkg-query",
        &[
            "-W",
            "-f=${binary:Package}\t${Version}\t${db:Status-Status}\n",
        ],
    )
    .await?;
    let needle = search.to_lowercase();
    let all: Vec<_> = data
        .lines()
        .filter_map(|line| {
            let p: Vec<_> = line.split('\t').collect();
            if p.len() != 3 || p[2] != "installed" || !p[0].to_lowercase().contains(&needle) {
                return None;
            }
            Some(json!({"name":p[0],"version":p[1],"status":p[2]}))
        })
        .collect();
    let count = all.len();
    Ok(
        json!({"packages":all.into_iter().take(500).collect::<Vec<_>>(),"total":count,"limit":500,"mutation":{"supported":false,"reason":"APT transaction previews and job recovery are not implemented"}}),
    )
}
pub async fn logs(
    unit: Option<&str>,
    priority: Option<u8>,
    since: Option<&str>,
    boot: bool,
) -> ApiResult<Value> {
    if let Some(u) = unit
        && !linuxpilot_shared::valid_service(u)
    {
        return Err(ApiError::bad("Invalid service name"));
    }
    if priority.is_some_and(|p| p > 7) {
        return Err(ApiError::bad("Priority must be 0–7"));
    }
    if since.is_some_and(|v| {
        v.len() > 40
            || !v
                .bytes()
                .all(|b| b.is_ascii_digit() || b"-: T".contains(&b))
    }) {
        return Err(ApiError::bad("Use a numeric date for since"));
    }
    let mut args = vec![
        "--no-pager".into(),
        "-o".into(),
        "json".into(),
        "-n".into(),
        "200".into(),
    ];
    if let Some(u) = unit {
        args.extend(["--unit".into(), u.into()]);
    }
    if let Some(p) = priority {
        args.extend(["--priority".into(), p.to_string()]);
    }
    if let Some(t) = since {
        args.extend(["--since".into(), t.into()]);
    }
    if boot {
        args.push("--boot".into());
    }
    let refs: Vec<_> = args.iter().map(String::as_str).collect();
    let data = command("/usr/bin/journalctl", &refs).await?;
    let rows:Vec<_>=data.lines().filter_map(|l|serde_json::from_str::<Value>(l).ok()).map(|r|json!({"timestamp":r["__REALTIME_TIMESTAMP"],"unit":r["_SYSTEMD_UNIT"],"priority":r["PRIORITY"],"message":r["MESSAGE"]})).collect();
    Ok(
        json!({"entries":rows,"limit":200,"scope":"Only journal entries visible to the API's OS identity"}),
    )
}
pub async fn firewall() -> ApiResult<Value> {
    let status = command("/usr/sbin/ufw", &["status", "numbered"]).await?;
    Ok(
        json!({"backend":"ufw","status":status,"mutation":{"supported":false,"reason":"Timed connectivity rollback is not implemented"}}),
    )
}
pub async fn ssh() -> ApiResult<Value> {
    let config = tokio::fs::read_to_string("/etc/ssh/sshd_config")
        .await
        .map_err(|_| ApiError::unsupported("OpenSSH server configuration is unavailable"))?;
    let allowed = [
        "port",
        "permitrootlogin",
        "passwordauthentication",
        "pubkeyauthentication",
        "permitemptypasswords",
        "maxauthtries",
        "allowusers",
        "allowgroups",
        "include",
        "match",
    ];
    let directives: Vec<_> = config
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .filter(|l| {
            l.split_whitespace()
                .next()
                .is_some_and(|k| allowed.contains(&k.to_lowercase().as_str()))
        })
        .map(str::to_string)
        .collect();
    Ok(
        json!({"source":"/etc/ssh/sshd_config","directives":directives,"warning":"These are main-file directives, not effective settings; includes and Match blocks require sshd validation.","mutation":{"supported":false,"reason":"SSH validation, recovery and authorized-key adapters are pending"}}),
    )
}
pub async fn docker() -> ApiResult<Value> {
    // The API service is deliberately not a member of the docker group.
    let data = command(
        "/usr/bin/docker",
        &[
            "--host",
            "unix:///var/run/docker.sock",
            "ps",
            "--all",
            "--format",
            "{{json .}}",
        ],
    )
    .await?;
    Ok(
        json!({"containers":data.lines().filter_map(|l|serde_json::from_str::<Value>(l).ok()).collect::<Vec<_>>(),"mutation":{"supported":false,"reason":"Container control requires a separate root-equivalent capability policy"}}),
    )
}
pub async fn scheduler() -> ApiResult<Value> {
    let units = super::systemd::services().await?;
    Ok(
        json!({"timers":units.as_array().into_iter().flatten().filter(|v|v["name"].as_str().unwrap_or("").ends_with(".timer")).collect::<Vec<_>>(),"mutation":{"supported":false,"reason":"A typed user-job adapter is not implemented"}}),
    )
}
