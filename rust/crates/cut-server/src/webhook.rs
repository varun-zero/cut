//! Signed webhook delivery with SSRF guard and HMAC-SHA256 authentication headers.

use crate::crypto::sign_webhook_payload;
use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

#[derive(Debug, Error)]
pub enum WebhookError {
    #[error("Blocked webhook URL '{url}': {reason}")]
    BlockedUrl { url: String, reason: String },
    #[error("Webhook transport error: {0}")]
    Transport(String),
}

/// Parsed HTTP webhook target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedWebhookUrl {
    pub host: String,
    pub port: u16,
    pub path: String,
}

/// Validates a webhook URL against SSRF vectors (non-HTTP schemes, loopback/private/link-local
/// IP literals, and localhost hostnames unless `allow_loopback` is explicitly enabled for local tests).
pub fn validate_webhook_url(
    url: &str,
    allow_loopback: bool,
) -> Result<ParsedWebhookUrl, WebhookError> {
    let trimmed = url.trim();
    let rest = if let Some(r) = trimmed.strip_prefix("http://") {
        r
    } else if trimmed.starts_with("https://") {
        return Err(WebhookError::BlockedUrl {
            url: trimmed.to_string(),
            reason:
                "HTTPS webhook delivery requires a TLS-terminating egress proxy in zero-TLS mode"
                    .into(),
        });
    } else {
        return Err(WebhookError::BlockedUrl {
            url: trimmed.to_string(),
            reason: "only http:// webhook URLs are supported".into(),
        });
    };

    let (host_port, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if host_port.is_empty() || host_port.contains('@') || path.contains('\r') || path.contains('\n')
    {
        return Err(WebhookError::BlockedUrl {
            url: trimmed.to_string(),
            reason: "malformed host or header-injection characters".into(),
        });
    }

    let (host, port) = if let Some((h, p)) = host_port.rsplit_once(':') {
        let parsed_port = p.parse::<u16>().map_err(|_| WebhookError::BlockedUrl {
            url: trimmed.to_string(),
            reason: "invalid TCP port".into(),
        })?;
        (h.to_string(), parsed_port)
    } else {
        (host_port.to_string(), 80)
    };

    let lower_host = host.to_ascii_lowercase();
    if !allow_loopback {
        if lower_host == "localhost"
            || lower_host.ends_with(".local")
            || lower_host.ends_with(".internal")
            || lower_host == "metadata.google.internal"
        {
            return Err(WebhookError::BlockedUrl {
                url: trimmed.to_string(),
                reason: "loopback and internal hostnames are blocked by SSRF policy".into(),
            });
        }
        if let Ok(ip) = host
            .trim_matches(|c| c == '[' || c == ']')
            .parse::<IpAddr>()
        {
            let blocked = match ip {
                IpAddr::V4(v4) => {
                    v4.is_loopback()
                        || v4.is_private()
                        || v4.is_link_local()
                        || v4.is_unspecified()
                        || v4.is_multicast()
                }
                IpAddr::V6(v6) => v6.is_loopback() || v6.is_unspecified() || v6.is_multicast(),
            };
            if blocked {
                return Err(WebhookError::BlockedUrl {
                    url: trimmed.to_string(),
                    reason:
                        "private, loopback, or link-local IP addresses are blocked by SSRF policy"
                            .into(),
                });
            }
        }
    }

    Ok(ParsedWebhookUrl {
        host,
        port,
        path: path.to_string(),
    })
}

/// Record of a webhook delivery attempt stored on the render job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebhookDeliveryRecord {
    pub url: String,
    pub event: String,
    pub timestamp_secs: u64,
    pub signature: String,
    pub status_code: Option<u16>,
    pub delivered: bool,
    pub error: Option<String>,
}

/// Delivers a JSON webhook payload over HTTP/1.1 with `X-Cut-Signature-256`, `X-Cut-Timestamp`,
/// and `X-Cut-Event` headers.
pub async fn deliver_signed_webhook(
    url: &str,
    event_name: &str,
    secret: &str,
    payload: &serde_json::Value,
    allow_loopback: bool,
) -> WebhookDeliveryRecord {
    let timestamp_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let body = serde_json::to_vec(payload).unwrap_or_default();
    let signature = sign_webhook_payload(secret, timestamp_secs, &body);

    let parsed = match validate_webhook_url(url, allow_loopback) {
        Ok(p) => p,
        Err(err) => {
            return WebhookDeliveryRecord {
                url: url.to_string(),
                event: event_name.to_string(),
                timestamp_secs,
                signature,
                status_code: None,
                delivered: false,
                error: Some(err.to_string()),
            };
        }
    };

    let addr = format!("{}:{}", parsed.host, parsed.port);
    let send_fut = async {
        let mut stream = TcpStream::connect(&addr)
            .await
            .map_err(|e| WebhookError::Transport(format!("Connect to {addr} failed: {e}")))?;
        let head = format!(
            "POST {} HTTP/1.1\r\n\
             Host: {}:{}\r\n\
             Content-Type: application/json\r\n\
             Content-Length: {}\r\n\
             X-Cut-Event: {event_name}\r\n\
             X-Cut-Timestamp: {timestamp_secs}\r\n\
             X-Cut-Signature-256: {signature}\r\n\
             Connection: close\r\n\r\n",
            parsed.path,
            parsed.host,
            parsed.port,
            body.len()
        );
        stream
            .write_all(head.as_bytes())
            .await
            .map_err(|e| WebhookError::Transport(e.to_string()))?;
        stream
            .write_all(&body)
            .await
            .map_err(|e| WebhookError::Transport(e.to_string()))?;
        stream
            .flush()
            .await
            .map_err(|e| WebhookError::Transport(e.to_string()))?;

        let mut resp = Vec::new();
        stream
            .read_to_end(&mut resp)
            .await
            .map_err(|e| WebhookError::Transport(e.to_string()))?;
        let text = String::from_utf8_lossy(&resp);
        let code = text
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|s| s.parse::<u16>().ok());
        Ok::<Option<u16>, WebhookError>(code)
    };

    match timeout(Duration::from_secs(10), send_fut).await {
        Ok(Ok(code)) => {
            let delivered = code.is_some_and(|c| (200..300).contains(&c));
            WebhookDeliveryRecord {
                url: url.to_string(),
                event: event_name.to_string(),
                timestamp_secs,
                signature,
                status_code: code,
                delivered,
                error: if delivered {
                    None
                } else {
                    Some(format!("Non-2xx HTTP status: {code:?}"))
                },
            }
        }
        Ok(Err(err)) => WebhookDeliveryRecord {
            url: url.to_string(),
            event: event_name.to_string(),
            timestamp_secs,
            signature,
            status_code: None,
            delivered: false,
            error: Some(err.to_string()),
        },
        Err(_) => WebhookDeliveryRecord {
            url: url.to_string(),
            event: event_name.to_string(),
            timestamp_secs,
            signature,
            status_code: None,
            delivered: false,
            error: Some("Webhook delivery timed out after 10s".into()),
        },
    }
}
