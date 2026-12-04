use std::collections::HashSet;

use crate::iam_enumeration::{IamCertExtKind, OAuth2ResponseType, Oauth2GrantType, Oauth2TokenType, WayToAdd, WayToDelete};
use bios_basic::rbum::rbum_enumeration::RbumCertStatusKind;
use serde::{Deserialize, Serialize};

#[derive(poem_openapi::Object, Serialize, Deserialize)]
pub struct IamLoginRefreshReq {
    #[oai(validator(min_length = "64", max_length = "64"))]
    pub refresh_token: String,
}

#[derive(poem_openapi::Object, Serialize, Deserialize)]
pub struct IamLoginRefreshResp {
    pub token: String,
    pub refresh_token: String,
}
use tardis::basic::field::TrimString;
use tardis::chrono::{DateTime, Utc};
use tardis::web::poem_openapi;

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamContextFetchReq {
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub token: String,
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub app_id: Option<String>,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamCertUserNameNewReq {
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub original_ak: TrimString,
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub new_ak: TrimString,
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub sk: TrimString,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamCertPwdNewReq {
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub ak: TrimString,
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub original_sk: TrimString,
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub new_sk: TrimString,
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub tenant_id: Option<String>,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamCertUserPwdAddReq {
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub ak: TrimString,
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub sk: TrimString,
    pub is_ignore_check_sk: bool,
    pub status: Option<RbumCertStatusKind>,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamCertUserPwdModifyReq {
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub original_sk: TrimString,
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub new_sk: TrimString,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamCertUserPwdRestReq {
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub new_sk: Option<TrimString>,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamCertGenericValidateSkReq {
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub sk: TrimString,
    // when ldap validate , the validate_type is supplier
    pub validate_type: Option<String>,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamCertMailVCodeAddReq {
    #[oai(validator(min_length = "2", max_length = "255", custom = "tardis::web::web_validation::Mail"))]
    pub mail: String,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamCertMailVCodeModifyReq {
    #[oai(validator(min_length = "2", max_length = "255", custom = "tardis::web::web_validation::Mail"))]
    pub mail: String,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamCertMailVCodeResendActivationReq {
    #[oai(validator(min_length = "2", max_length = "255", custom = "tardis::web::web_validation::Mail"))]
    pub mail: String,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamCertMailVCodeActivateReq {
    #[oai(validator(min_length = "2", max_length = "255", custom = "tardis::web::web_validation::Mail"))]
    pub mail: String,
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub vcode: String,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamCertPhoneVCodeAddReq {
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub phone: TrimString,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamCertPhoneVCodeModifyReq {
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub phone: TrimString,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamCertPhoneVCodeBindReq {
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub phone: String,
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub vcode: String,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamThirdPartyCertExtAddReq {
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub rel_rbum_id: String,
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub ak: String,
    #[oai(validator(min_length = "1", max_length = "255"))]
    pub supplier: Option<String>,
    #[oai(validator(min_length = "2", max_length = "10000"))]
    pub sk: Option<String>,
    pub ext: Option<String>,
    /// Certificate effective time
    ///
    /// Default is ``Current time``
    ///
    /// 默认为 ``当前时间``
    ///
    /// 凭证的生效时间
    pub start_time: Option<DateTime<Utc>>,
    /// Certificate expiration time
    ///
    /// When associated with [certificate configuration](crate::rbum::dto::rbum_cert_conf_dto::RbumCertConfDetailResp), it defaults to ``start_time + expiration time of the certificate configuration``,
    /// otherwise it defaults to ``start_time + 100 years``.
    ///
    /// 当关联了 [凭证配置](crate::rbum::dto::rbum_cert_conf_dto::RbumCertConfDetailResp) 时，默认为 ``start_time + 凭证配置的过期时间``, 否则默认为 ``start_time + 100年``。
    ///
    /// NOTE: When associated with [certificate configuration](crate::rbum::dto::rbum_cert_conf_dto::RbumCertConfDetailResp) and ``is dynamic sk``, it defaults to ``start_time + 100 years``.
    ///
    /// NOTE: 当关联了 [凭证配置](crate::rbum::dto::rbum_cert_conf_dto::RbumCertConfDetailResp) 且 ``为动态sk时`` 默认为 ``start_time + 100年``
    pub end_time: Option<DateTime<Utc>>,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamThirdPartyCertExtModifyReq {
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub rel_rbum_id: String,
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub ak: String,
    #[oai(validator(min_length = "1", max_length = "255"))]
    pub supplier: String,
    #[oai(validator(min_length = "2", max_length = "10000"))]
    pub sk: Option<String>,
    pub ext: Option<String>,
    /// Certificate effective time
    ///
    /// Default is ``Current time``
    ///
    /// 默认为 ``当前时间``
    ///
    /// 凭证的生效时间
    pub start_time: Option<DateTime<Utc>>,
    /// Certificate expiration time
    ///
    /// When associated with [certificate configuration](crate::rbum::dto::rbum_cert_conf_dto::RbumCertConfDetailResp), it defaults to ``start_time + expiration time of the certificate configuration``,
    /// otherwise it defaults to ``start_time + 100 years``.
    ///
    /// 当关联了 [凭证配置](crate::rbum::dto::rbum_cert_conf_dto::RbumCertConfDetailResp) 时，默认为 ``start_time + 凭证配置的过期时间``, 否则默认为 ``start_time + 100年``。
    ///
    /// NOTE: When associated with [certificate configuration](crate::rbum::dto::rbum_cert_conf_dto::RbumCertConfDetailResp) and ``is dynamic sk``, it defaults to ``start_time + 100 years``.
    ///
    /// NOTE: 当关联了 [凭证配置](crate::rbum::dto::rbum_cert_conf_dto::RbumCertConfDetailResp) 且 ``为动态sk时`` 默认为 ``start_time + 100年``
    pub end_time: Option<DateTime<Utc>>,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamThirdIntegrationSyncAddReq {
    pub account_sync_from: IamCertExtKind,
    pub account_sync_cron: Option<String>,
    pub account_way_to_add: Option<WayToAdd>,
    pub account_way_to_delete: Option<WayToDelete>,
}
#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamThirdIntegrationConfigDto {
    pub account_sync_from: IamCertExtKind,
    /// None表示手动
    pub account_sync_cron: Option<String>,
    pub account_way_to_add: WayToAdd,
    pub account_way_to_delete: WayToDelete,
    // pub org_sync_from: IamCertExtKind,
    // pub org_sync_cron: String,
    //
    // ///组织关联账号
    // pub org_rel_account: bool,
}
#[derive(poem_openapi::Object, Serialize, Deserialize, Debug, Clone)]
pub struct IamThirdIntegrationSyncStatusDto {
    pub total: usize,
    pub success: u64,
    pub failed: u64,
}
#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamCertManageAddReq {
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub ak: String,
    #[oai(validator(min_length = "2", max_length = "10000"))]
    pub sk: Option<String>,
    #[oai(default)]
    pub sk_invisible: Option<bool>,
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub conn_uri: Option<String>,
    #[oai(validator(min_length = "2", max_length = "2000"))]
    pub supplier: String,
    #[oai(validator(min_length = "2", max_length = "10000"))]
    pub ext: Option<String>,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamCertManageModifyReq {
    #[oai(validator(min_length = "2", max_length = "255"))]
    pub ak: String,
    #[oai(validator(min_length = "2", max_length = "10000"))]
    pub sk: Option<String>,
    #[oai(default)]
    pub sk_invisible: Option<bool>,
    #[oai(validator(min_length = "2", max_length = "2000"))]
    pub conn_uri: Option<String>,
    #[oai(validator(min_length = "2", max_length = "10000"))]
    pub ext: Option<String>,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamCertOAuth2AddOrModifyReq {
    #[oai(validator(min_length = "2", max_length = "2000"))]
    pub open_id: TrimString,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamCertLdapAddOrModifyReq {
    // ldap account unique id
    #[oai(validator(min_length = "2", max_length = "2000"))]
    pub ldap_id: TrimString,
    pub status: RbumCertStatusKind,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamCertAkSkAddReq {
    pub tenant_id: String,
    pub app_id: Option<String>,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamCertAkSkResp {
    pub id: String,
    pub ak: String,
    pub sk: String,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamOauth2AkSkResp {
    pub access_token: String,
    pub token_type: Oauth2TokenType,
    pub expires_in: String,
    pub refresh_token: String,
    pub scope: String,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamCertDecodeRequest {
    pub codes: HashSet<String>,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug)]
pub struct IamCertModifyVisibilityRequest {
    pub sk_invisible: bool,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug, Clone)]
pub struct IamCertOAuth2ServiceCodeAddReq {
    #[oai(validator(min_length = "2", max_length = "2000"))]
    pub client_id: TrimString,
    pub state: Option<String>,
    #[oai(validator(min_length = "2", max_length = "2000"))]
    pub scope: TrimString,
    #[oai(validator(min_length = "2", max_length = "2000"))]
    pub redirect_uri: TrimString,
    #[oai(default)]
    pub response_type: OAuth2ResponseType,
}

#[derive(poem_openapi::Object, Serialize, Deserialize, Debug, Clone)]
pub struct IamCertOAuth2ServiceCodeVerifyReq {
    pub grant_type: Oauth2GrantType,
    pub code: String,
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: Option<String>,
}

// 新增：刷新令牌请求
#[derive(poem_openapi::Object, Serialize, Deserialize, Debug, Clone)]
pub struct IamCertOAuth2ServiceRefreshTokenReq {
    pub grant_type: Oauth2GrantType,
    pub refresh_token: String,
    pub client_id: String,
    pub client_secret: Option<String>,
    pub scope: Option<String>,
}

// 改进令牌响应
#[derive(poem_openapi::Object, Serialize, Deserialize, Debug, Clone)]
pub struct IamOauth2TokenResp {
    pub access_token: String,
    pub token_type: Oauth2TokenType,
    pub expires_in: i64,
    pub refresh_token: Option<String>,
    pub scope: Option<String>,
}

// OAuth2 授权响应
#[derive(poem_openapi::Object, Serialize, Deserialize, Debug, Clone)]
pub struct IamOauth2AuthorizeResp {
    pub redirect_url: String,
}

/// OAuth2 用户信息响应（Provider 侧，供接入方据此映射本地账号）
#[derive(poem_openapi::Object, Serialize, Deserialize, Debug, Clone)]
pub struct IamOauth2UserInfoResp {
    /// 身份提供方标识，固定为 bios IAM
    pub provider: String,
    /// 唯一主体标识，等于 Provider 侧账号 ID（接入方应据此建立绑定关系）
    pub sub: String,
    /// 账号所属租户 ID（own_paths），全局账号为空字符串
    pub tenant_id: String,
    /// 账号名称
    pub name: String,
    /// 登录用户名（Provider 侧用户密码凭证的 ak，若有）
    pub user_name: Option<String>,
    /// 邮箱（若有）
    pub mail: Option<String>,
    /// 手机号（若有）
    pub phone: Option<String>,
    /// 员工工号（若有）
    pub employee_no: Option<String>,
    /// 证件号（若有）
    pub id_card_no: Option<String>,
    /// 账号是否已禁用/注销
    pub disabled: bool,
}

/// OAuth2 应用列表响应，仅返回接入方需要的应用字段。
#[derive(poem_openapi::Object, Serialize, Deserialize, Debug, Clone)]
pub struct IamOauth2AppResp {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub kind: crate::basic::dto::iam_app_dto::IamAppKind,
    pub description: Option<String>,
}

/// OAuth2 应用角色成员列表响应。
#[derive(poem_openapi::Object, Serialize, Deserialize, Debug, Clone)]
pub struct IamOauth2RoleMemberResp {
    pub id: String,
    pub name: String,
    pub avatar: String,
}

/// 通过 Redis 与 Gateway Auth 共享的 OAuth2 访问令牌元数据。
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct IamOauth2TokenMeta {
    pub version: u8,
    pub client_id: String,
    pub scopes: Vec<String>,
}

/// OAuth2 令牌内省请求
#[derive(poem_openapi::Object, Serialize, Deserialize, Debug, Clone)]
pub struct IamOauth2IntrospectReq {
    pub token: String,
}

/// OAuth2 令牌内省响应
#[derive(poem_openapi::Object, Serialize, Deserialize, Debug, Clone)]
pub struct IamOauth2IntrospectResp {
    /// 令牌是否有效
    pub active: bool,
    /// 身份提供方标识（仅 active 时返回）
    pub provider: Option<String>,
    /// 主体标识，等于 Provider 侧账号 ID（仅 active 时返回）
    pub sub: Option<String>,
}

/// 临时脚本：为仅有 LDAP 凭证、无 UserPwd 的账号补全 UserPwd 后的单条结果
#[derive(poem_openapi::Object, Serialize, Deserialize, Debug, Clone)]
pub struct IamCiLdapBootstrapUserPwdItemResp {
    /// 账号对应 rbum_item 的 name
    pub account_name: String,
    /// UserPwd 凭证的 ak（与 LDAP 侧登录名一致，必要时已去重改名）
    pub ak: String,
    /// 生成的 UserPwd 明文密码
    pub password_plain: String,
}

/// 临时脚本：为仅有 LDAP 凭证、无 UserPwd 的账号批量补全 UserPwd 的返回
#[derive(poem_openapi::Object, Serialize, Deserialize, Debug, Clone)]
pub struct IamCiLdapBootstrapUserPwdResp {
    pub items: Vec<IamCiLdapBootstrapUserPwdItemResp>,
}

/// 定时脚本：三方凭证到期提醒 — 已发送记录
#[derive(poem_openapi::Object, Serialize, Deserialize, Debug, Clone)]
pub struct IamCcThirdPartyCertExpiryNotifyItemResp {
    pub cert_id: String,
    pub account_id: String,
    pub supplier: String,
    pub end_time: DateTime<Utc>,
    pub remaining_days: i64,
}

/// 定时脚本：三方凭证到期提醒 — 跳过记录
#[derive(poem_openapi::Object, Serialize, Deserialize, Debug, Clone)]
pub struct IamCcThirdPartyCertExpiryNotifySkippedItemResp {
    pub cert_id: String,
    pub account_id: String,
    pub reason: String,
}

/// 定时脚本：三方凭证到期提醒返回
#[derive(poem_openapi::Object, Serialize, Deserialize, Debug, Clone)]
pub struct IamCcThirdPartyCertExpiryNotifyResp {
    pub sent: Vec<IamCcThirdPartyCertExpiryNotifyItemResp>,
    pub skipped: Vec<IamCcThirdPartyCertExpiryNotifySkippedItemResp>,
}
