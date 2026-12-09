use crate::error::ApiResult;
use crate::ApiState;
use axum::extract::State;
use axum::Json;
use serde_json::{json, Value};

pub async fn get_all(State(s): State<ApiState>) -> ApiResult<Json<Value>> {
    Ok(Json(
        s.call(|e| {
            let profiles: Vec<_> = e.profiles().cloned().collect();
            let macros: Vec<_> = e.macros().cloned().collect();
            json!({ "settings": e.settings(), "profiles": profiles, "macros": macros })
        })
        .await?,
    ))
}
