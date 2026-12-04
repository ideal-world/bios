//! One refresh session per interactive login, tied to its existing device slot.
//! Each optimistic transaction holds its own pooled connection from WATCH through EXEC.
use bios_basic::rbum::dto::rbum_filer_dto::RbumBasicFilterReq;
use bios_basic::rbum::serv::rbum_item_serv::RbumItemCrudOperation;
use serde::{Deserialize, Serialize};
use tardis::basic::{dto::TardisContext, error::TardisError, result::TardisResult};
use tardis::cache::{self, aio::MultiplexedConnection, AsyncCommands, Pipeline};
use tardis::{TardisFuns, TardisFunsInst};

use super::{iam_account_serv::IamAccountServ, iam_cert_serv::IamCertServ, iam_key_cache_serv::IamIdentCacheServ, iam_tenant_serv::IamTenantServ};
use crate::basic::dto::{iam_cert_dto::IamLoginRefreshResp, iam_filer_dto::IamAccountFilterReq};
use crate::iam_config::IamConfig;
use crate::iam_constants::{self, IAM_OAUTH2_TOKEN_META_CACHE_KEY_PREFIX};
use crate::iam_enumeration::{IamAccountStatusKind, IamCertTokenKind};

#[derive(Serialize, Deserialize)]
struct Session {
    account: String,
    tenant: String,
    access: String,
    info: String,
    digest: String,
    access_ttl_ms: i64,
    expires_at_ms: i64,
}

fn invalid() -> TardisError {
    TardisError::unauthorized("Invalid or expired login refresh token", "401-iam-login-refresh-invalid")
}

fn contention() -> TardisError {
    TardisError::conflict("Login session changed concurrently, please retry", "409-iam-login-refresh-conflict")
}

// The first 128 bits locate the session. The remaining 128 bits change on each exchange.
fn new_secret(id: &str) -> TardisResult<(String, String)> {
    let secret = format!("{id}{}", TardisFuns::crypto.key.rand_32_hex());
    let digest = TardisFuns::crypto.digest.sha256(secret.as_bytes())?;
    Ok((secret, digest))
}

async fn watch(conn: &mut MultiplexedConnection, keys: &[&str]) -> TardisResult<()> {
    Ok(cache::cmd("WATCH").arg(keys).exec_async(conn).await?)
}

async fn commit(tx: &Pipeline, conn: &mut MultiplexedConnection) -> TardisResult<bool> {
    Ok(tx.query_async::<Option<()>>(conn).await?.is_some())
}

fn set_until(tx: &mut Pipeline, key: &str, value: &str, deadline_ms: i64) {
    tx.set(key, value).ignore().cmd("PEXPIREAT").arg(key).arg(deadline_ms).ignore();
}

impl Session {
    fn publish(&self, tx: &mut Pipeline, key: &str, config: &IamConfig) -> TardisResult<()> {
        set_until(tx, key, &TardisFuns::json.obj_to_string(self)?, self.expires_at_ms);
        // A logout or eviction racing with rotation can still find this login by its old access token.
        set_until(tx, &format!("{}{}", config.cache_key_login_access_, self.access), key, self.expires_at_ms);
        Ok(())
    }

    fn remove(&self, tx: &mut Pipeline, key: &str, config: &IamConfig) {
        tx.del(key)
            .ignore()
            .del(format!("{}{}", config.cache_key_login_access_, self.access))
            .ignore()
            .del(format!("{}{}", config.cache_key_token_info_, self.access))
            .ignore()
            .hdel(format!("{}{}", config.cache_key_account_rel_, self.account), &self.access)
            .ignore();
    }
}

pub(crate) async fn issue(access: &str, account: &str, tenant: &str, kind: &IamCertTokenKind, funs: &TardisFunsInst) -> TardisResult<Option<String>> {
    let config = funs.conf::<IamConfig>();
    if !config.login_refresh_token_enabled
        || !matches!(
            kind,
            IamCertTokenKind::TokenDefault | IamCertTokenKind::TokenPc | IamCertTokenKind::TokenPhone | IamCertTokenKind::TokenPad
        )
    {
        return Ok(None);
    }
    if config.login_refresh_token_ttl_sec == 0 {
        return Err(TardisError::internal_error("Login refresh lifetime must be positive", "500-iam-login-refresh-config"));
    }
    let access_key = format!("{}{access}", config.cache_key_token_info_);
    let slots = format!("{}{account}", config.cache_key_account_rel_);
    let id = TardisFuns::crypto.key.rand_32_hex();
    let session_key = format!("{}{id}", config.cache_key_login_session_);
    let (secret, digest) = new_secret(&id)?;
    for _ in 0..config.login_refresh_max_attempts.get() {
        let mut conn = funs.cache().cmd().await?;
        watch(&mut conn, &[&access_key, &slots]).await?;
        let (info, ttl, has_slot, (seconds, micros)): (Option<String>, i64, bool, (i64, i64)) =
            cache::pipe().get(&access_key).pttl(&access_key).hexists(&slots, access).cmd("TIME").query_async(&mut conn).await?;
        if !has_slot || (ttl <= 0 && ttl != -1) {
            return Err(invalid());
        }
        let session = Session {
            account: account.into(),
            tenant: tenant.into(),
            access: access.into(),
            info: info.ok_or_else(invalid)?,
            digest: digest.clone(),
            access_ttl_ms: ttl,
            expires_at_ms: seconds * 1000 + micros / 1000 + i64::from(config.login_refresh_token_ttl_sec) * 1000,
        };
        let mut tx = cache::pipe();
        session.publish(tx.atomic(), &session_key, &config)?;
        if commit(&tx, &mut conn).await? {
            return Ok(Some(secret));
        }
    }
    Err(contention())
}

async fn validate_account(session: &Session, context_data: &str, funs: &TardisFunsInst) -> TardisResult<()> {
    let ctx: TardisContext = TardisFuns::json.str_to_obj(context_data)?;
    if ctx.owner != session.account || ctx.own_paths != session.tenant {
        return Err(invalid());
    }
    if !ctx.own_paths.is_empty() && IamTenantServ::is_disabled(&ctx.own_paths, funs).await? {
        return Err(invalid());
    }
    let account = IamAccountServ::get_item(
        &ctx.owner,
        &IamAccountFilterReq {
            basic: RbumBasicFilterReq {
                own_paths: Some(String::new()),
                with_sub_own_paths: true,
                ..Default::default()
            },
            ..Default::default()
        },
        funs,
        &ctx,
    )
    .await?;
    if account.status != IamAccountStatusKind::Active || !IamCertServ::is_account_enabled_and_unlocked(account.disabled, &account.lock_status) {
        return Err(invalid());
    }
    Ok(())
}

pub(crate) async fn exchange(secret: &str, funs: &TardisFunsInst) -> TardisResult<IamLoginRefreshResp> {
    let config = funs.conf::<IamConfig>();
    if !config.login_refresh_token_enabled || secret.len() != 64 || !secret.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(invalid());
    }
    let digest = TardisFuns::crypto.digest.sha256(secret.as_bytes())?;
    let id = &secret[..32];
    let key = format!("{}{id}", config.cache_key_login_session_);
    for _ in 0..config.login_refresh_max_attempts.get() {
        let encoded = funs.cache().get(&key).await?.ok_or_else(invalid)?;
        let mut session: Session = TardisFuns::json.str_to_obj(&encoded)?;
        if session.digest != digest {
            return Err(invalid());
        }
        let slots = format!("{}{}", config.cache_key_account_rel_, session.account);
        let context_key = format!("{}{}", config.cache_key_account_info_, session.account);
        let context_field = match iam_constants::parse_token_info(&session.info).tenant_id {
            Some(tenant) if tenant == session.tenant => iam_constants::account_tenant_context_field(tenant),
            Some(_) => return Err(invalid()),
            None => String::new(),
        };
        // Perform DB checks outside the watched connection, then compare both snapshots.
        let context_data = funs.cache().hget(&context_key, &context_field).await?.ok_or_else(invalid)?;
        validate_account(&session, &context_data, funs).await?;
        let mut conn = funs.cache().cmd().await?;
        watch(&mut conn, &[&key, &slots, &context_key]).await?;
        let (current, slot, context): (Option<String>, Option<String>, Option<String>) =
            cache::pipe().get(&key).hget(&slots, &session.access).hget(&context_key, &context_field).query_async(&mut conn).await?;
        if current.as_deref() != Some(&encoded) || context.as_deref() != Some(&context_data) {
            continue;
        }
        let slot = slot.ok_or_else(invalid)?;
        let token = TardisFuns::crypto.key.generate_token()?;
        let (refresh_token, new_digest) = new_secret(id)?;
        let mut tx = cache::pipe();
        tx.atomic();
        tx.del(format!("{}{}", config.cache_key_token_info_, session.access)).ignore().hdel(&slots, &session.access).ignore();
        session.access.clone_from(&token);
        session.digest = new_digest;
        let new_access_key = format!("{}{token}", config.cache_key_token_info_);
        if session.access_ttl_ms > 0 {
            tx.pset_ex(new_access_key, &session.info, session.access_ttl_ms as u64).ignore();
        } else {
            tx.set(new_access_key, &session.info).ignore();
        }
        tx.hset(&slots, &token, slot).ignore();
        session.publish(&mut tx, &key, &config)?;
        if commit(&tx, &mut conn).await? {
            return Ok(IamLoginRefreshResp { token, refresh_token });
        }
    }
    Err(contention())
}

pub(crate) async fn switch_tenant(access: &str, tenant: &str, funs: &TardisFunsInst) -> TardisResult<()> {
    let config = funs.conf::<IamConfig>();
    let index = format!("{}{access}", config.cache_key_login_access_);
    let access_key = format!("{}{access}", config.cache_key_token_info_);
    for _ in 0..config.login_refresh_max_attempts.get() {
        let mut conn = funs.cache().cmd().await?;
        if config.login_refresh_token_enabled {
            watch(&mut conn, &[&index, &access_key]).await?;
        } else {
            watch(&mut conn, &[&access_key]).await?;
        }
        let ((seconds, micros), info, ttl): ((i64, i64), Option<String>, i64) = cache::pipe().cmd("TIME").get(&access_key).pttl(&access_key).query_async(&mut conn).await?;
        let info = info.ok_or_else(invalid)?;
        if ttl <= 0 && ttl != -1 {
            return Err(invalid());
        }
        let parts = iam_constants::parse_token_info(&info);
        let new_info = iam_constants::build_token_info(parts.token_kind, parts.account_id, parts.renewal_expire_sec, Some(tenant));
        let mut tx = cache::pipe();
        tx.atomic().set(&access_key, &new_info).ignore();
        if ttl > 0 {
            tx.cmd("PEXPIREAT").arg(&access_key).arg(seconds * 1000 + micros / 1000 + ttl).ignore();
        }
        if config.login_refresh_token_enabled {
            if let Some(key) = conn.get::<_, Option<String>>(&index).await? {
                watch(&mut conn, &[&key]).await?;
                if let Some(encoded) = conn.get::<_, Option<String>>(&key).await? {
                    let mut session: Session = TardisFuns::json.str_to_obj(&encoded)?;
                    if session.access != access {
                        return Err(invalid());
                    }
                    session.info = new_info;
                    session.tenant = tenant.into();
                    set_until(&mut tx, &key, &TardisFuns::json.obj_to_string(&session)?, session.expires_at_ms);
                }
            }
        }
        if commit(&tx, &mut conn).await? {
            return Ok(());
        }
    }
    Err(contention())
}

pub(crate) async fn revoke(access: &str, funs: &TardisFunsInst) -> TardisResult<Option<String>> {
    let config = funs.conf::<IamConfig>();
    let access_key = format!("{}{access}", config.cache_key_token_info_);
    if !config.login_refresh_token_enabled {
        let info = funs.cache().get(&access_key).await?;
        if let Some(token_info) = &info {
            let account = token_info.split(',').nth(1).unwrap_or("");
            funs.cache().del(&access_key).await?;
            funs.cache().del(&format!("{IAM_OAUTH2_TOKEN_META_CACHE_KEY_PREFIX}{access}")).await?;
            IamIdentCacheServ::delete_double_auth(account, funs).await?;
            funs.cache().hdel(&format!("{}{account}", config.cache_key_account_rel_), access).await?;
        } else {
            funs.cache().del(&format!("{IAM_OAUTH2_TOKEN_META_CACHE_KEY_PREFIX}{access}")).await?;
        }
        return Ok(info);
    }
    let index = format!("{}{access}", config.cache_key_login_access_);
    for _ in 0..config.login_refresh_max_attempts.get() {
        let mut conn = funs.cache().cmd().await?;
        watch(&mut conn, &[&index, &access_key]).await?;
        let (family, mut info): (Option<String>, Option<String>) = cache::pipe().get(&index).get(&access_key).query_async(&mut conn).await?;
        let mut tx = cache::pipe();
        tx.atomic().del(&access_key).ignore().del(&index).ignore().del(format!("{IAM_OAUTH2_TOKEN_META_CACHE_KEY_PREFIX}{access}")).ignore();
        if let Some(key) = family {
            watch(&mut conn, &[&key]).await?;
            if let Some(encoded) = conn.get::<_, Option<String>>(&key).await? {
                let session: Session = TardisFuns::json.str_to_obj(&encoded)?;
                session.remove(&mut tx, &key, &config);
                info = Some(session.info);
            }
        }
        if let Some(account) = info.as_deref().and_then(|value| value.split(',').nth(1)) {
            tx.hdel(format!("{}{account}", config.cache_key_account_rel_), access).ignore();
        }
        if commit(&tx, &mut conn).await? {
            drop(conn);
            if let Some(token_info) = &info {
                let account = token_info.split(',').nth(1).unwrap_or("");
                IamIdentCacheServ::delete_double_auth(account, funs).await?;
            }
            return Ok(info);
        }
    }
    Err(contention())
}

pub(crate) async fn tenant_for_access(access: &str, funs: &TardisFunsInst) -> TardisResult<Option<String>> {
    let config = funs.conf::<IamConfig>();
    if !config.login_refresh_token_enabled {
        return Ok(None);
    }
    let index = format!("{}{access}", config.cache_key_login_access_);
    let Some(key) = funs.cache().get(&index).await? else { return Ok(None) };
    let Some(encoded) = funs.cache().get(&key).await? else { return Ok(None) };
    let session: Session = TardisFuns::json.str_to_obj(&encoded)?;
    Ok(Some(session.tenant))
}

pub(crate) async fn revoke_account(account: &str, funs: &TardisFunsInst) -> TardisResult<()> {
    let config = funs.conf::<IamConfig>();
    if !config.login_refresh_token_enabled {
        let tokens = funs.cache().hgetall(format!("{}{}", config.cache_key_account_rel_, account).as_str()).await?;
        for (token, _) in tokens.iter() {
            funs.cache().del(format!("{}{}", config.cache_key_token_info_, token).as_str()).await?;
            funs.cache().del(format!("{}{}", IAM_OAUTH2_TOKEN_META_CACHE_KEY_PREFIX, token).as_str()).await?;
        }
        funs.cache().del(format!("{}{}", config.cache_key_account_rel_, account).as_str()).await?;
        funs.cache().del(format!("{}{}", config.cache_key_account_info_, account).as_str()).await?;
        return Ok(());
    }
    let slots = format!("{}{account}", config.cache_key_account_rel_);
    for _ in 0..config.login_refresh_max_attempts.get() {
        let mut conn = funs.cache().cmd().await?;
        watch(&mut conn, &[&slots]).await?;
        let tokens: Vec<String> = conn.hkeys(&slots).await?;
        let mut tx = cache::pipe();
        tx.atomic().del(&slots).ignore().del(format!("{}{account}", config.cache_key_account_info_)).ignore();
        if !tokens.is_empty() {
            let indexes: Vec<String> = tokens.iter().map(|token| format!("{}{token}", config.cache_key_login_access_)).collect();
            cache::cmd("WATCH").arg(&indexes).exec_async(&mut conn).await?;
            let families: Vec<Option<String>> = conn.mget(&indexes).await?;
            for key in families.into_iter().flatten() {
                tx.del(key).ignore();
            }
            tx.del(indexes).ignore();
            for token in tokens {
                tx.del(format!("{}{token}", config.cache_key_token_info_)).ignore().del(format!("{IAM_OAUTH2_TOKEN_META_CACHE_KEY_PREFIX}{token}")).ignore();
            }
        }
        if commit(&tx, &mut conn).await? {
            return Ok(());
        }
    }
    Err(contention())
}
