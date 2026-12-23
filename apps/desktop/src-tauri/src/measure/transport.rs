//! The one HTTPS request of the P-HEALTH sender (MEASURE-002): a POST of the exact body the crate hands out,
//! to the fixed Edge Function of Kohbor's own Supabase project. Nothing else is sent: no cookies, no
//! account token, no apikey, no extra header beyond the content type. The recipient is a compile-time constant,
//! so no caller and no file can redirect it.

use kohbor_measure::SendError;

/// Kohbor's own Supabase project (the same project host as the account service).
pub(crate) const ENDPOINT_HOST: &str = "wmmvawvfnwdfzxvumlfc.supabase.co";
/// The `measure-health` Edge Function. Not deployed yet: until it is, a request fails and is retried with back-off.
pub(crate) const ENDPOINT_PATH: &str = "/functions/v1/measure-health";

/// Makes the request for one ticket. Faked in tests.
pub(crate) trait Transport: Send + Sync {
    fn post(&self, body: &str) -> Result<(), SendError>;
}

/// 2xx is sent; other 4xx is refused for good (an event is dropped); 408, 429 and every 5xx or odd status
/// are retried with back-off.
pub(crate) fn status_result(status: u16) -> Result<(), SendError> {
    match status {
        200..=299 => Ok(()),
        408 | 429 => Err(SendError::Network),
        400..=499 => Err(SendError::Rejected),
        _ => Err(SendError::Network),
    }
}

/// The `measure-usage` Edge Function (P-USAGE). Not deployed.
pub(crate) const USAGE_ENDPOINT_PATH: &str = "/functions/v1/measure-usage";

/// Posts to one of the fixed paths above on the fixed host.
pub(crate) struct WinHttpTransport(pub(crate) &'static str);

impl Transport for WinHttpTransport {
    fn post(&self, body: &str) -> Result<(), SendError> {
        post_json(self.0, body.as_bytes()).and_then(status_result)
    }
}

#[cfg(windows)]
fn post_json(endpoint_path: &str, body: &[u8]) -> Result<u16, SendError> {
    use std::ffi::c_void;
    use std::ptr;
    use windows::core::PCWSTR;
    use windows::Win32::Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
        WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
        WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY,
        WINHTTP_OPTION_REDIRECT_POLICY_NEVER, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    };

    struct Handle(*mut c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let agent = wide("Kohbor");
    let session = unsafe {
        WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    };
    if session.is_null() {
        return Err(SendError::Network);
    }
    let session = Handle(session);
    unsafe {
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 15_000)
            .map_err(|_| SendError::Network)?;
    }
    let host = wide(ENDPOINT_HOST);
    let connection = unsafe { WinHttpConnect(session.0, PCWSTR(host.as_ptr()), 443, 0) };
    if connection.is_null() {
        return Err(SendError::Network);
    }
    let connection = Handle(connection);
    let method = wide("POST");
    let path = wide(endpoint_path);
    let request = unsafe {
        WinHttpOpenRequest(
            connection.0,
            PCWSTR(method.as_ptr()),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    };
    if request.is_null() {
        return Err(SendError::Network);
    }
    let request = Handle(request);
    let redirect_policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_le_bytes();
    unsafe {
        WinHttpSetOption(
            Some(request.0 as *const c_void),
            WINHTTP_OPTION_REDIRECT_POLICY,
            Some(redirect_policy.as_slice()),
        )
        .map_err(|_| SendError::Network)?;
    }
    let headers: Vec<u16> = "Content-Type: application/json\r\n"
        .encode_utf16()
        .collect();
    let body_length = u32::try_from(body.len()).map_err(|_| SendError::Network)?;
    unsafe {
        WinHttpSendRequest(
            request.0,
            Some(&headers),
            Some(body.as_ptr().cast::<c_void>()),
            body_length,
            body_length,
            0,
        )
        .map_err(|_| SendError::Network)?;
        WinHttpReceiveResponse(request.0, ptr::null_mut()).map_err(|_| SendError::Network)?;
    }
    let mut status = 0u32;
    let mut status_bytes = std::mem::size_of::<u32>() as u32;
    unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status as *mut u32).cast::<c_void>()),
            &mut status_bytes,
            ptr::null_mut(),
        )
        .map_err(|_| SendError::Network)?;
    }
    // The response body is never read: the answer is the status code only.
    u16::try_from(status).map_err(|_| SendError::Network)
}

#[cfg(not(windows))]
fn post_json(_endpoint_path: &str, _body: &[u8]) -> Result<u16, SendError> {
    Err(SendError::Network)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_classes() {
        assert_eq!(status_result(200), Ok(()));
        assert_eq!(status_result(204), Ok(()));
        assert_eq!(status_result(400), Err(SendError::Rejected));
        assert_eq!(status_result(409), Err(SendError::Rejected));
        assert_eq!(status_result(413), Err(SendError::Rejected));
        assert_eq!(status_result(408), Err(SendError::Network));
        assert_eq!(status_result(429), Err(SendError::Network));
        assert_eq!(status_result(503), Err(SendError::Network));
        assert_eq!(status_result(302), Err(SendError::Network));
    }

    #[test]
    fn the_recipient_is_the_kohbor_supabase_project_only() {
        assert!(ENDPOINT_HOST.ends_with(".supabase.co"));
        assert!(ENDPOINT_PATH.starts_with("/functions/v1/"));
        assert!(USAGE_ENDPOINT_PATH.starts_with("/functions/v1/"));
    }
}
