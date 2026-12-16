use std::fmt::Write;

use tower_lsp::lsp_types::*;

use dt_index::Index;
use dt_index::nav::RefStatus;

use crate::nav;

const MAX_HOVER_NOTES: usize = 3;

fn markdown(value: String, range: Option<Range>) -> Hover {
    Hover {
        contents: HoverContents::Markup(MarkupContent {
            kind: MarkupKind::Markdown,
            value,
        }),
        range,
    }
}

fn format_note_item(m: &nav::Mention) -> String {
    let d = &m.doc;
    let title = match nav::file_link(&d.note_path, m.range.start.line) {
        Some(u) => format!("[{}]({u})", d.note_title),
        None => format!("**{}**", d.note_title),
    };
    let meta = if d.confidence.is_verified() {
        format!("_({})_", d.note_type)
    } else {
        format!("_({}, {} match)_", d.note_type, d.confidence)
    };
    match nav::obsidian_link(&d.note_path) {
        Some(u) => format!("{title} {meta} · [Obsidian]({u})"),
        None => format!("{title} {meta}"),
    }
}

/// Handle textDocument/hover. In code, only a symbol's declaration name
/// produces a compact list of the notes that name it. In a note, the hover
/// says where the code reference under the cursor points.
pub fn handle_hover(index: &Index, params: HoverParams) -> Option<Hover> {
    let pos = params.text_document_position_params;
    let path = pos.text_document.uri.to_file_path().ok()?;

    if let Some(note) = nav::note(index, &path) {
        return note_hover(index, &note, pos.position);
    }

    let sym = nav::symbol_at(index, &path, pos.position, false)?;
    let mentions = nav::naming(index, &path, &sym, false);
    if mentions.is_empty() {
        return None;
    }

    let content = if mentions.len() == 1 {
        format!("**doctrack:** {}", format_note_item(&mentions[0]))
    } else {
        let mut out = format!("**doctrack** ({} notes):\n", mentions.len());
        for m in mentions.iter().take(MAX_HOVER_NOTES) {
            let _ = writeln!(out, "- {}", format_note_item(m));
        }
        if mentions.len() > MAX_HOVER_NOTES {
            let _ = writeln!(out, "- _…and {} more_", mentions.len() - MAX_HOVER_NOTES);
        }
        out
    };
    Some(markdown(content, Some(nav::name_range(&sym))))
}

fn note_hover(
    index: &Index,
    note: &dt_index::vault::VaultNote,
    position: Position,
) -> Option<Hover> {
    let r = nav::ref_at(index, note, position)?;
    let mut content = String::new();
    let line = |t: &dt_index::nav::NavTarget| {
        let what = match &t.name {
            Some(n) => format!("`{n}` in `{}:{}`", t.file, t.line + 1),
            None => format!("`{}:{}`", t.file, t.line + 1),
        };
        match nav::file_link(&nav::target_path(index, t), t.line) {
            Some(u) => format!("{what} · [Open]({u})"),
            None => what,
        }
    };
    match r.status {
        RefStatus::Resolved => {
            let _ = writeln!(content, "{}", line(r.target.as_ref()?));
        }
        RefStatus::Moved => {
            let _ = writeln!(
                content,
                "**Moved.** `{}` is now {}",
                r.text,
                line(r.target.as_ref()?)
            );
        }
        RefStatus::Ambiguous => {
            let _ = writeln!(
                content,
                "`{}` matches {} definitions. Add its path, as in `` `name` in `path` ``.\n",
                r.text,
                r.targets.len()
            );
            for t in &r.targets {
                let _ = writeln!(content, "- {}", line(t));
            }
        }
        RefStatus::Missing => {
            let _ = writeln!(
                content,
                "**Missing.** `{}` is not defined where the note says.",
                r.text
            );
        }
        RefStatus::Stale => {
            let _ = writeln!(content, "**Stale.** `{}` is not in the project.", r.text);
        }
    }
    Some(markdown(content, Some(nav::span_range(&r.span))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;

    fn hover(fx: &Fixture, rel: &str, line: u32, ch: u32) -> Option<(String, Option<Range>)> {
        let params = HoverParams {
            text_document_position_params: fx.pos(rel, line, ch),
            work_done_progress_params: Default::default(),
        };
        handle_hover(&fx.index, params).map(|h| match h.contents {
            HoverContents::Markup(m) => (m.value, h.range),
            _ => panic!("markdown expected"),
        })
    }

    #[test]
    fn symbol_name_shows_compact_single_and_multi_note_cards() {
        let fx = Fixture::new("hover-compact");
        // Single note on `Index::new` (line 2, `new` at cols 7..10).
        let (text, range) = hover(&fx, "src/lib.rs", 2, 8).unwrap();
        assert!(!text.contains("###"), "{text}");
        assert!(text.starts_with("**doctrack:** [Store](file://"), "{text}");
        assert!(text.contains("store.md#L15) _(component)_"), "{text}");
        assert!(
            text.contains(" · [Obsidian](obsidian://open?path="),
            "{text}"
        );
        let range = range.unwrap();
        assert_eq!(range.start, Position::new(2, 7));
        assert_eq!(range.end, Position::new(2, 10));

        // Multiple notes on `helper` (line 12, `helper` at cols 7..13).
        let (text, _) = hover(&fx, "src/lib.rs", 12, 8).unwrap();
        assert!(text.starts_with("**doctrack** (2 notes):\n"), "{text}");
        assert!(text.contains("- [Store](file://"), "{text}");
        assert!(text.contains("- [Other](file://"), "{text}");
    }

    #[test]
    fn symbol_hover_caps_list_at_three_notes() {
        let fx = Fixture::new("hover-cap");
        for (name, title) in [("extra1.md", "Extra One"), ("extra2.md", "Extra Two")] {
            std::fs::write(
                fx.abs(&format!(".doctrack/concepts/{name}")),
                format!(
                    "---\ntype: concept\nsummary: \"{title}\"\n---\n# {title}\n\nUses `helper`.\n"
                ),
            )
            .unwrap();
        }
        let index = Index::new(fx.root.clone(), fx.root.join(".doctrack"));
        index.build().unwrap();
        let params = HoverParams {
            text_document_position_params: fx.pos("src/lib.rs", 12, 8),
            work_done_progress_params: Default::default(),
        };
        let HoverContents::Markup(m) = handle_hover(&index, params).unwrap().contents else {
            panic!("markdown expected");
        };
        assert!(
            m.value.starts_with("**doctrack** (4 notes):\n"),
            "{}",
            m.value
        );
        assert_eq!(m.value.matches(" · [Obsidian](").count(), 3, "{}", m.value);
        assert!(m.value.contains("- _…and 1 more_"), "{}", m.value);
    }

    #[test]
    fn outside_symbol_names_and_undocumented_symbols_return_none() {
        let fx = Fixture::new("hover-none");
        // Inside function body.
        assert!(hover(&fx, "src/lib.rs", 3, 1).is_none());
        // Keyword before name.
        assert!(hover(&fx, "src/lib.rs", 2, 0).is_none());
        assert!(hover(&fx, "src/lib.rs", 12, 0).is_none());
        // `(` immediately after name.
        assert!(hover(&fx, "src/lib.rs", 2, 10).is_none());
        assert!(hover(&fx, "src/lib.rs", 12, 13).is_none());
        // Blank line.
        assert!(hover(&fx, "src/lib.rs", 15, 0).is_none());
        // Undocumented symbol name.
        assert!(hover(&fx, "src/lib.rs", 16, 8).is_none());
    }

    #[test]
    fn in_a_note_hover_only_triggers_on_code_refs() {
        let fx = Fixture::new("hover-note");
        let note = ".doctrack/components/store.md";
        let (text, range) = hover(&fx, note, 15, 4).unwrap();
        assert!(text.starts_with("`helper` in `src/lib.rs:13`"), "{text}");
        assert_eq!(range.unwrap().start, Position::new(15, 3));
        let (text, _) = hover(&fx, note, 16, 3).unwrap();
        assert!(text.contains("matches 2 definitions"), "{text}");
        let (text, _) = hover(&fx, note, 10, 8).unwrap();
        assert!(text.starts_with("**Stale.**"), "{text}");
        // Plain prose in a note returns None.
        assert!(hover(&fx, note, 8, 2).is_none());
        assert!(hover(&fx, note, 10, 0).is_none());
    }
}
