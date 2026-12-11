use crate::error::{ApiError, ApiResult};
pub use linuxpilot_shared::valid_package_name;
use linuxpilot_shared::{MAX_TRANSACTION_PACKAGES, PROTECTED_PACKAGES};
use serde_json::{Value, json};
use std::{path::Path, process::Stdio};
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
fn parse_dns_fallback(raw: &str) -> Value {
    let mut nameservers = Vec::new();
    let mut search = Vec::new();
    for line in raw.lines() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        match parts.next() {
            Some("nameserver") => {
                if let Some(ns) = parts.next() {
                    nameservers.push(ns.to_string());
                }
            }
            Some("search" | "domain") => {
                for domain in parts {
                    search.push(domain.to_string());
                }
            }
            _ => {}
        }
    }
    json!({
        "nameservers": nameservers,
        "search": search,
        "raw": raw,
    })
}
pub async fn network() -> ApiResult<Value> {
    let address = command("/usr/sbin/ip", &["-j", "address", "show"])
        .await
        .map_err(|_| ApiError::unsupported("iproute2 is required for network inspection"))?;
    let raw_v4 = command("/usr/sbin/ip", &["-j", "route", "show"]).await?;
    let raw_v6 = command("/usr/sbin/ip", &["-j", "-6", "route", "show"])
        .await
        .ok();
    let listeners = command("/usr/bin/ss", &["-H", "-lntu"]).await;
    let dns_raw = tokio::fs::read_to_string("/etc/resolv.conf")
        .await
        .unwrap_or_default();
    let interfaces: Vec<Value> = serde_json::from_str::<Vec<Value>>(&address)
        .unwrap_or_default()
        .into_iter()
        .map(|mut iface| {
            let ifname = iface["ifname"].as_str().unwrap_or("").to_string();
            let protected = !linuxpilot_shared::valid_network_interface(&ifname);
            let admin_up = iface["flags"]
                .as_array()
                .is_some_and(|f| f.iter().any(|v| v == "UP"));
            if let Some(obj) = iface.as_object_mut() {
                obj.insert("protected".into(), json!(protected));
                obj.insert("admin_up".into(), json!(admin_up));
                if let Some(addrs) = obj.get_mut("addr_info").and_then(Value::as_array_mut) {
                    for a in addrs {
                        if let Some(ao) = a.as_object_mut() {
                            let local = ao.get("local").and_then(Value::as_str).unwrap_or("");
                            let prefix = ao.get("prefixlen").and_then(Value::as_u64).unwrap_or(0);
                            ao.insert("cidr".into(), json!(format!("{local}/{prefix}")));
                            ao.insert("removable".into(), json!(false));
                        }
                    }
                }
            }
            iface
        })
        .collect();
    let mut routes: Vec<Value> = Vec::new();
    for (raw, family) in [
        (Some(raw_v4.as_str()), "inet"),
        (raw_v6.as_deref(), "inet6"),
    ] {
        let Some(text) = raw else {
            continue;
        };
        for mut r in serde_json::from_str::<Vec<Value>>(text).unwrap_or_default() {
            if let Some(obj) = r.as_object_mut() {
                obj.insert("family".into(), json!(family));
                obj.insert("removable".into(), json!(false));
            }
            routes.push(r);
        }
    }
    Ok(json!({
        "installed": true,
        "management": false,
        "helper_available": false,
        "persistence_backend": "unknown",
        "reason": "The LinuxPilot helper service is not running. Start linuxpilot-helper.service to apply rollback-guarded network changes.",
        "default_rollback_seconds": linuxpilot_shared::DEFAULT_ROLLBACK_SECONDS,
        "min_rollback_seconds": linuxpilot_shared::MIN_ROLLBACK_SECONDS,
        "max_rollback_seconds": linuxpilot_shared::MAX_ROLLBACK_SECONDS,
        "pending_rollback": null,
        "interfaces": interfaces,
        "routes": routes,
        "dns": parse_dns_fallback(&dns_raw),
        "listeners": listeners.unwrap_or_else(|_| "Socket inventory unavailable".into()),
    }))
}
fn parse_fstab_fallback(content: &str) -> Vec<Value> {
    content
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                return None;
            }
            let p: Vec<&str> = trimmed.split_whitespace().collect();
            if p.len() < 4 {
                return None;
            }
            let target = p[1].replace("\\040", " ");
            let fstype = p[2];
            let protected =
                fstype == "swap" || linuxpilot_shared::is_protected_mount_target(&target);
            Some(json!({
                "source": p[0].replace("\\040", " "),
                "target": target,
                "fstype": fstype,
                "options": p[3],
                "dump": p.get(4).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0),
                "pass": p.get(5).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0),
                "protected": protected,
            }))
        })
        .collect()
}
fn parse_mounts_fallback(content: &str) -> Vec<Value> {
    const VIRTUAL_FS: &[&str] = &[
        "proc",
        "sysfs",
        "devtmpfs",
        "devpts",
        "tmpfs",
        "cgroup",
        "cgroup2",
        "pstore",
        "securityfs",
        "debugfs",
        "tracefs",
        "configfs",
        "fusectl",
        "hugetlbfs",
        "mqueue",
        "autofs",
        "efivarfs",
        "bpf",
        "overlay",
        "nsfs",
        "ramfs",
        "rpc_pipefs",
        "binfmt_misc",
        "fuse.portal",
        "fuse.gvfsd-fuse",
        "squashfs",
    ];
    let mut seen = std::collections::HashSet::new();
    content
        .lines()
        .filter_map(|line| {
            let p: Vec<&str> = line.split_whitespace().collect();
            if p.len() < 4 || VIRTUAL_FS.contains(&p[2]) {
                return None;
            }
            let target = p[1].replace("\\040", " ");
            if target.starts_with("/snap/") || !seen.insert(target.clone()) {
                return None;
            }
            let read_only = p[3].split(',').any(|o| o == "ro");
            Some(json!({
                "source": p[0].replace("\\040", " "),
                "target": target,
                "fstype": p[2],
                "options": p[3],
                "read_only": read_only,
                "protected": linuxpilot_shared::is_protected_mount_target(&target),
            }))
        })
        .collect()
}
fn parse_swaps_fallback(content: &str) -> Vec<Value> {
    content
        .lines()
        .skip(1)
        .filter_map(|line| {
            let p: Vec<&str> = line.split_whitespace().collect();
            if p.len() < 5 {
                return None;
            }
            let size_kib = p[2].parse::<u64>().unwrap_or(0);
            let used_kib = p[3].parse::<u64>().unwrap_or(0);
            Some(json!({
                "filename": p[0],
                "kind": p[1],
                "size_bytes": size_kib.saturating_mul(1024),
                "used_bytes": used_kib.saturating_mul(1024),
                "priority": p[4].parse::<i32>().unwrap_or(0),
            }))
        })
        .collect()
}
pub async fn storage() -> ApiResult<Value> {
    let data = command(
        "/usr/bin/lsblk",
        &[
            "--json",
            "--bytes",
            "--output",
            "NAME,KNAME,TYPE,SIZE,FSTYPE,UUID,LABEL,MOUNTPOINTS,MODEL,SERIAL,RO,RM,TRAN,DISC-GRAN",
        ],
    )
    .await?;
    let fstab_raw = tokio::fs::read_to_string("/etc/fstab")
        .await
        .unwrap_or_default();
    let mounts_raw = tokio::fs::read_to_string("/proc/mounts")
        .await
        .unwrap_or_default();
    let swap_raw = tokio::fs::read_to_string("/proc/swaps")
        .await
        .unwrap_or_default();
    let raid_raw = tokio::fs::read_to_string("/proc/mdstat")
        .await
        .unwrap_or_default();
    Ok(json!({
        "devices": serde_json::from_str::<Value>(&data).unwrap_or(json!({})),
        "fstab": parse_fstab_fallback(&fstab_raw),
        "mounts": parse_mounts_fallback(&mounts_raw),
        "swaps": parse_swaps_fallback(&swap_raw),
        "swap": swap_raw,
        "raid": raid_raw,
        "smart_available": false,
        "smart": [],
        "management": false,
        "helper_available": false,
    }))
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
    Ok(json!({"packages":all.into_iter().take(500).collect::<Vec<_>>(),"total":count,"limit":500}))
}
pub fn parse_apt_sim_updates(data: &str) -> Vec<Value> {
    data.lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("Inst ")?;
            let mut parts = rest.splitn(2, ' ');
            let name = parts.next()?.trim();
            let tail = parts.next().unwrap_or("");
            let current = tail
                .split('[')
                .nth(1)
                .and_then(|s| s.split(']').next())
                .unwrap_or("")
                .trim();
            let paren = tail
                .split('(')
                .nth(1)
                .and_then(|s| s.rsplit_once(')').map(|(inner, _)| inner))
                .unwrap_or("");
            let mut paren_parts = paren.splitn(2, ' ');
            let candidate = paren_parts.next().unwrap_or("").trim();
            let origin = paren_parts.next().unwrap_or("").trim();
            let security = origin.to_lowercase().contains("-security");
            Some(json!({
                "name": name,
                "current": current,
                "candidate": candidate,
                "origin": origin,
                "security": security,
            }))
        })
        .collect()
}
pub fn parse_dpkg_status(raw: &str) -> Value {
    let mut map = serde_json::Map::new();
    let mut description = Vec::new();
    let mut in_desc = false;
    for line in raw.lines() {
        if in_desc {
            if line.starts_with(' ') {
                description.push(line.trim());
                continue;
            }
            in_desc = false;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_lowercase().replace('-', "_");
            let val = v.trim();
            if key == "description" {
                description.push(val);
                in_desc = true;
            } else if matches!(
                key.as_str(),
                "package"
                    | "version"
                    | "status"
                    | "architecture"
                    | "section"
                    | "installed_size"
                    | "maintainer"
                    | "depends"
                    | "homepage"
            ) {
                map.insert(key, Value::String(val.to_string()));
            }
        }
    }
    if !description.is_empty() {
        map.insert("description".into(), Value::String(description.join("\n")));
    }
    Value::Object(map)
}
pub async fn package_detail(name: &str) -> ApiResult<Value> {
    if !valid_package_name(name) {
        return Err(ApiError::bad("Invalid Debian package name"));
    }
    let data = command("/usr/bin/dpkg-query", &["-s", "--", name]).await?;
    Ok(parse_dpkg_status(&data))
}
pub fn parse_apt_sim_removals(data: &str) -> Vec<Value> {
    data.lines()
        .filter_map(|line| {
            let rest = line
                .strip_prefix("Remv ")
                .or_else(|| line.strip_prefix("Purg "))?;
            let mut parts = rest.splitn(2, ' ');
            let name = parts.next()?.trim();
            let tail = parts.next().unwrap_or("");
            let current = tail
                .split('[')
                .nth(1)
                .and_then(|s| s.split(']').next())
                .unwrap_or("")
                .trim();
            Some(json!({
                "name": name,
                "current": current,
            }))
        })
        .collect()
}
pub async fn package_preview(action: &str, packages: &[String]) -> ApiResult<Value> {
    let mut args = vec![
        "-s".to_string(),
        "-q".to_string(),
        "-o".to_string(),
        "Debug::NoLocking=true".to_string(),
    ];
    match action {
        "upgrade" => {
            if !packages.is_empty() {
                return Err(ApiError::bad(
                    "System upgrade preview does not take individual package names",
                ));
            }
            args.push("upgrade".into());
        }
        "install" | "remove" | "purge" => {
            if packages.is_empty() || packages.len() > MAX_TRANSACTION_PACKAGES {
                return Err(ApiError::bad("Name 1 to 20 packages to preview"));
            }
            for pkg in packages {
                if !valid_package_name(pkg) {
                    return Err(ApiError::bad("Invalid package name in preview request"));
                }
            }
            args.push(action.into());
            args.push("--".into());
            args.extend(packages.iter().cloned());
        }
        _ => {
            return Err(ApiError::bad(
                "Preview action must be upgrade, install, remove or purge",
            ));
        }
    }
    let refs: Vec<_> = args.iter().map(String::as_str).collect();
    let data = command("/usr/bin/apt-get", &refs).await?;
    let install_or_upgrade = parse_apt_sim_updates(&data);
    let remove = parse_apt_sim_removals(&data);
    let protected: Vec<_> = remove
        .iter()
        .filter_map(|r| r["name"].as_str())
        .filter(|name| {
            let base = name.split(':').next().unwrap_or(name);
            PROTECTED_PACKAGES.contains(&base)
        })
        .collect();
    let security_count = install_or_upgrade
        .iter()
        .filter(|u| u["security"] == true)
        .count();
    let summary = data
        .lines()
        .rev()
        .find(|l| l.contains("upgraded,"))
        .unwrap_or("")
        .trim()
        .to_string();
    Ok(json!({
        "action": action,
        "packages": packages,
        "install_or_upgrade": install_or_upgrade,
        "remove": remove,
        "security_count": security_count,
        "summary": summary,
        "protected": protected,
        "output": data,
    }))
}
pub async fn package_updates() -> ApiResult<Value> {
    // The state below is reported even when APT cannot simulate, because
    // that is when an interrupted dpkg run needs to be seen.
    let simulated = command(
        "/usr/bin/apt-get",
        &["-s", "-q", "-o", "Debug::NoLocking=true", "upgrade"],
    )
    .await;
    let (updates, error) = match simulated {
        Ok(data) => (parse_apt_sim_updates(&data), None),
        Err(e) => (Vec::new(), Some(e.2)),
    };
    let security_count = updates.iter().filter(|u| u["security"] == true).count();
    let total = updates.len();
    let (reboot_required, reboot_packages) = reboot_state(Path::new("/run"));
    Ok(json!({
        "updates": updates,
        "total": total,
        "security_count": security_count,
        "source": "apt-get simulation (cached local APT lists)",
        "lists_updated": lists_updated(Path::new("/var/lib/apt/lists")),
        "reboot_required": reboot_required,
        "reboot_packages": reboot_packages,
        "interrupted": dpkg_interrupted(Path::new("/var/lib/dpkg/updates")),
        "error": error,
    }))
}
fn is_apt_uri(token: &str) -> bool {
    [
        "http://",
        "https://",
        "ftp://",
        "file:",
        "copy:",
        "cdrom:",
        "mirror://",
        "mirror+http://",
        "mirror+https://",
        "tor+http://",
        "tor+https://",
    ]
    .iter()
    .any(|p| token.starts_with(p))
}
fn parse_one_line_entry(trimmed: &str) -> Option<(String, String, Vec<String>, Option<String>)> {
    let rest = trimmed
        .strip_prefix("deb-src")
        .or_else(|| trimmed.strip_prefix("deb"))?;
    if !rest.starts_with([' ', '\t']) {
        return None;
    }
    let mut after = rest.trim_start();
    let mut signed_by = None;
    if after.starts_with('[') {
        let end = after.find(']')?;
        let opts = &after[1..end];
        for opt in opts.split_whitespace() {
            if let Some(val) = opt.strip_prefix("signed-by=") {
                signed_by = Some(val.trim_matches('"').to_string());
            }
        }
        after = after[end + 1..].trim_start();
    }
    let mut parts = after.split_whitespace();
    let uri = parts.next()?.to_string();
    if !is_apt_uri(&uri) {
        return None;
    }
    let suite = parts.next().unwrap_or("").to_string();
    let components: Vec<String> = parts.map(String::from).collect();
    Some((uri, suite, components, signed_by))
}
fn parse_apt_list_file(file: &str, path: &Path, content: &str, protected: bool) -> Option<Value> {
    let mut uris = Vec::new();
    let mut suites = Vec::new();
    let mut components = Vec::new();
    let mut signed_by: Option<String> = None;
    let mut active_count = 0usize;
    let mut commented_count = 0usize;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (is_commented, candidate) = if trimmed.starts_with('#') {
            (true, trimmed.trim_start_matches('#').trim_start())
        } else {
            (false, trimmed)
        };
        let clean = candidate.split('#').next().unwrap_or("").trim();
        if let Some((uri, suite, comps, sb)) = parse_one_line_entry(clean) {
            if is_commented {
                commented_count += 1;
            } else {
                active_count += 1;
            }
            if !uris.contains(&uri) {
                uris.push(uri);
            }
            if !suite.is_empty() && !suites.contains(&suite) {
                suites.push(suite);
            }
            for c in comps {
                if !components.contains(&c) {
                    components.push(c);
                }
            }
            if signed_by.is_none() {
                signed_by = sb;
            }
        }
    }
    if active_count == 0 && commented_count == 0 {
        return None;
    }
    let keyring_exists = signed_by.as_deref().map(|s| Path::new(s).exists());
    Some(json!({
        "file": file,
        "path": path.to_string_lossy(),
        "format": "list",
        "enabled": active_count > 0,
        "protected": protected,
        "uris": uris,
        "suites": suites,
        "components": components,
        "signed_by": signed_by,
        "keyring_exists": keyring_exists,
    }))
}
fn parse_apt_deb822_file(file: &str, path: &Path, content: &str, protected: bool) -> Option<Value> {
    let mut uris = Vec::new();
    let mut suites = Vec::new();
    let mut components = Vec::new();
    let mut signed_by: Option<String> = None;
    let mut inline_key = false;
    let mut stanzas = Vec::new();
    let mut cur = Vec::new();
    let mut in_pgp = false;
    for line in content.lines() {
        let t = line.trim();
        if t.contains("-----BEGIN PGP PUBLIC KEY BLOCK-----") {
            in_pgp = true;
            inline_key = true;
        }
        if t.contains("-----END PGP PUBLIC KEY BLOCK-----") {
            in_pgp = false;
        }
        if t.is_empty() && !in_pgp {
            if !cur.is_empty() {
                stanzas.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(line);
        }
    }
    if !cur.is_empty() {
        stanzas.push(cur);
    }

    let mut active_stanzas = 0usize;
    let mut total_stanzas = 0usize;
    for stanza in stanzas {
        let mut has_uris = false;
        let mut stanza_enabled = true;
        for line in stanza {
            if line.starts_with([' ', '\t', '#']) {
                continue;
            }
            let Some((raw_k, raw_v)) = line.split_once(':') else {
                continue;
            };
            let k = raw_k.trim().to_ascii_lowercase();
            let v = raw_v.trim();
            match k.as_str() {
                "enabled" => {
                    stanza_enabled = !matches!(
                        v.to_ascii_lowercase().as_str(),
                        "no" | "false" | "0" | "off"
                    );
                }
                "uris" => {
                    for u in v.split_whitespace() {
                        has_uris = true;
                        let s = u.to_string();
                        if !uris.contains(&s) {
                            uris.push(s);
                        }
                    }
                }
                "suites" => {
                    for s in v.split_whitespace() {
                        let st = s.to_string();
                        if !suites.contains(&st) {
                            suites.push(st);
                        }
                    }
                }
                "components" => {
                    for c in v.split_whitespace() {
                        let cm = c.to_string();
                        if !components.contains(&cm) {
                            components.push(cm);
                        }
                    }
                }
                "signed-by" if signed_by.is_none() && !v.is_empty() => {
                    signed_by = Some(v.to_string());
                }
                _ => {}
            }
        }
        if has_uris {
            total_stanzas += 1;
            if stanza_enabled {
                active_stanzas += 1;
            }
        }
    }
    if total_stanzas == 0 {
        return None;
    }
    let (sb_display, keyring_exists) = if inline_key {
        (Some("inline PGP key".to_string()), Some(true))
    } else {
        let exists = signed_by
            .as_deref()
            .map(|s| s.split_whitespace().all(|p| Path::new(p).exists()));
        (signed_by, exists)
    };
    Some(json!({
        "file": file,
        "path": path.to_string_lossy(),
        "format": "deb822",
        "enabled": active_stanzas > 0,
        "protected": protected,
        "uris": uris,
        "suites": suites,
        "components": components,
        "signed_by": sb_display,
        "keyring_exists": keyring_exists,
    }))
}
pub fn read_apt_sources(sources_list: &Path, sources_d: &Path) -> Vec<Value> {
    let mut rows = Vec::new();
    if let Ok(content) = std::fs::read_to_string(sources_list)
        && let Some(parsed) = parse_apt_list_file("sources.list", sources_list, &content, true)
    {
        rows.push(parsed);
    }
    if let Ok(entries) = std::fs::read_dir(sources_d) {
        let mut files: Vec<_> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                if linuxpilot_shared::valid_apt_source_file(&name) {
                    Some((name, e.path()))
                } else {
                    None
                }
            })
            .collect();
        files.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, path) in files {
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            let protected = linuxpilot_shared::is_protected_apt_source_file(&name);
            let parsed = if name.ends_with(".sources") {
                parse_apt_deb822_file(&name, &path, &content, protected)
            } else {
                parse_apt_list_file(&name, &path, &content, protected)
            };
            if let Some(row) = parsed {
                rows.push(row);
            }
        }
    }
    rows
}
pub async fn package_sources() -> ApiResult<Value> {
    let sources = read_apt_sources(
        Path::new("/etc/apt/sources.list"),
        Path::new("/etc/apt/sources.list.d"),
    );
    Ok(json!({ "sources": sources }))
}
/// `reboot-required` and the packages that asked for it, as written by
/// Debian's and Ubuntu's package hooks into `run_dir`.
pub fn reboot_state(run_dir: &Path) -> (bool, Vec<String>) {
    let required = run_dir.join("reboot-required").exists();
    let packages = std::fs::read_to_string(run_dir.join("reboot-required.pkgs"))
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|p| valid_package_name(p))
        .take(100)
        .map(String::from)
        .collect();
    (required, packages)
}
/// A dpkg run that stopped before it finished leaves journal files in
/// `/var/lib/dpkg/updates`; dpkg then refuses to work until
/// `dpkg --configure -a` has run.
pub fn dpkg_interrupted(updates_dir: &Path) -> bool {
    std::fs::read_dir(updates_dir)
        .map(|entries| {
            entries.flatten().any(|e| {
                e.file_name()
                    .to_str()
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            })
        })
        .unwrap_or(false)
}
/// When the package lists were last refreshed (Unix time), if known.
pub fn lists_updated(lists_dir: &Path) -> Option<i64> {
    use std::os::unix::fs::MetadataExt;
    std::fs::read_dir(lists_dir)
        .ok()?
        .flatten()
        .filter(|e| {
            e.file_name().to_str().is_some_and(|n| {
                n.ends_with("_Packages") || n.ends_with("_InRelease") || n.ends_with("_Release")
            })
        })
        .filter_map(|e| e.metadata().ok().map(|m| m.mtime()))
        .max()
}
pub fn validate_log_filters(
    unit: Option<&str>,
    priority: Option<u8>,
    since: Option<&str>,
    cursor: Option<&str>,
) -> ApiResult<()> {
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
    if cursor.is_some_and(|c| {
        c.is_empty()
            || c.len() > 256
            || c.starts_with('-')
            || !c
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"=;:-_,".contains(&b))
    }) {
        return Err(ApiError::bad("Invalid journal cursor"));
    }
    Ok(())
}
pub fn journalctl_filter_args(
    unit: Option<&str>,
    priority: Option<u8>,
    since: Option<&str>,
    boot: bool,
) -> Vec<String> {
    let mut args = Vec::new();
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
    args
}
pub fn parse_journal_entry(r: &Value) -> Value {
    json!({
        "timestamp": r["__REALTIME_TIMESTAMP"],
        "unit": r["_SYSTEMD_UNIT"],
        "priority": r["PRIORITY"],
        "message": r["MESSAGE"],
        "cursor": r["__CURSOR"],
    })
}
pub async fn logs(
    unit: Option<&str>,
    priority: Option<u8>,
    since: Option<&str>,
    boot: bool,
    cursor: Option<&str>,
) -> ApiResult<Value> {
    validate_log_filters(unit, priority, since, cursor)?;
    let mut args = vec![
        "--no-pager".into(),
        "-o".into(),
        "json".into(),
        "--reverse".into(),
        "-n".into(),
        "201".into(),
    ];
    if let Some(c) = cursor {
        args.extend(["--cursor".into(), c.into()]);
    }
    args.extend(journalctl_filter_args(unit, priority, since, boot));
    let refs: Vec<_> = args.iter().map(String::as_str).collect();
    let data = command("/usr/bin/journalctl", &refs).await?;
    let mut rows: Vec<Value> = data
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|r| cursor.is_none_or(|c| r["__CURSOR"].as_str() != Some(c)))
        .map(|r| parse_journal_entry(&r))
        .collect();
    let has_more = rows.len() > 200;
    rows.truncate(200);
    let newest_cursor = rows
        .first()
        .and_then(|r| r["cursor"].as_str())
        .map(str::to_string);
    let next_cursor = rows
        .last()
        .and_then(|r| r["cursor"].as_str())
        .map(str::to_string);
    Ok(json!({
        "entries": rows,
        "limit": 200,
        "has_more": has_more,
        "next_cursor": next_cursor,
        "newest_cursor": newest_cursor,
        "scope": "Only journal entries visible to the API's OS identity"
    }))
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
        json!({"source":"/etc/ssh/sshd_config","directives":directives,"warning":"These are main-file directives, not effective settings; includes and Match blocks require sshd validation.","mutation":{"supported":false,"reason":"SSH daemon configuration validation and rollback adapters are pending (per-user authorized keys are managed under Users)"}}),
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
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_apt_simulation_updates_and_security_classification() {
        let sample = "\
Reading package lists...
Inst openssl [3.0.13-0ubuntu3.4] (3.0.13-0ubuntu3.5 Ubuntu:24.04/noble-security [amd64])
Inst curl [8.5.0-2ubuntu10.4] (8.5.0-2ubuntu10.5 Ubuntu:24.04/noble-updates [amd64])
Conf openssl (3.0.13-0ubuntu3.5 Ubuntu:24.04/noble-security [amd64])
";
        let rows = parse_apt_sim_updates(sample);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["name"], "openssl");
        assert_eq!(rows[0]["current"], "3.0.13-0ubuntu3.4");
        assert_eq!(rows[0]["candidate"], "3.0.13-0ubuntu3.5");
        assert_eq!(rows[0]["security"], true);
        assert_eq!(rows[1]["name"], "curl");
        assert_eq!(rows[1]["security"], false);
    }
    #[test]
    fn parses_dpkg_status_and_apt_removals() {
        assert!(valid_package_name("libssl3t64"));
        assert!(!valid_package_name("-bad"));
        assert!(!valid_package_name("pkg;id"));
        let status = "Package: curl\nStatus: install ok installed\nArchitecture: amd64\nVersion: 8.5.0\nDescription: transfer data\n more details\n";
        let parsed = parse_dpkg_status(status);
        assert_eq!(parsed["package"], "curl");
        assert_eq!(parsed["architecture"], "amd64");
        assert_eq!(parsed["description"], "transfer data\nmore details");
        let remv = parse_apt_sim_removals("Remv oldpkg [1.0]\nInst newpkg [1.0] (2.0 repo)\n");
        assert_eq!(remv.len(), 1);
        assert_eq!(remv[0]["name"], "oldpkg");
        assert_eq!(remv[0]["current"], "1.0");
        let purged = parse_apt_sim_removals("Purg cowsay [3.03]\n");
        assert_eq!(purged[0]["name"], "cowsay");
    }
    #[test]
    fn reads_reboot_and_interrupted_dpkg_state() {
        let run = tempfile::tempdir().unwrap();
        assert_eq!(reboot_state(run.path()), (false, vec![]));
        std::fs::write(
            run.path().join("reboot-required"),
            "*** System restart required ***\n",
        )
        .unwrap();
        std::fs::write(
            run.path().join("reboot-required.pkgs"),
            "linux-image-6.1.0-28-arm64\nnot a package!\n",
        )
        .unwrap();
        assert_eq!(
            reboot_state(run.path()),
            (true, vec!["linux-image-6.1.0-28-arm64".to_string()])
        );

        let updates = tempfile::tempdir().unwrap();
        assert!(!dpkg_interrupted(updates.path()));
        std::fs::write(updates.path().join("tmp.i"), "").unwrap();
        assert!(
            !dpkg_interrupted(updates.path()),
            "dpkg's temporary file is not a journal"
        );
        std::fs::write(updates.path().join("0001"), "").unwrap();
        assert!(dpkg_interrupted(updates.path()));
        assert!(!dpkg_interrupted(&updates.path().join("missing")));
    }
    #[test]
    fn parses_apt_list_and_deb822_sources() {
        let tmp = tempfile::tempdir().unwrap();
        let main_list = tmp.path().join("sources.list");
        let dir = tmp.path().join("sources.list.d");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(
            &main_list,
            "# Commented default\n\
             deb http://deb.debian.org/debian bookworm main contrib\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("cursor.list"),
            "# Vendor repo\n\
             # deb [arch=amd64] https://downloads.cursor.com/aptrepo stable main\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("vscode.sources"),
            "Types: deb\n\
             URIs: https://packages.microsoft.com/repos/code\n\
             Suites: stable\n\
             Components: main\n\
             Signed-By: /nonexistent/microsoft.gpg\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("ubuntu.sources"),
            "Types: deb\nURIs: http://archive.ubuntu.com/ubuntu\nSuites: noble\n",
        )
        .unwrap();

        let rows = read_apt_sources(&main_list, &dir);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0]["file"], "sources.list");
        assert_eq!(rows[0]["protected"], true);
        assert_eq!(rows[0]["enabled"], true);

        assert_eq!(rows[1]["file"], "cursor.list");
        assert_eq!(rows[1]["protected"], false);
        assert_eq!(rows[1]["enabled"], false);
        assert_eq!(rows[1]["uris"][0], "https://downloads.cursor.com/aptrepo");

        assert_eq!(rows[2]["file"], "ubuntu.sources");
        assert_eq!(rows[2]["protected"], true);

        assert_eq!(rows[3]["file"], "vscode.sources");
        assert_eq!(rows[3]["format"], "deb822");
        assert_eq!(rows[3]["enabled"], true);
        assert_eq!(rows[3]["keyring_exists"], false);
    }
}
