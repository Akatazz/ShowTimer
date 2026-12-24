use std::time::Duration;

use reqwest::Method;

use crate::config::HttpWebhookTarget;
use crate::template::TemplateContext;

/// Executes a non-blocking outbound HTTP webhook with template variable rendering
/// and a strict timeout so a sluggish remote endpoint can never stall the show timer.
pub async fn send_http_webhook(
    client: &reqwest::Client,
    target: &HttpWebhookTarget,
    method_str: &str,
    path_template: Option<&str>,
    body_template: Option<&str>,
    ctx: &TemplateContext,
) -> Result<String, String> {
    let base = target.base_url.trim_end_matches('/');
    let url = match path_template {
        Some(p) if !p.trim().is_empty() => {
            let rendered_path = ctx.render(p);
            if rendered_path.starts_with("http://") || rendered_path.starts_with("https://") {
                rendered_path
            } else {
                format!("{base}/{}", rendered_path.trim_start_matches('/'))
            }
        }
        _ => base.to_string(),
    };

    let method = Method::from_bytes(method_str.trim().to_ascii_uppercase().as_bytes())
        .unwrap_or(Method::POST);

    let mut req = client
        .request(method.clone(), &url)
        .timeout(Duration::from_millis(target.timeout_ms.clamp(250, 15_000)));

    if let Some(ref auth) = target.auth_header
        && !auth.trim().is_empty()
    {
        req = req.header("Authorization", auth.trim());
    }

    if let Some(body_tpl) = body_template {
        let rendered_body = ctx.render(body_tpl);
        req = req
            .header("Content-Type", "application/json")
            .body(rendered_body);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Webhook {method} {url} failed: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("Webhook {method} {url} returned HTTP {status}"));
    }
    Ok(format!("HTTP {method} {url} -> {status}"))
}
