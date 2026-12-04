use bios_auth::{
    dto::auth_kernel_dto::AuthReq,
    serv::{auth_kernel_serv, auth_res_serv},
};
use bios_basic::test::init_test_container::postgres_custom;
use bios_iam::basic::dto::iam_cert_dto::IamContextFetchReq;
use bios_iam::basic::serv::iam_key_cache_serv::IamIdentCacheServ;
use bios_iam::console_passport::api::iam_cp_cert_api::IamCpCertApi;
use bios_iam::{iam_config::IamConfig, iam_constants};
use tardis::basic::result::TardisResult;
use tardis::serde_json::{json, Value};
use tardis::test::test_container::TardisTestContainer;
use tardis::testcontainers::{
    core::{IntoContainerPort, WaitFor},
    runners::AsyncRunner,
    GenericImage, ImageExt,
};
use tardis::web::poem::{http::Method, Body, Endpoint, EndpointExt, Request, Route};
use tardis::web::poem_openapi::OpenApiService;
use tardis::web::uniform_error_mw::UniformError;
use tardis::{tokio, TardisFuns};

async fn request(method: Method, path: &str, body: &Value) -> TardisResult<Value> {
    let app = Route::new().nest("/iam", OpenApiService::new(IamCpCertApi, "login", "1")).with(UniformError);
    let request = Request::builder().method(method).uri(path.parse().unwrap()).header("Content-Type", "application/json").body(Body::from_json(body).unwrap());
    Ok(app.get_response(request).await.into_body().into_json().await.unwrap())
}

async fn enable(enabled: bool) -> TardisResult<()> {
    let mut config = TardisFuns::clone_config();
    config.cs.get_mut("iam").unwrap()["login_refresh_token_enabled"] = json!(enabled);
    TardisFuns::hot_reload(config).await
}

async fn refresh(secret: &Value) -> TardisResult<Value> {
    request(Method::POST, "/iam/cp/token/refresh", &json!({"refresh_token": secret})).await
}

async fn rebind_expiry_checks() -> TardisResult<()> {
    let funs = iam_constants::get_tardis_inst();
    let config = funs.conf::<IamConfig>();
    let key = format!("{}rebind-expiring", config.cache_key_token_info_);
    let _: () = tardis::cache::cmd("SET").arg(&key).arg("TokenDefault,account").arg("PX").arg(900).query_async(&mut funs.cache().cmd().await?).await?;
    IamIdentCacheServ::rebind_token_tenant("rebind-expiring", "tenant", &funs).await?;
    let ttl: i64 = tardis::cache::cmd("PTTL").arg(&key).query_async(&mut funs.cache().cmd().await?).await?;
    assert!(ttl > 0 && ttl <= 900);
    assert_eq!(funs.cache().get(&key).await?.as_deref(), Some("TokenDefault,account,,tenant"));
    funs.cache().del(&key).await?;
    assert!(IamIdentCacheServ::rebind_token_tenant("rebind-expiring", "tenant", &funs).await.is_err());
    assert!(!funs.cache().exists(&key).await?);

    funs.cache().set(&key, "TokenDefault,account").await?;
    IamIdentCacheServ::rebind_token_tenant("rebind-expiring", "tenant", &funs).await?;
    let ttl: i64 = tardis::cache::cmd("PTTL").arg(&key).query_async(&mut funs.cache().cmd().await?).await?;
    assert_eq!(ttl, -1);
    funs.cache().del(&key).await?;
    Ok(())
}

async fn legacy_lifecycle(legacy: &Value, credentials: &Value) -> TardisResult<()> {
    let funs = iam_constants::get_tardis_inst();
    let config = funs.conf::<IamConfig>();
    let legacy_token = legacy["data"]["token"].as_str().unwrap();
    let account = legacy["data"]["account_id"].as_str().unwrap();
    let legacy_index = format!("{}{legacy_token}", config.cache_key_login_access_);
    funs.cache().hset(&legacy_index, "sentinel", "untouched").await?;
    let legacy_context = IamIdentCacheServ::get_context(
        &IamContextFetchReq {
            token: legacy_token.into(),
            app_id: None,
        },
        &funs,
    )
    .await?;
    let app = Route::new().nest("/iam", OpenApiService::new(IamCpCertApi, "login", "1")).with(UniformError);
    let switch = Request::builder()
        .method(Method::PUT)
        .uri("/iam/cp/token/switch".parse().unwrap())
        .header("Content-Type", "application/json")
        .header("Tardis-Context", TardisFuns::crypto.base64.encode(TardisFuns::json.obj_to_string(&legacy_context)?))
        .body(Body::from_json(&json!({"token": legacy_token})).unwrap());
    let switched: Value = Box::pin(app.get_response(switch)).await.into_body().into_json().await.unwrap();
    assert_eq!(switched["code"], "200");
    assert_eq!(switched["data"]["token"], legacy_token);
    assert_eq!(funs.cache().hget(&legacy_index, "sentinel").await?.as_deref(), Some("untouched"));
    let double_auth_key = format!("{}{account}", config.cache_key_double_auth_info);
    let metadata_key = format!("{}{legacy_token}", iam_constants::IAM_OAUTH2_TOKEN_META_CACHE_KEY_PREFIX);
    IamIdentCacheServ::add_double_auth(account, &funs).await?;
    funs.cache().set(&metadata_key, "metadata").await?;
    IamIdentCacheServ::delete_token_by_token(legacy_token, None, &funs).await?;
    assert!(funs.cache().get(&format!("{}{legacy_token}", config.cache_key_token_info_)).await?.is_none());
    assert!(funs.cache().hget(&format!("{}{account}", config.cache_key_account_rel_), legacy_token).await?.is_none());
    assert!(!funs.cache().exists(&double_auth_key).await?);
    assert!(!funs.cache().exists(&metadata_key).await?);
    assert_eq!(funs.cache().hget(&legacy_index, "sentinel").await?.as_deref(), Some("untouched"));
    funs.cache().set(&metadata_key, "metadata").await?;
    IamIdentCacheServ::delete_token_by_token(legacy_token, None, &funs).await?;
    assert!(!funs.cache().exists(&metadata_key).await?);

    let legacy_account = request(Method::PUT, "/iam/cp/login/userpwd", credentials).await?["data"].clone();
    let account_token = legacy_account["token"].as_str().unwrap();
    let account_index = format!("{}{account_token}", config.cache_key_login_access_);
    funs.cache().hset(&account_index, "sentinel", "untouched").await?;
    IamIdentCacheServ::delete_tokens_and_contexts_by_account_id(account, None, &funs).await?;
    assert!(funs.cache().get(&format!("{}{account_token}", config.cache_key_token_info_)).await?.is_none());
    assert!(!funs.cache().exists(&format!("{}{account}", config.cache_key_account_rel_)).await?);
    assert!(!funs.cache().exists(&format!("{}{account}", config.cache_key_account_info_)).await?);
    assert_eq!(funs.cache().hget(&account_index, "sentinel").await?.as_deref(), Some("untouched"));
    Ok(())
}

#[tokio::test]
#[ignore = "requires Docker for isolated PostgreSQL, Redis and RabbitMQ"]
async fn passport_refresh_lifecycle() -> TardisResult<()> {
    Box::pin(lifecycle()).await
}

async fn lifecycle() -> TardisResult<()> {
    let redis = GenericImage::new("redis", "5.0")
        .with_exposed_port(6379.tcp())
        .with_wait_for(WaitFor::message_on_stdout("Ready to accept connections"))
        .with_cmd([
            "redis-server",
            "--rename-command",
            "EVAL",
            "",
            "--rename-command",
            "EVALSHA",
            "",
            "--rename-command",
            "SCRIPT",
            "",
        ])
        .start()
        .await?;
    let db = postgres_custom(None).await?;
    let mq = TardisTestContainer::rabbit_custom().await?;
    let cache_port = redis.get_host_port_ipv4(6379).await?;
    let db_port = db.get_host_port_ipv4(5432).await?;
    let mq_port = mq.get_host_port_ipv4(5672).await?;
    std::env::set_var("TARDIS_FW.CACHE.URL", format!("redis://127.0.0.1:{cache_port}/0"));
    std::env::set_var("TARDIS_FW.DB.URL", format!("postgres://postgres:123456@127.0.0.1:{db_port}/test"));
    std::env::set_var("TARDIS_FW.MQ.URL", format!("amqp://guest:guest@127.0.0.1:{mq_port}/%2f"));
    TardisFuns::init(Some("tests/config")).await?;
    let commands: Vec<Option<String>> =
        tardis::cache::cmd("COMMAND").arg("INFO").arg(&["EVAL", "EVALSHA", "SCRIPT"]).query_async(&mut iam_constants::get_tardis_inst().cache().cmd().await?).await?;
    assert_eq!(commands, [None, None, None]);
    let (ak, sk) = Box::pin(bios_iam::iam_initializer::init_db(iam_constants::get_tardis_inst())).await?.unwrap();
    let credentials = json!({"ak":ak, "sk":sk});
    let login = || request(Method::PUT, "/iam/cp/login/userpwd", &credentials);
    let legacy = login().await?;
    assert_eq!(legacy["code"], "200");
    assert!(legacy["data"].get("refresh_token").is_none());
    Box::pin(legacy_lifecycle(&legacy, &credentials)).await?;
    Box::pin(rebind_expiry_checks()).await?;
    let funs = iam_constants::get_tardis_inst();
    enable(true).await?;
    let mut custom_prefixes = TardisFuns::clone_config();
    custom_prefixes.cs.get_mut("iam").unwrap()["cache_key_login_session_"] = json!("test:login:session:");
    custom_prefixes.cs.get_mut("iam").unwrap()["cache_key_login_access_"] = json!("test:login:access:");
    TardisFuns::hot_reload(custom_prefixes).await?;
    let config = funs.conf::<IamConfig>();
    let login_data = login().await?["data"].clone();
    let token = login_data["token"].as_str().unwrap();
    let secret = &login_data["refresh_token"];
    let session_key = format!("{}{}", config.cache_key_login_session_, &secret.as_str().unwrap()[..32]);
    let access_index = format!("{}{token}", config.cache_key_login_access_);
    assert_eq!(funs.cache().get(&access_index).await?.as_deref(), Some(session_key.as_str()));
    assert!(funs.cache().get(&session_key).await?.is_some());
    IamIdentCacheServ::rebind_token_tenant(token, "other-tenant", &funs).await?;
    let rebound: Value = tardis::serde_json::from_str(&funs.cache().get(&session_key).await?.unwrap()).unwrap();
    assert_eq!(rebound["tenant"], "other-tenant");
    assert_eq!(iam_constants::parse_token_info(rebound["info"].as_str().unwrap()).tenant_id, Some("other-tenant"));
    IamIdentCacheServ::rebind_token_tenant(token, "", &funs).await?;
    let context = |token: &str| IamContextFetchReq {
        token: token.into(),
        app_id: None,
    };
    assert!(IamIdentCacheServ::get_context(&context(secret.as_str().unwrap()), &funs).await.is_err());
    auth_res_serv::init_res()?;
    let mut gateway = AuthReq {
        scheme: "https".into(),
        method: "POST".into(),
        host: "gateway".into(),
        port: 443,
        path: "iam/cp/token/refresh".into(),
        headers: Default::default(),
        query: Default::default(),
        body: Some(json!({"refresh_token":secret}).to_string()),
    };
    assert!(auth_kernel_serv::auth(&mut gateway, false).await?.e.is_none());
    gateway.headers.insert("Bios-Token".into(), secret.as_str().unwrap().into());
    assert!(auth_kernel_serv::auth(&mut gateway, false).await?.e.is_some());
    funs.cache().del(&format!("{}{token}", config.cache_key_token_info_)).await?;
    enable(false).await?;
    assert_ne!(refresh(secret).await?["code"], "200");

    enable(true).await?;
    let account = login_data["account_id"].as_str().unwrap();
    let context_key = format!("{}{account}", config.cache_key_account_info_);
    let legacy_context = funs.cache().hget(&context_key, "").await?.unwrap();
    funs.cache()
        .hset(
            &context_key,
            "",
            &json!({"owner": account, "own_paths": "other-tenant", "roles": [], "groups": []}).to_string(),
        )
        .await?;
    let pair = refresh(secret).await?;
    funs.cache().hset(&context_key, "", &legacy_context).await?;
    assert_eq!(pair["code"], "200");
    let new_token = pair["data"]["token"].as_str().unwrap();
    let next = &pair["data"]["refresh_token"];
    assert_ne!(next, secret);
    assert_eq!(
        funs.cache().get(&format!("{}{new_token}", config.cache_key_login_access_)).await?.as_deref(),
        Some(session_key.as_str())
    );
    gateway.headers.insert("Bios-Token".into(), new_token.into());
    assert!(auth_kernel_serv::auth(&mut gateway, false).await?.e.is_none());
    assert_eq!(
        IamIdentCacheServ::get_context(&context(new_token), &funs).await?.owner,
        login_data["account_id"].as_str().unwrap()
    );
    assert_ne!(refresh(secret).await?["code"], "200");
    assert_eq!(refresh(next).await?["code"], "200");

    let data = login().await?["data"].clone();
    let token = data["token"].as_str().unwrap();
    let account = data["account_id"].as_str().unwrap();
    let double_auth_key = format!("{}{account}", config.cache_key_double_auth_info);
    IamIdentCacheServ::add_double_auth(account, &funs).await?;
    funs.cache().del(&format!("{}{token}", config.cache_key_token_info_)).await?;
    IamIdentCacheServ::delete_token_by_token(token, None, &funs).await?;
    assert_ne!(refresh(&data["refresh_token"]).await?["code"], "200");
    assert!(!funs.cache().exists(&double_auth_key).await?);

    let data = login().await?["data"].clone();
    let (left, right) = tokio::join!(refresh(&data["refresh_token"]), refresh(&data["refresh_token"]));
    assert_ne!(left?["code"] == "200", right?["code"] == "200");
    let data = login().await?["data"].clone();
    let token = data["token"].as_str().unwrap();
    let index = format!("{}{token}", config.cache_key_login_access_);
    let session_key = funs.cache().get(&index).await?.unwrap();
    IamIdentCacheServ::delete_tokens_and_contexts_by_account_id(data["account_id"].as_str().unwrap(), None, &funs).await?;
    assert_ne!(refresh(&data["refresh_token"]).await?["code"], "200");
    assert!(funs.cache().get(&index).await?.is_none());
    assert!(funs.cache().get(&session_key).await?.is_none());
    let mut short = TardisFuns::clone_config();
    short.cs.get_mut("iam").unwrap()["login_refresh_token_ttl_sec"] = json!(1);
    TardisFuns::hot_reload(short).await?;
    let short_lived = login().await?["data"].clone();
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    assert_eq!(refresh(&short_lived["refresh_token"]).await?["code"], "401");
    Ok(())
}
