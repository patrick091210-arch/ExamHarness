use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Manager, Runtime};

pub fn install_menu<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let about = PredefinedMenuItem::about(app, Some("About APForge"), None)?;
    let settings = MenuItem::with_id(app, "settings", "Settings…", true, Some("CmdOrCtrl+,"))?;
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

    let import = MenuItem::with_id(app, "import", "Import…", true, Some("CmdOrCtrl+I"))?;
    let new_exam = MenuItem::with_id(app, "new_exam", "New Exam", true, Some("CmdOrCtrl+N"))?;
    let export_pdf = MenuItem::with_id(app, "export_pdf", "Export PDF…", true, None::<&str>)?;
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
    let find = MenuItem::with_id(app, "find", "Find", true, Some("CmdOrCtrl+F"))?;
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

    let toggle_sidebar = MenuItem::with_id(app, "toggle_sidebar", "Show/Hide Sidebar", true, None::<&str>)?;
    let toggle_inspector = MenuItem::with_id(
        app,
        "toggle_inspector",
        "Show/Hide Inspector",
        true,
        Some("CmdOrCtrl+Alt+I"),
    )?;
    let search = MenuItem::with_id(app, "search", "Search", true, Some("CmdOrCtrl+K"))?;
    let fullscreen = PredefinedMenuItem::fullscreen(app, None)?;
    let view_import = MenuItem::with_id(app, "view_import", "Import & Review", true, None::<&str>)?;
    let view_bank = MenuItem::with_id(app, "view_bank", "Question Bank", true, None::<&str>)?;
    let view_studio = MenuItem::with_id(app, "view_studio", "Exam Studio", true, None::<&str>)?;
    let view_history = MenuItem::with_id(app, "view_history", "Exam History", true, None::<&str>)?;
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
            &view_import,
            &view_bank,
            &view_studio,
            &view_history,
        ],
    )?;

    let compile = MenuItem::with_id(app, "compile", "Compile Preview", true, Some("CmdOrCtrl+R"))?;
    let approve = MenuItem::with_id(app, "approve", "Approve Question", true, None::<&str>)?;
    let add_to_exam = MenuItem::with_id(app, "add_to_exam", "Add to Exam", true, None::<&str>)?;
    let reveal = MenuItem::with_id(app, "reveal_bank", "Reveal in Bank", true, None::<&str>)?;
    let exam_menu = Submenu::with_items(
        app,
        "Exam",
        true,
        &[&compile, &approve, &add_to_exam, &reveal],
    )?;

    let minimize = PredefinedMenuItem::minimize(app, None)?;
    let zoom = PredefinedMenuItem::maximize(app, Some("Zoom"))?;
    let window_menu = Submenu::with_items(app, "Window", true, &[&minimize, &zoom])?;

    let help_item = MenuItem::with_id(app, "help", "APForge Help", true, Some("CmdOrCtrl+Shift+/"))?;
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
    .title("APForge Settings")
    .inner_size(640.0, 620.0)
    .resizable(false)
    .minimizable(false)
    .maximizable(false)
    .build()?;
    #[cfg(not(target_os = "macos"))]
    {
        let _ = _settings.remove_menu();
    }
    Ok(())
}
