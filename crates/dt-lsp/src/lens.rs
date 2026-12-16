use tower_lsp::lsp_types::*;

use dt_index::Index;

use crate::nav;

fn open_notes_lens(range: Range, title: String, targets: &[nav::NoteTarget]) -> Option<CodeLens> {
    Some(CodeLens {
        range,
        command: Some(Command {
            title,
            command: nav::OPEN_NOTES.to_string(),
            arguments: Some(vec![serde_json::to_value(targets).ok()?]),
        }),
        data: None,
    })
}

/// Handle textDocument/codeLens: a file-level note count at line 0 and
/// "2 notes" above each documented symbol. Title-similarity guesses get no
/// lens. Clicking runs `doctrack.openNotes` with the note lines, which opens
/// the note or asks which one.
pub fn handle_code_lens(index: &Index, params: CodeLensParams) -> Option<Vec<CodeLens>> {
    let path = params.text_document.uri.to_file_path().ok()?;
    if path.starts_with(&index.vault_root) {
        return None;
    }

    let mut lenses = Vec::new();
    let file_targets = nav::file_note_targets(index, &path);
    if !file_targets.is_empty() {
        let title = match file_targets.len() {
            1 => "1 file note".to_string(),
            n => format!("{n} file notes"),
        };
        let zero = Position::new(0, 0);
        if let Some(lens) = open_notes_lens(Range::new(zero, zero), title, &file_targets) {
            lenses.push(lens);
        }
    }

    let symbols = index
        .code_symbols
        .get(&path)
        .map(|s| s.value().clone())
        .unwrap_or_default();
    for sym in &symbols {
        let targets: Vec<nav::NoteTarget> = nav::naming(index, &path, sym, true)
            .iter()
            .filter_map(nav::Mention::target)
            .collect();
        if targets.is_empty() {
            continue;
        }
        let title = match targets.len() {
            1 => "1 note".to_string(),
            n => format!("{n} notes"),
        };
        if let Some(lens) = open_notes_lens(nav::name_range(sym), title, &targets) {
            lenses.push(lens);
        }
    }
    Some(lenses)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;

    #[test]
    fn documented_symbols_and_files_get_note_count_lenses() {
        let fx = Fixture::new("lens");
        let lenses = handle_code_lens(
            &fx.index,
            CodeLensParams {
                text_document: TextDocumentIdentifier {
                    uri: fx.uri("src/lib.rs"),
                },
                work_done_progress_params: Default::default(),
                partial_result_params: Default::default(),
            },
        )
        .unwrap();
        let at = |line: u32| lenses.iter().find(|l| l.range.start.line == line);

        let file_lens = at(0).expect("file lens on line 0");
        let file_cmd = file_lens.command.as_ref().unwrap();
        assert_eq!(file_cmd.command, "doctrack.openNotes");
        assert_eq!(file_cmd.title, "2 file notes");
        let file_targets: Vec<nav::NoteTarget> =
            serde_json::from_value(file_cmd.arguments.as_ref().unwrap()[0].clone()).unwrap();
        assert_eq!(file_targets.len(), 2);
        assert_eq!(file_targets[0].title, "Store");
        assert_eq!(file_targets[0].line, 0);

        let helper = at(12).expect("helper lens");
        let cmd = helper.command.as_ref().unwrap();
        assert_eq!(cmd.command, "doctrack.openNotes");
        assert_eq!(cmd.title, "2 notes");
        let targets: Vec<nav::NoteTarget> =
            serde_json::from_value(cmd.arguments.as_ref().unwrap()[0].clone()).unwrap();
        assert_eq!(targets[0].line, 15);
        assert!(at(2).is_some(), "Index::new is documented");
        assert!(at(16).is_none(), "undocumented gets no lens");
    }

    #[test]
    fn undocumented_file_gets_no_lenses() {
        let fx = Fixture::new("lens-empty");
        std::fs::write(fx.abs("src/plain.rs"), "pub fn plain() {}\n").unwrap();
        let index = Index::new(fx.root.clone(), fx.root.join(".doctrack"));
        index.build().unwrap();
        let lenses = handle_code_lens(
            &index,
            CodeLensParams {
                text_document: TextDocumentIdentifier {
                    uri: fx.uri("src/plain.rs"),
                },
                work_done_progress_params: Default::default(),
                partial_result_params: Default::default(),
            },
        )
        .unwrap();
        assert!(lenses.is_empty(), "{lenses:?}");
    }
}
