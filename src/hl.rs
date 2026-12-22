//! A small, linear syntax highlighter for code blocks and diffs.
//!
//! One pass per line, no regex, no grammar files: keywords, strings, numbers,
//! comments, calls and type-ish names. Good enough to read code at a glance,
//! and cheap enough to re-run on every streamed delta.

use ratatui::style::{Color, Style};
use ratatui::text::Span;

use crate::theme::Syn;

#[derive(Clone, Copy, PartialEq)]
enum Fam {
    C,      // rust, c, go, js, ts, java, swift, kotlin, …
    Script, // python, ruby, shell, yaml, toml
    Lisp,
    Markup, // html, xml, svg
    Css,    // css, scss
    Plain,
}

fn family(lang: &str) -> (Fam, &'static [&'static str]) {
    let l = lang.trim().to_ascii_lowercase();
    match l.as_str() {
        "rs" | "rust" => (Fam::C, RUST),
        "js" | "jsx" | "ts" | "tsx" | "javascript" | "typescript" | "mjs" | "cjs" => (Fam::C, JS),
        "go" | "golang" => (Fam::C, GO),
        "c" | "h" | "cpp" | "cc" | "hpp" | "c++" | "java" | "kt" | "kotlin" | "swift" | "cs" | "csharp" | "zig"
        | "dart" | "scala" => (Fam::C, CLIKE),
        "py" | "python" => (Fam::Script, PY),
        "sh" | "bash" | "zsh" | "shell" | "console" | "fish" => (Fam::Script, SH),
        "rb" | "ruby" => (Fam::Script, RB),
        "toml" | "yaml" | "yml" | "ini" | "conf" | "dockerfile" | "make" | "makefile" => (Fam::Script, CONF),
        "json" | "jsonc" => (Fam::C, JSON),
        "sql" => (Fam::Script, SQL),
        "lisp" | "clj" | "clojure" | "scheme" | "el" => (Fam::Lisp, &[]),
        "html" | "htm" | "xhtml" | "xml" | "svg" => (Fam::Markup, &[]),
        "css" | "scss" => (Fam::Css, &[]),
        "md" | "markdown" | "diff" | "text" | "txt" | "" => (Fam::Plain, &[]),
        _ => (Fam::C, CLIKE),
    }
}

/// Language from a path's extension (for diffs).
pub fn lang_of(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    if name.eq_ignore_ascii_case("makefile") {
        return "make";
    }
    if name.eq_ignore_ascii_case("dockerfile") {
        return "dockerfile";
    }
    name.rsplit_once('.').map(|(_, e)| e).unwrap_or("")
}

const RUST: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn", "for",
    "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self", "static",
    "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while", "Some", "None", "Ok", "Err",
];
const JS: &[&str] = &[
    "async", "await", "break", "case", "catch", "class", "const", "continue", "default", "delete", "do", "else",
    "export", "extends", "false", "finally", "for", "from", "function", "if", "import", "in", "instanceof", "interface",
    "let", "new", "null", "of", "return", "static", "super", "switch", "this", "throw", "true", "try", "type", "typeof",
    "undefined", "var", "void", "while", "yield", "enum", "implements", "readonly", "as",
];
const GO: &[&str] = &[
    "break", "case", "chan", "const", "continue", "default", "defer", "else", "fallthrough", "for", "func", "go", "goto",
    "if", "import", "interface", "map", "package", "range", "return", "select", "struct", "switch", "type", "var", "nil",
    "true", "false",
];
const CLIKE: &[&str] = &[
    "auto", "break", "case", "catch", "class", "const", "continue", "default", "do", "else", "enum", "extern", "false",
    "final", "for", "fun", "func", "if", "import", "let", "namespace", "new", "null", "nullptr", "override", "package",
    "private", "protected", "public", "return", "sizeof", "static", "struct", "switch", "this", "throw", "true", "try",
    "typedef", "using", "val", "var", "virtual", "void", "while", "self", "guard", "pub", "fn", "const",
];
const PY: &[&str] = &[
    "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else", "except",
    "False", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda", "None", "nonlocal", "not", "or",
    "pass", "raise", "return", "True", "try", "while", "with", "yield", "self", "match", "case",
];
const SH: &[&str] = &[
    "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac", "in", "function",
    "return", "local", "export", "set", "unset", "echo", "cd", "exit", "source", "sudo", "true", "false",
];
const RB: &[&str] = &[
    "begin", "class", "def", "do", "else", "elsif", "end", "ensure", "false", "if", "in", "module", "nil", "require",
    "rescue", "return", "self", "then", "true", "unless", "until", "when", "while", "yield",
];
const CONF: &[&str] = &["true", "false", "null", "yes", "no", "on", "off", "FROM", "RUN", "COPY", "CMD", "ENV", "WORKDIR"];
const JSON: &[&str] = &["true", "false", "null"];
const SQL: &[&str] = &[
    "select", "from", "where", "and", "or", "not", "insert", "into", "values", "update", "set", "delete", "create",
    "table", "index", "primary", "key", "join", "left", "right", "inner", "on", "group", "by", "order", "limit", "as",
    "null", "is", "in", "distinct", "having", "union", "SELECT", "FROM", "WHERE", "AND", "OR", "NOT", "INSERT", "INTO",
    "VALUES", "UPDATE", "SET", "DELETE", "CREATE", "TABLE", "JOIN", "ON", "GROUP", "BY", "ORDER", "LIMIT", "AS", "NULL",
];

/// Highlight one line. `base` carries the background and default foreground.
pub fn line(src: &str, lang: &str, syn: &Syn, base: Style) -> Vec<Span<'static>> {
    let (fam, kws) = family(lang);
    if fam == Fam::Plain {
        return vec![Span::styled(src.to_string(), base)];
    }
    if fam == Fam::Markup {
        return highlight_markup(src, syn, base);
    }
    if fam == Fam::Css {
        return highlight_css(src, syn, base);
    }
    let mut out: Vec<Span<'static>> = Vec::new();
    let push = |out: &mut Vec<Span<'static>>, s: &str, c: Option<Color>| {
        if s.is_empty() {
            return;
        }
        let st = match c {
            Some(c) => base.fg(c),
            None => base,
        };
        // Merge with the previous span when the style matches.
        if let Some(last) = out.last_mut() {
            if last.style == st {
                last.content.to_mut().push_str(s);
                return;
            }
        }
        out.push(Span::styled(s.to_string(), st));
    };
    let b = src.as_bytes();
    let n = b.len();
    let mut i = 0;
    let mut plain_start = 0;
    let comment_here = |i: usize| -> bool {
        match fam {
            Fam::C => b[i] == b'/' && i + 1 < n && (b[i + 1] == b'/' || b[i + 1] == b'*'),
            Fam::Script => b[i] == b'#' || (lang == "sql" && b[i] == b'-' && i + 1 < n && b[i + 1] == b'-'),
            Fam::Lisp => b[i] == b';',
            Fam::Markup | Fam::Css | Fam::Plain => false,
        }
    };
    while i < n {
        let c = b[i];
        if comment_here(i) {
            push(&mut out, &src[plain_start..i], None);
            push(&mut out, &src[i..], Some(syn.comment));
            return out;
        }
        if c == b'"' || c == b'\'' || c == b'`' {
            // A lone apostrophe in Rust is usually a lifetime; leave it plain.
            if c == b'\'' && lang.starts_with("r") && fam == Fam::C && !(i + 2 < n && b[i + 2] == b'\'') {
                i += 1;
                continue;
            }
            push(&mut out, &src[plain_start..i], None);
            let start = i;
            i += 1;
            while i < n && b[i] != c {
                if b[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(n);
            push(&mut out, &src[start..i], Some(syn.string));
            plain_start = i;
            continue;
        }
        if c.is_ascii_digit() && (i == 0 || !is_ident(b[i - 1])) {
            push(&mut out, &src[plain_start..i], None);
            let start = i;
            while i < n && (b[i].is_ascii_alphanumeric() || b[i] == b'.' || b[i] == b'_') {
                i += 1;
            }
            push(&mut out, &src[start..i], Some(syn.num));
            plain_start = i;
            continue;
        }
        if is_ident_start(c) {
            // The first char may be one only a word can start with (`@decorator`, `$var`).
            let start = i;
            i += 1;
            while i < n && is_ident(b[i]) {
                i += 1;
            }
            let word = &src[start..i];
            let color = if kws.contains(&word) {
                Some(syn.kw)
            } else if i < n && (b[i] == b'(' || (b[i] == b'!' && fam == Fam::C)) {
                Some(syn.func)
            } else if word.as_bytes().first().is_some_and(|c| c.is_ascii_uppercase()) && word.len() > 1 && fam != Fam::Script {
                Some(syn.typ)
            } else {
                None
            };
            if color.is_some() {
                push(&mut out, &src[plain_start..start], None);
                push(&mut out, word, color);
                plain_start = i;
            }
            continue;
        }
        if c.is_ascii_punctuation() {
            push(&mut out, &src[plain_start..i], None);
            let start = i;
            i += 1;
            push(&mut out, &src[start..i], Some(syn.punct));
            plain_start = i;
            continue;
        }
        // Advance over one UTF-8 char.
        i += utf8_len(c);
    }
    push(&mut out, &src[plain_start..n.min(src.len())], None);
    out
}

fn push_span(out: &mut Vec<Span<'static>>, s: &str, c: Option<Color>, base: Style) {
    if s.is_empty() {
        return;
    }
    let st = match c {
        Some(c) => base.fg(c),
        None => base,
    };
    if let Some(last) = out.last_mut() && last.style == st {
        last.content.to_mut().push_str(s);
        return;
    }
    out.push(Span::styled(s.to_string(), st));
}

fn highlight_markup(src: &str, syn: &Syn, base: Style) -> Vec<Span<'static>> {
    let mut out = Vec::new();
    let b = src.as_bytes();
    let n = b.len();
    let mut i = 0;
    let mut in_tag = false;
    let mut want_tag_name = false;
    while i < n {
        if src[i..].starts_with("<!--") {
            let end = src[i + 4..].find("-->").map(|k| i + 4 + k + 3).unwrap_or(n);
            push_span(&mut out, &src[i..end], Some(syn.comment), base);
            i = end;
            continue;
        }
        if src[i..].starts_with("<!") || src[i..].starts_with("<?") {
            let end = src[i..].find('>').map(|k| i + k + 1).unwrap_or(n);
            push_span(&mut out, &src[i..end], Some(syn.comment), base);
            i = end;
            continue;
        }
        let c = b[i];
        if !in_tag {
            if c == b'<' {
                let start = i;
                i += 1;
                if i < n && b[i] == b'/' {
                    i += 1;
                }
                push_span(&mut out, &src[start..i], Some(syn.punct), base);
                in_tag = true;
                want_tag_name = true;
                continue;
            }
            if c == b'&'
                && let Some(semi) = src[i..].find(';').filter(|&k| k <= 12)
            {
                push_span(&mut out, &src[i..i + semi + 1], Some(syn.num), base);
                i += semi + 1;
                continue;
            }
            let len = utf8_len(c);
            push_span(&mut out, &src[i..(i + len).min(n)], None, base);
            i += len;
        } else {
            if c == b'>' {
                push_span(&mut out, ">", Some(syn.punct), base);
                i += 1;
                in_tag = false;
                want_tag_name = false;
                continue;
            }
            if c == b'/' && i + 1 < n && b[i + 1] == b'>' {
                push_span(&mut out, "/>", Some(syn.punct), base);
                i += 2;
                in_tag = false;
                want_tag_name = false;
                continue;
            }
            if c == b'"' || c == b'\'' {
                let start = i;
                i += 1;
                while i < n && b[i] != c {
                    i += 1;
                }
                i = (i + 1).min(n);
                push_span(&mut out, &src[start..i], Some(syn.string), base);
                continue;
            }
            if c.is_ascii_whitespace() {
                let start = i;
                while i < n && b[i].is_ascii_whitespace() {
                    i += 1;
                }
                push_span(&mut out, &src[start..i], None, base);
                continue;
            }
            if c == b'=' || c == b'/' {
                push_span(&mut out, &src[i..i + 1], Some(syn.punct), base);
                i += 1;
                continue;
            }
            let start = i;
            while i < n && !b[i].is_ascii_whitespace() && !matches!(b[i], b'=' | b'>' | b'/' | b'"' | b'\'') {
                i += utf8_len(b[i]);
            }
            if i == start {
                let len = utf8_len(c);
                push_span(&mut out, &src[i..(i + len).min(n)], None, base);
                i += len;
                continue;
            }
            let color = if want_tag_name { syn.kw } else { syn.func };
            want_tag_name = false;
            push_span(&mut out, &src[start..i], Some(color), base);
        }
    }
    out
}

fn highlight_css(src: &str, syn: &Syn, base: Style) -> Vec<Span<'static>> {
    let mut out = Vec::new();
    let b = src.as_bytes();
    let n = b.len();
    let mut i = 0;
    while i < n {
        if src[i..].starts_with("/*") {
            let end = src[i + 2..].find("*/").map(|k| i + 2 + k + 2).unwrap_or(n);
            push_span(&mut out, &src[i..end], Some(syn.comment), base);
            i = end;
            continue;
        }
        let c = b[i];
        if c == b'"' || c == b'\'' {
            let start = i;
            i += 1;
            while i < n && b[i] != c {
                if b[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(n);
            push_span(&mut out, &src[start..i], Some(syn.string), base);
            continue;
        }
        if c == b'#' && i + 1 < n && b[i + 1].is_ascii_hexdigit() {
            let start = i;
            i += 1;
            while i < n && b[i].is_ascii_hexdigit() {
                i += 1;
            }
            push_span(&mut out, &src[start..i], Some(syn.num), base);
            continue;
        }
        if c.is_ascii_digit() && (i == 0 || !is_ident(b[i - 1])) {
            let start = i;
            while i < n && (b[i].is_ascii_alphanumeric() || b[i] == b'.' || b[i] == b'%') {
                i += 1;
            }
            push_span(&mut out, &src[start..i], Some(syn.num), base);
            continue;
        }
        if c == b'@' {
            let start = i;
            i += 1;
            while i < n && (b[i].is_ascii_alphanumeric() || b[i] == b'-') {
                i += 1;
            }
            push_span(&mut out, &src[start..i], Some(syn.kw), base);
            continue;
        }
        if c.is_ascii_alphabetic() || c == b'-' || c == b'_' {
            let start = i;
            i += 1;
            while i < n && (b[i].is_ascii_alphanumeric() || b[i] == b'-' || b[i] == b'_') {
                i += 1;
            }
            let word = &src[start..i];
            let mut j = i;
            while j < n && b[j].is_ascii_whitespace() {
                j += 1;
            }
            let color = if word.starts_with("--") {
                Some(syn.typ)
            } else if j < n && b[j] == b':' {
                Some(syn.func)
            } else {
                None
            };
            push_span(&mut out, word, color, base);
            continue;
        }
        if c.is_ascii_punctuation() {
            push_span(&mut out, &src[i..i + 1], Some(syn.punct), base);
            i += 1;
            continue;
        }
        let len = utf8_len(c);
        push_span(&mut out, &src[i..(i + len).min(n)], None, base);
        i += len;
    }
    out
}

fn is_ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_' || c == b'$' || c == b'@'
}
fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$'
}
fn utf8_len(c: u8) -> usize {
    match c {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        _ => 4,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn at_signs_and_dollars_never_break_highlighting() {
        let syn = crate::theme::Pal::night().syn;
        for src in ["@", "@ to mention", "a @@ b", "$", "x = $ 1", "@Override public", "email@host.com", "@@ -1,2 +1,2 @@"] {
            for lang in ["rs", "py", "js", "sh", "java"] {
                let spans = line(src, lang, &syn, ratatui::style::Style::new());
                let text: String = spans.iter().map(|s| s.content.as_ref()).collect();
                assert_eq!(text, src, "{lang}: {src}");
            }
        }
    }

    use super::*;
    use crate::theme::Pal;

    #[test]
    fn rust_tokens() {
        let p = Pal::night();
        let spans = line("let x = foo(\"hi\", 42); // done", "rust", &p.syn, Style::new());
        let text: String = spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(text, "let x = foo(\"hi\", 42); // done");
        let find = |w: &str| spans.iter().find(|s| s.content.contains(w)).unwrap().style.fg;
        assert_eq!(find("let"), Some(p.syn.kw));
        assert_eq!(find("foo"), Some(p.syn.func));
        assert_eq!(find("\"hi\""), Some(p.syn.string));
        assert_eq!(find("42"), Some(p.syn.num));
        assert_eq!(find("// done"), Some(p.syn.comment));
    }

    #[test]
    fn unicode_survives() {
        let p = Pal::night();
        let spans = line("x = \"héllo\" # ünï", "python", &p.syn, Style::new());
        let text: String = spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(text, "x = \"héllo\" # ünï");
    }

    #[test]
    fn html_and_css_tokens_highlight_and_round_trip() {
        let p = Pal::night();
        let html = r#"<a href="https://kiln.dev" class="btn">hi &amp; bye</a> <!-- c -->"#;
        let spans = line(html, "html", &p.syn, Style::new());
        let joined: String = spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(joined, html);
        let find = |w: &str| spans.iter().find(|s| s.content.as_ref() == w).map(|s| s.style.fg).flatten();
        assert_eq!(find("a"), Some(p.syn.kw));
        assert_eq!(find("href"), Some(p.syn.func));
        assert_eq!(find("\"https://kiln.dev\""), Some(p.syn.string));
        assert_eq!(find("&amp;"), Some(p.syn.num));
        assert_eq!(find("<!-- c -->"), Some(p.syn.comment));

        let css = "color: #FF7A2E; font-size: 14px; @media /* x */";
        let cspans = line(css, "css", &p.syn, Style::new());
        let cjoined: String = cspans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(cjoined, css);
        let cfind = |w: &str| cspans.iter().find(|s| s.content.as_ref() == w).map(|s| s.style.fg).flatten();
        assert_eq!(cfind("color"), Some(p.syn.func));
        assert_eq!(cfind("#FF7A2E"), Some(p.syn.num));
        assert_eq!(cfind("14px"), Some(p.syn.num));
        assert_eq!(cfind("@media"), Some(p.syn.kw));
        assert_eq!(cfind("/* x */"), Some(p.syn.comment));
    }
}
