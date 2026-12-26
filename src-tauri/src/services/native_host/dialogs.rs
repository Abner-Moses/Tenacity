//! Message boxes and file dialogs (tauri-plugin-dialog). They block: never call them on the main thread.

use std::path::{Path, PathBuf};

use serde_json::{Value as Json, json};
use tauri::{AppHandle, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, MessageDialogButtons, MessageDialogKind, MessageDialogResult};
use vscode_ipc::CallError;

pub fn show_message_box(app: &AppHandle, parent: &WebviewWindow, options: &Json) -> Result<Json, CallError> {
	let labels: Vec<String> = options["buttons"].as_array().into_iter().flatten().filter_map(|b| b.as_str().map(str::to_owned)).collect();
	let cancel_id = options["cancelId"].as_u64().map(|i| i as usize);
	let (buttons, shown, picked) = message_buttons(&labels, cancel_id);
	let kind = match options["type"].as_str() {
		Some("warning") => MessageDialogKind::Warning,
		Some("error") => MessageDialogKind::Error,
		_ => MessageDialogKind::Info,
	};
	let text = match options["detail"].as_str().filter(|d| !d.is_empty()) {
		Some(detail) => format!("{}\n\n{detail}", options["message"].as_str().unwrap_or_default()),
		None => options["message"].as_str().unwrap_or_default().to_owned(),
	};
	let mut dialog = app.dialog().message(text).kind(kind).buttons(buttons);
	if let Some(title) = options["title"].as_str() {
		dialog = dialog.title(title);
	}
	let result = dialog.parent(parent).blocking_show_with_result();
	// shortcut: no checkbox in tauri-plugin-dialog; checkboxChecked is always false.
	Ok(json!({ "response": answer_index(&shown, &picked, &result, cancel_id), "checkboxChecked": false }))
}

/// A configured file dialog from `defaultPath`, `title` and `filters` of the Electron options.
pub fn file_dialog(app: &AppHandle, parent: &WebviewWindow, options: &Json) -> FileDialogBuilder<tauri::Wry> {
	let mut dialog = app.dialog().file().set_parent(parent);
	if let Some(title) = options["title"].as_str() {
		dialog = dialog.set_title(title);
	}
	if let Some(default) = options["defaultPath"].as_str().map(Path::new) {
		if default.is_dir() {
			dialog = dialog.set_directory(default);
		} else {
			if let Some(parent) = default.parent() {
				dialog = dialog.set_directory(parent);
			}
			if let Some(name) = default.file_name() {
				dialog = dialog.set_file_name(name.to_string_lossy());
			}
		}
	}
	let filters: Vec<(&str, Vec<&str>)> = options["filters"].as_array().into_iter().flatten()
		.map(|f| (f["name"].as_str().unwrap_or_default(), f["extensions"].as_array().into_iter().flatten().filter_map(Json::as_str).collect()))
		.collect();
	// Electron treats `*` as "any type"; the plugin has no such filter, so none means any.
	if !filters.iter().any(|(_, exts)| exts.contains(&"*")) {
		for (name, extensions) in &filters {
			dialog = dialog.add_filter(*name, extensions);
		}
	}
	dialog
}

pub fn pick(app: &AppHandle, parent: &WebviewWindow, options: &Json, folders: bool, multiple: bool) -> Vec<PathBuf> {
	let dialog = file_dialog(app, parent, options);
	let picked = match (folders, multiple) {
		(true, true) => dialog.blocking_pick_folders(),
		(true, false) => dialog.blocking_pick_folder().map(|p| vec![p]),
		(false, true) => dialog.blocking_pick_files(),
		(false, false) => dialog.blocking_pick_file().map(|p| vec![p]),
	};
	picked.into_iter().flatten().filter_map(|p| p.into_path().ok()).collect()
}

/// The plugin's button set for the labels, the labels shown, and each shown button's original index.
/// shortcut: at most 3 buttons (tauri-plugin-dialog); extra middle buttons are dropped.
fn message_buttons(labels: &[String], cancel_id: Option<usize>) -> (MessageDialogButtons, Vec<String>, Vec<usize>) {
	let mut picked: Vec<usize> = (0..labels.len()).collect();
	if labels.len() > 3 {
		let cancel = cancel_id.filter(|c| (2..labels.len()).contains(c)).unwrap_or(labels.len() - 1);
		picked = vec![0, 1, cancel];
	}
	let mut shown: Vec<String> = picked.iter().map(|&i| super::super::strip_mnemonics(&labels[i])).collect();
	if shown.is_empty() {
		shown.push("OK".into());
		picked.push(0);
	}
	let buttons = match shown.as_slice() {
		[a] => MessageDialogButtons::OkCustom(a.clone()),
		[a, b] => MessageDialogButtons::OkCancelCustom(a.clone(), b.clone()),
		[a, b, c] => MessageDialogButtons::YesNoCancelCustom(a.clone(), b.clone(), c.clone()),
		_ => unreachable!(),
	};
	(buttons, shown, picked)
}

/// The original index of the clicked button; a dismissed dialog gives `cancelId`, else the last button.
fn answer_index(shown: &[String], picked: &[usize], result: &MessageDialogResult, cancel_id: Option<usize>) -> usize {
	match result {
		MessageDialogResult::Custom(label) => shown.iter().position(|s| s == label).map(|i| picked[i]),
		_ => None,
	}
	.unwrap_or_else(|| cancel_id.filter(|i| picked.contains(i)).unwrap_or(picked[picked.len() - 1]))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn message_box_answers_map_to_button_indexes() {
		let labels: Vec<String> = ["Save", "Don't Save", "Cancel"].map(String::from).to_vec();
		let (_, shown, picked) = message_buttons(&labels, None);
		let custom = |l: &str| MessageDialogResult::Custom(l.into());
		assert_eq!(answer_index(&shown, &picked, &custom("Don't Save"), None), 1);
		assert_eq!(answer_index(&shown, &picked, &MessageDialogResult::Cancel, Some(1)), 1, "dismiss uses cancelId");
		assert_eq!(answer_index(&shown, &picked, &MessageDialogResult::Cancel, None), 2, "else the last button");
		assert_eq!(message_buttons(&[], None).1, ["OK"]);
	}
	#[test]
	fn more_than_three_buttons_keep_the_cancel_button() {
		let labels: Vec<String> = ["A", "B", "C", "Cancel"].map(String::from).to_vec();
		let (_, shown, picked) = message_buttons(&labels, Some(3));
		assert_eq!(shown, ["A", "B", "Cancel"]);
		assert_eq!(answer_index(&shown, &picked, &MessageDialogResult::Custom("Cancel".into()), Some(3)), 3);
	}
}
