use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Manager, Runtime};

pub fn install_menu<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let about = PredefinedMenuItem::about(app, Some("About APForge"), None)?;
    let settings = MenuItem::with_id(app, "settings", "设置…", true, Some("CmdOrCtrl+,"))?;
    let hide = PredefinedMenuItem::hide(app, Some("Hide APForge"))?;
    let hide_others = PredefinedMenuItem::hide_others(app, None)?;
    let show_all = PredefinedMenuItem::show_all(app, None)?;
    let quit = PredefinedMenuItem::quit(app, Some("Quit APForge"))?;
    let app_menu = Submenu::with_items(
        app,
        "APForge",
        true,
        &[
            &about,
            &PredefinedMenuItem::separator(app)?,
            &settings,
            &PredefinedMenuItem::separator(app)?,
            &hide,
            &hide_others,
            &show_all,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    let import = MenuItem::with_id(app, "import", "导入试卷…", true, Some("CmdOrCtrl+I"))?;
    let new_exam = MenuItem::with_id(app, "new_exam", "新建试卷", true, Some("CmdOrCtrl+N"))?;
    let export_pdf = MenuItem::with_id(app, "export_pdf", "导出…", true, None::<&str>)?;
    let close = PredefinedMenuItem::close_window(app, Some("Close"))?;
    let file_menu = Submenu::with_items(
        app,
        "File",
        true,
        &[&import, &new_exam, &export_pdf, &PredefinedMenuItem::separator(app)?, &close],
    )?;

    let undo = PredefinedMenuItem::undo(app, None)?;
    let redo = PredefinedMenuItem::redo(app, None)?;
    let cut = PredefinedMenuItem::cut(app, None)?;
    let copy = PredefinedMenuItem::copy(app, None)?;
    let paste = PredefinedMenuItem::paste(app, None)?;
    let select_all = PredefinedMenuItem::select_all(app, None)?;
    let find = MenuItem::with_id(app, "find", "查找", true, Some("CmdOrCtrl+F"))?;
    let edit_menu = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &undo,
            &redo,
            &PredefinedMenuItem::separator(app)?,
            &cut,
            &copy,
            &paste,
            &select_all,
            &PredefinedMenuItem::separator(app)?,
            &find,
        ],
    )?;

    let toggle_sidebar = MenuItem::with_id(app, "toggle_sidebar", "显示或隐藏侧栏", true, None::<&str>)?;
    let toggle_inspector = MenuItem::with_id(
        app,
        "toggle_inspector",
        "显示或隐藏详情",
        true,
        Some("CmdOrCtrl+Alt+I"),
    )?;
    let search = MenuItem::with_id(app, "search", "搜索", true, Some("CmdOrCtrl+K"))?;
    let fullscreen = PredefinedMenuItem::fullscreen(app, None)?;
    let zoom_in = MenuItem::with_id(app, "zoom_in", "放大", true, Some("CmdOrCtrl+="))?;
    let zoom_out = MenuItem::with_id(app, "zoom_out", "缩小", true, Some("CmdOrCtrl+-"))?;
    let zoom_reset = MenuItem::with_id(app, "zoom_reset", "实际大小", true, Some("CmdOrCtrl+0"))?;
    let view_import = MenuItem::with_id(app, "view_import", "导入与核对", true, None::<&str>)?;
    let view_bank = MenuItem::with_id(app, "view_bank", "题库", true, None::<&str>)?;
    let view_studio = MenuItem::with_id(app, "view_studio", "组卷", true, None::<&str>)?;
    let view_history = MenuItem::with_id(app, "view_history", "历史试卷", true, None::<&str>)?;
    let view_menu = Submenu::with_items(
        app,
        "View",
        true,
        &[
            &toggle_sidebar,
            &toggle_inspector,
            &search,
            &fullscreen,
            &PredefinedMenuItem::separator(app)?,
            &zoom_in,
            &zoom_out,
            &zoom_reset,
            &PredefinedMenuItem::separator(app)?,
            &view_import,
            &view_bank,
            &view_studio,
            &view_history,
        ],
    )?;

    let compile = MenuItem::with_id(app, "compile", "生成预览", true, Some("CmdOrCtrl+R"))?;
    let approve = MenuItem::with_id(app, "approve", "通过并入库", true, None::<&str>)?;
    let add_to_exam = MenuItem::with_id(app, "add_to_exam", "加入试卷", true, None::<&str>)?;
    let reveal = MenuItem::with_id(app, "reveal_bank", "在题库中显示", true, None::<&str>)?;
    let exam_menu = Submenu::with_items(
        app,
        "试卷",
        true,
        &[&compile, &approve, &add_to_exam, &reveal],
    )?;

    let minimize = PredefinedMenuItem::minimize(app, None)?;
    let zoom = PredefinedMenuItem::maximize(app, Some("Zoom"))?;
    let window_menu = Submenu::with_items(app, "Window", true, &[&minimize, &zoom])?;

    let help_item = MenuItem::with_id(app, "help", "APForge 帮助", true, Some("CmdOrCtrl+Shift+/"))?;
    let help_menu = Submenu::with_items(app, "Help", true, &[&help_item])?;

    let menu = Menu::with_items(
        app,
        &[
            &app_menu,
            &file_menu,
            &edit_menu,
            &view_menu,
            &exam_menu,
            &window_menu,
            &help_menu,
        ],
    )?;
    app.set_menu(menu)?;
    Ok(())
}

pub fn handle_menu<R: Runtime>(app: &AppHandle<R>, id: &str) {
    match id {
        "settings" => {
            let _ = open_settings(app);
        }
        other => {
            let _ = app.emit("menu", other.to_string());
        }
    }
}

pub fn open_settings<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    if let Some(existing) = app.get_webview_window("settings") {
        existing.set_focus()?;
        return Ok(());
    }
    let _settings = tauri::WebviewWindowBuilder::new(
        app,
        "settings",
        tauri::WebviewUrl::App("index.html?window=settings".into()),
    )
    .title("APForge 设置")
    .inner_size(780.0, 680.0)
    .min_inner_size(640.0, 540.0)
    .resizable(true)
    .minimizable(true)
    .maximizable(false)
    .build()?;
    #[cfg(not(target_os = "macos"))]
    {
        let _ = _settings.remove_menu();
    }
    Ok(())
}
