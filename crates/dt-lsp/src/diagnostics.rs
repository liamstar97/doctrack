use std::path::Path;

use tower_lsp::lsp_types::*;

use dt_index::Index;
use dt_index::validate::IssueSeverity;

use crate::nav;

/// Check a vault note and return its validation issues as diagnostics, each
/// at the span that holds the problem when doctrack knows it.
pub fn check_note(index: &Index, note_path: &Path) -> Vec<Diagnostic> {
    let Some(report) = dt_index::validate::validate_note(index, note_path) else {
        return Vec::new();
    };
    report
        .issues
        .iter()
        .map(|issue| Diagnostic {
            range: issue
                .range
                .as_ref()
                .map(nav::span_range)
                .unwrap_or_default(),
            severity: Some(match issue.severity {
                IssueSeverity::Error => DiagnosticSeverity::ERROR,
                IssueSeverity::Warning => DiagnosticSeverity::WARNING,
                IssueSeverity::Hint => DiagnosticSeverity::HINT,
            }),
            code: serde_json::to_value(issue.kind)
                .ok()
                .and_then(|v| v.as_str().map(|s| NumberOrString::String(s.to_string()))),
            source: Some("doctrack".to_string()),
            message: issue.message.clone(),
            ..Default::default()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;

    #[test]
    fn a_stale_reference_is_underlined_where_it_is() {
        let fx = Fixture::new("diag");
        let diags = check_note(&fx.index, &fx.note());
        let stale = diags
            .iter()
            .find(|d| d.message.contains("src/gone.rs"))
            .expect("stale diagnostic");
        assert_eq!(stale.severity, Some(DiagnosticSeverity::ERROR));
        assert_eq!(stale.range.start, Position::new(10, 6));
        assert_eq!(stale.range.end, Position::new(10, 17));
        let hint = diags
            .iter()
            .find(|d| d.message.contains("AMBIGUOUS SYMBOL"))
            .expect("ambiguous hint");
        assert_eq!(hint.severity, Some(DiagnosticSeverity::HINT));
        assert_eq!(hint.range.start.line, 16);
    }
}
