use serde::Serialize;
use tauri::{AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

#[derive(Debug, Clone, Serialize)]
pub struct MonitorInfo {
    pub index: usize,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub is_primary: bool,
}

pub fn list_monitors(app: &AppHandle) -> Result<Vec<MonitorInfo>, String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window unavailable".to_string())?;
    let primary_pos = win.primary_monitor().ok().flatten().map(|m| *m.position());
    let monitors = win.available_monitors().map_err(|e| e.to_string())?;

    Ok(monitors
        .into_iter()
        .enumerate()
        .map(|(index, m)| {
            let pos = *m.position();
            let size = *m.size();
            let is_primary = primary_pos
                .map(|p| p.x == pos.x && p.y == pos.y)
                .unwrap_or(index == 0);
            MonitorInfo {
                index,
                name: m
                    .name()
                    .cloned()
                    .unwrap_or_else(|| format!("Display {}", index + 1)),
                width: size.width,
                height: size.height,
                x: pos.x,
                y: pos.y,
                is_primary,
            }
        })
        .collect())
}

/// Opens or focuses the dedicated multi-monitor Stage Display window (`stage-display`),
/// positioning it cleanly onto the chosen monitor (HDMI/SDI DSM/Confidence output) and enabling fullscreen.
pub fn open_stage_display(
    app: &AppHandle,
    monitor_index: Option<usize>,
    fullscreen: bool,
    stage_url: Option<String>,
) -> Result<(), String> {
    let target_pos = if let Some(idx) = monitor_index {
        list_monitors(app)?
            .into_iter()
            .find(|m| m.index == idx)
            .map(|m| PhysicalPosition::new(m.x, m.y))
    } else {
        None
    };

    if let Some(existing) = app.get_webview_window("stage-display") {
        if let Some(pos) = target_pos {
            let _ = existing.set_fullscreen(false);
            let _ = existing.set_position(pos);
        }
        let _ = existing.set_fullscreen(fullscreen);
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(());
    }

    let webview_url = match stage_url {
        Some(url) => {
            WebviewUrl::External(url.parse().map_err(|e| format!("invalid stage URL: {e}"))?)
        }
        None => WebviewUrl::App("index.html#stage".into()),
    };
    let mut builder = WebviewWindowBuilder::new(app, "stage-display", webview_url)
        .title("ShowTimer — Stage Display")
        .decorations(!fullscreen)
        .inner_size(1280.0, 720.0);

    if let Some(pos) = target_pos {
        builder = builder.position(pos.x as f64, pos.y as f64);
    }

    let stage_win = builder.build().map_err(|e| e.to_string())?;
    if let Some(pos) = target_pos {
        let _ = stage_win.set_position(pos);
    }
    if fullscreen {
        let _ = stage_win.set_fullscreen(true);
    }
    Ok(())
}

pub fn close_stage_display(app: &AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("stage-display") {
        win.close().map_err(|e| e.to_string())?;
    }
    Ok(())
}
