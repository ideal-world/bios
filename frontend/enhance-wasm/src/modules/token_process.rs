use crate::{constants::SESSION_CONFIG, initializer, mini_tardis::basic::TardisResult};

pub fn set_token(token: &str, refresh_token: Option<String>, new_login: bool) -> TardisResult<()> {
    let mut config_container = SESSION_CONFIG.write().unwrap();
    let session_config = config_container.as_mut().unwrap();
    if new_login {
        session_config.login_id = if refresh_token.is_some() { Some(crate::mini_tardis::crypto::key::rand_16_hex()?) } else { None };
    }
    session_config.token = Some(token.to_string());
    session_config.refresh_token = refresh_token;
    initializer::change_behavior(session_config, false)
}

pub fn remove_token() -> TardisResult<()> {
    let mut config_container = SESSION_CONFIG.write().unwrap();
    let session_config = config_container.as_mut().unwrap();
    session_config.login_id = None;
    session_config.token = None;
    session_config.refresh_token = None;
    initializer::change_behavior(session_config, false)
}

pub fn get_token() -> TardisResult<Option<String>> {
    let config = SESSION_CONFIG.read().unwrap();
    if let Some(token) = config.as_ref().unwrap().token.as_ref() {
        Ok(Some(token.to_string()))
    } else {
        Ok(None)
    }
}
