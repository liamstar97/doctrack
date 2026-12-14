use std::path::Path;

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use streaming_iterator::StreamingIterator;
use tracing::debug;

/// A code symbol extracted via tree-sitter.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CodeSymbol {
    pub name: String,
    pub kind: SymbolKind,
    /// First and last line (0-based) of the name, not the whole definition.
    pub start_line: u32,
    pub end_line: u32,
    /// The type a method belongs to, written without generics: `Index` for
    /// `impl<T> Index<T> { fn resolve() }`, `SessionManager` for a Java or
    /// TypeScript class method. `None` for free functions and types.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// Column (0-based, in UTF-16 code units) where the name starts.
    #[serde(default)]
    pub col: u32,
    /// First and last line (0-based) of the whole definition, body included.
    /// Hover picks the innermost symbol by this span.
    #[serde(default)]
    pub body_start: u32,
    #[serde(default)]
    pub body_end: u32,
}

impl CodeSymbol {
    /// The name with its parent type, joined the way `lang` writes it:
    /// `Index::resolve` for Rust and C++, `SessionManager.refresh` otherwise.
    pub fn qualified_name(&self, lang: &str) -> String {
        match &self.parent {
            Some(parent) => format!("{parent}{}{}", separator(lang), self.name),
            None => self.name.clone(),
        }
    }

    /// True when `line` (0-based) is inside the definition.
    pub fn body_contains(&self, line: u32) -> bool {
        let (start, end) = self.body_range();
        line >= start && line <= end
    }

    /// The definition's line span, falling back to the name's span for
    /// symbols read from an old cache entry.
    pub fn body_range(&self) -> (u32, u32) {
        if self.body_end == 0 && self.body_start == 0 {
            (self.start_line, self.end_line)
        } else {
            (self.body_start, self.body_end)
        }
    }
}

/// The separator between a type and its member in `lang`.
pub fn separator(lang: &str) -> &'static str {
    match lang {
        "rust" | "cpp" => "::",
        _ => ".",
    }
}

/// The language name doctrack uses for a file, from its extension.
pub fn language_name(path: &Path) -> Option<&'static str> {
    let ext = path.extension().and_then(|e| e.to_str())?;
    Some(match ext {
        "rs" => "rust",
        "py" => "python",
        "js" | "jsx" => "javascript",
        "ts" | "tsx" => "typescript",
        "go" => "go",
        "java" => "java",
        "c" | "h" => "c",
        "cpp" | "cc" | "cxx" | "hpp" => "cpp",
        _ => return None,
    })
}

/// Split a qualified name such as `Index::resolve` or `Session.refresh` into
/// `(Some(parent), name)`. A bare identifier returns `(None, name)`. Returns
/// `None` when any part is not an identifier.
pub fn split_qualified(text: &str) -> Option<(Option<&str>, &str)> {
    let text = text.trim().trim_end_matches("()");
    let is_ident = |s: &str| {
        !s.is_empty()
            && s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    let (parent, name) = if let Some((p, n)) = text.rsplit_once("::") {
        (Some(p.rsplit("::").next().unwrap_or(p)), n)
    } else if let Some((p, n)) = text.rsplit_once('.') {
        (Some(p.rsplit('.').next().unwrap_or(p)), n)
    } else {
        (None, text)
    };
    if !is_ident(name) || parent.is_some_and(|p| !is_ident(p)) {
        return None;
    }
    Some((parent, name))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SymbolKind {
    Function,
    Class,
    Struct,
    Enum,
    Interface,
    Module,
    Constant,
    Method,
}

impl std::fmt::Display for SymbolKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Function => write!(f, "function"),
            Self::Class => write!(f, "class"),
            Self::Struct => write!(f, "struct"),
            Self::Enum => write!(f, "enum"),
            Self::Interface => write!(f, "interface"),
            Self::Module => write!(f, "module"),
            Self::Constant => write!(f, "constant"),
            Self::Method => write!(f, "method"),
        }
    }
}

/// Every file extension the indexer can extract symbols from.
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "rs", "py", "js", "jsx", "ts", "tsx", "go", "java", "c", "h", "cpp", "cc", "cxx", "hpp",
];

/// True if [`extract_symbols`] knows how to parse this path.
pub fn is_supported(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| SUPPORTED_EXTENSIONS.contains(&ext))
}

/// Resolve a file extension to its grammar and symbol query.
fn language_for(ext: &str) -> Option<(tree_sitter::Language, &'static str)> {
    let pair = match ext {
        "rs" => (tree_sitter_rust::LANGUAGE.into(), rust_queries()),
        "py" => (tree_sitter_python::LANGUAGE.into(), python_queries()),
        "js" | "jsx" => (tree_sitter_javascript::LANGUAGE.into(), js_queries()),
        "ts" => (
            tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            ts_queries(),
        ),
        // JSX does not parse with the plain TypeScript grammar, which left
        // most React components with no symbols.
        "tsx" => (tree_sitter_typescript::LANGUAGE_TSX.into(), ts_queries()),
        "go" => (tree_sitter_go::LANGUAGE.into(), go_queries()),
        "java" => (tree_sitter_java::LANGUAGE.into(), java_queries()),
        "c" | "h" => (tree_sitter_c::LANGUAGE.into(), c_queries()),
        "cpp" | "cc" | "cxx" | "hpp" => (tree_sitter_cpp::LANGUAGE.into(), cpp_queries()),
        _ => return None,
    };
    Some(pair)
}

/// Determine the language from file extension and extract symbols.
pub fn extract_symbols(path: &Path) -> Result<Vec<CodeSymbol>> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");

    let Some((language, queries)) = language_for(ext) else {
        debug!("unsupported file extension: {ext}");
        bail!("unsupported language: {ext}")
    };

    let source = std::fs::read_to_string(path)?;
    extract_with_language(language, &source, queries)
}

fn extract_with_language(
    language: tree_sitter::Language,
    source: &str,
    queries: &str,
) -> Result<Vec<CodeSymbol>> {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language)?;

    let tree = parser
        .parse(source, None)
        .ok_or_else(|| anyhow::anyhow!("failed to parse source"))?;

    // A malformed query is a bug in this file, not a property of the source
    // being parsed — surface it rather than reporting "no symbols" forever.
    let query = tree_sitter::Query::new(&language, queries)
        .map_err(|e| anyhow::anyhow!("doctrack symbol query failed to compile: {e:?}"))?;
    let mut cursor = tree_sitter::QueryCursor::new();
    let mut matches = cursor.matches(&query, tree.root_node(), source.as_bytes());

    let mut symbols = Vec::new();
    let capture_names = query.capture_names();

    while let Some(m) = matches.next() {
        let mut name = None;
        let mut kind = None;
        let mut start_line = 0;
        let mut end_line = 0;
        let mut col = 0;
        let mut body = None;

        for capture in m.captures {
            let capture_name = &capture_names[capture.index as usize];
            let text = &source[capture.node.byte_range()];

            match *capture_name {
                "name" => {
                    name = Some(text.to_string());
                    let start = capture.node.start_position();
                    start_line = start.row as u32;
                    end_line = capture.node.end_position().row as u32;
                    col = utf16_col(source, capture.node.start_byte(), start.column);
                }
                "kind" => {
                    // The `#set! kind` property names the kind. The capture's
                    // own text is the whole definition, which only parsed
                    // as a kind by luck.
                    let set = query
                        .property_settings(m.pattern_index)
                        .iter()
                        .find(|p| &*p.key == "kind")
                        .and_then(|p| p.value.as_deref())
                        .unwrap_or(text);
                    kind = Some(parse_kind(set));
                    body = Some(capture.node);
                }
                _ => {}
            }
        }

        let (Some(mut name), Some(mut kind), Some(body)) = (name, kind, body) else {
            continue;
        };
        // C++ writes an out-of-class method as `Session::open`.
        let mut parent = None;
        if let Some((p, n)) = name.rsplit_once("::") {
            parent = Some(p.rsplit("::").next().unwrap_or(p).to_string());
            name = n.to_string();
        }
        if parent.is_none() {
            parent = enclosing_type(body, source);
        }
        if parent.is_some() && kind == SymbolKind::Function {
            kind = SymbolKind::Method;
        }
        symbols.push(CodeSymbol {
            name,
            kind,
            start_line,
            end_line,
            parent,
            col,
            body_start: body.start_position().row as u32,
            body_end: body.end_position().row as u32,
        });
    }

    // Two patterns can match one definition (a top-level `const f = () =>`
    // is both a constant and an arrow function). Keep one, preferring the
    // more specific kind.
    let mut out: Vec<CodeSymbol> = Vec::with_capacity(symbols.len());
    for sym in symbols {
        match out
            .iter_mut()
            .find(|o| o.name == sym.name && o.start_line == sym.start_line && o.col == sym.col)
        {
            Some(o) if o.kind == SymbolKind::Constant => *o = sym,
            Some(_) => {}
            None => out.push(sym),
        }
    }
    Ok(out)
}

/// Convert a byte column to UTF-16 code units, the unit LSP positions use.
fn utf16_col(source: &str, start_byte: usize, byte_col: usize) -> u32 {
    let line_start = start_byte - byte_col;
    source
        .get(line_start..start_byte)
        .map(|s| s.encode_utf16().count() as u32)
        .unwrap_or(byte_col as u32)
}

/// Node kinds that hold methods, and the field that names them.
const TYPE_CONTAINERS: &[&str] = &[
    "class_definition",
    "class_declaration",
    "abstract_class_declaration",
    "class",
    "interface_declaration",
    "enum_declaration",
    "record_declaration",
    "trait_item",
    "class_specifier",
    "struct_specifier",
];

/// Node kinds that start a new scope, so a type above them doesn't own a
/// definition inside them.
const FUNCTION_SCOPES: &[&str] = &[
    "function_item",
    "function_definition",
    "function_declaration",
    "method_definition",
    "method_declaration",
    "arrow_function",
    "function_expression",
    "lambda",
];

/// The type a definition belongs to: the class, trait, interface or `impl`
/// block around it, or a Go method's receiver type.
fn enclosing_type(node: tree_sitter::Node, source: &str) -> Option<String> {
    if node.kind() == "method_declaration"
        && let Some(receiver) = node.child_by_field_name("receiver")
    {
        // `(s *Store[T])` -> `Store`
        let text = &source[receiver.byte_range()];
        let last = text
            .trim_matches(|c| c == '(' || c == ')')
            .split_whitespace()
            .last()?;
        let bare = last.trim_start_matches('*');
        let bare = bare.split('[').next().unwrap_or(bare);
        return (!bare.is_empty()).then(|| bare.to_string());
    }
    let mut current = node.parent();
    while let Some(n) = current {
        let kind = n.kind();
        if FUNCTION_SCOPES.contains(&kind) {
            return None;
        }
        if kind == "impl_item" {
            let ty = n.child_by_field_name("type")?;
            return Some(type_name(ty, source));
        }
        if TYPE_CONTAINERS.contains(&kind) {
            let name = n.child_by_field_name("name")?;
            return Some(source[name.byte_range()].to_string());
        }
        current = n.parent();
    }
    None
}

/// A type node's name without generics or a path: `Index` for
/// `crate::index::Index<'a, T>`.
fn type_name(node: tree_sitter::Node, source: &str) -> String {
    let text = &source[node.byte_range()];
    let base = text.split('<').next().unwrap_or(text).trim();
    base.rsplit("::").next().unwrap_or(base).to_string()
}

fn parse_kind(text: &str) -> SymbolKind {
    match text {
        "fn" | "func" | "def" | "function" => SymbolKind::Function,
        "class" => SymbolKind::Class,
        "struct" => SymbolKind::Struct,
        "enum" => SymbolKind::Enum,
        "interface" | "trait" => SymbolKind::Interface,
        "mod" | "module" | "package" => SymbolKind::Module,
        "const" | "static" => SymbolKind::Constant,
        _ => SymbolKind::Function,
    }
}

// --- Tree-sitter queries per language ---

fn rust_queries() -> &'static str {
    r#"
    (function_item name: (identifier) @name (#set! kind "fn")) @kind
    (struct_item name: (type_identifier) @name (#set! kind "struct")) @kind
    (enum_item name: (type_identifier) @name (#set! kind "enum")) @kind
    (trait_item name: (type_identifier) @name (#set! kind "trait")) @kind
    (impl_item trait: (type_identifier) @name (#set! kind "trait")) @kind
    (mod_item name: (identifier) @name (#set! kind "mod")) @kind
    (const_item name: (identifier) @name (#set! kind "const")) @kind
    "#
}

fn python_queries() -> &'static str {
    r#"
    (function_definition name: (identifier) @name (#set! kind "def")) @kind
    (class_definition name: (identifier) @name (#set! kind "class")) @kind
    "#
}

fn js_queries() -> &'static str {
    r#"
    (function_declaration name: (identifier) @name (#set! kind "function")) @kind
    (class_declaration name: (identifier) @name (#set! kind "class")) @kind
    (variable_declarator name: (identifier) @name value: (arrow_function) (#set! kind "function")) @kind
    (method_definition name: (property_identifier) @name (#set! kind "function")) @kind
    (program (lexical_declaration (variable_declarator name: (identifier) @name (#set! kind "const")) @kind))
    (export_statement (lexical_declaration (variable_declarator name: (identifier) @name (#set! kind "const")) @kind))
    "#
}

fn ts_queries() -> &'static str {
    // Note: in the TypeScript grammar a class name is a `type_identifier`, not an
    // `identifier` as it is in JavaScript. Getting this wrong doesn't just drop
    // classes — it makes the whole query fail to compile, which silently reduced
    // TypeScript support to zero. `queries_compile` guards against a repeat.
    r#"
    (function_declaration name: (identifier) @name (#set! kind "function")) @kind
    (class_declaration name: (type_identifier) @name (#set! kind "class")) @kind
    (abstract_class_declaration name: (type_identifier) @name (#set! kind "class")) @kind
    (interface_declaration name: (type_identifier) @name (#set! kind "interface")) @kind
    (enum_declaration name: (identifier) @name (#set! kind "enum")) @kind
    (type_alias_declaration name: (type_identifier) @name (#set! kind "interface")) @kind
    (method_definition name: (property_identifier) @name (#set! kind "function")) @kind
    (variable_declarator name: (identifier) @name value: (arrow_function) (#set! kind "function")) @kind
    (program (lexical_declaration (variable_declarator name: (identifier) @name (#set! kind "const")) @kind))
    (export_statement (lexical_declaration (variable_declarator name: (identifier) @name (#set! kind "const")) @kind))
    "#
}

fn go_queries() -> &'static str {
    r#"
    (function_declaration name: (identifier) @name (#set! kind "func")) @kind
    (method_declaration name: (field_identifier) @name (#set! kind "func")) @kind
    (type_declaration (type_spec name: (type_identifier) @name (#set! kind "struct"))) @kind
    "#
}

fn java_queries() -> &'static str {
    r#"
    (method_declaration name: (identifier) @name (#set! kind "function")) @kind
    (class_declaration name: (identifier) @name (#set! kind "class")) @kind
    (interface_declaration name: (identifier) @name (#set! kind "interface")) @kind
    (enum_declaration name: (identifier) @name (#set! kind "enum")) @kind
    "#
}

fn c_queries() -> &'static str {
    r#"
    (function_definition declarator: (function_declarator declarator: (identifier) @name) (#set! kind "function")) @kind
    (struct_specifier name: (type_identifier) @name (#set! kind "struct")) @kind
    (enum_specifier name: (type_identifier) @name (#set! kind "enum")) @kind
    "#
}

fn cpp_queries() -> &'static str {
    r#"
    (function_definition declarator: (function_declarator declarator: (qualified_identifier) @name) (#set! kind "function")) @kind
    (function_definition declarator: (function_declarator declarator: (identifier) @name) (#set! kind "function")) @kind
    (class_specifier name: (type_identifier) @name (#set! kind "class")) @kind
    (struct_specifier name: (type_identifier) @name (#set! kind "struct")) @kind
    (enum_specifier name: (type_identifier) @name (#set! kind "enum")) @kind
    "#
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(source: &str, ext: &str) -> Vec<String> {
        let (language, queries) = language_for(ext).expect("extension should be supported");
        let mut names: Vec<String> = extract_with_language(language, source, queries)
            .unwrap_or_else(|e| panic!("extraction failed for .{ext}: {e}"))
            .into_iter()
            .map(|s| s.name)
            .collect();
        names.sort();
        names.dedup();
        names
    }

    /// Regression: the TypeScript query referenced `class_declaration name:
    /// (identifier)`, which isn't a valid node/field pair in that grammar. The
    /// whole query failed to compile, `extract_symbols` returned `Err` for every
    /// `.ts` file, and `Index::build` logged it at debug and moved on — so
    /// TypeScript projects indexed to nothing without any visible error.
    #[test]
    fn every_language_query_compiles() {
        for ext in SUPPORTED_EXTENSIONS {
            let (language, queries) =
                language_for(ext).unwrap_or_else(|| panic!(".{ext} has no grammar mapping"));
            if let Err(e) = tree_sitter::Query::new(&language, queries) {
                panic!("query for .{ext} does not compile: {e:?}");
            }
        }
    }

    #[test]
    fn tsx_components_and_top_level_constants_are_symbols() {
        let tsx = "import x from 'y';\nexport default function Heatmap({ a }: P) {\n  return <div className=\"h\">{a}</div>;\n}\nexport const PREAMBLE = `x`;\nconst Card = () => <span />;\nfunction inner() { const local = 1; return local; }\n";
        let syms = extract_with_language(
            tree_sitter_typescript::LANGUAGE_TSX.into(),
            tsx,
            ts_queries(),
        )
        .unwrap();
        let names: Vec<(&str, SymbolKind)> =
            syms.iter().map(|s| (s.name.as_str(), s.kind)).collect();
        assert!(
            names.contains(&("Heatmap", SymbolKind::Function)),
            "{names:?}"
        );
        assert!(
            names.contains(&("PREAMBLE", SymbolKind::Constant)),
            "{names:?}"
        );
        assert!(names.contains(&("Card", SymbolKind::Function)), "{names:?}");
        assert_eq!(syms.iter().filter(|s| s.name == "Card").count(), 1);
        assert!(
            !names.iter().any(|(n, _)| *n == "local"),
            "locals stay out: {names:?}"
        );
    }

    #[test]
    fn extracts_typescript_symbols() {
        let names = names(
            "export interface Shape { area(): number }\n\
             export class Circle implements Shape { area() { return 1 } }\n\
             export abstract class Base {}\n\
             export enum Color { Red }\n\
             export type Alias = string;\n\
             export function build(): void {}\n",
            "ts",
        );
        assert_eq!(
            names,
            vec!["Alias", "Base", "Circle", "Color", "Shape", "area", "build"]
        );
    }

    fn symbols(source: &str, ext: &str) -> Vec<CodeSymbol> {
        let (language, queries) = language_for(ext).expect("extension should be supported");
        extract_with_language(language, source, queries).expect("extraction")
    }

    fn find<'a>(syms: &'a [CodeSymbol], name: &str, parent: Option<&str>) -> &'a CodeSymbol {
        syms.iter()
            .find(|s| s.name == name && s.parent.as_deref() == parent)
            .unwrap_or_else(|| panic!("no {parent:?}.{name} in {syms:#?}"))
    }

    #[test]
    fn methods_record_their_parent_type() {
        let rust = symbols(
            "pub struct Index;\nimpl<'a> Index {\n    pub fn new() -> Self { Index }\n}\n\
             pub struct Cache;\nimpl Cache {\n    fn new() -> Self { Cache }\n}\n\
             impl std::fmt::Display for Index {\n    fn fmt(&self) {}\n}\nfn free() { fn inner() {} }\n",
            "rs",
        );
        assert_eq!(find(&rust, "new", Some("Index")).kind, SymbolKind::Method);
        assert_eq!(find(&rust, "new", Some("Cache")).start_line, 6);
        find(&rust, "fmt", Some("Index"));
        assert_eq!(find(&rust, "Index", None).kind, SymbolKind::Struct);
        assert_eq!(find(&rust, "free", None).kind, SymbolKind::Function);
        find(&rust, "inner", None);

        let java = symbols(
            "class SessionManager {\n  void refresh() {}\n  class Inner { void go() {} }\n}\n",
            "java",
        );
        find(&java, "refresh", Some("SessionManager"));
        find(&java, "go", Some("Inner"));

        let ts = symbols("class Store {\n  load() { return 1 }\n}\n", "ts");
        let load = find(&ts, "load", Some("Store"));
        assert_eq!(load.qualified_name("typescript"), "Store.load");
        assert_eq!((load.body_start, load.body_end), (1, 1));

        let py = symbols("class Widget:\n    def method(self):\n        pass\n", "py");
        find(&py, "method", Some("Widget"));

        let go = symbols(
            "package main\ntype Store struct{}\nfunc (s *Store) Run() {}\nfunc Free() {}\n",
            "go",
        );
        find(&go, "Run", Some("Store"));
        find(&go, "Free", None);

        let cpp = symbols("int Session::open() { return 0; }\n", "cpp");
        assert_eq!(
            find(&cpp, "open", Some("Session")).qualified_name("cpp"),
            "Session::open"
        );
    }

    #[test]
    fn symbols_carry_their_column_and_body_span() {
        let syms = symbols(
            "// é\nfn alpha() {\n    let x = 1;\n}\n  fn beta() {}\n",
            "rs",
        );
        let alpha = find(&syms, "alpha", None);
        assert_eq!((alpha.start_line, alpha.col), (1, 3));
        assert_eq!(alpha.body_range(), (1, 3));
        assert!(alpha.body_contains(2));
        assert_eq!(find(&syms, "beta", None).col, 5);
    }

    #[test]
    fn qualified_names_split_into_parent_and_name() {
        assert_eq!(
            split_qualified("Index::resolve"),
            Some((Some("Index"), "resolve"))
        );
        assert_eq!(
            split_qualified("crate::a::Index::resolve"),
            Some((Some("Index"), "resolve"))
        );
        assert_eq!(
            split_qualified("Session.refresh()"),
            Some((Some("Session"), "refresh"))
        );
        assert_eq!(
            split_qualified("handle_hover"),
            Some((None, "handle_hover"))
        );
        assert_eq!(split_qualified("a b"), None);
        assert_eq!(split_qualified("x::"), None);
    }

    #[test]
    fn extracts_rust_symbols() {
        let names = names(
            "pub struct Session;\npub enum Mode { A }\npub trait Store {}\n\
             pub fn connect() {}\npub const LIMIT: u8 = 1;\npub mod inner {}\n",
            "rs",
        );
        assert_eq!(
            names,
            vec!["LIMIT", "Mode", "Session", "Store", "connect", "inner"]
        );
    }

    #[test]
    fn extracts_python_symbols() {
        assert_eq!(
            names(
                "class Widget:\n    def method(self): pass\n\ndef build(): pass\n",
                "py"
            ),
            vec!["Widget", "build", "method"]
        );
    }

    #[test]
    fn extracts_javascript_symbols() {
        assert_eq!(
            names("export class Circle {}\nexport function build() {}\n", "js"),
            vec!["Circle", "build"]
        );
    }

    #[test]
    fn extracts_go_symbols() {
        assert_eq!(
            names(
                "package main\n\ntype Store struct{}\n\nfunc Run() {}\n",
                "go"
            ),
            vec!["Run", "Store"]
        );
    }

    #[test]
    fn extracts_java_symbols() {
        assert_eq!(
            names(
                "public class Session { public void open() {} }\n\
                 interface Store {}\nenum Mode { A }\n",
                "java"
            ),
            vec!["Mode", "Session", "Store", "open"]
        );
    }

    #[test]
    fn extracts_c_and_cpp_symbols() {
        assert_eq!(
            names(
                "struct Node {};\nenum Mode { A };\nint run(void) { return 0; }\n",
                "c"
            ),
            vec!["Mode", "Node", "run"]
        );
        assert_eq!(
            names(
                "class Session {};\nstruct Node {};\nint run() { return 0; }\n",
                "cpp"
            ),
            vec!["Node", "Session", "run"]
        );
    }

    #[test]
    fn unsupported_extensions_are_rejected() {
        assert!(!is_supported(Path::new("notes.md")));
        assert!(!is_supported(Path::new("Makefile")));
        assert!(is_supported(Path::new("src/main.rs")));
        assert!(is_supported(Path::new("src/app.tsx")));
    }
}
