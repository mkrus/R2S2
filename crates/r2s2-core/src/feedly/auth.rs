use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use chrono::{DateTime, TimeDelta, Utc};
use reqwest::{Client, Url};
use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::model::FeedlyCredentials;

const AUTH_URL: &str = "https://cloud.feedly.com/v3/auth/auth";
const TOKEN_URL: &str = "https://cloud.feedly.com/v3/auth/token";
const PROFILE_URL: &str = "https://cloud.feedly.com/v3/profile";
const CALLBACK_TIMEOUT: Duration = Duration::from_mins(2);

/// Run the browser-based OAuth2 authorization code flow.
///
/// Opens the user's browser to the Feedly authorization page, starts a
/// temporary local HTTP server to receive the redirect, exchanges the
/// authorization code for tokens, and fetches the user's display name.
///
/// Returns `(FeedlyCredentials, display_name)` on success.
///
/// `client_id` and `client_secret` must be obtained by registering an
/// application at <https://feedly.com/v3/auth/app>.
pub async fn oauth_connect(client_id: &str, client_secret: &str) -> Result<(FeedlyCredentials, String)> {
    let http = Client::builder()
        .timeout(Duration::from_secs(30))
        .build()?;

    // Bind on a random available port.
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .context("bind OAuth callback server")?;
    let port = listener.local_addr()?.port();
    let redirect_uri = format!("http://localhost:{port}/cb");

    let auth_url = auth_url(client_id, &redirect_uri)?;
    open::that(auth_url.as_str()).context("open browser for Feedly auth")?;

    let code = tokio::time::timeout(CALLBACK_TIMEOUT, accept_code(listener))
        .await
        .context("OAuth callback timed out after 2 minutes")??;

    let token = exchange_code(&http, client_id, client_secret, &code, &redirect_uri).await?;
    let name = fetch_display_name(&http, &token.access_token).await?;

    let expires_at = expiry(Utc::now(), token.expires_in);

    let creds = FeedlyCredentials {
        access_token: token.access_token,
        refresh_token: token.refresh_token,
        token_expires_at: expires_at,
        feedly_user_id: token.id,
    };

    Ok((creds, name))
}

/// The Feedly page where the user allows R2S2 to read their subscriptions.
fn auth_url(client_id: &str, redirect_uri: &str) -> Result<Url> {
    Ok(Url::parse_with_params(
        AUTH_URL,
        [
            ("response_type", "code"),
            ("client_id", client_id),
            ("redirect_uri", redirect_uri),
            ("scope", "https://cloud.feedly.com/subscriptions"),
        ],
    )?)
}

/// When a token that lives `expires_in` seconds from `now` expires.
/// `None` when the server sends no lifetime, or one too large for a date.
fn expiry(now: DateTime<Utc>, expires_in: Option<i64>) -> Option<DateTime<Utc>> {
    now.checked_add_signed(TimeDelta::try_seconds(expires_in?)?)
}

// ── Callback server ───────────────────────────────────────────────────────────

/// Accept one connection, extract the `code` query param, reply with HTML.
async fn accept_code(listener: TcpListener) -> Result<String> {
    let (mut stream, _) = listener.accept().await?;
    let mut buf = vec![0u8; 4096];
    let n = stream.read(&mut buf).await?;
    let request = String::from_utf8_lossy(&buf[..n]);

    // First request line: "GET /cb?code=XXXX&... HTTP/1.1"
    let code = request
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|path| path.split_once('?').map(|(_, qs)| qs))
        .and_then(|qs| {
            qs.split('&').find_map(|kv| {
                let (k, v) = kv.split_once('=')?;
                (k == "code").then(|| v.to_string())
            })
        })
        .ok_or_else(|| anyhow!("no 'code' parameter in OAuth callback URL"))?;

    let body = "<html><body><h2>R2S2: Feedly connected!</h2>\
                <p>You may close this tab.</p></body></html>";
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body,
    );
    stream.write_all(response.as_bytes()).await.ok();

    Ok(code)
}

// ── Token exchange ────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: String,
    #[serde(default)]
    expires_in: Option<i64>,
    id: String,
}

async fn exchange_code(
    http: &Client,
    client_id: &str,
    client_secret: &str,
    code: &str,
    redirect_uri: &str,
) -> Result<TokenResponse> {
    let resp = http
        .post(TOKEN_URL)
        .form(&[
            ("grant_type", "authorization_code"),
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("code", code),
            ("redirect_uri", redirect_uri),
        ])
        .send()
        .await
        .context("token exchange request")?;

    if !resp.status().is_success() {
        bail!("token exchange failed: HTTP {}", resp.status());
    }

    resp.json::<TokenResponse>().await.context("parse token response")
}

// ── Profile ───────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProfileResponse {
    full_name: Option<String>,
    given_name: Option<String>,
    email: Option<String>,
}

async fn fetch_display_name(http: &Client, access_token: &str) -> Result<String> {
    let resp = http
        .get(PROFILE_URL)
        .bearer_auth(access_token)
        .send()
        .await
        .context("profile request")?;

    if !resp.status().is_success() {
        bail!("profile fetch failed: HTTP {}", resp.status());
    }

    let profile = resp.json::<ProfileResponse>().await.context("parse profile")?;

    Ok(profile
        .full_name
        .or(profile.given_name)
        .or(profile.email)
        .unwrap_or_else(|| "Feedly".to_string()))
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    #[test]
    fn auth_url_encodes_every_parameter() {
        let url = auth_url("id&x=1", "http://localhost:4000/cb").unwrap();
        assert_eq!(url.as_str().split('?').next(), Some(AUTH_URL));
        let pairs: Vec<(String, String)> = url.query_pairs().into_owned().collect();
        let expected = [
            ("response_type", "code"),
            ("client_id", "id&x=1"),
            ("redirect_uri", "http://localhost:4000/cb"),
            ("scope", "https://cloud.feedly.com/subscriptions"),
        ];
        assert_eq!(pairs, expected.map(|(k, v)| (k.to_string(), v.to_string())));
    }

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap()
    }

    #[test]
    fn expiry_adds_the_lifetime() {
        assert_eq!(expiry(now(), Some(3600)), Some(now() + TimeDelta::hours(1)));
        assert_eq!(expiry(now(), None), None);
    }

    #[test]
    fn expiry_out_of_range_is_none() {
        // Too large for a TimeDelta.
        assert_eq!(expiry(now(), Some(i64::MAX)), None);
        // A valid TimeDelta, but too large for a date.
        assert_eq!(expiry(now(), Some(i64::MAX / 1000)), None);
    }
}
