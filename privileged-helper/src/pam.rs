//! PAM authentication in a short-lived child process, like Cockpit's
//! `cockpit-session`: a misbehaving PAM module cannot hang or corrupt the
//! long-running helper, and every attempt gets a hard deadline.
//!
//! The child is this executable started with `--pam-authenticate`. It reads
//! `username\npassword\n` from stdin, runs `pam_authenticate` and
//! `pam_acct_mgmt` for the `linuxpilot` PAM service and reports the outcome
//! only through its exit status.
use std::{
    cell::Cell,
    ffi::{CString, c_char, c_int, c_void},
    io::Read,
    process::Stdio,
    time::Duration,
};
use tokio::io::AsyncWriteExt;
pub const SERVICE: &str = "linuxpilot";
const WORKER_FLAG: &str = "--pam-authenticate";
const DEADLINE: Duration = Duration::from_secs(20);

const PAM_SUCCESS: c_int = 0;
const PAM_BUF_ERR: c_int = 5;
const PAM_PERM_DENIED: c_int = 6;
const PAM_AUTH_ERR: c_int = 7;
const PAM_CRED_INSUFFICIENT: c_int = 8;
const PAM_USER_UNKNOWN: c_int = 10;
const PAM_MAXTRIES: c_int = 11;
const PAM_NEW_AUTHTOK_REQD: c_int = 12;
const PAM_ACCT_EXPIRED: c_int = 13;
const PAM_CONV_ERR: c_int = 19;
const PAM_PROMPT_ECHO_OFF: c_int = 1;
const PAM_PROMPT_ECHO_ON: c_int = 2;
const PAM_ERROR_MSG: c_int = 3;
const PAM_TEXT_INFO: c_int = 4;
const PAM_SILENT: c_int = 0x8000;
const PAM_DISALLOW_NULL_AUTHTOK: c_int = 0x0001;

#[repr(C)]
struct PamMessage {
    msg_style: c_int,
    msg: *const c_char,
}
#[repr(C)]
struct PamResponse {
    resp: *mut c_char,
    resp_retcode: c_int,
}
type ConversationFn = unsafe extern "C" fn(
    c_int,
    *mut *const PamMessage,
    *mut *mut PamResponse,
    *mut c_void,
) -> c_int;
#[repr(C)]
struct PamConv {
    conv: Option<ConversationFn>,
    appdata_ptr: *mut c_void,
}
#[repr(C)]
struct PamHandle {
    _private: [u8; 0],
}
#[link(name = "pam")]
unsafe extern "C" {
    fn pam_start(
        service: *const c_char,
        user: *const c_char,
        conv: *const PamConv,
        pamh: *mut *mut PamHandle,
    ) -> c_int;
    fn pam_authenticate(pamh: *mut PamHandle, flags: c_int) -> c_int;
    fn pam_acct_mgmt(pamh: *mut PamHandle, flags: c_int) -> c_int;
    fn pam_end(pamh: *mut PamHandle, status: c_int) -> c_int;
}

/// Exit statuses of the worker, and the outcomes the helper reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Success = 0,
    Denied = 10,
    PasswordExpired = 11,
    AccountUnavailable = 12,
    /// PAM asked for more than one secret (for example an OTP).
    UnsupportedConversation = 13,
    Error = 20,
}
impl Outcome {
    fn from_code(code: i32) -> Self {
        match code {
            0 => Self::Success,
            10 => Self::Denied,
            11 => Self::PasswordExpired,
            12 => Self::AccountUnavailable,
            13 => Self::UnsupportedConversation,
            _ => Self::Error,
        }
    }
}

/// Answers exactly one hidden prompt with the password. Visible prompts get
/// the username. A second hidden prompt is refused: LinuxPilot supports
/// password authentication only and must not replay the password as an OTP.
struct Conversation {
    username: CString,
    password: CString,
    secrets_given: Cell<u32>,
}
unsafe fn free_responses(responses: *mut PamResponse, count: usize) {
    for i in 0..count {
        // SAFETY: responses has `count` zero-initialised entries from calloc.
        let r = unsafe { &mut *responses.add(i) };
        if !r.resp.is_null() {
            // SAFETY: allocated by strdup below.
            unsafe {
                let len = libc::strlen(r.resp);
                let slice = std::slice::from_raw_parts_mut(r.resp.cast::<u8>(), len);
                linuxpilot_shared::secret::zeroize_bytes(slice);
                libc::free(r.resp.cast());
            }
        }
    }
    // SAFETY: allocated by calloc below.
    unsafe { libc::free(responses.cast()) };
}
unsafe extern "C" fn converse(
    count: c_int,
    messages: *mut *const PamMessage,
    out: *mut *mut PamResponse,
    data: *mut c_void,
) -> c_int {
    if count <= 0 || count > 32 || messages.is_null() || out.is_null() || data.is_null() {
        return PAM_CONV_ERR;
    }
    // SAFETY: data is the Conversation passed to pam_start, alive for the PAM transaction.
    let conversation = unsafe { &*(data as *const Conversation) };
    let count = count as usize;
    // PAM frees the responses with free(), so they must come from malloc.
    let responses =
        unsafe { libc::calloc(count, std::mem::size_of::<PamResponse>()) } as *mut PamResponse;
    if responses.is_null() {
        return PAM_BUF_ERR;
    }
    for i in 0..count {
        // SAFETY: Linux-PAM passes an array of `count` message pointers.
        let message = unsafe { *messages.add(i) };
        if message.is_null() {
            unsafe { free_responses(responses, count) };
            return PAM_CONV_ERR;
        }
        let style = unsafe { (*message).msg_style };
        let answer = match style {
            PAM_PROMPT_ECHO_OFF => {
                if conversation.secrets_given.get() > 0 {
                    unsafe { free_responses(responses, count) };
                    return PAM_CONV_ERR;
                }
                conversation.secrets_given.set(1);
                Some(&conversation.password)
            }
            PAM_PROMPT_ECHO_ON => Some(&conversation.username),
            PAM_ERROR_MSG | PAM_TEXT_INFO => None,
            _ => {
                unsafe { free_responses(responses, count) };
                return PAM_CONV_ERR;
            }
        };
        if let Some(text) = answer {
            let copy = unsafe { libc::strdup(text.as_ptr()) };
            if copy.is_null() {
                unsafe { free_responses(responses, count) };
                return PAM_BUF_ERR;
            }
            unsafe { (*responses.add(i)).resp = copy };
        }
    }
    unsafe { *out = responses };
    PAM_SUCCESS
}

fn run_pam(username: &str, password: &str) -> Outcome {
    let (Ok(c_user), Ok(c_pass), Ok(service)) = (
        CString::new(username),
        CString::new(password),
        CString::new(SERVICE),
    ) else {
        return Outcome::Denied;
    };
    let conversation = Conversation {
        username: c_user.clone(),
        password: c_pass,
        secrets_given: Cell::new(0),
    };
    let conv = PamConv {
        conv: Some(converse),
        appdata_ptr: &conversation as *const Conversation as *mut c_void,
    };
    let mut handle: *mut PamHandle = std::ptr::null_mut();
    // SAFETY: all pointers are valid for the whole transaction, which ends in pam_end.
    let started = unsafe { pam_start(service.as_ptr(), c_user.as_ptr(), &conv, &mut handle) };
    if started != PAM_SUCCESS || handle.is_null() {
        return Outcome::Error;
    }
    let flags = PAM_SILENT | PAM_DISALLOW_NULL_AUTHTOK;
    let auth = unsafe { pam_authenticate(handle, flags) };
    let outcome = if auth != PAM_SUCCESS {
        match auth {
            PAM_CONV_ERR if conversation.secrets_given.get() > 0 => {
                Outcome::UnsupportedConversation
            }
            PAM_AUTH_ERR
            | PAM_USER_UNKNOWN
            | PAM_MAXTRIES
            | PAM_CRED_INSUFFICIENT
            | PAM_PERM_DENIED => Outcome::Denied,
            _ => Outcome::Error,
        }
    } else {
        match unsafe { pam_acct_mgmt(handle, flags) } {
            PAM_SUCCESS => Outcome::Success,
            PAM_NEW_AUTHTOK_REQD => Outcome::PasswordExpired,
            PAM_ACCT_EXPIRED | PAM_PERM_DENIED | PAM_AUTH_ERR | PAM_USER_UNKNOWN => {
                Outcome::AccountUnavailable
            }
            _ => Outcome::Error,
        }
    };
    unsafe {
        pam_end(
            handle,
            if auth == PAM_SUCCESS {
                PAM_SUCCESS
            } else {
                auth
            },
        )
    };
    let mut secret = conversation.password.into_bytes();
    linuxpilot_shared::secret::zeroize_bytes(&mut secret);
    outcome
}

/// Entry point of the worker child. Returns `None` unless started as one.
pub fn worker(args: &[String]) -> Option<i32> {
    if args.get(1).map(String::as_str) != Some(WORKER_FLAG) {
        return None;
    }
    // pam_unix reads /etc/shadow directly only as root; refuse anything else
    // instead of silently falling back to unix_chkpwd semantics.
    if args.len() != 2 || unsafe { libc::geteuid() } != 0 {
        return Some(Outcome::Error as i32);
    }
    let mut input = Vec::new();
    if std::io::stdin().take(1024).read_to_end(&mut input).is_err() {
        return Some(Outcome::Error as i32);
    }
    let outcome = match std::str::from_utf8(&input)
        .ok()
        .and_then(|text| text.strip_suffix('\n'))
        .and_then(|text| text.split_once('\n'))
    {
        Some((user, pass)) => run_pam(user, pass),
        None => Outcome::Error,
    };
    linuxpilot_shared::secret::zeroize_bytes(&mut input);
    Some(outcome as i32)
}

/// Authenticate one account in a fresh worker process with a hard deadline.
pub async fn authenticate(username: &str, password: &str) -> anyhow::Result<Outcome> {
    let mut child = tokio::process::Command::new(std::env::current_exe()?)
        .arg(WORKER_FLAG)
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| anyhow::anyhow!("PAM worker stdin unavailable"))?;
    let mut payload = format!("{username}\n{password}\n").into_bytes();
    let written = stdin.write_all(&payload).await;
    linuxpilot_shared::secret::zeroize_bytes(&mut payload);
    written?;
    drop(stdin);
    let status = tokio::time::timeout(DEADLINE, child.wait())
        .await
        .map_err(|_| anyhow::anyhow!("PAM authentication timed out"))??;
    Ok(Outcome::from_code(status.code().unwrap_or(-1)))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn message(style: c_int, text: &CString) -> PamMessage {
        PamMessage {
            msg_style: style,
            msg: text.as_ptr(),
        }
    }
    fn answers(
        conversation: &Conversation,
        styles: &[c_int],
    ) -> Result<Vec<Option<String>>, c_int> {
        let prompt = CString::new("prompt").unwrap();
        let messages: Vec<PamMessage> = styles.iter().map(|s| message(*s, &prompt)).collect();
        let mut pointers: Vec<*const PamMessage> =
            messages.iter().map(|m| m as *const PamMessage).collect();
        let mut out: *mut PamResponse = std::ptr::null_mut();
        let rc = unsafe {
            converse(
                styles.len() as c_int,
                pointers.as_mut_ptr(),
                &mut out,
                conversation as *const Conversation as *mut c_void,
            )
        };
        if rc != PAM_SUCCESS {
            return Err(rc);
        }
        let result = (0..styles.len())
            .map(|i| {
                let r = unsafe { &*out.add(i) };
                (!r.resp.is_null()).then(|| {
                    unsafe { std::ffi::CStr::from_ptr(r.resp) }
                        .to_string_lossy()
                        .into_owned()
                })
            })
            .collect();
        unsafe { free_responses(out, styles.len()) };
        Ok(result)
    }
    fn conversation() -> Conversation {
        Conversation {
            username: CString::new("alice").unwrap(),
            password: CString::new("correct horse").unwrap(),
            secrets_given: Cell::new(0),
        }
    }
    #[test]
    fn conversation_answers_one_password_and_refuses_a_second_secret() {
        let c = conversation();
        assert_eq!(
            answers(
                &c,
                &[PAM_TEXT_INFO, PAM_PROMPT_ECHO_ON, PAM_PROMPT_ECHO_OFF]
            )
            .unwrap(),
            vec![None, Some("alice".into()), Some("correct horse".into())]
        );
        // An OTP prompt after the password must not receive the password again.
        assert_eq!(answers(&c, &[PAM_PROMPT_ECHO_OFF]), Err(PAM_CONV_ERR));
        assert_eq!(answers(&conversation(), &[99]), Err(PAM_CONV_ERR));
    }
    #[test]
    fn worker_is_inert_unless_requested() {
        assert!(worker(&["helper".into()]).is_none());
        assert!(worker(&["helper".into(), "--other".into()]).is_none());
        assert_eq!(Outcome::from_code(10), Outcome::Denied);
        assert_eq!(Outcome::from_code(-1), Outcome::Error);
    }
}
