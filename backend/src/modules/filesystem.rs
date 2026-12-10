use crate::error::{ApiJson, ApiQuery};
use crate::{
    app::AppState,
    auth::{self, Auth},
    database,
    error::{ApiError, ApiResult},
    helper,
};
use axum::{
    Json,
    body::Bytes,
    extract::State,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use cap_std::fs::{OpenOptions, OpenOptionsExt};
use linuxpilot_shared::{FileScope, HelperRequest, UserFsAction, base64_decode, base64_encode};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    ffi::OsStr,
    io::{Read, Write},
    os::fd::AsRawFd,
    path::{Component, Path},
    process::Stdio,
};
use tokio::{io::AsyncReadExt, process::Command};
const MAX_TEXT_BYTES: usize = 1024 * 1024;
const MAX_BINARY_BYTES: usize = 4 * 1024 * 1024;
pub fn validate(path: &str) -> ApiResult<()> {
    if path.len() > 4096
        || path.contains('\0')
        || Path::new(path)
            .components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return Err(ApiError::bad(
            "Use a relative path within the configured file root",
        ));
    }
    Ok(())
}
fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}
fn conflict(code: &'static str, message: impl Into<String>) -> ApiError {
    ApiError(StatusCode::CONFLICT, code, message.into())
}
fn split_parent_and_name<'a>(
    s: &AppState,
    rel: &'a str,
) -> ApiResult<(cap_std::fs::Dir, &'a OsStr)> {
    validate(rel)?;
    let path = Path::new(rel);
    let name = path
        .file_name()
        .ok_or_else(|| ApiError::bad("A file or directory name is required"))?;
    let parent = s.files.open_dir(
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    )?;
    Ok((parent, name))
}
fn open_regular_bytes(
    dir: &cap_std::fs::Dir,
    name: &OsStr,
    max_bytes: usize,
    nofollow: bool,
) -> ApiResult<Vec<u8>> {
    // Nonblocking open prevents FIFOs and device nodes from hanging a request.
    let mut flags = libc::O_NONBLOCK;
    if nofollow {
        flags |= libc::O_NOFOLLOW;
    }
    let f = dir.open_with(name, OpenOptions::new().read(true).custom_flags(flags))?;
    if !f.metadata()?.is_file() {
        return Err(ApiError::bad("Only regular files are supported"));
    }
    let mut data = Vec::new();
    f.take(max_bytes as u64 + 1).read_to_end(&mut data)?;
    if data.len() > max_bytes {
        return Err(ApiError::bad(format!(
            "File exceeds the {} MiB limit",
            max_bytes / (1024 * 1024)
        )));
    }
    Ok(data)
}
fn atomic_write_bytes(parent: &cap_std::fs::Dir, name: &OsStr, data: &[u8]) -> std::io::Result<()> {
    atomic_write_with(parent, name, data, |_| Ok(()))
}
/// Writes a new inode next to `name`, lets `prepare` set its metadata, and
/// renames it over `name` within the same directory capability. Replacing a
/// symlink replaces the link itself; it cannot follow it out of the root.
fn atomic_write_with(
    parent: &cap_std::fs::Dir,
    name: &OsStr,
    data: &[u8],
    prepare: impl FnOnce(&cap_std::fs::File) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let temp = format!(".linuxpilot-{}", uuid::Uuid::new_v4());
    let mut file = parent.open_with(
        &temp,
        OpenOptions::new().write(true).create_new(true).mode(0o600),
    )?;
    let result = (|| -> std::io::Result<()> {
        file.write_all(data)?;
        prepare(&file)?;
        file.sync_all()?;
        parent.rename(&temp, parent, name)?;
        parent
            .open_with(
                ".",
                OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_DIRECTORY),
            )?
            .sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = parent.remove_file(&temp);
    }
    result
}
const ACCESS_ACL: &std::ffi::CStr = c"system.posix_acl_access";
/// The raw access ACL of an open file, if it has one.
fn read_access_acl(fd: i32) -> Option<Vec<u8>> {
    // SAFETY: a null buffer of size 0 asks for the attribute's size only.
    let size = unsafe { libc::fgetxattr(fd, ACCESS_ACL.as_ptr(), std::ptr::null_mut(), 0) };
    if size <= 0 {
        return None;
    }
    let mut value = vec![0u8; size as usize];
    // SAFETY: the buffer holds `value.len()` bytes.
    let read = unsafe {
        libc::fgetxattr(
            fd,
            ACCESS_ACL.as_ptr(),
            value.as_mut_ptr().cast(),
            value.len(),
        )
    };
    (read > 0).then(|| {
        value.truncate(read as usize);
        value
    })
}
fn os_result(code: i32) -> std::io::Result<()> {
    if code == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}
/// What replacing a regular file must keep: what an administrator set on it
/// with the permission editors.
struct Kept {
    mode: u32,
    uid: u32,
    gid: u32,
    acl: Option<Vec<u8>>,
}
/// Writes `data` to `name`. A new file, or a symlink, is written atomically
/// with mode 0600. An existing regular file keeps its permission bits, owner,
/// group and access ACL: it is replaced atomically when LinuxPilot owns it
/// and can keep its group, and otherwise written in place, which needs write
/// access to the file itself.
fn write_preserving(parent: &cap_std::fs::Dir, name: &OsStr, data: &[u8]) -> ApiResult<()> {
    use cap_std::fs::MetadataExt;
    let meta = match parent.symlink_metadata(name) {
        Ok(m) if m.is_file() => m,
        _ => return Ok(atomic_write_bytes(parent, name, data)?),
    };
    let flags = libc::O_NOFOLLOW | libc::O_NONBLOCK;
    let kept = Kept {
        // Special bits are never carried over to new content.
        mode: meta.mode() & 0o777,
        uid: meta.uid(),
        gid: meta.gid(),
        acl: parent
            .open_with(name, OpenOptions::new().read(true).custom_flags(flags))
            .ok()
            .and_then(|f| read_access_acl(f.as_raw_fd())),
    };
    // SAFETY: geteuid has no preconditions.
    if kept.uid == unsafe { libc::geteuid() } {
        let replaced = atomic_write_with(parent, name, data, |temp| {
            let fd = temp.as_raw_fd();
            // SAFETY: fd is an open file this process owns; -1 keeps the owner.
            os_result(unsafe { libc::fchown(fd, u32::MAX, kept.gid) })?;
            os_result(unsafe { libc::fchmod(fd, kept.mode) })?;
            if let Some(acl) = &kept.acl {
                // SAFETY: the value buffer holds acl.len() bytes.
                os_result(unsafe {
                    libc::fsetxattr(fd, ACCESS_ACL.as_ptr(), acl.as_ptr().cast(), acl.len(), 0)
                })?;
            }
            Ok(())
        });
        match replaced {
            Ok(()) => return Ok(()),
            // The group cannot be kept by a new inode: write in place instead.
            Err(e) if e.raw_os_error() == Some(libc::EPERM) => {}
            Err(e) => return Err(e.into()),
        }
    }
    let mut file = parent
        .open_with(name, OpenOptions::new().write(true).custom_flags(flags))
        .map_err(|_| {
            ApiError(
                StatusCode::FORBIDDEN,
                "not_writable",
                "LinuxPilot cannot save this file without changing its owner: it belongs to \
                 another account and does not grant LinuxPilot write access."
                    .into(),
            )
        })?;
    if !file.metadata()?.is_file() {
        return Err(ApiError::bad("Only regular files are supported"));
    }
    file.write_all(data)?;
    file.set_len(data.len() as u64)?;
    file.sync_all()?;
    Ok(())
}
#[derive(Deserialize)]
pub struct PathQuery {
    #[serde(default = "dot")]
    pub path: String,
    #[serde(default)]
    pub scope: FileScope,
}
fn dot() -> String {
    ".".into()
}
async fn call_userfs(s: &AppState, a: &Auth, action: UserFsAction) -> ApiResult<Value> {
    let token = a.admin_token()?;
    let result = helper::call(s, HelperRequest::UserFs { token, action }).await;
    if matches!(&result, Err(e) if e.1 == "admin_session_invalid") {
        auth::forget_admin(s, &a.session_hash);
    }
    Ok(result?.data.unwrap_or_else(|| json!({})))
}
pub async fn list(
    State(s): State<AppState>,
    a: Auth,
    ApiQuery(q): ApiQuery<PathQuery>,
) -> ApiResult<Json<Value>> {
    a.require("files.read")?;
    validate(&q.path)?;
    if q.scope == FileScope::Home {
        return Ok(Json(
            call_userfs(&s, &a, UserFsAction::List { path: q.path }).await?,
        ));
    }
    let dir = s.files.open_dir(&q.path)?;
    let mut items = Vec::new();
    for entry in dir.entries()?.take(2001) {
        let Ok(e) = entry else {
            continue;
        };
        let Ok(m) = e.metadata() else {
            continue;
        };
        use cap_std::fs::MetadataExt;
        items.push(json!({"name":e.file_name().to_string_lossy(),"directory":m.is_dir(),"symlink":m.is_symlink(),"size":m.len(),"mode":format!("{:04o}",m.mode()&0o7777),"uid":m.uid(),"gid":m.gid(),"modified":m.mtime()}));
    }
    let truncated = items.len() > 2000;
    items.truncate(2000);
    items.sort_by_key(|v| {
        (
            v["directory"] != true,
            v["name"].as_str().unwrap_or("").to_lowercase(),
        )
    });
    Ok(Json(
        json!({"path":q.path,"root":s.config.file_root,"scope":"managed","entries":items,"truncated":truncated}),
    ))
}
pub async fn read(
    State(s): State<AppState>,
    a: Auth,
    ApiQuery(q): ApiQuery<PathQuery>,
) -> ApiResult<Json<Value>> {
    a.require("files.read")?;
    if q.scope == FileScope::Home {
        validate(&q.path)?;
        return Ok(Json(
            call_userfs(&s, &a, UserFsAction::Read { path: q.path }).await?,
        ));
    }
    let (parent, name) = split_parent_and_name(&s, &q.path)?;
    let data = open_regular_bytes(&parent, name, MAX_TEXT_BYTES, false)?;
    let sha256 = sha256_hex(&data);
    let text = String::from_utf8(data).map_err(|_| ApiError::bad("This file is not UTF-8 text"))?;
    Ok(Json(json!({"path":q.path,"content":text,"sha256":sha256})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WriteFile {
    pub path: String,
    pub content: String,
    pub confirmed: bool,
    #[serde(default)]
    pub expected_sha256: Option<String>,
    #[serde(default)]
    pub create_only: bool,
    #[serde(default)]
    pub scope: FileScope,
}
pub async fn write(
    State(s): State<AppState>,
    a: Auth,
    ApiJson(body): ApiJson<WriteFile>,
) -> ApiResult<Json<Value>> {
    a.require("files.write")?;
    if !body.confirmed || body.content.len() > MAX_TEXT_BYTES {
        return Err(ApiError::bad("Confirm the write; maximum size is 1 MiB"));
    }
    if body.scope == FileScope::Home {
        validate(&body.path)?;
        let res = call_userfs(
            &s,
            &a,
            UserFsAction::Write {
                path: body.path.clone(),
                content: body.content,
                expected_sha256: body.expected_sha256,
                create_only: body.create_only,
            },
        )
        .await?;
        database::audit(
            &s.db,
            Some(&a.username),
            "files.write",
            &format!("home:{}", body.path),
            "success",
        )
        .await?;
        return Ok(Json(res));
    }
    let (parent, name) = split_parent_and_name(&s, &body.path)?;
    if body.create_only && parent.symlink_metadata(name).is_ok() {
        return Err(conflict(
            "file_exists",
            "A file or directory already exists at this path",
        ));
    }
    if let Some(expected) = &body.expected_sha256 {
        let current = open_regular_bytes(&parent, name, MAX_TEXT_BYTES, false).map_err(|_| {
            conflict(
                "edit_conflict",
                "The target changed or was removed on disk. Reload before saving.",
            )
        })?;
        if sha256_hex(&current) != *expected {
            return Err(conflict(
                "edit_conflict",
                "The file was modified on disk since you opened it. Reload before saving.",
            ));
        }
    }
    write_preserving(&parent, name, body.content.as_bytes())?;
    database::audit(
        &s.db,
        Some(&a.username),
        "files.write",
        &body.path,
        "success",
    )
    .await?;
    Ok(Json(
        json!({"ok":true,"sha256":sha256_hex(body.content.as_bytes())}),
    ))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewDirectory {
    pub path: String,
    #[serde(default)]
    pub scope: FileScope,
}
pub async fn mkdir(
    State(s): State<AppState>,
    a: Auth,
    ApiJson(body): ApiJson<NewDirectory>,
) -> ApiResult<Json<Value>> {
    a.require("files.write")?;
    validate(&body.path)?;
    if body.scope == FileScope::Home {
        let res = call_userfs(
            &s,
            &a,
            UserFsAction::Mkdir {
                path: body.path.clone(),
            },
        )
        .await?;
        database::audit(
            &s.db,
            Some(&a.username),
            "files.mkdir",
            &format!("home:{}", body.path),
            "success",
        )
        .await?;
        return Ok(Json(res));
    }
    s.files.create_dir(&body.path)?;
    database::audit(
        &s.db,
        Some(&a.username),
        "files.mkdir",
        &body.path,
        "success",
    )
    .await?;
    Ok(Json(json!({"ok":true})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveOrCopy {
    pub from: String,
    pub to: String,
    pub confirmed: bool,
    #[serde(default)]
    pub scope: FileScope,
}
pub async fn rename_entry(
    State(s): State<AppState>,
    a: Auth,
    ApiJson(body): ApiJson<MoveOrCopy>,
) -> ApiResult<Json<Value>> {
    a.require("files.write")?;
    if !body.confirmed || body.from == body.to {
        return Err(ApiError::bad(
            "Confirm the rename or move with distinct source and target paths",
        ));
    }
    if body.scope == FileScope::Home {
        validate(&body.from)?;
        validate(&body.to)?;
        let res = call_userfs(
            &s,
            &a,
            UserFsAction::Rename {
                from: body.from.clone(),
                to: body.to.clone(),
            },
        )
        .await?;
        database::audit(
            &s.db,
            Some(&a.username),
            "files.rename",
            &format!("home:{} -> {}", body.from, body.to),
            "success",
        )
        .await?;
        return Ok(Json(res));
    }
    let (from_parent, from_name) = split_parent_and_name(&s, &body.from)?;
    let (to_parent, to_name) = split_parent_and_name(&s, &body.to)?;
    from_parent.symlink_metadata(from_name)?;
    if to_parent.symlink_metadata(to_name).is_ok() {
        return Err(conflict(
            "file_exists",
            "Destination already exists inside the file root",
        ));
    }
    from_parent.rename(from_name, &to_parent, to_name)?;
    database::audit(
        &s.db,
        Some(&a.username),
        "files.rename",
        &format!("{} -> {}", body.from, body.to),
        "success",
    )
    .await?;
    Ok(Json(json!({"ok":true})))
}
pub async fn copy_entry(
    State(s): State<AppState>,
    a: Auth,
    ApiJson(body): ApiJson<MoveOrCopy>,
) -> ApiResult<Json<Value>> {
    a.require("files.write")?;
    if !body.confirmed || body.from == body.to {
        return Err(ApiError::bad(
            "Confirm the copy with distinct source and target paths",
        ));
    }
    if body.scope == FileScope::Home {
        validate(&body.from)?;
        validate(&body.to)?;
        let res = call_userfs(
            &s,
            &a,
            UserFsAction::Copy {
                from: body.from.clone(),
                to: body.to.clone(),
            },
        )
        .await?;
        database::audit(
            &s.db,
            Some(&a.username),
            "files.copy",
            &format!("home:{} -> {}", body.from, body.to),
            "success",
        )
        .await?;
        return Ok(Json(res));
    }
    let (from_parent, from_name) = split_parent_and_name(&s, &body.from)?;
    let (to_parent, to_name) = split_parent_and_name(&s, &body.to)?;
    if to_parent.symlink_metadata(to_name).is_ok() {
        return Err(conflict(
            "file_exists",
            "Destination already exists inside the file root",
        ));
    }
    let data = open_regular_bytes(&from_parent, from_name, MAX_BINARY_BYTES, true)?;
    atomic_write_bytes(&to_parent, to_name, &data)?;
    database::audit(
        &s.db,
        Some(&a.username),
        "files.copy",
        &format!("{} -> {}", body.from, body.to),
        "success",
    )
    .await?;
    Ok(Json(json!({"ok":true})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeleteEntry {
    pub path: String,
    pub confirmed: bool,
    #[serde(default)]
    pub scope: FileScope,
}
pub async fn delete_entry(
    State(s): State<AppState>,
    a: Auth,
    ApiJson(body): ApiJson<DeleteEntry>,
) -> ApiResult<Json<Value>> {
    a.require("files.write")?;
    if !body.confirmed {
        return Err(ApiError::bad("Explicit confirmation is required"));
    }
    if body.scope == FileScope::Home {
        validate(&body.path)?;
        let res = call_userfs(
            &s,
            &a,
            UserFsAction::Delete {
                path: body.path.clone(),
            },
        )
        .await?;
        database::audit(
            &s.db,
            Some(&a.username),
            "files.delete",
            &format!("home:{}", body.path),
            "success",
        )
        .await?;
        return Ok(Json(res));
    }
    let (parent, name) = split_parent_and_name(&s, &body.path)?;
    let meta = parent.symlink_metadata(name)?;
    if meta.is_dir() {
        parent.remove_dir(name)?;
    } else {
        parent.remove_file(name)?;
    }
    database::audit(
        &s.db,
        Some(&a.username),
        "files.delete",
        &body.path,
        "success",
    )
    .await?;
    Ok(Json(json!({"ok":true})))
}
pub async fn download(
    State(s): State<AppState>,
    a: Auth,
    ApiQuery(q): ApiQuery<PathQuery>,
) -> ApiResult<Response> {
    a.require("files.read")?;
    let (raw_name, data) = if q.scope == FileScope::Home {
        validate(&q.path)?;
        let res = call_userfs(&s, &a, UserFsAction::Download { path: q.path }).await?;
        let name = res["name"].as_str().unwrap_or("download").to_string();
        let bytes = res["data_b64"]
            .as_str()
            .and_then(base64_decode)
            .ok_or_else(|| ApiError::bad("Invalid file download payload"))?;
        (name, bytes)
    } else {
        let (parent, name) = split_parent_and_name(&s, &q.path)?;
        let bytes = open_regular_bytes(&parent, name, MAX_BINARY_BYTES, true)?;
        (name.to_string_lossy().into_owned(), bytes)
    };
    let safe_name: String = raw_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let filename = if safe_name.is_empty() {
        "download".to_string()
    } else {
        safe_name
    };
    let mut response = data.into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        "application/octet-stream".parse().unwrap(),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        format!("attachment; filename=\"{filename}\"")
            .parse()
            .unwrap(),
    );
    Ok(response)
}
#[derive(Deserialize)]
pub struct UploadQuery {
    pub path: String,
    #[serde(default)]
    pub confirmed: bool,
    #[serde(default)]
    pub overwrite: bool,
    #[serde(default)]
    pub scope: FileScope,
}
pub async fn upload(
    State(s): State<AppState>,
    a: Auth,
    ApiQuery(q): ApiQuery<UploadQuery>,
    body: Bytes,
) -> ApiResult<Json<Value>> {
    a.require("files.write")?;
    if !q.confirmed || body.len() > MAX_TEXT_BYTES {
        return Err(ApiError::bad("Confirm the upload; maximum size is 1 MiB"));
    }
    if q.scope == FileScope::Home {
        validate(&q.path)?;
        let res = call_userfs(
            &s,
            &a,
            UserFsAction::Upload {
                path: q.path.clone(),
                data_b64: base64_encode(&body),
                overwrite: q.overwrite,
            },
        )
        .await?;
        database::audit(
            &s.db,
            Some(&a.username),
            "files.upload",
            &format!("home:{}", q.path),
            "success",
        )
        .await?;
        return Ok(Json(res));
    }
    let (parent, name) = split_parent_and_name(&s, &q.path)?;
    if !q.overwrite && parent.symlink_metadata(name).is_ok() {
        return Err(conflict(
            "file_exists",
            "Destination already exists; confirm overwrite to replace it",
        ));
    }
    write_preserving(&parent, name, &body)?;
    database::audit(&s.db, Some(&a.username), "files.upload", &q.path, "success").await?;
    Ok(Json(
        json!({"ok":true,"size":body.len(),"sha256":sha256_hex(&body)}),
    ))
}
pub fn parse_getfacl_output(raw: &str) -> Vec<Value> {
    raw.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let parts: Vec<&str> = line.split(':').collect();
            if parts.len() != 3 {
                return None;
            }
            let subject_type = match parts[0] {
                "user" => "user",
                "group" => "group",
                "mask" => "mask",
                "other" => "other",
                _ => return None,
            };
            let subject = if parts[1].is_empty() {
                Value::Null
            } else {
                Value::String(parts[1].to_string())
            };
            let perm = parts[2].as_bytes();
            if perm.len() < 3 {
                return None;
            }
            Some(json!({
                "subject_type": subject_type,
                "subject": subject,
                "read": perm[0] == b'r',
                "write": perm[1] == b'w',
                "execute": perm[2] == b'x',
            }))
        })
        .collect()
}
pub async fn acl(
    State(s): State<AppState>,
    a: Auth,
    ApiQuery(q): ApiQuery<PathQuery>,
) -> ApiResult<Json<Value>> {
    a.require("files.read")?;
    if !Path::new("/usr/bin/getfacl").is_file() {
        return Err(ApiError::unsupported(
            "Required OS tool /usr/bin/getfacl is not installed",
        ));
    }
    let (parent, name) = split_parent_and_name(&s, &q.path)?;
    let file = parent.open_with(
        name,
        OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW),
    )?;
    use cap_std::fs::MetadataExt;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.nlink() != 1 {
        return Err(ApiError::bad(
            "Only regular single-link files support ACL inspection",
        ));
    }
    let raw_fd = file.as_raw_fd();
    let mut cmd = Command::new("/usr/bin/getfacl");
    cmd.args(["-c", &format!("/proc/self/fd/{raw_fd}")])
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    unsafe {
        use std::os::unix::process::CommandExt;
        cmd.as_std_mut().pre_exec(move || {
            if libc::fcntl(raw_fd, libc::F_SETFD, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = cmd.spawn()?;
    let out = child.stdout.take().unwrap();
    let result = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        let mut bytes = Vec::new();
        out.take(64 * 1024 + 1).read_to_end(&mut bytes).await?;
        let status = child.wait().await?;
        if !status.success() {
            return Err(ApiError::unsupported("getfacl could not read file ACL"));
        }
        Ok(String::from_utf8_lossy(&bytes).to_string())
    })
    .await
    .unwrap_or_else(|_| Err(ApiError::unsupported("ACL query timed out")))?;
    Ok(Json(json!({
        "path": q.path,
        "entries": parse_getfacl_output(&result),
    })))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths() {
        for p in ["/etc/shadow", "../etc", "a/../../x"] {
            assert!(validate(p).is_err());
        }
        assert!(validate("a/b").is_ok());
    }
    #[test]
    fn parses_getfacl_entries() {
        let sample =
            "# file: sample.txt\nuser::rw-\nuser:alice:r--\ngroup::r--\nmask::r--\nother::r--\n";
        let entries = parse_getfacl_output(sample);
        assert_eq!(entries.len(), 5);
        assert_eq!(entries[0]["subject_type"], "user");
        assert_eq!(entries[0]["subject"], Value::Null);
        assert_eq!(entries[0]["write"], true);
        assert_eq!(entries[1]["subject_type"], "user");
        assert_eq!(entries[1]["subject"], "alice");
        assert_eq!(entries[1]["read"], true);
        assert_eq!(entries[1]["write"], false);
    }
}
