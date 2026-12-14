//! `workspace/executeCommand` handlers. The planning is pure so it can be
//! tested; the server turns each plan into `window/showDocument` requests.

use serde_json::Value;
use tower_lsp::lsp_types::*;

use dt_index::Index;

use crate::nav::{self, NoteTarget};

/// What a command asks the editor to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Plan {
    /// Open this document, at this selection when given.
    Show(ShowDocumentParams),
    /// Ask which of these to open, then show it.
    Pick(Vec<(String, ShowDocumentParams)>),
    /// Nothing to open; tell the user why.
    Nothing(String),
}

fn show_note(t: &NoteTarget) -> ShowDocumentParams {
    let at = Position::new(t.line, 0);
    ShowDocumentParams {
        uri: t.uri.clone(),
        external: Some(false),
        take_focus: Some(true),
        selection: Some(Range { start: at, end: at }),
    }
}

fn show_external(uri: Url) -> ShowDocumentParams {
    ShowDocumentParams {
        uri,
        external: Some(true),
        take_focus: Some(true),
        selection: None,
    }
}

fn pick_or_show(mut options: Vec<(String, ShowDocumentParams)>, none: &str) -> Plan {
    match options.len() {
        0 => Plan::Nothing(none.to_string()),
        1 => Plan::Show(options.remove(0).1),
        _ => Plan::Pick(options),
    }
}

/// `doctrack.openNotes [targets]`: the code lens command.
pub fn plan_open_notes(args: &[Value]) -> Plan {
    let targets: Vec<NoteTarget> = args
        .first()
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    pick_or_show(
        targets
            .iter()
            .map(|t| (t.title.clone(), show_note(t)))
            .collect(),
        "No notes to open.",
    )
}

/// `doctrack.notesForFile [uri]`: the notes for a file, as targets that
/// `doctrack.openNotes` takes. A vault note lists nothing.
pub fn list_notes_for_file(index: &Index, args: &[Value]) -> Vec<NoteTarget> {
    let Some(path) = args
        .first()
        .and_then(Value::as_str)
        .and_then(|s| Url::parse(s).ok())
        .and_then(|u| u.to_file_path().ok())
    else {
        return Vec::new();
    };
    if path.starts_with(&index.vault_root) {
        return Vec::new();
    }
    nav::notes_for_file(index, &path)
        .into_iter()
        .filter_map(|d| {
            Some(NoteTarget {
                uri: Url::from_file_path(&d.note_path).ok()?,
                line: 0,
                title: d.note_title,
            })
        })
        .collect()
}

/// `doctrack.openInObsidian [uri]`: open the current note, or the notes for
/// the current code file, in Obsidian.
pub fn plan_open_in_obsidian(index: &Index, args: &[Value]) -> Plan {
    let Some(path) = args
        .first()
        .and_then(Value::as_str)
        .and_then(|s| Url::parse(s).ok())
        .and_then(|u| u.to_file_path().ok())
    else {
        return Plan::Nothing("Open a file first.".to_string());
    };
    if path.starts_with(&index.vault_root) {
        return match nav::obsidian_link(&path) {
            Some(u) => Plan::Show(show_external(u)),
            None => Plan::Nothing("This note's path can't be linked.".to_string()),
        };
    }
    let options = nav::notes_for_file(index, &path)
        .into_iter()
        .filter_map(|d| {
            Some((
                d.note_title,
                show_external(nav::obsidian_link(&d.note_path)?),
            ))
        })
        .collect();
    pick_or_show(options, "No doctrack note documents this file.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;

    #[test]
    fn notes_for_file_lists_targets_for_code_and_nothing_for_notes() {
        let fx = Fixture::new("cmd-list");
        let lib = serde_json::Value::String(fx.uri("src/lib.rs").to_string());
        let targets = list_notes_for_file(&fx.index, &[lib]);
        let titles: Vec<&str> = targets.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles[0], "Store");
        assert!(titles.contains(&"Other"), "{titles:?}");
        let note = serde_json::Value::String(fx.uri(".doctrack/components/store.md").to_string());
        assert!(list_notes_for_file(&fx.index, &[note]).is_empty());
        assert!(list_notes_for_file(&fx.index, &[]).is_empty());
    }

    #[test]
    fn open_notes_shows_one_note_and_asks_between_several() {
        let fx = Fixture::new("cmd-open");
        let one = NoteTarget {
            uri: fx.uri(".doctrack/components/store.md"),
            line: 15,
            title: "Store".into(),
        };
        let Plan::Show(p) = plan_open_notes(&[serde_json::to_value(vec![&one]).unwrap()]) else {
            panic!("show expected");
        };
        assert_eq!(p.selection.unwrap().start, Position::new(15, 0));
        let two = NoteTarget {
            title: "Other".into(),
            ..one.clone()
        };
        let plan = plan_open_notes(&[serde_json::to_value(vec![&one, &two]).unwrap()]);
        assert!(matches!(plan, Plan::Pick(ref o) if o.len() == 2));
        assert!(matches!(plan_open_notes(&[]), Plan::Nothing(_)));
    }

    #[test]
    fn open_in_obsidian_uses_the_path_form() {
        let fx = Fixture::new("cmd-obsidian");
        let arg = Value::String(fx.uri("src/lib.rs").to_string());
        // Store names the file; Other documents `helper`.
        let Plan::Pick(options) = plan_open_in_obsidian(&fx.index, &[arg]) else {
            panic!("pick expected");
        };
        assert_eq!(options[0].0, "Store");
        let p = &options[0].1;
        assert_eq!(p.external, Some(true));
        assert!(p.uri.as_str().starts_with("obsidian://open?path=/"));
        assert!(p.uri.as_str().ends_with("/.doctrack/components/store.md"));
        let note = Value::String(fx.uri(".doctrack/concepts/other.md").to_string());
        assert!(matches!(
            plan_open_in_obsidian(&fx.index, &[note]),
            Plan::Show(_)
        ));
    }
}
