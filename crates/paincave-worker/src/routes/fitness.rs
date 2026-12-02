//! `/api/fitness/*` routes: PMC + MMP + CP overview and 7d/60d biometrics history.

use crate::auth::require_ui_auth;
use crate::runtime::{AppRequest, AppResponse, HttpMethod, Runtime};
use crate::services::fitness_service::{get_biometrics_history, get_fitness_overview};

/// Dispatch all `/api/fitness/*` routes.
pub async fn handle_fitness_routes(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let path = req.path();
    let days = req.query_param("days").and_then(|s| s.parse::<i64>().ok());

    match (req.method, path.as_str()) {
        (HttpMethod::Get, "/api/fitness/overview") => {
            match get_fitness_overview(rt, &auth.user_id, days.unwrap_or(42)).await {
                Ok(data) => AppResponse::json(200, &data),
                Err(e) => AppResponse::error(500, e),
            }
        }
        (HttpMethod::Get, "/api/fitness/biometrics") => {
            match get_biometrics_history(rt, &auth.user_id, days.unwrap_or(30)).await {
                Ok(data) => AppResponse::json(200, &data),
                Err(e) => AppResponse::error(500, e),
            }
        }
        _ => AppResponse::error(404, "Not found"),
    }
}
