// Authenticated, loopback-only NoticeHub transport.
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::{Duration, Instant};

use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::blocking::{Client, RequestBuilder, Response};
use reqwest::header::{HeaderValue, ACCEPT, CONTENT_TYPE};
use reqwest::{redirect::Policy, Url};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Serialize)]
pub struct NoticeHubResponse {
    pub status: u16,
    pub body: Value,
}

fn validate_origin(base: &str) -> Result<Url, String> {
    let invalid =
        || "base must be an http loopback origin (127.0.0.1, localhost or [::1])".to_string();
    // Validate the original spelling before URL normalization, which otherwise
    // accepts unusual IPv4 forms, dot paths, userinfo and backslashes.
    if base.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(invalid());
    }
    let authority = base.strip_prefix("http://").ok_or_else(invalid)?;
    let authority = authority.strip_suffix('/').unwrap_or(authority);
    let suffix = ["127.0.0.1", "localhost", "[::1]"]
        .iter()
        .find_map(|host| authority.strip_prefix(host))
        .ok_or_else(invalid)?;
    if !suffix.is_empty() {
        let port = suffix.strip_prefix(':').ok_or_else(invalid)?;
        if port.is_empty() || !port.bytes().all(|c| c.is_ascii_digit()) {
            return Err(invalid());
        }
        if port.parse::<u16>().ok().filter(|port| *port != 0).is_none() {
            return Err(invalid());
        }
    }
    let url = Url::parse(base).map_err(|_| invalid())?;
    if url.scheme() != "http"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid());
    }
    Ok(url)
}

fn valid_task_id(id: u64) -> bool {
    id > 0 && id <= i64::MAX as u64
}

fn task_path(task_id: Option<u64>, action: Option<&str>) -> Result<String, String> {
    match (task_id, action) {
        (None, None) => Ok("/api/tasks".into()),
        (Some(id), Some("delete-source")) if valid_task_id(id) => {
            Ok(format!("/api/tasks/{id}/delete-source"))
        }
        (Some(id), Some(action)) if valid_task_id(id) => {
            if !matches!(
                action,
                "confirm" | "dismiss" | "done" | "reopen" | "snooze" | "delete"
            ) {
                return Err("unsupported task action".into());
            }
            Ok(format!("/api/tasks/{id}"))
        }
        (Some(_), Some(_)) => Err("taskId must be a positive signed 64-bit integer".into()),
        _ => Err("taskId and action must either both be provided or both be omitted".into()),
    }
}

/// 群务台安装目录。可用环境变量 DESKTOP_COMPANION_NOTICEHUB_DIR 指定；
/// 否则在 %LOCALAPPDATA%\Programs 下找 notice-hub* 目录（取名字排序最后的一个，即最新版本）。
fn install_env_file() -> Option<std::path::PathBuf> {
    if let Ok(dir) = std::env::var("DESKTOP_COMPANION_NOTICEHUB_DIR") {
        let env = std::path::PathBuf::from(dir).join(".env");
        return env.is_file().then_some(env);
    }
    let programs = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Programs");
    let mut dirs: Vec<_> = std::fs::read_dir(programs)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("notice-hub"))
                && p.join(".env").is_file()
        })
        .collect();
    dirs.sort();
    dirs.pop().map(|d| d.join(".env"))
}

/// 从 .env 文本里取网页令牌（新名优先，兼容旧名）。只在原生层使用，不会传给网页。
fn token_from_env_text(text: &str) -> Option<String> {
    let find = |key: &str| {
        text.lines().find_map(|line| {
            let line = line.trim();
            let rest = line.strip_prefix(key)?.trim_start();
            let value = rest.strip_prefix('=')?.trim();
            let value = value.trim_matches(|c| c == '"' || c == '\'').trim();
            (!value.is_empty()).then(|| value.to_string())
        })
    };
    find("NOTICEHUB_WEB_TOKEN").or_else(|| find("QQ_DIGEST_WEB_TOKEN"))
}

fn installed_token() -> Option<String> {
    let text = std::fs::read_to_string(install_env_file()?).ok()?;
    token_from_env_text(&text)
}

const TIMEOUT: Duration = Duration::from_secs(5);
const MAX_MEDIA_BYTES: usize = 8 * 1024 * 1024;
const MAX_JSON_BYTES: usize = 8 * 1024 * 1024;
const MEDIA_ORIGIN: &str = "http://127.0.0.1:8766";

fn token_header(token: String) -> Result<HeaderValue, String> {
    // 前端没填令牌时，自动用本机群务台安装目录里的令牌；用户手动填的优先。
    let token = if token.trim().is_empty() {
        installed_token()
            .ok_or("找不到群务台的访问令牌：请确认群务台已安装，或在连接设置里手动填写")?
    } else {
        token
    };
    let mut token_header = HeaderValue::from_str(&token).map_err(|_| "invalid token header")?;
    token_header.set_sensitive(true);
    Ok(token_header)
}

fn loopback_client(url: &Url) -> Result<Client, String> {
    let port = url.port_or_known_default().ok_or("invalid loopback port")?;
    // Pin localhost to actual loopback addresses, bypassing both system proxies
    // and hosts/DNS overrides. The caller cannot choose other destinations.
    let loopback = [
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port),
        SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), port),
    ];
    Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .timeout(TIMEOUT)
        .connect_timeout(TIMEOUT)
        .resolve_to_addrs("localhost", &loopback)
        .build()
        .map_err(|_| "could not initialize NoticeHub client".into())
}

fn send(builder: RequestBuilder, token: String, accept: &'static str) -> Result<Response, String> {
    builder
        .header("X-Token", token_header(token)?)
        .header(ACCEPT, accept)
        .send()
        .map_err(|error| {
            if error.is_timeout() {
                "NoticeHub request timed out after 5 seconds".into()
            } else {
                "could not reach NoticeHub".into()
            }
        })
}

fn bounded_body(
    mut response: Response,
    limit: usize,
    deadline: Instant,
) -> Result<Vec<u8>, String> {
    let too_large = "NoticeHub response exceeds size limit";
    if response.content_length().is_some_and(|n| n > limit as u64) {
        return Err(too_large.into());
    }
    let mut body = Vec::new();
    let mut block = [0u8; 8192];
    loop {
        if Instant::now() >= deadline {
            return Err("NoticeHub request timed out after 5 seconds".into());
        }
        let count = response
            .read(&mut block)
            .map_err(|_| "could not read NoticeHub response")?;
        if count == 0 {
            return Ok(body);
        }
        if count > limit - body.len() {
            return Err(too_large.into());
        }
        body.extend_from_slice(&block[..count]);
    }
}

fn request(
    base: String,
    token: String,
    task_id: Option<u64>,
    action: Option<String>,
) -> Result<NoticeHubResponse, String> {
    let mut url = validate_origin(&base)?;
    url.set_path(&task_path(task_id, action.as_deref())?);
    let client = loopback_client(&url)?;
    let builder = match action.as_deref() {
        Some("delete-source") => client.post(url).json(&serde_json::json!({})),
        Some(action) => client
            .post(url)
            .json(&serde_json::json!({"action": action})),
        None => client.get(url),
    };
    let deadline = Instant::now() + TIMEOUT;
    let response = send(builder, token, "application/json")?;
    let status = response.status().as_u16();
    let bytes = bounded_body(response, MAX_JSON_BYTES, deadline)?;
    let body = serde_json::from_slice(&bytes)
        .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()));
    Ok(NoticeHubResponse { status, body })
}

fn media_path(task_id: u64, media_id: &str) -> Result<String, String> {
    if !valid_task_id(task_id) {
        return Err("invalid taskId".into());
    }
    if media_id.len() != 64
        || !media_id
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err("invalid mediaId".into());
    }
    Ok(format!("/api/tasks/{task_id}/media/{media_id}"))
}

fn raster_mime(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if data.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if data.starts_with(b"RIFF")
        && data.get(8..12) == Some(b"WEBP")
        && matches!(data.get(12..16), Some(b"VP8 " | b"VP8L" | b"VP8X"))
    {
        Some("image/webp")
    } else {
        None
    }
}

fn media_request(
    base: &str,
    token: String,
    task_id: u64,
    media_id: &str,
) -> Result<String, String> {
    let mut url = validate_origin(base)?;
    url.set_path(&media_path(task_id, media_id)?);
    let client = loopback_client(&url)?;
    let deadline = Instant::now() + TIMEOUT;
    let response = send(
        client.get(url),
        token,
        "image/png, image/jpeg, image/gif, image/webp",
    )?;
    if response.status() != reqwest::StatusCode::OK {
        return Err(format!(
            "NoticeHub media unavailable (HTTP {})",
            response.status().as_u16()
        ));
    }
    let invalid = "unsupported NoticeHub media type";
    let mut types = response.headers().get_all(CONTENT_TYPE).iter();
    let header = types.next().and_then(|v| v.to_str().ok()).ok_or(invalid)?;
    let mime = header
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if types.next().is_some()
        || !matches!(
            mime.as_str(),
            "image/png" | "image/jpeg" | "image/gif" | "image/webp"
        )
    {
        return Err(invalid.into());
    }
    let bytes = bounded_body(response, MAX_MEDIA_BYTES, deadline)?;
    if raster_mime(&bytes) != Some(mime.as_str()) {
        return Err(invalid.into());
    }
    let mut result = format!("data:{mime};base64,");
    STANDARD.encode_string(bytes, &mut result);
    Ok(result)
}

#[tauri::command]
pub async fn read_task_media(task_id: u64, media_id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        media_request(MEDIA_ORIGIN, String::new(), task_id, &media_id)
    })
    .await
    .map_err(|_| "NoticeHub media worker failed".to_string())?
}

#[tauri::command]
pub async fn noticehub_request(
    base: String,
    token: String,
    task_id: Option<u64>,
    action: Option<String>,
) -> Result<NoticeHubResponse, String> {
    // Build, send, read and drop the blocking client on the blocking pool.
    tauri::async_runtime::spawn_blocking(move || request(base, token, task_id, action))
        .await
        .map_err(|_| "NoticeHub request worker failed".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_token_from_env_text() {
        let text =
            "# 注释\nNOTICEHUB_WEB_PORT=8766\n  NOTICEHUB_WEB_TOKEN = \"abc-123\" \nOTHER=x\n";
        assert_eq!(token_from_env_text(text).as_deref(), Some("abc-123"));
        assert_eq!(
            token_from_env_text("QQ_DIGEST_WEB_TOKEN='old'\n").as_deref(),
            Some("old")
        );
        // 新名优先于旧名
        assert_eq!(
            token_from_env_text("QQ_DIGEST_WEB_TOKEN=old\nNOTICEHUB_WEB_TOKEN=new\n").as_deref(),
            Some("new")
        );
        // 空值、前缀相似的键都不算
        assert_eq!(
            token_from_env_text("NOTICEHUB_WEB_TOKEN=\nNOTICEHUB_WEB_TOKEN_X=y\n"),
            None
        );
        assert_eq!(
            token_from_env_text("#NOTICEHUB_WEB_TOKEN=commented\n"),
            None
        );
    }

    #[test]
    fn accepts_only_explicit_loopback_origins() {
        for base in [
            "http://127.0.0.1",
            "http://localhost:8765",
            "http://[::1]:8080",
            "http://localhost/",
            "http://127.0.0.1:65535/",
        ] {
            assert!(validate_origin(base).is_ok(), "{base}");
        }
        for base in [
            "",
            "https://localhost",
            "http://example.com",
            "http://127.0.0.2",
            "http://0.0.0.0",
            "http://[::]",
            "http://[::ffff:127.0.0.1]",
            "http://127.1",
            "http://2130706433",
            "http://0177.0.0.1",
            "http://0x7f000001",
            "http://localhost.evil.test",
            "http://localhost.",
            "http://LOCALHOST",
            "http://user@localhost",
            "http://user:pass@127.0.0.1",
            "http://@localhost",
            "http://localhost/api/tasks",
            "http://localhost/../",
            "http://localhost//",
            "http://localhost?token=secret",
            "http://localhost#fragment",
            "http://localhost/?",
            "http://localhost:0",
            "http://localhost:65536",
            "http://localhost:",
            "http://localhost:+80",
            "http://localhost:80/path",
            "http://localhost\\evil.test",
            " http://localhost",
            "http://localhost\n",
            "http://local%68ost",
        ] {
            assert!(validate_origin(base).is_err(), "{base}");
        }
    }

    #[test]
    fn action_and_id_must_be_safe_and_paired() {
        assert_eq!(task_path(None, None).unwrap(), "/api/tasks");
        for action in ["confirm", "dismiss", "done", "reopen", "snooze", "delete"] {
            assert_eq!(task_path(Some(42), Some(action)).unwrap(), "/api/tasks/42");
        }
        for action in [
            "",
            "correct",
            "Done",
            "done ",
            "../delete",
            "create",
            "done\n",
        ] {
            assert!(task_path(Some(1), Some(action)).is_err());
        }
        assert!(task_path(Some(0), Some("done")).is_err());
        assert!(task_path(Some(u64::MAX), Some("done")).is_err());
        assert!(task_path(Some(1), None).is_err());
        assert!(task_path(None, Some("done")).is_err());
    }

    #[test]
    fn transport_sends_expected_requests_and_never_follows_redirects() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::thread;

        for (host, task_id, action, status, body, extra) in [
            (
                "127.0.0.1",
                Some(42),
                Some("delete-source"),
                200,
                r#"{"ok":true,"cleanup_pending":true}"#,
                "",
            ),
            (
                "127.0.0.1",
                Some(42),
                Some("delete-source"),
                409,
                r#"{"ok":false,"error":"busy"}"#,
                "",
            ),
            ("localhost", None, None, 200, r#"{"today":[]}"#, ""),
            (
                "127.0.0.1",
                Some(42),
                Some("done"),
                409,
                r#"{"ok":false}"#,
                "",
            ),
            (
                "127.0.0.1",
                None,
                None,
                302,
                "redirect",
                "Location: http://127.0.0.1:1/forbidden\r\n",
            ),
        ] {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            let port = listener.local_addr().unwrap().port();
            let server = thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut bytes = Vec::new();
                let mut chunk = [0; 1024];
                loop {
                    let n = stream.read(&mut chunk).unwrap();
                    assert!(n > 0, "request ended before its body");
                    bytes.extend_from_slice(&chunk[..n]);
                    if let Some(end) = bytes.windows(4).position(|s| s == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&bytes[..end]).to_ascii_lowercase();
                        let length = headers
                            .lines()
                            .find_map(|line| {
                                line.strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if bytes.len() >= end + 4 + length {
                            break;
                        }
                    }
                }
                let response = format!(
                    "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n{body}",
                    body.len(),
                );
                stream.write_all(response.as_bytes()).unwrap();
                String::from_utf8(bytes).unwrap()
            });
            let response = request(
                format!("http://{host}:{port}"),
                "test-explicit-token".into(),
                task_id,
                action.map(str::to_owned),
            )
            .unwrap();
            assert_eq!(response.status, status);
            assert_eq!(
                response.body,
                serde_json::from_str::<Value>(body).unwrap_or(Value::String(body.into()))
            );
            let sent = server.join().unwrap();
            assert!(sent
                .to_ascii_lowercase()
                .contains("x-token: test-explicit-token\r\n"));
            if action.is_some() {
                if action == Some("delete-source") {
                    assert!(sent.starts_with("POST /api/tasks/42/delete-source HTTP/1.1\r\n"));
                    assert!(sent.ends_with("\r\n\r\n{}"));
                } else {
                    assert!(sent.starts_with("POST /api/tasks/42 HTTP/1.1\r\n"));
                    assert!(sent.ends_with(r#"{"action":"done"}"#));
                }
                assert!(sent
                    .to_ascii_lowercase()
                    .contains("content-type: application/json"));
            } else {
                assert!(sent.starts_with("GET /api/tasks HTTP/1.1\r\n"));
            }
        }
    }

    const MEDIA_ID: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn media_path_accepts_only_positive_task_and_backend_opaque_id() {
        assert_eq!(
            media_path(42, MEDIA_ID).unwrap(),
            format!("/api/tasks/42/media/{MEDIA_ID}")
        );
        for id in [0, i64::MAX as u64 + 1] {
            assert!(media_path(id, MEDIA_ID).is_err());
        }
        for id in [
            "",
            "abc",
            "../path",
            "https://example.test/",
            &"a".repeat(65),
            &MEDIA_ID.to_uppercase(),
        ] {
            assert!(media_path(1, id).is_err());
        }
        for suffix in [".", "/", "\\", "%", "?", "#", "\n", " ", "g", "é"] {
            assert!(media_path(1, &format!("{}{suffix}", &MEDIA_ID[..63])).is_err());
        }
    }

    // This helper uses only a fresh ephemeral listener and an explicit synthetic token.
    fn mock_media(headers: &str, body: &[u8]) -> Result<String, String> {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        std::thread::scope(|scope| {
            let server = scope.spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                stream.set_read_timeout(Some(TIMEOUT)).unwrap();
                let lines: Vec<_> = BufReader::new(&stream)
                    .lines()
                    .map(Result::unwrap)
                    .take_while(|s| !s.is_empty())
                    .collect();
                assert_eq!(
                    lines[0],
                    format!("GET /api/tasks/42/media/{MEDIA_ID} HTTP/1.1")
                );
                assert!(lines
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case("x-token: mock-token")));
                write!(stream, "HTTP/1.1 {headers}\r\nConnection: close\r\n\r\n").unwrap();
                // An early rejection may close the socket without consuming the body.
                let _ = stream.write_all(body);
            });
            let result = media_request(&origin, "mock-token".into(), 42, MEDIA_ID);
            server.join().unwrap();
            result
        })
    }

    #[test]
    fn media_returns_only_matching_raster_data_urls() {
        for (mime, bytes) in [
            ("image/png", b"\x89PNG\r\n\x1a\n".as_slice()),
            ("image/jpeg", b"\xff\xd8\xff"),
            ("image/gif", b"GIF89a"),
            ("image/webp", b"RIFF\x10\0\0\0WEBPVP8L"),
        ] {
            assert_eq!(
                mock_media(&format!("200 OK\r\nContent-Type: {mime}"), bytes).unwrap(),
                format!("data:{mime};base64,{}", STANDARD.encode(bytes))
            );
        }
        for (headers, bytes) in [
            ("200 OK", b"GIF87a".as_slice()),
            ("200 OK\r\nContent-Type: image/svg+xml", b"<svg/>"),
            ("200 OK\r\nContent-Type: image/png", b"<svg/>"),
            ("200 OK\r\nContent-Type: image/jpeg", b"GIF89a"),
            (
                "200 OK\r\nContent-Type: image/png\r\nContent-Type: image/gif",
                b"GIF87a",
            ),
            ("200 OK\r\nContent-Type: image/webp", b"RIFFxxxxWAVE"),
            ("200 OK\r\nContent-Type: image/png", b""),
        ] {
            assert!(mock_media(headers, bytes).is_err());
        }
    }

    #[test]
    fn media_rejects_redirect_and_http_error_without_forwarding_body() {
        let trap = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        trap.set_nonblocking(true).unwrap();
        let redirect = format!(
            "302 Found\r\nLocation: http://{}/private",
            trap.local_addr().unwrap()
        );
        assert_eq!(
            mock_media(&redirect, b"mock-token").unwrap_err(),
            "NoticeHub media unavailable (HTTP 302)"
        );
        assert_eq!(
            trap.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        assert_eq!(
            mock_media("401 Unauthorized", b"mock-token").unwrap_err(),
            "NoticeHub media unavailable (HTTP 401)"
        );
    }

    #[test]
    fn media_rejects_oversized_declared_and_chunked_bodies() {
        let n = MAX_MEDIA_BYTES + 1;
        let header = "200 OK\r\nContent-Type: image/gif";
        let expected = "NoticeHub response exceeds size limit";
        assert_eq!(
            mock_media(&format!("{header}\r\nContent-Length: {n}"), b"").unwrap_err(),
            expected
        );
        let mut chunk = format!("{n:x}\r\nGIF87a").into_bytes();
        chunk.resize(chunk.len() + n - 6, 0);
        chunk.extend_from_slice(b"\r\n0\r\n\r\n");
        assert_eq!(
            mock_media(&format!("{header}\r\nTransfer-Encoding: chunked"), &chunk).unwrap_err(),
            expected
        );
    }

    #[test]
    fn validation_errors_never_echo_token() {
        let token = "private-token-do-not-echo";
        let error = request("http://remote.test".into(), token.into(), None, None).unwrap_err();
        assert!(!error.contains(token));
        let token = "private\r\nInjected: secret";
        let error = request("http://localhost".into(), token.into(), None, None).unwrap_err();
        assert_eq!(error, "invalid token header");
    }
}
