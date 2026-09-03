use crate::errors::AppError;

/// Open a native directory picker and return the selected path, or `None`
/// if the user cancelled.
///
/// Used by the frontend to let users choose where converted files go.
/// Returning `Option<String>` (rather than an error) keeps "user pressed
/// cancel" a normal outcome, not an exceptional one.
#[tauri::command]
pub async fn choose_output_directory(
    app: tauri::AppHandle,
) -> Result<Option<String>, AppError> {
    use tauri_plugin_dialog::DialogExt;

    let picked = app
        .dialog()
        .file()
        .set_title("Choose output folder")
        .blocking_pick_folder();

    Ok(picked.and_then(|p| {
        p.into_path()
            .ok()
            .map(|path| path.to_string_lossy().to_string())
    }))
}

#[cfg(test)]
mod tests {
    // The dialog command requires a live Tauri app; we can't unit-test the
    // picker itself. The "user cancelled" path is exercised by the frontend
    // (it gets `None` back and shows the default "follow input" behaviour).
    // Keeping this module's tests to a compilation smoke check only.
}
