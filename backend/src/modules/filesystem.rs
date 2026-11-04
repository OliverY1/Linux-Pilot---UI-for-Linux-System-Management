use crate::error::{ApiJson, ApiQuery};
use crate::{
    app::AppState,
    auth::Auth,
    database,
    error::{ApiError, ApiResult},
};
use axum::{Json, extract::State};
use cap_std::fs::{OpenOptions, OpenOptionsExt};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    path::{Component, Path},
};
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
#[derive(Deserialize)]
pub struct PathQuery {
    #[serde(default = "dot")]
    pub path: String,
}
fn dot() -> String {
    ".".into()
}
pub async fn list(
    State(s): State<AppState>,
    a: Auth,
    ApiQuery(q): ApiQuery<PathQuery>,
) -> ApiResult<Json<Value>> {
    a.require("files.read")?;
    validate(&q.path)?;
    let dir = s.files.open_dir(&q.path)?;
    let mut items = Vec::new();
    for entry in dir.entries()?.take(2001) {
        let e = entry?;
        let m = e.metadata()?;
        use cap_std::fs::MetadataExt;
        items.push(json!({"name":e.file_name().to_string_lossy(),"directory":m.is_dir(),"symlink":m.is_symlink(),"size":m.len(),"mode":format!("{:04o}",m.mode()&0o7777),"uid":m.uid(),"gid":m.gid()}));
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
        json!({"path":q.path,"root":s.config.file_root,"entries":items,"truncated":truncated}),
    ))
}
pub async fn read(
    State(s): State<AppState>,
    a: Auth,
    ApiQuery(q): ApiQuery<PathQuery>,
) -> ApiResult<Json<Value>> {
    a.require("files.read")?;
    validate(&q.path)?;
    // Nonblocking open prevents FIFOs and device nodes from hanging a request.
    use cap_std::fs::OpenOptionsExt;
    let f = s.files.open_with(
        &q.path,
        OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK),
    )?;
    if !f.metadata()?.is_file() {
        return Err(ApiError::bad("Only regular text files can be read"));
    }
    let mut data = Vec::new();
    f.take(1024 * 1024 + 1).read_to_end(&mut data)?;
    if data.len() > 1024 * 1024 {
        return Err(ApiError::bad("Text files are limited to 1 MiB"));
    }
    let text = String::from_utf8(data).map_err(|_| ApiError::bad("This file is not UTF-8 text"))?;
    Ok(Json(json!({"path":q.path,"content":text})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WriteFile {
    pub path: String,
    pub content: String,
    pub confirmed: bool,
}
pub async fn write(
    State(s): State<AppState>,
    a: Auth,
    ApiJson(body): ApiJson<WriteFile>,
) -> ApiResult<Json<Value>> {
    a.require("files.write")?;
    validate(&body.path)?;
    if !body.confirmed || body.content.len() > 1024 * 1024 {
        return Err(ApiError::bad("Confirm the write; maximum size is 1 MiB"));
    }
    let path = Path::new(&body.path);
    let name = path
        .file_name()
        .ok_or_else(|| ApiError::bad("A file name is required"))?;
    let parent = s.files.open_dir(
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    )?;
    // Resolve parent once. Create a new inode and rename within that same capability.
    // Replacing a symlink replaces the link itself; it cannot follow it out of root.
    let temp = format!(".linuxpilot-{}", uuid::Uuid::new_v4());
    let mut file = parent.open_with(
        &temp,
        OpenOptions::new().write(true).create_new(true).mode(0o600),
    )?;
    let result = (|| -> std::io::Result<()> {
        file.write_all(body.content.as_bytes())?;
        file.sync_all()?;
        parent.rename(&temp, &parent, name)?;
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
    result?;
    database::audit(&s.db, Some(&a.id), "files.write", &body.path, "success").await?;
    Ok(Json(json!({"ok":true})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewDirectory {
    pub path: String,
}
pub async fn mkdir(
    State(s): State<AppState>,
    a: Auth,
    ApiJson(body): ApiJson<NewDirectory>,
) -> ApiResult<Json<Value>> {
    a.require("files.write")?;
    validate(&body.path)?;
    s.files.create_dir(&body.path)?;
    database::audit(&s.db, Some(&a.id), "files.mkdir", &body.path, "success").await?;
    Ok(Json(json!({"ok":true})))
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
}
