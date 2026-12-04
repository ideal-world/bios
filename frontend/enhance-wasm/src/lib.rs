use std::collections::HashMap;

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsValue;

use constants::{BIOS_TOKEN, STABLE_CONFIG};
use modules::global_api_process::MixRequest;

mod constants;
mod initializer;
mod mini_tardis;
mod modules;

#[global_allocator]
static ALLOC: wee_alloc::WeeAlloc = wee_alloc::WeeAlloc::INIT;

#[wasm_bindgen]
pub async fn main(service_url: &str, config: JsValue) -> Result<(), JsValue> {
    let strict_security_mode = if config == JsValue::NULL {
        initializer::init(service_url, None).await?
    } else {
        initializer::init(service_url, Some(mini_tardis::serde::jsvalue_to_obj(config)?)).await?
    };
    if !strict_security_mode {
        console_error_panic_hook::set_once();
    }
    Ok(())
}

fn is_refresh_request(method: &str, uri: &str) -> bool {
    method.eq_ignore_ascii_case("post") && uri.split('?').next().unwrap_or_default().trim_start_matches('/') == "iam/cp/token/refresh"
}

#[wasm_bindgen]
/// uri: path?query eg. /iam/ct/xxx?q=1
pub fn on_before_request(method: &str, uri: &str, body: JsValue, headers: JsValue, ignore_token: JsValue) -> Result<JsValue, JsValue> {
    if modules::double_auth_process::need_auth(method, uri)? {
        return Err(JsValue::from(JsError::new("Need double auth.")));
    }
    let body = if body == JsValue::NULL {
        "".to_string()
    } else {
        mini_tardis::serde::jsvalue_to_str(&body)?
    };
    let mut headers = mini_tardis::serde::jsvalue_to_obj::<HashMap<String, String>>(headers)?;
    let ignore_token = if ignore_token == JsValue::NULL {
        false
    } else {
        mini_tardis::serde::jsvalue_to_obj::<bool>(ignore_token)?
    };
    if is_refresh_request(method, uri) {
        headers.retain(|k, _| !k.eq_ignore_ascii_case(BIOS_TOKEN));
    } else if !ignore_token {
        if let Some(token) = modules::token_process::get_token()? {
            headers.insert(BIOS_TOKEN.to_string(), token);
        }
    }
    //skip encrypt_decrypt by exclude_encrypt_decrypt_path
    let config = STABLE_CONFIG.read().unwrap();
    let config = config.as_ref().unwrap();
    let remove_host_uri = if let Some(uri) = uri.strip_prefix('/') { uri } else { uri };
    let path = remove_host_uri.split('?').collect::<Vec<_>>()[0];
    for exclude_path in config.exclude_encrypt_decrypt_path.clone() {
        if path.starts_with(&exclude_path) {
            return Ok(mini_tardis::serde::obj_to_jsvalue(&MixRequest {
                method: method.to_string(),
                uri: uri.to_string(),
                body,
                headers,
            })?);
        }
    }

    let mix_req = if constants::get_strict_security_mode()? {
        modules::global_api_process::mix(method, uri, &body, headers)?
    } else {
        let resp = modules::crypto_process::encrypt(method, uri, &body)?;
        headers.extend(resp.additional_headers);
        MixRequest {
            method: method.to_string(),
            uri: uri.to_string(),
            body: resp.body,
            headers,
        }
    };
    Ok(mini_tardis::serde::obj_to_jsvalue(&mix_req)?)
}

#[wasm_bindgen]
pub fn on_before_response(body: JsValue, headers: JsValue) -> Result<String, JsValue> {
    let body = mini_tardis::serde::jsvalue_to_str(&body)?;
    let body = mini_tardis::basic::remove_quotes(&body);
    let headers = mini_tardis::serde::jsvalue_to_obj(headers)?;
    Ok(modules::crypto_process::decrypt(body, headers)?)
}

#[wasm_bindgen]
pub fn on_response_success(method: &str, uri: &str, body: JsValue) -> Result<(), JsValue> {
    let uri = if uri.starts_with('/') { uri.to_string() } else { format!("/{uri}") };
    let spec_opt = {
        let config = STABLE_CONFIG.read().unwrap();
        let config = config.as_ref().unwrap();
        if is_refresh_request(method, &uri) {
            4
        } else if config.login_req_method.to_lowercase() == method.to_lowercase() && config.login_req_paths.iter().any(|u| uri.starts_with(u)) {
            1
        } else if config.logout_req_method.to_lowercase() == method.to_lowercase() && uri.starts_with(&config.logout_req_path) {
            2
        } else if config.double_auth_req_method.to_lowercase() == method.to_lowercase() && uri.starts_with(&config.double_auth_req_path) {
            3
        } else {
            0
        }
    };
    match spec_opt {
        1 | 4 => {
            let token = js_sys::Reflect::get(&body, &"token".into())?.as_string().ok_or_else(|| JsError::new("Missing login token"))?;
            let refresh_token = js_sys::Reflect::get(&body, &"refresh_token".into())?.as_string();
            modules::token_process::set_token(&token, refresh_token, spec_opt == 1)?;
            if spec_opt == 1 {
                modules::double_auth_process::remove_latest_authed()?;
            }
        }
        2 => {
            modules::token_process::remove_token()?;
            modules::double_auth_process::remove_latest_authed()?;
        }
        3 => {
            modules::double_auth_process::set_latest_authed()?;
        }
        _ => {}
    }
    Ok(())
}

#[wasm_bindgen]
pub fn encrypt(text: &str) -> Result<String, JsValue> {
    Ok(modules::crypto_process::simple_encrypt(text)?)
}

#[wasm_bindgen]
pub fn decrypt(encrypt_text: &str) -> Result<String, JsValue> {
    Ok(modules::crypto_process::simple_decrypt(encrypt_text)?)
}

#[wasm_bindgen]
pub fn get_token() -> Result<String, JsValue> {
    Ok(modules::token_process::get_token()?.unwrap_or_default())
}

#[wasm_bindgen]
pub fn get_refresh_token() -> String {
    constants::SESSION_CONFIG.read().unwrap().as_ref().and_then(|session| session.refresh_token.clone()).unwrap_or_default()
}

#[wasm_bindgen]
pub fn get_login_id() -> String {
    constants::SESSION_CONFIG.read().unwrap().as_ref().and_then(|session| session.login_id.clone()).unwrap_or_default()
}

#[wasm_bindgen]
pub fn clear_login_session() -> Result<(), JsValue> {
    modules::token_process::remove_token()?;
    modules::double_auth_process::remove_latest_authed()?;
    Ok(())
}

/// Re-read the saved pair after acquiring a browser-wide refresh lock.
#[wasm_bindgen]
pub fn sync_login_session() -> Result<(), JsValue> {
    #[cfg(target_arch = "wasm32")]
    {
        let window = web_sys::window().ok_or_else(|| JsError::new("Missing window"))?;
        let storage = if constants::get_strict_security_mode()? { window.session_storage()? } else { window.local_storage()? };
        let Some(storage) = storage else { return Ok(()) };
        if let Some(value) = storage.get_item(constants::BIOS_SESSION_CONFIG)? {
            let decoded = modules::crypto_process::simple_decrypt(&value)?;
            let session = mini_tardis::serde::str_to_obj(&decoded)?;
            *constants::SESSION_CONFIG.write().unwrap() = Some(session);
        }
    }
    Ok(())
}
