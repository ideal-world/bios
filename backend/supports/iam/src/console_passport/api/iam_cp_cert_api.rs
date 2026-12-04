use bios_basic::helper::request_helper::try_get_real_ip_from_req;
use bios_basic::rbum::dto::rbum_cert_dto::{RbumCertSummaryResp, RbumCertSummaryWithSkResp};
use bios_basic::rbum::dto::rbum_filer_dto::{RbumBasicFilterReq, RbumCertFilterReq};
use bios_basic::rbum::helper::rbum_scope_helper::get_max_level_id_by_context;
use bios_basic::rbum::serv::rbum_item_serv::RbumItemCrudOperation;
use tardis::basic::dto::TardisContext;
use tardis::log;
use tardis::web::context_extractor::TardisContextExtractor;
use tardis::web::poem_openapi;
use tardis::web::poem_openapi::param::Query;
use tardis::web::poem_openapi::{param::Path, payload::Json};
use tardis::web::web_resp::{TardisApiResult, TardisResp, Void};
use tardis::TardisFuns;

use crate::basic::dto::iam_cert_dto::{IamLoginRefreshReq, IamLoginRefreshResp};
use crate::basic::dto::iam_account_dto::{IamAccountInfoResp, IamAccountInfoWithUserPwdAkResp, IamCpUserPwdBindResp};
use crate::basic::dto::iam_cert_dto::{
    IamCertGenericValidateSkReq, IamCertMailVCodeActivateReq, IamCertMailVCodeAddReq, IamCertPhoneVCodeAddReq, IamCertPhoneVCodeBindReq, IamCertPwdNewReq, IamCertUserNameNewReq,
    IamCertUserPwdModifyReq, IamCertUserPwdRestReq, IamContextFetchReq,
};
use crate::basic::dto::iam_oauth2_task_grant_dto::{
    IamOAuth2TaskGrantCreateReq, IamOAuth2TaskGrantCurrentReq, IamOAuth2TaskGrantExchangeReq, IamOAuth2TaskGrantRef, IamOAuth2TaskGrantToken,
};
use crate::basic::serv::clients::iam_log_client::{IamLogClient, LogParamTag};
use crate::basic::serv::iam_account_serv::IamAccountServ;
use crate::basic::serv::iam_cert_mail_vcode_serv::IamCertMailVCodeServ;
use crate::basic::serv::iam_cert_oauth2_serv::IamCertOAuth2Serv;
use crate::basic::serv::iam_cert_phone_vcode_serv::IamCertPhoneVCodeServ;
use crate::basic::serv::iam_cert_serv::IamCertServ;
use crate::basic::serv::iam_login_refresh_serv;
use crate::basic::serv::iam_cert_token_serv::IamCertTokenServ;
use crate::basic::serv::iam_cert_user_pwd_serv::IamCertUserPwdServ;
use crate::basic::serv::iam_key_cache_serv::IamIdentCacheServ;
use crate::basic::serv::iam_oauth2_task_grant_serv::IamOAuth2TaskGrantServ;
use crate::basic::serv::iam_tenant_serv::IamTenantServ;
use crate::console_passport::dto::iam_cp_cert_dto::{
    IamCpExistMailVCodeReq, IamCpExistPhoneVCodeReq, IamCpLdapLoginReq, IamCpMailVCodeLoginGenVCodeReq, IamCpMailVCodeLoginReq, IamCpOAuth2BindCheckReq, IamCpOAuth2LoginReq,
    IamCpPhoneVCodeLoginGenVCodeReq, IamCpPhoneVCodeLoginSendVCodeReq, IamCpTokenSwitchReq, IamCpUserPwdBindWithLdapReq, IamCpUserPwdCheckReq, IamCpUserPwdLoginReq,
};
#[cfg(feature = "ldap_client")]
use crate::console_passport::serv::iam_cp_cert_ldap_serv::IamCpCertLdapServ;
use crate::console_passport::serv::iam_cp_cert_mail_vcode_serv::IamCpCertMailVCodeServ;
use crate::console_passport::serv::iam_cp_cert_oauth2_serv::IamCpCertOAuth2Serv;
use crate::console_passport::serv::iam_cp_cert_phone_vcode_serv::IamCpCertPhoneVCodeServ;
use crate::console_passport::serv::iam_cp_cert_user_pwd_serv::IamCpCertUserPwdServ;
use crate::iam_constants;
use crate::iam_enumeration::{IamCertKernelKind, IamCertOAuth2Supplier};
use bios_basic::helper::request_helper::try_set_real_ip_from_req_to_ctx;
use bios_basic::rbum::helper::rbum_event_helper;
use tardis::web::poem::Request;
#[derive(Clone, Default)]
pub struct IamCpCertApi;
#[derive(Clone, Default)]
pub struct IamCpCertLdapApi;

/// Passport Console Cert API
/// 通行证控制台凭证API
#[poem_openapi::OpenApi(prefix_path = "/cp", tag = "bios_basic::ApiTag::Passport")]
impl IamCpCertApi {
    /// 将当前用户的授权委托给指定后台任务。
    #[oai(path = "/cert/oauth2/task-grants", method = "post")]
    async fn create_oauth_task_grant(&self, req: Json<IamOAuth2TaskGrantCreateReq>, ctx: TardisContextExtractor) -> TardisApiResult<IamOAuth2TaskGrantRef> {
        let mut funs = iam_constants::get_tardis_inst();
        IamOAuth2TaskGrantServ::validate_create(&req.0, &funs, &ctx.0).await?;
        let provider_grant_id = if req.0.requires_external_oauth {
            Some(IamCertOAuth2Serv::ensure_provider_grant(&ctx.0.owner, &ctx.0.own_paths, &funs).await?)
        } else {
            None
        };
        funs.begin().await?;
        let grant = IamOAuth2TaskGrantServ::create(&req.0, provider_grant_id.as_deref(), &funs, &ctx.0).await?;
        funs.commit().await?;
        ctx.0.execute_task().await?;
        if let Some(notify_events) = rbum_event_helper::get_notify_event_with_ctx(&ctx.0).await? {
            rbum_event_helper::try_notifies(notify_events, &iam_constants::get_tardis_inst(), &ctx.0).await?;
        }
        TardisResp::ok(grant)
    }

    /// 获取当前任务授权槽位；仅返回引用，不返回任何凭证。
    #[oai(path = "/cert/oauth2/task-grants/current", method = "post")]
    async fn current_oauth_task_grant(&self, req: Json<IamOAuth2TaskGrantCurrentReq>, ctx: TardisContextExtractor) -> TardisApiResult<Option<IamOAuth2TaskGrantRef>> {
        let funs = iam_constants::get_tardis_inst();
        TardisResp::ok(IamOAuth2TaskGrantServ::current(&req.0.task_id, &funs, &ctx.0).await?)
    }

    /// 兑换当前用户自己的任务授权。
    #[oai(path = "/cert/oauth2/task-grants/exchange", method = "post")]
    async fn exchange_oauth_task_grant(&self, req: Json<IamOAuth2TaskGrantExchangeReq>, ctx: TardisContextExtractor) -> TardisApiResult<IamOAuth2TaskGrantToken> {
        let funs = iam_constants::get_tardis_inst();
        TardisResp::ok(IamOAuth2TaskGrantServ::exchange(&req.0, &funs, &ctx.0).await?)
    }

    /// 撤销任务授权。
    #[oai(path = "/cert/oauth2/task-grants/:grant_id", method = "delete")]
    async fn revoke_oauth_task_grant(&self, grant_id: Path<String>, ctx: TardisContextExtractor) -> TardisApiResult<Void> {
        let mut funs = iam_constants::get_tardis_inst();
        funs.begin().await?;
        IamOAuth2TaskGrantServ::revoke(&grant_id.0, &funs, &ctx.0).await?;
        funs.commit().await?;
        ctx.0.execute_task().await?;
        if let Some(notify_events) = rbum_event_helper::get_notify_event_with_ctx(&ctx.0).await? {
            rbum_event_helper::try_notifies(notify_events, &iam_constants::get_tardis_inst(), &ctx.0).await?;
        }
        TardisResp::ok(Void {})
    }

    /// Fetch TardisContext By Token
    ///
    /// This api is for testing only!
    ///
    /// First access `PUT /cp/login/userpwd` api to get `token` .
    /// This api input  `token` and return base64 encoded `tardis context` ,
    /// set `tardis context` to the `Tardis-Context` request header.
    ///
    /// 获取TardisContext通过Token
    ///
    /// 该API仅用于测试！
    ///
    /// 首先访问 `PUT /cp/login/userpwd` api 获取 `token` 。
    /// 该api输入 `token` 并返回base64编码的 `tardis context`，
    /// 将 `tardis context` 设置到请求头的 `Tardis-Context`。
    #[oai(path = "/context", method = "put")]
    async fn fetch_context(&self, fetch_req: Json<IamContextFetchReq>) -> TardisApiResult<String> {
        let funs = iam_constants::get_tardis_inst();
        let ctx = IamIdentCacheServ::get_context(&fetch_req.0, &funs).await?;
        let ctx = TardisFuns::crypto.base64.encode(TardisFuns::json.obj_to_string(&ctx)?);
        TardisResp::ok(ctx)
    }

    /// Login by Phone and VCode
    /// 手机验证码登录
    #[oai(path = "/login/pwd/status", method = "get")]
    async fn login_status(&self, ctx: TardisContextExtractor, request: &Request) -> TardisApiResult<String> {
        try_set_real_ip_from_req_to_ctx(request, &ctx.0).await?;
        let funs = iam_constants::get_tardis_inst();
        let status = IamCertServ::get_kernel_cert(&ctx.0.owner, &IamCertKernelKind::UserPwd, &funs, &ctx.0).await?.status;
        ctx.0.execute_task().await?;
        TardisResp::ok(status.to_string())
    }

    /// Login by Username and Password
    /// 用户名密码登录
    #[oai(path = "/login/userpwd", method = "put")]
    async fn login_by_user_pwd(&self, login_req: Json<IamCpUserPwdLoginReq>, request: &Request) -> TardisApiResult<IamAccountInfoResp> {
        let funs = iam_constants::get_tardis_inst();
        let resp = IamCpCertUserPwdServ::login_by_user_pwd(&login_req.0, try_get_real_ip_from_req(request).await?, &funs).await;
        if let Err(e) = &resp {
            log::error!("login_by_user_pwd error: {:?}", e);
            let mut ctx = TardisContext::default();
            if let Some(tenant_id) = login_req.0.tenant_id {
                ctx.own_paths = tenant_id;
            }
            try_set_real_ip_from_req_to_ctx(request, &ctx).await?;
            let _ = IamLogClient::add_ctx_task(
                LogParamTag::IamAbnormal,
                None,
                format!("[{}]账号密码错误登录失败", login_req.0.ak),
                Some("login_error".to_string()),
                &ctx,
            )
            .await;
            ctx.execute_task().await?;
        }
        TardisResp::ok(resp?)
    }

    /// Exchange a login refresh token. This route authenticates the request body.
    #[oai(path = "/token/refresh", method = "post")]
    async fn refresh_login_token(&self, req: Json<IamLoginRefreshReq>) -> TardisApiResult<IamLoginRefreshResp> {
        let funs = iam_constants::get_tardis_inst();
        TardisResp::ok(iam_login_refresh_serv::exchange(&req.refresh_token, &funs).await?)
    }

    /// Logout By Token
    /// 通过Token登出
    #[oai(path = "/logout/:token", method = "delete")]
    async fn logout(&self, token: Path<String>, request: &Request) -> TardisApiResult<Void> {
        let funs = iam_constants::get_tardis_inst();
        log::debug!("logout headers: {:?}", request.headers());
        IamCertTokenServ::delete_cert(&token.0, try_get_real_ip_from_req(request).await?, &funs).await?;
        TardisResp::ok(Void {})
    }

    /// Find Certs By Current Account
    /// 根据当前账号查找证书
    #[oai(path = "/cert", method = "get")]
    async fn find_certs(&self, ctx: TardisContextExtractor, request: &Request) -> TardisApiResult<Vec<RbumCertSummaryResp>> {
        try_set_real_ip_from_req_to_ctx(request, &ctx.0).await?;
        let funs = iam_constants::get_tardis_inst();
        let own_paths = if ctx.0.own_paths.is_empty() {
            None
        } else {
            Some(IamTenantServ::get_id_by_ctx(&ctx.0, &funs)?)
        };
        let rbum_certs = IamCertServ::find_certs(
            &RbumCertFilterReq {
                basic: RbumBasicFilterReq {
                    own_paths,
                    with_sub_own_paths: true,
                    ..Default::default()
                },
                rel_rbum_id: Some(ctx.0.owner.to_string()),
                ..Default::default()
            },
            None,
            None,
            &funs,
            &ctx.0,
        )
        .await?;
        ctx.0.execute_task().await?;
        TardisResp::ok(rbum_certs)
    }

    /// Find Third-kind Certs By Current Account
    /// 根据当前账号查找第三方证书
    #[oai(path = "/cert/third-kind", method = "get")]
    async fn get_third_cert(&self, supplier: Query<String>, ctx: TardisContextExtractor, request: &Request) -> TardisApiResult<RbumCertSummaryWithSkResp> {
        try_set_real_ip_from_req_to_ctx(request, &ctx.0).await?;
        let funs = iam_constants::get_tardis_inst();
        let rbum_cert = IamCertServ::get_3th_kind_cert_by_rel_rbum_id(Some(ctx.0.owner.clone()), Some(vec![supplier.0]), true, None, &funs, &ctx.0).await?;
        ctx.0.execute_task().await?;
        TardisResp::ok(rbum_cert)
    }

    /// Set New Username(cert_conf kind usrpwd)
    /// 设置新用户名(cert_conf kind usrpwd)
    #[oai(path = "/cert/username/new", method = "put")]
    async fn new_user_name(&self, pwd_new_req: Json<IamCertUserNameNewReq>, ctx: TardisContextExtractor, request: &Request) -> TardisApiResult<Void> {
        try_set_real_ip_from_req_to_ctx(request, &ctx.0).await?;
        let mut funs = iam_constants::get_tardis_inst();
        funs.begin().await?;
        IamCpCertUserPwdServ::new_user_name(&pwd_new_req.0, &funs, &ctx.0).await?;
        funs.commit().await?;
        ctx.0.execute_task().await?;
        TardisResp::ok(Void {})
    }

    /// Set New Password
    /// 设置新密码
    #[oai(path = "/cert/userpwd/new", method = "put")]
    async fn new_pwd_without_login(&self, pwd_new_req: Json<IamCertPwdNewReq>, request: &Request) -> TardisApiResult<Void> {
        let mut funs = iam_constants::get_tardis_inst();
        funs.begin().await?;
        IamCpCertUserPwdServ::new_pwd_without_login(&pwd_new_req.0, try_get_real_ip_from_req(request).await?, &funs).await?;
        funs.commit().await?;
        TardisResp::ok(Void {})
    }

    /// new userpwd-cert password by account_id
    /// 通过账号ID设置新密码
    ///
    /// only for user is global account
    /// 仅适用于用户是全局账号
    #[oai(path = "/cert/userpwd/reset", method = "put")]
    async fn new_password_for_pending_status(&self, modify_req: Json<IamCertUserPwdRestReq>, ctx: TardisContextExtractor, request: &Request) -> TardisApiResult<Void> {
        try_set_real_ip_from_req_to_ctx(request, &ctx.0).await?;
        let mut funs = iam_constants::get_tardis_inst();
        let account_id = &ctx.0.owner.clone();
        let ctx = IamCertServ::use_global_account_ctx(ctx.0, account_id, &funs).await?;
        funs.begin().await?;
        let rbum_cert_conf_id = IamCertServ::get_cert_conf_id_by_kind(IamCertKernelKind::UserPwd.to_string().as_str(), get_max_level_id_by_context(&ctx), &funs).await?;
        IamCertUserPwdServ::reset_sk_to_enable_status(&modify_req.0, &ctx.owner, &rbum_cert_conf_id, &funs, &ctx).await?;
        funs.commit().await?;
        ctx.execute_task().await?;
        TardisResp::ok(Void {})
    }

    /// Modify Password By Current Account
    /// 通过当前账号修改密码
    #[oai(path = "/cert/userpwd", method = "put")]
    async fn modify_cert_user_pwd(&self, modify_req: Json<IamCertUserPwdModifyReq>, ctx: TardisContextExtractor, request: &Request) -> TardisApiResult<Void> {
        try_set_real_ip_from_req_to_ctx(request, &ctx.0).await?;
        let mut funs = iam_constants::get_tardis_inst();
        funs.begin().await?;
        let ctx = IamCertServ::use_sys_or_tenant_ctx_unsafe(ctx.0)?;
        IamCpCertUserPwdServ::modify_cert_user_pwd(&ctx.owner, &modify_req.0, &funs, &ctx).await?;
        funs.commit().await?;
        ctx.execute_task().await?;
        TardisResp::ok(Void {})
    }

    /// Login by general oauth2
    /// 通用oauth2登录
    #[oai(path = "/login/oauth2/:supplier", method = "put")]
    async fn login_or_register_by_oauth2(&self, supplier: Path<String>, login_req: Json<IamCpOAuth2LoginReq>, request: &Request) -> TardisApiResult<IamAccountInfoResp> {
        let mut funs = iam_constants::get_tardis_inst();
        funs.begin().await?;
        let resp = IamCpCertOAuth2Serv::login_or_register(IamCertOAuth2Supplier::parse(&supplier.0)?, &login_req.0, try_get_real_ip_from_req(request).await?, &funs).await;
        if let Err(e) = &resp {
            log::error!("login_or_register_by_oauth2 error: {:?}", e);
            let mut ctx = TardisContext::default();
            ctx.own_paths = login_req.0.tenant_id.unwrap_or_default();
            try_set_real_ip_from_req_to_ctx(request, &ctx).await?;
            let _ = IamLogClient::add_ctx_task(
                LogParamTag::IamAbnormal,
                None,
                format!("[{}]账号密码错误登录失败", login_req.0.code),
                Some("login_error".to_string()),
                &ctx,
            )
            .await;
            ctx.execute_task().await?;
        }
        funs.commit().await?;
        TardisResp::ok(resp?)
    }

    /// Bind general oauth2 identity to current logged-in account
    /// 将通用 oauth2 身份绑定到当前登录账号
    ///
    /// 用于已登录用户首次登录时手动绑定外部身份提供方账号与本地账号。
    /// 账号取自当前登录上下文，不会新建账号；返回绑定的 open_id。
    #[oai(path = "/cert/oauth2/bind/:supplier", method = "put")]
    async fn bind_oauth2(&self, supplier: Path<String>, bind_req: Json<IamCpOAuth2LoginReq>, ctx: TardisContextExtractor, request: &Request) -> TardisApiResult<String> {
        try_set_real_ip_from_req_to_ctx(request, &ctx.0).await?;
        let mut funs = iam_constants::get_tardis_inst();
        funs.begin().await?;
        let open_id = IamCpCertOAuth2Serv::bind(IamCertOAuth2Supplier::parse(&supplier.0)?, &bind_req.0, &funs, &ctx.0).await?;
        funs.commit().await?;
        ctx.0.execute_task().await?;
        TardisResp::ok(open_id)
    }

    /// Check whether the oauth2 identity is bound to a local account
    /// 判断 oauth2 身份是否已绑定本地账号
    ///
    /// 传入 oauth2 对应的用户 id（open_id），已绑定返回 true，未绑定返回 false。
    #[oai(path = "/exist/oauth2/:supplier", method = "put")]
    async fn is_oauth2_bound(&self, supplier: Path<String>, check_req: Json<IamCpOAuth2BindCheckReq>, ctx: TardisContextExtractor) -> TardisApiResult<bool> {
        let funs = iam_constants::get_tardis_inst();
        let resp = IamCpCertOAuth2Serv::is_bound(
            IamCertOAuth2Supplier::parse(&supplier.0)?,
            &check_req.0.open_id,
            check_req.0.tenant_id.as_deref().unwrap_or_default(),
            &funs,
        )
        .await?;
        ctx.0.execute_task().await?;
        TardisResp::ok(resp)
    }

    /// Get the third-party provider's cached token
    /// 获取已缓存的第三方 Provider token
    ///
    /// 账号取自当前登录上下文；返回 Provider token 信息（access_token/refresh_token/过期时间）。
    #[oai(path = "/cert/oauth2/token/:supplier", method = "get")]
    async fn get_oauth2_token(&self, supplier: Path<String>, ctx: TardisContextExtractor) -> TardisApiResult<crate::basic::serv::iam_cert_oauth2_serv::IamCertOAuth2TokenInfo> {
        let funs = iam_constants::get_tardis_inst();
        let resp = IamCpCertOAuth2Serv::get_provider_token(IamCertOAuth2Supplier::parse(&supplier.0)?, &funs, &ctx.0).await?;
        ctx.0.execute_task().await?;
        TardisResp::ok(resp)
    }

    /// Refresh the third-party provider's access_token via stored refresh_token
    /// 通过已缓存的 refresh_token 置换第三方 Provider 的 access_token
    ///
    /// 账号取自当前登录上下文；返回最新的 Provider token 信息（access_token/refresh_token/过期时间）。
    #[oai(path = "/cert/oauth2/refresh/:supplier", method = "put")]
    async fn refresh_oauth2_token(&self, supplier: Path<String>, ctx: TardisContextExtractor) -> TardisApiResult<crate::basic::serv::iam_cert_oauth2_serv::IamCertOAuth2TokenInfo> {
        let funs = iam_constants::get_tardis_inst();
        let resp = IamCpCertOAuth2Serv::refresh_provider_token(IamCertOAuth2Supplier::parse(&supplier.0)?, &funs, &ctx.0).await?;
        ctx.0.execute_task().await?;
        TardisResp::ok(resp)
    }

    /// Get the third-party provider's user info via stored access_token
    /// 通过已缓存的 access_token 查询第三方 Provider 的用户信息
    ///
    /// 账号取自当前登录上下文；返回 Provider 原始用户信息 JSON。
    #[oai(path = "/cert/oauth2/userinfo/:supplier", method = "get")]
    async fn get_oauth2_user_info(&self, supplier: Path<String>, ctx: TardisContextExtractor) -> TardisApiResult<tardis::serde_json::Value> {
        let funs = iam_constants::get_tardis_inst();
        let resp = IamCpCertOAuth2Serv::get_provider_user_info(IamCertOAuth2Supplier::parse(&supplier.0)?, &funs, &ctx.0).await?;
        ctx.0.execute_task().await?;
        TardisResp::ok(resp)
    }

    /// Validate userpwd By Current Account
    /// 通过当前账号验证用户密码
    ///
    /// when ldap validate , the validate_type is supplier
    /// 当ldap验证时，validate_type为supplier
    #[oai(path = "/validate/userpwd", method = "put")]
    async fn validate_by_user_pwd_and_ldap(&self, req: Json<IamCertGenericValidateSkReq>, ctx: TardisContextExtractor, request: &Request) -> TardisApiResult<Void> {
        try_set_real_ip_from_req_to_ctx(request, &ctx.0).await?;
        let funs = iam_constants::get_tardis_inst();
        IamCpCertUserPwdServ::generic_sk_validate(
            &req.0.sk,
            req.0.validate_type,
            &funs,
            &IamAccountServ::new_context_if_account_is_global(&ctx.0, &funs).await?,
        )
        .await?;
        TardisResp::ok(Void {})
    }

    /// Validate userpwd By Current Account and ignore expired
    /// 通过当前账号验证用户密码并忽略过期
    #[oai(path = "/validate/userpwd/ignore/expired", method = "put")]
    async fn validate_by_user_pwd_ignore_expired(&self, req: Json<IamCertGenericValidateSkReq>, ctx: TardisContextExtractor, request: &Request) -> TardisApiResult<Void> {
        try_set_real_ip_from_req_to_ctx(request, &ctx.0).await?;
        let funs = iam_constants::get_tardis_inst();
        IamCpCertUserPwdServ::validate_by_user_pwd(&req.0.sk, true, &funs, &IamAccountServ::new_context_if_account_is_global(&ctx.0, &funs).await?).await?;
        TardisResp::ok(Void {})
    }

    // /// Add Mail-VCode Cert
    // /// Send Activation Mail
    // #[oai(path = "/cert/mailvcode/send", method = "put")]
    // async fn resend_activation_mail(&self, req: Json<IamCertMailVCodeResendActivationReq>, ctx: TardisContextExtractor) -> TardisApiResult<Void> {
    //     let funs = iam_constants::get_tardis_inst();
    //     IamCertMailVCodeServ::resend_activation_mail(&ctx.0.owner, &req.0.mail, &funs, &ctx.0).await?;
    //     TardisResp::ok(Void {})
    // }
    //
    // /// Activate Mail
    // #[oai(path = "/cert/mailvcode/activate", method = "put")]
    // async fn activate_mail(&self, req: Json<IamCertMailVCodeActivateReq>, ctx: TardisContextExtractor) -> TardisApiResult<Void> {
    //     let mut funs = iam_constants::get_tardis_inst();
    //     funs.begin().await?;
    //     IamCertMailVCodeServ::activate_mail(&req.0.mail, &req.0.vcode, &funs, &ctx.0).await?;
    //     funs.commit().await?;
    //     TardisResp::ok(Void {})
    // }

    /// exist Mail
    /// 邮箱是否存在
    #[oai(path = "/exist/mailvcode", method = "put")]
    async fn exist_mail(&self, exist_req: Json<IamCpExistMailVCodeReq>, request: &Request) -> TardisApiResult<bool> {
        let funs = iam_constants::get_tardis_inst();
        let own_paths = if let Some(tenant_id) = exist_req.0.tenant_id { tenant_id } else { "".to_string() };
        let mock_ctx: TardisContext = TardisContext { own_paths, ..Default::default() };
        try_set_real_ip_from_req_to_ctx(request, &mock_ctx).await?;
        let count = IamCertServ::count_cert_ak_by_kind(&IamCertKernelKind::MailVCode.to_string(), &exist_req.0.mail, &funs, &mock_ctx).await?;
        mock_ctx.execute_task().await?;
        TardisResp::ok(count > 0)
    }

    /// Send bind Mail
    /// 发送绑定邮箱
    #[oai(path = "/cert/mailvcode/send", method = "put")]
    async fn send_bind_mail(&self, req: Json<IamCertMailVCodeAddReq>, ctx: TardisContextExtractor, request: &Request) -> TardisApiResult<Void> {
        try_set_real_ip_from_req_to_ctx(request, &ctx.0).await?;
        let mut funs = iam_constants::get_tardis_inst();
        let config = funs.conf::<crate::iam_config::IamConfig>();
        funs.begin().await?;
        IamCertMailVCodeServ::send_bind_mail(&req.0.mail, Some(config.vcode_cd_in_sec), &funs, &ctx.0).await?;
        funs.commit().await?;
        ctx.0.execute_task().await?;
        TardisResp::ok(Void {})
    }

    /// Bind Mail
    /// 绑定邮箱
    #[oai(path = "/cert/mailvcode/bind", method = "put")]
    async fn bind_mail(&self, req: Json<IamCertMailVCodeActivateReq>, ctx: TardisContextExtractor, request: &Request) -> TardisApiResult<Void> {
        try_set_real_ip_from_req_to_ctx(request, &ctx.0).await?;
        let mut funs = iam_constants::get_tardis_inst();
        funs.begin().await?;
        IamCertMailVCodeServ::bind_mail(&req.0.mail, &req.0.vcode, &funs, &ctx.0).await?;
        funs.commit().await?;
        ctx.0.execute_task().await?;
        TardisResp::ok(Void {})
    }

    /// Send Login Mail
    /// 发送登录邮箱验证码
    #[oai(path = "/login/mailvcode/vcode", method = "post")]
    async fn send_login_mail(&self, login_req: Json<IamCpMailVCodeLoginGenVCodeReq>) -> TardisApiResult<Void> {
        let mut funs = iam_constants::get_tardis_inst();
        let config = funs.conf::<crate::iam_config::IamConfig>();
        funs.begin().await?;
        IamCertMailVCodeServ::send_login_mail(&login_req.0.mail, &login_req.0.tenant_id.unwrap_or("".to_string()), Some(config.vcode_cd_in_sec), &funs).await?;
        funs.commit().await?;
        TardisResp::ok(Void {})
    }

    /// Login by Mail And Vcode
    /// 邮箱验证码登录
    #[oai(path = "/login/mailvcode", method = "put")]
    async fn login_by_mail_vocde(&self, login_req: Json<IamCpMailVCodeLoginReq>, request: &Request) -> TardisApiResult<IamAccountInfoResp> {
        let mut funs = iam_constants::get_tardis_inst();
        funs.begin().await?;
        let resp = IamCpCertMailVCodeServ::login_by_mail_vocde(&login_req.0, try_get_real_ip_from_req(request).await?, &funs).await;
        if let Err(e) = &resp {
            log::error!("login_by_mail_vocde error: {:?}", e);
            let mut ctx: TardisContext = TardisContext::default();
            if let Some(tenant_id) = login_req.0.tenant_id {
                ctx.own_paths = tenant_id;
            }
            try_set_real_ip_from_req_to_ctx(request, &ctx).await?;
            let _ = IamLogClient::add_ctx_task(
                LogParamTag::IamAbnormal,
                None,
                format!("[{}]:邮箱验证码验证失败", login_req.0.mail),
                Some("mail_error".to_string()),
                &ctx,
            )
            .await;
            ctx.execute_task().await?;
        }
        funs.commit().await?;
        TardisResp::ok(resp?)
    }

    /// exist phone
    /// 手机是否存在
    #[oai(path = "/exist/phonevcode", method = "put")]
    async fn exist_phone(&self, exist_req: Json<IamCpExistPhoneVCodeReq>, request: &Request) -> TardisApiResult<bool> {
        let funs = iam_constants::get_tardis_inst();
        let own_paths = if let Some(tenant_id) = exist_req.0.tenant_id { tenant_id } else { "".to_string() };
        let mock_ctx = TardisContext { own_paths, ..Default::default() };
        try_set_real_ip_from_req_to_ctx(request, &mock_ctx).await?;
        let count = IamCertServ::count_cert_ak_by_kind(&IamCertKernelKind::PhoneVCode.to_string(), &exist_req.0.phone, &funs, &mock_ctx).await?;
        mock_ctx.execute_task().await?;
        TardisResp::ok(count > 0)
    }

    /// Send bind phone
    /// 发送绑定手机
    #[oai(path = "/cert/phonevcode/send", method = "put")]
    async fn send_bind_phone(&self, req: Json<IamCertPhoneVCodeAddReq>, ctx: TardisContextExtractor, request: &Request) -> TardisApiResult<Void> {
        try_set_real_ip_from_req_to_ctx(request, &ctx.0).await?;
        let mut funs = iam_constants::get_tardis_inst();
        let config = funs.conf::<crate::iam_config::IamConfig>();
        funs.begin().await?;
        IamCertPhoneVCodeServ::send_bind_phone(&req.0.phone, Some(config.vcode_cd_in_sec), &funs, &ctx.0).await?;
        funs.commit().await?;
        ctx.0.execute_task().await?;
        TardisResp::ok(Void {})
    }

    /// Bind phone
    /// 绑定手机
    #[oai(path = "/cert/phonevcode/bind", method = "put")]
    async fn bind_phone(&self, req: Json<IamCertPhoneVCodeBindReq>, ctx: TardisContextExtractor, request: &Request) -> TardisApiResult<Void> {
        try_set_real_ip_from_req_to_ctx(request, &ctx.0).await?;
        let mut funs = iam_constants::get_tardis_inst();
        funs.begin().await?;
        IamCertPhoneVCodeServ::bind_phone(&req.0.phone.to_string(), &req.0.vcode, &funs, &ctx.0).await?;
        funs.commit().await?;
        ctx.0.execute_task().await?;
        TardisResp::ok(Void {})
    }

    /// Send Login Phone
    /// 发送登录手机验证码
    #[oai(path = "/login/phonecode/vcode", method = "post")]
    async fn send_login_phone(&self, login_req: Json<IamCpPhoneVCodeLoginGenVCodeReq>) -> TardisApiResult<Void> {
        let mut funs = iam_constants::get_tardis_inst();
        let config = funs.conf::<crate::iam_config::IamConfig>();
        funs.begin().await?;
        IamCertPhoneVCodeServ::send_login_phone(&login_req.0.phone, &login_req.0.tenant_id.unwrap_or("".to_string()), Some(config.vcode_cd_in_sec), &funs).await?;
        funs.commit().await?;
        TardisResp::ok(Void {})
    }

    /// Login by Phone And Vcode
    /// 手机验证码登录
    #[oai(path = "/login/phonevcode", method = "put")]
    async fn login_by_phone_vocde(&self, login_req: Json<IamCpPhoneVCodeLoginSendVCodeReq>, request: &Request) -> TardisApiResult<IamAccountInfoResp> {
        let mut funs = iam_constants::get_tardis_inst();
        funs.begin().await?;
        let resp = IamCpCertPhoneVCodeServ::login_by_phone_vocde(&login_req.0, try_get_real_ip_from_req(request).await?, &funs).await;
        if let Err(e) = &resp {
            log::error!("login_by_phone_vocde error: {:?}", e);
            let mut ctx: TardisContext = TardisContext::default();
            if let Some(tenant_id) = login_req.0.tenant_id {
                ctx.own_paths = tenant_id;
            }
            try_set_real_ip_from_req_to_ctx(request, &ctx).await?;
            let _ = IamLogClient::add_ctx_task(
                LogParamTag::IamAbnormal,
                None,
                format!("{}短信验证码验证失败", login_req.0.phone),
                Some("phone_error".to_string()),
                &ctx,
            )
            .await;
            ctx.execute_task().await?;
        }
        funs.commit().await?;
        TardisResp::ok(resp?)
    }

    /// Switch Tenant / Platform Context by Existing Token
    ///
    /// Refresh the Redis account context (`cache_key_account_info_`) to the target tenant scope
    /// **without** issuing a new token. The same token remains valid and is returned in the response.
    /// Only the calling token is rebound to the target tenant; other sessions of the same account
    /// keep their own tenant context.
    ///
    /// 通过现有 Token 刷新账号上下文至目标租户或平台
    ///
    /// 不生成新 token，仅将 Redis 中的账号上下文数据（`cache_key_account_info_`）
    /// 刷新为目标租户维度，原 token 保持不变并随响应返回。
    /// 仅重绑当前请求的 token，同一账号的其他浏览器/设备会话不受影响。
    #[oai(path = "/token/switch", method = "put")]
    async fn switch_token(&self, switch_req: Json<IamCpTokenSwitchReq>, ctx: TardisContextExtractor, request: &Request) -> TardisApiResult<IamAccountInfoResp> {
        try_set_real_ip_from_req_to_ctx(request, &ctx.0).await?;
        let funs = iam_constants::get_tardis_inst();
        // 验证请求体中的 token 确实属于当前已认证的账号，防止越权
        let token_ctx = IamIdentCacheServ::get_context(
            &IamContextFetchReq {
                token: switch_req.0.token.clone(),
                app_id: None,
            },
            &funs,
        )
        .await?;
        if token_ctx.owner != ctx.0.owner {
            return Err(funs.err().unauthorized("iam_cp_cert", "switch_token", "token does not belong to current account", "401-iam-token-owner-mismatch").into());
        }
        let account_id = ctx.0.owner.clone();
        let target_tenant_id = switch_req.0.tenant_id.unwrap_or_default();
        if !target_tenant_id.is_empty() && IamTenantServ::is_disabled(&target_tenant_id, &funs).await? {
            return Err(funs
                .err()
                .conflict(
                    "iam_cp_cert",
                    "switch_token",
                    &format!("tenant {target_tenant_id} is disabled"),
                    "409-iam-tenant-is-disabled",
                )
                .into());
        }
        if !IamAccountServ::can_access_tenant(&account_id, &target_tenant_id, &funs, &ctx.0).await? {
            return Err(tardis::basic::error::TardisError::forbidden("account has no access to target tenant", "403-iam-tenant-access-denied").into());
        }
        let target_ctx = TardisContext {
            own_paths: target_tenant_id.clone(),
            owner: account_id.clone(),
            roles: vec![],
            groups: vec![],
            ..Default::default()
        };
        // 以目标租户维度刷新 Redis 账号上下文，token 保持不变
        let resp = IamCertServ::package_tardis_account_context_and_resp(&account_id, &target_tenant_id, switch_req.0.token.clone(), None, &funs, &target_ctx).await?;
        // 只重绑当前会话的 token，其他浏览器/设备的 token 保持各自租户
        IamIdentCacheServ::rebind_token_tenant(&switch_req.0.token, &target_tenant_id, &funs).await?;
        target_ctx.execute_task().await?;
        TardisResp::ok(resp)
    }
}

/// Passport Console Cert LDAP API
/// 通行证控制台LDAP凭证API
#[cfg(feature = "ldap_client")]
#[poem_openapi::OpenApi(prefix_path = "/cp/ldap", tag = "bios_basic::ApiTag::Passport")]
impl IamCpCertLdapApi {
    /// Login by LDAP
    /// LDAP登录
    // #[oai(path = "/login", method = "put")]
    // async fn login_or_register_by_ldap(&self, login_req: Json<IamCpLdapLoginReq>, request: &Request) -> TardisApiResult<IamAccountInfoWithUserPwdAkResp> {
    //     let mut funs = iam_constants::get_tardis_inst();
    //     funs.begin().await?;
    //     let resp = IamCpCertLdapServ::login_or_register(&login_req.0, try_get_real_ip_from_req(request).await?, &funs).await?;
    //     funs.commit().await?;
    //     TardisResp::ok(resp)
    // }
    /// Check userpwd cert binding with ldap cert
    /// 检查用户名密码证书是否绑定LDAP证书
    #[oai(path = "/check-bind", method = "post")]
    async fn check_user_pwd_is_bind(&self, login_req: Json<IamCpUserPwdCheckReq>) -> TardisApiResult<IamCpUserPwdBindResp> {
        let mut funs = iam_constants::get_tardis_inst();
        funs.begin().await?;
        let resp = IamCpCertLdapServ::check_user_pwd_is_bind(&login_req.0, &funs).await?;
        funs.commit().await?;
        TardisResp::ok(resp)
    }

    /// bind username password cert by ldap
    ///
    /// if ak param is None then create new userpwd cert \
    /// else bind with ldap cert
    /// name-password -ldap login
    ///
    /// 绑定用户名密码证书通过LDAP
    ///
    /// 如果ak参数为None，则创建新的用户密码证书
    /// 否则与ldap证书绑定
    /// 用户名-密码-ldap登录
    #[oai(path = "/bind-or-create-userpwd", method = "put")]
    async fn bind_or_create_user_pwd_cert_by_ldap(&self, login_req: Json<IamCpUserPwdBindWithLdapReq>, request: &Request) -> TardisApiResult<IamAccountInfoWithUserPwdAkResp> {
        let mut funs = iam_constants::get_tardis_inst();
        funs.begin().await?;
        let resp = IamCpCertLdapServ::bind_or_create_user_pwd_by_ldap(&login_req.0, try_get_real_ip_from_req(request).await?, &funs).await?;
        funs.commit().await?;
        TardisResp::ok(resp)
    }
}

/// 后台服务接口不使用用户登录态；服务凭据与任务用户身份分离。
#[derive(Clone, Default)]
pub struct IamTaskRuntimeApi;

#[poem_openapi::OpenApi(prefix_path = "/internal/oauth2/task-grants", tag = "bios_basic::ApiTag::Interface")]
impl IamTaskRuntimeApi {
    #[oai(path = "/exchange", method = "post")]
    async fn exchange_runtime(
        &self,
        req: Json<crate::basic::dto::iam_oauth2_task_grant_dto::IamOAuth2TaskRuntimeReq>,
        request: &Request,
    ) -> TardisApiResult<crate::basic::dto::iam_oauth2_task_grant_dto::IamOAuth2TaskRuntimeResp> {
        let funs = iam_constants::get_tardis_inst();
        let configured = std::env::var("BIOS_OAUTH2_TASK_SERVICE_TOKEN").unwrap_or_else(|_| funs.conf::<crate::iam_config::IamConfig>().oauth2_task_service_token.clone());
        crate::basic::serv::iam_oauth2_task_grant_serv::validate_task_service_token(&configured, request.headers().get("X-Bios-Task-Service-Token").and_then(|v| v.to_str().ok()))?;
        TardisResp::ok(IamOAuth2TaskGrantServ::runtime(&req.0, &funs).await?)
    }
}
