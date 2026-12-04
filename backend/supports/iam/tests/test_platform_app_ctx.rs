use std::time::Duration;

use bios_basic::rbum::rbum_initializer::get_first_account_context;
use bios_basic::test::init_test_container;
use bios_iam::basic::dto::iam_account_dto::IamAccountAggAddReq;
use bios_iam::basic::dto::iam_app_dto::IamAppAggAddReq;
use bios_iam::basic::dto::iam_tenant_dto::IamTenantAggAddReq;
use bios_iam::basic::serv::iam_account_serv::IamAccountServ;
use bios_iam::basic::serv::iam_app_serv::IamAppServ;
use bios_iam::basic::serv::iam_cert_serv::IamCertServ;
use bios_iam::basic::serv::iam_tenant_serv::IamTenantServ;
use bios_iam::iam_config::IamConfig;
use bios_iam::iam_constants;
use tardis::basic::dto::TardisContext;
use tardis::basic::field::TrimString;
use tardis::basic::result::TardisResult;
use tardis::tokio::time::sleep;
use tardis::{tokio, TardisFuns};

/// 平台层登录时，`app::{app_id}` 由同步写入和异步补写各写一次。
/// 异步补写的列表必须以账号直接关联的应用为基线，否则其清理逻辑会把这些字段删掉。
#[tokio::test]
async fn test_platform_app_context_survives_async_rewrite() -> TardisResult<()> {
    let _hold = init_test_container::init(None).await?;
    TardisFuns::init(Some("tests/config")).await?;
    let funs = iam_constants::get_tardis_inst();
    bios_iam::iam_initializer::init_db(iam_constants::get_tardis_inst()).await?;
    sleep(Duration::from_secs(1)).await;

    let system_admin_context = get_first_account_context(
        iam_constants::RBUM_KIND_CODE_IAM_ACCOUNT,
        iam_constants::COMPONENT_CODE,
        &TardisFuns::inst_with_db_conn("".to_string(), None),
    )
    .await?
    .unwrap();

    let (tenant_id, _admin_pwd, _audit_pwd) = IamTenantServ::add_tenant_agg(
        &IamTenantAggAddReq {
            name: TrimString("平台应用上下文测试租户".to_string()),
            icon: None,
            contact_phone: None,
            note: None,
            admin_username: TrimString("bios".to_string()),
            admin_name: TrimString("测试管理员".to_string()),
            admin_password: None,
            admin_phone: None,
            admin_mail: None,
            audit_username: TrimString("audit".to_string()),
            audit_name: TrimString("审计管理员".to_string()),
            audit_password: None,
            audit_phone: None,
            audit_mail: None,
            disabled: None,
            account_self_reg: None,
            cert_conf_by_oauth2: None,
            cert_conf_by_ldap: None,
        },
        &funs,
        &system_admin_context,
    )
    .await?;
    let tenant_ctx = IamCertServ::try_use_tenant_ctx(system_admin_context.clone(), Some(tenant_id.clone()))?;

    let app_id = IamAppServ::add_app_agg(
        &IamAppAggAddReq {
            app_name: TrimString("platform-app".to_string()),
            app_description: None,
            app_icon: None,
            app_sort: None,
            app_contact_phone: None,
            admin_ids: None,
            publish_system_ids: None,
            disabled: None,
            set_cate_id: None,
            kind: None,
            sync_apps_group: None,
        },
        &funs,
        &tenant_ctx,
    )
    .await?;

    let account_id = IamAccountServ::add_account_agg(
        &IamAccountAggAddReq {
            id: None,
            name: TrimString("platform-account".to_string()),
            cert_user_name: TrimString("platform_user".to_string()),
            cert_password: Some(TrimString("123456".to_string())),
            cert_phone: None,
            cert_mail: None,
            role_ids: None,
            org_node_ids: None,
            lock_status: None,
            scope_level: None,
            disabled: None,
            logout_type: None,
            labor_type: None,
            id_card_no: None,
            employee_code: None,
            others_id: None,
            temporary: None,
            icon: None,
            exts: None,
            status: None,
        },
        false,
        &funs,
        &tenant_ctx,
    )
    .await?;

    // 账号直接关联该应用（Product 类型，不在 Project 查询与集合授权中）
    IamAppServ::add_rel_account(&app_id, &account_id, false, &funs, &tenant_ctx).await?;

    let platform_ctx = TardisContext {
        own_paths: "".to_string(),
        owner: account_id.clone(),
        ..Default::default()
    };
    IamCertServ::package_tardis_account_context_and_resp(&account_id, "", "".to_string(), None, &funs, &platform_ctx).await?;
    // 等待异步补写完成
    sleep(Duration::from_secs(2)).await;

    let cache_key = format!("{}{}", funs.conf::<IamConfig>().cache_key_account_info_, account_id);
    let app_field = iam_constants::account_app_context_field("", &app_id);
    assert!(
        funs.cache().hget(&cache_key, &app_field).await?.is_some(),
        "platform app context [{app_field}] should survive the async rewrite"
    );
    Ok(())
}
