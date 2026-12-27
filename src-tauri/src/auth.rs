use axum::{extract::{Query, State}, http::StatusCode, response::{Html, IntoResponse}, routing::get, Router};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chacha20poly1305::{aead::{Aead, KeyInit}, XChaCha20Poly1305, XNonce};
use jsonwebtoken::{decode, decode_header, jwk::JwkSet, Algorithm, DecodingKey, Validation};
use rand::{rngs::OsRng, RngCore};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, io::Write, path::PathBuf, sync::Arc, time::{Duration, SystemTime, UNIX_EPOCH}};
use tokio::{net::TcpListener, sync::{oneshot, Mutex}};
use url::Url;

const ISSUER: &str = "https://auth.openai.com";
const RESOURCE: &str = "https://api.openai.com/v1";
const AUTHORIZE: &str = "https://auth.openai.com/api/accounts/authorize";
const TOKEN: &str = "https://auth.openai.com/api/accounts/oauth/token";
const DISCOVERY: &str = "https://auth.openai.com/.well-known/openid-configuration";
const SCOPES: &str = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
const PLAN_SCOPE: &str = "chatgpt.tokens.use.direct";
pub type Result<T> = std::result::Result<T, String>;

pub fn random_string(n: usize) -> String {
    let mut bytes = vec![0; n];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}
pub fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() }

#[derive(Clone, Serialize, Deserialize)]
pub struct Session {
    pub client_id: String,
    pub subject: String,
    pub email: String,
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub id_token: Option<String>,
    pub scope: String,
    pub expires_at: u64,
}
impl Session {
    pub fn authorized(&self) -> bool {
        !self.access_token.is_empty() && self.scope.split_whitespace().any(|s| s == PLAN_SCOPE)
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Saved {
    pub host_id: String,
    pub local_key: String,
    pub session: Option<Session>,
}
impl Saved {
    fn new() -> Self {
        Self { host_id: format!("urn:uuid:{}", uuid::Uuid::new_v4()), local_key: format!("pb_{}", random_string(32)), session: None }
    }
}

pub struct Vault {
    path: PathBuf,
    cipher: XChaCha20Poly1305,
}
impl Vault {
    pub fn open(dir: PathBuf) -> Result<(Self, Saved)> {
        std::fs::create_dir_all(&dir).map_err(|_| "Cannot create app data directory.")?;
        #[cfg(unix)] {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).map_err(|_| "Cannot protect app data directory.")?;
        }
        let path = dir.join("session.enc");
        let entry = keyring::Entry::new("com.ashalogic.planbridge", "vault-v1").map_err(|_| "OS credential vault is unavailable.")?;
        let key = match entry.get_password() {
            Ok(value) => URL_SAFE_NO_PAD.decode(value).map_err(|_| "Credential vault key is invalid.")?,
            Err(keyring::Error::NoEntry) if !path.exists() => {
                let mut key = vec![0; 32]; OsRng.fill_bytes(&mut key);
                entry.set_password(&URL_SAFE_NO_PAD.encode(&key)).map_err(|_| "Could not save encryption key in the OS credential vault.")?;
                key
            }
            Err(_) => return Err("Cannot unlock OS credential vault. Check Keychain or Secret Service.".into()),
        };
        let cipher = XChaCha20Poly1305::new_from_slice(&key).map_err(|_| "Credential vault key is invalid.")?;
        let vault = Self { path, cipher };
        let saved = if vault.path.exists() {
            let bytes = std::fs::read(&vault.path).map_err(|_| "Cannot read encrypted session.")?;
            if bytes.len() < 24 { return Err("Encrypted session is damaged.".into()); }
            let clear = vault.cipher.decrypt(XNonce::from_slice(&bytes[..24]), &bytes[24..]).map_err(|_| "Encrypted session cannot be unlocked.")?;
            serde_json::from_slice(&clear).map_err(|_| "Encrypted session is invalid.")?
        } else {
            let initial = Saved::new();
            vault.save(&initial)?;
            initial
        };
        Ok((vault, saved))
    }
    pub fn save(&self, saved: &Saved) -> Result<()> {
        let clear = serde_json::to_vec(saved).map_err(|_| "Cannot encode session.")?;
        let mut nonce = [0u8; 24]; OsRng.fill_bytes(&mut nonce);
        let encrypted = self.cipher.encrypt(XNonce::from_slice(&nonce), clear.as_ref()).map_err(|_| "Cannot encrypt session.")?;
        let mut temp = tempfile::NamedTempFile::new_in(self.path.parent().ok_or("Missing vault directory.")?).map_err(|_| "Cannot create protected session file.")?;
        temp.write_all(&nonce).and_then(|_| temp.write_all(&encrypted)).and_then(|_| temp.as_file().sync_all()).map_err(|_| "Cannot save protected session.")?;
        temp.persist(&self.path).map_err(|_| "Cannot atomically replace protected session.")?;
        Ok(())
    }
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    refresh_token: Option<String>,
    id_token: Option<String>,
    expires_in: u64,
    scope: Option<String>,
}
#[derive(Deserialize)]
struct Discovery { issuer: String, jwks_uri: String, revocation_endpoint: String }
#[derive(Deserialize)]
struct Identity { sub: String, email: Option<String>, nonce: String, iat: u64 }

async fn discovery(client: &Client) -> Result<Discovery> {
    let data: Discovery = client.get(DISCOVERY).send().await.map_err(|_| "OpenAI discovery unavailable.")?.error_for_status().map_err(|_| "OpenAI discovery refused.")?.json().await.map_err(|_| "Invalid OpenAI discovery document.")?;
    if data.issuer != ISSUER { return Err("Invalid OpenAI issuer.".into()); }
    for endpoint in [&data.jwks_uri, &data.revocation_endpoint] {
        let url = Url::parse(endpoint).map_err(|_| "Invalid OpenAI metadata URL.")?;
        if url.scheme() != "https" || url.host_str() != Some("auth.openai.com") || !url.username().is_empty() || url.password().is_some() { return Err("Untrusted OpenAI metadata URL.".into()); }
    }
    Ok(data)
}
async fn identity(client: &Client, token: &str, client_id: &str, nonce: &str) -> Result<Identity> {
    let metadata = discovery(client).await?;
    let header = decode_header(token).map_err(|_| "Invalid identity token.")?;
    if !matches!(header.alg, Algorithm::RS256 | Algorithm::ES256) { return Err("Unsupported identity signature.".into()); }
    let kid = header.kid.ok_or("Missing identity key identifier.")?;
    let keys: JwkSet = client.get(metadata.jwks_uri).send().await.map_err(|_| "Unable to load OpenAI identity keys.")?.error_for_status().map_err(|_| "OpenAI identity keys unavailable.")?.json().await.map_err(|_| "Invalid identity keys.")?;
    let jwk = keys.find(&kid).ok_or("OpenAI identity key not found.")?;
    let key = DecodingKey::from_jwk(jwk).map_err(|_| "Invalid OpenAI identity key.")?;
    let mut validation = Validation::new(header.alg);
    validation.set_issuer(&[ISSUER]); validation.set_audience(&[client_id]);
    validation.set_required_spec_claims(&["exp", "iss", "aud", "sub", "iat"]);
    validation.leeway = 5;
    let claims = decode::<Identity>(token, &key, &validation).map_err(|_| "OpenAI identity could not be verified.")?.claims;
    if claims.nonce != nonce || claims.iat > now() + 5 || claims.sub.is_empty() { return Err("OpenAI identity verification failed.".into()); }
    Ok(claims)
}

#[derive(Clone)]
struct Callback {
    expected_state: String,
    sender: Arc<Mutex<Option<oneshot::Sender<Result<(String, Option<String>)>>>>>,
}
async fn callback(State(state): State<Callback>, Query(query): Query<HashMap<String,String>>) -> impl IntoResponse {
    if query.get("state") != Some(&state.expected_state) {
        return (StatusCode::BAD_REQUEST, Html("Invalid authorization attempt. Return to PlanBridge."));
    }
    let mut sender = state.sender.lock().await;
    let Some(sender) = sender.take() else { return (StatusCode::GONE, Html("This authorization attempt has ended. Return to PlanBridge.")); };
    let result = if query.contains_key("error") { Err("ChatGPT authorization was declined.".into()) }
        else { query.get("code").filter(|c| !c.is_empty()).map(|c| (c.clone(), query.get("client_id").cloned())).ok_or_else(|| "Missing authorization code.".into()) };
    let _ = sender.send(result);
    (StatusCode::OK, Html("You can return to PlanBridge. This window can be closed."))
}

pub async fn sign_in(client: &Client, saved: &Saved) -> Result<Session> {
    let listener = TcpListener::bind("127.0.0.1:0").await.map_err(|_| "Cannot open local authorization callback.")?;
    let addr = listener.local_addr().map_err(|_| "Cannot read callback address.")?;
    let redirect = format!("http://127.0.0.1:{}/auth/callback", addr.port());
    let state = random_string(32);
    let nonce = random_string(32);
    let verifier = random_string(32);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let (tx, rx) = oneshot::channel();
    let router = Router::new().route("/auth/callback", get(callback)).with_state(Callback { expected_state: state.clone(), sender: Arc::new(Mutex::new(Some(tx))) });
    let server = tokio::spawn(async move { let _ = axum::serve(listener, router).await; });
    let existing = saved.session.as_ref();
    let client_id = existing.map(|s| s.client_id.as_str()).unwrap_or("dynamic_agent_client");
    let mut url = Url::parse(AUTHORIZE).map_err(|_| "Invalid authorization endpoint.")?;
    {
        let mut q = url.query_pairs_mut();
        q.append_pair("client_id", client_id).append_pair("ext_agent_host_id", &saved.host_id)
            .append_pair("response_type", "code").append_pair("redirect_uri", &redirect)
            .append_pair("scope", SCOPES).append_pair("resource", RESOURCE).append_pair("state", &state)
            .append_pair("nonce", &nonce).append_pair("code_challenge", &challenge).append_pair("code_challenge_method", "S256");
        if existing.is_none() { q.append_pair("agent_name_hint", "PlanBridge"); }
        if let Some(s) = existing {
            if let Some(hint) = &s.id_token { q.append_pair("id_token_hint", hint); }
            if !s.authorized() { q.append_pair("prompt", "consent"); }
        }
    }
    if webbrowser::open(url.as_str()).is_err() { server.abort(); return Err("Unable to open the system browser.".into()); }
    let callback = tokio::time::timeout(Duration::from_secs(300), rx).await;
    server.abort();
    let (code, returned_id) = callback.map_err(|_| "Sign-in timed out. Try again.")?.map_err(|_| "Sign-in callback closed.")??;
    let issued = match (existing, returned_id) {
        (None, Some(id)) if !id.is_empty() && id != "dynamic_agent_client" => id,
        (Some(s), Some(id)) if id == s.client_id => id,
        (Some(s), None) => s.client_id.clone(),
        _ => return Err("OpenAI registration did not return the expected client ID.".into()),
    };
    let tokens: Tokens = client.post(TOKEN).form(&[("grant_type","authorization_code"),("client_id",&issued),("code",&code),("code_verifier",&verifier),("redirect_uri",&redirect),("resource",RESOURCE)])
        .send().await.map_err(|_| "OpenAI token exchange unavailable.")?.error_for_status().map_err(|_| "OpenAI token exchange rejected.")?.json().await.map_err(|_| "Invalid token response.")?;
    let jwt = tokens.id_token.as_deref().ok_or("No validated identity token was returned.")?;
    let user = identity(client, jwt, &issued, &nonce).await?;
    if let Some(s) = existing { if s.subject != user.sub { return Err("Sign-in belongs to a different registration.".into()); } }
    let scope = tokens.scope.unwrap_or_default();
    Ok(Session { client_id: issued, subject: user.sub, email: user.email.unwrap_or_else(|| "ChatGPT account".into()), access_token: tokens.access_token, refresh_token: tokens.refresh_token, id_token: tokens.id_token, scope, expires_at: now() + tokens.expires_in })
}

pub async fn refresh(client: &Client, session: &Session) -> Result<Session> {
    let refresh_token = session.refresh_token.as_deref().ok_or("Sign in again to renew access.")?;
    let response = client.post(TOKEN).form(&[("grant_type","refresh_token"),("client_id",&session.client_id),("refresh_token",refresh_token),("resource",RESOURCE)]).send().await.map_err(|_| "Could not renew ChatGPT access.")?;
    if response.status().is_client_error() { return Err("ChatGPT access was revoked or expired. Sign out and sign in again.".into()); }
    let tokens: Tokens = response.error_for_status().map_err(|_| "OpenAI renewal service unavailable.")?.json().await.map_err(|_| "Invalid token renewal.")?;
    let mut next = session.clone();
    next.access_token = tokens.access_token;
    next.refresh_token = Some(tokens.refresh_token.ok_or("Missing replacement refresh token.")?);
    next.scope = tokens.scope.unwrap_or_else(|| session.scope.clone());
    next.expires_at = now() + tokens.expires_in;
    Ok(next)
}
pub async fn revoke(client: &Client, session: &Session) -> Result<()> {
    let Some(token) = session.refresh_token.as_deref() else { return Ok(()); };
    let metadata = discovery(client).await?;
    client.post(metadata.revocation_endpoint).form(&[("token",token),("token_type_hint","refresh_token"),("client_id",&session.client_id)]).send().await.map_err(|_| "Remote sign-out could not be confirmed.")?.error_for_status().map_err(|_| "Remote sign-out could not be confirmed.")?;
    Ok(())
}
