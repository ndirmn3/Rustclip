//! Text tools with no UI: code language detection + highlighting, Base64, find/replace,
//! and Windows path detection.

use std::ops::Range;

// ---------------------------------------------------------------- languages

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Python,
    Rust,
    JavaScript,
    Html,
    Css,
    Json,
    C,
    Java,
    CSharp,
    Go,
    Sql,
    PowerShell,
    Shell,
}

impl Lang {
    pub fn name(self) -> &'static str {
        match self {
            Lang::Python => "Python",
            Lang::Rust => "Rust",
            Lang::JavaScript => "JavaScript",
            Lang::Html => "HTML",
            Lang::Css => "CSS",
            Lang::Json => "JSON",
            Lang::C => "C / C++",
            Lang::Java => "Java",
            Lang::CSharp => "C#",
            Lang::Go => "Go",
            Lang::Sql => "SQL",
            Lang::PowerShell => "PowerShell",
            Lang::Shell => "Shell",
        }
    }

    fn keywords(self) -> &'static [&'static str] {
        match self {
            Lang::Python => &["def", "class", "import", "from", "as", "return", "if", "elif", "else", "for", "while", "in", "not", "and", "or", "is", "None", "True", "False", "try", "except", "finally", "with", "lambda", "yield", "pass", "break", "continue", "raise", "global", "async", "await", "self"],
            Lang::Rust => &["fn", "let", "mut", "pub", "use", "mod", "struct", "enum", "impl", "trait", "for", "in", "while", "loop", "if", "else", "match", "return", "self", "Self", "crate", "super", "const", "static", "unsafe", "where", "as", "ref", "move", "async", "await", "dyn", "true", "false", "type"],
            Lang::JavaScript => &["function", "const", "let", "var", "return", "if", "else", "for", "while", "of", "in", "new", "class", "extends", "import", "export", "from", "default", "async", "await", "try", "catch", "finally", "throw", "typeof", "instanceof", "this", "null", "undefined", "true", "false", "switch", "case", "break", "continue", "interface", "type"],
            Lang::C => &["int", "char", "void", "float", "double", "long", "short", "unsigned", "signed", "struct", "typedef", "enum", "const", "static", "return", "if", "else", "for", "while", "do", "switch", "case", "break", "continue", "sizeof", "include", "define", "class", "public", "private", "protected", "namespace", "using", "template", "auto", "nullptr", "true", "false", "new", "delete", "bool"],
            Lang::Java => &["public", "private", "protected", "class", "interface", "extends", "implements", "static", "final", "void", "int", "long", "double", "boolean", "char", "new", "return", "if", "else", "for", "while", "try", "catch", "finally", "throw", "throws", "import", "package", "this", "null", "true", "false", "String"],
            Lang::CSharp => &["using", "namespace", "class", "public", "private", "protected", "internal", "static", "void", "int", "string", "bool", "var", "new", "return", "if", "else", "for", "foreach", "in", "while", "try", "catch", "finally", "throw", "this", "null", "true", "false", "async", "await", "override", "virtual"],
            Lang::Go => &["package", "import", "func", "var", "const", "type", "struct", "interface", "return", "if", "else", "for", "range", "go", "defer", "chan", "map", "nil", "true", "false", "switch", "case", "break", "continue", "string", "int", "error"],
            Lang::Sql => &["select", "from", "where", "insert", "into", "values", "update", "set", "delete", "create", "table", "drop", "alter", "join", "left", "right", "inner", "outer", "on", "and", "or", "not", "null", "group", "by", "order", "having", "as", "limit", "distinct", "primary", "key", "count"],
            Lang::PowerShell => &["function", "param", "if", "else", "elseif", "foreach", "for", "while", "return", "switch", "try", "catch", "finally", "in", "true", "false", "null"],
            Lang::Shell => &["if", "then", "else", "elif", "fi", "for", "while", "do", "done", "case", "esac", "function", "echo", "export", "local", "return", "in", "sudo", "cd"],
            Lang::Html | Lang::Css | Lang::Json => &[],
        }
    }

    fn line_comment(self) -> Option<&'static str> {
        match self {
            Lang::Python | Lang::PowerShell | Lang::Shell => Some("#"),
            Lang::Sql => Some("--"),
            Lang::Html | Lang::Css | Lang::Json => None,
            _ => Some("//"),
        }
    }

    fn block_comment(self) -> Option<(&'static str, &'static str)> {
        match self {
            Lang::Html => Some(("<!--", "-->")),
            Lang::Python | Lang::Shell | Lang::Json => None,
            Lang::PowerShell => Some(("<#", "#>")),
            _ => Some(("/*", "*/")),
        }
    }
}

/// Guesses the programming language of copied text; None for plain prose, links, etc.
pub fn detect(text: &str) -> Option<Lang> {
    // Only look at the start: enough to decide, and big pastes stay fast.
    let end = (0..=text.len().min(20_000)).rev().find(|&i| text.is_char_boundary(i)).unwrap_or(0);
    let t = text[..end].trim();
    if t.len() < 8 || (!t.contains('\n') && t.starts_with("http")) {
        return None;
    }
    if (t.starts_with('{') || t.starts_with('[')) && serde_json::from_str::<serde_json::Value>(t).is_ok() {
        return Some(Lang::Json);
    }
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("<!doctype html") || lower.starts_with("<html") || (t.starts_with('<') && t.contains("</") && t.ends_with('>')) {
        return Some(Lang::Html);
    }
    // (pattern, weight). Patterns include punctuation so ordinary sentences rarely match.
    let rules: &[(Lang, &[(&str, u32)])] = &[
        (Lang::Python, &[("def ", 3), ("import ", 1), ("from ", 1), ("elif ", 3), ("self.", 2), ("print(", 2), ("__init__", 3), ("None", 1), ("):\n", 2), ("    return ", 1), ("f\"", 1), ("lambda ", 2), (" in range(", 3)]),
        (Lang::Rust, &[("fn ", 3), ("let mut ", 4), ("::", 1), ("impl ", 3), ("pub fn", 4), ("-> ", 1), ("&str", 3), ("Vec<", 3), ("println!", 4), ("use std", 4), ("#[derive", 4), ("Option<", 2), ("unwrap()", 3), ("match ", 1)]),
        (Lang::JavaScript, &[("function ", 2), ("const ", 2), ("let ", 1), ("=> ", 3), ("console.log", 4), ("===", 3), ("document.", 3), ("require(", 3), ("export ", 2), ("async ", 1), ("await ", 1), ("window.", 2), ("undefined", 2), ("});", 2)]),
        (Lang::Css, &[(" {\n", 1), ("color:", 2), ("margin:", 3), ("padding:", 3), ("display:", 3), ("font-", 2), ("px;", 3), ("background", 1), ("@media", 4), (": #", 2), ("border:", 2)]),
        (Lang::C, &[("#include", 5), ("int main", 4), ("printf(", 3), ("std::", 4), ("cout <<", 4), ("void ", 1), ("->", 1), ("nullptr", 4), ("malloc(", 4)]),
        (Lang::Java, &[("public class ", 4), ("public static void main", 5), ("System.out.", 5), ("private ", 1), ("import java.", 5), ("@Override", 4), ("extends ", 1)]),
        (Lang::CSharp, &[("using System", 5), ("namespace ", 2), ("Console.Write", 5), ("public ", 1), ("{ get; set; }", 5), ("var ", 1), ("async Task", 4)]),
        (Lang::Go, &[("package ", 3), ("func ", 3), (":= ", 3), ("fmt.", 4), ("import (", 4), ("err != nil", 5), ("chan ", 2)]),
        (Lang::Sql, &[("select ", 2), (" from ", 2), (" where ", 2), ("insert into ", 4), ("create table ", 5), (" join ", 2), ("group by ", 3), ("order by ", 3), ("update ", 1)]),
        (Lang::PowerShell, &[("$_", 3), ("Get-", 3), ("Set-", 2), ("Write-Host", 5), ("-eq ", 3), ("$env:", 4), ("| ForEach-Object", 5), ("param(", 2), ("New-Object", 4)]),
        (Lang::Shell, &[("#!/bin/", 6), ("echo ", 2), ("fi\n", 4), ("then\n", 3), ("sudo ", 3), ("apt ", 2), ("export ", 1), ("done", 1), ("$1", 2), ("chmod ", 3)]),
    ];
    let mut best = None;
    let mut best_score = 0;
    for (lang, pats) in rules {
        let hay = if *lang == Lang::Sql { &lower } else { t };
        let score: u32 = pats.iter().filter(|(p, _)| hay.contains(p)).map(|(_, w)| w).sum();
        if score > best_score {
            best_score = score;
            best = Some(*lang);
        }
    }
    // Code is full of brackets and symbols; prose isn't.
    let symbols = t.chars().filter(|c| "{}()[];=<>:$#".contains(*c)).count();
    (best_score >= 4 && symbols >= 2).then_some(best).flatten()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tok {
    Plain,
    Keyword,
    Str,
    Comment,
    Number,
    Func,
    Type,
    Tag,
    Attr,
}

/// Splits code into colored spans (byte ranges). Unlisted bytes are plain.
/// shortcut: a hand-written tokenizer, not a real parser; good enough for coloring snippets.
pub fn spans(text: &str, lang: Lang) -> Vec<(Range<usize>, Tok)> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || (lang == Lang::Css && c == b'-');
    let mut in_tag = false; // HTML: between < and >
    let mut embedded: Option<(Lang, &str)> = None; // HTML: language inside the tag being read
    while i < b.len() {
        let rest = &text[i..];
        let c = b[i];
        // Comments.
        if let Some((open, close)) = lang.block_comment() {
            if rest.starts_with(open) {
                let end = rest[open.len()..].find(close).map_or(b.len(), |e| i + open.len() + e + close.len());
                out.push((i..end, Tok::Comment));
                i = end;
                continue;
            }
        }
        if let Some(lc) = lang.line_comment() {
            // "#" isn't a comment in "$#" or "#include"-style C (handled by the C rules).
            if rest.starts_with(lc) && !(lc == "#" && i > 0 && b[i - 1] == b'$') {
                let end = rest.find('\n').map_or(b.len(), |e| i + e);
                out.push((i..end, Tok::Comment));
                i = end;
                continue;
            }
        }
        if lang == Lang::Html {
            if c == b'<' {
                let mut j = i + 1;
                while j < b.len() && (b[j] == b'/' || b[j] == b'!' || ident(b[j])) {
                    j += 1;
                }
                out.push((i..j, Tok::Tag));
                embedded = match text[i..j].to_ascii_lowercase().as_str() {
                    "<style" => Some((Lang::Css, "</style")),
                    "<script" => Some((Lang::JavaScript, "</script")),
                    _ => None,
                };
                in_tag = true;
                i = j;
                continue;
            }
            if c == b'>' && in_tag {
                out.push((i..i + 1, Tok::Tag));
                in_tag = false;
                i += 1;
                // Color what's inside <style> as CSS and inside <script> as JavaScript.
                if let Some((inner, close)) = embedded.take() {
                    let end = text[i..].to_ascii_lowercase().find(close).map_or(b.len(), |e| i + e);
                    out.extend(spans(&text[i..end], inner).into_iter().map(|(r, t)| (r.start + i..r.end + i, t)));
                    i = end;
                }
                continue;
            }
            if !in_tag {
                i += rest.chars().next().map_or(1, char::len_utf8);
                continue; // text between tags stays plain
            }
        }
        // Strings.
        if c == b'"' || c == b'\'' || c == b'`' {
            // Rust lifetimes ('a) and English apostrophes aren't strings.
            let quote_ok = c != b'\'' || !matches!(lang, Lang::Rust | Lang::Html) || rest.get(2..3) == Some("'") || rest.starts_with("'\\");
            if quote_ok {
                let mut j = i + 1;
                while j < b.len() && b[j] != c {
                    if b[j] == b'\\' {
                        j += 1;
                    }
                    if b[j.min(b.len() - 1)] == b'\n' && c != b'`' && lang != Lang::Python {
                        break;
                    }
                    j += 1;
                }
                let end = (j + 1).min(b.len());
                out.push((i..end, Tok::Str));
                i = end;
                continue;
            }
        }
        if c.is_ascii_digit() && (i == 0 || !ident(b[i - 1])) {
            let mut j = i;
            while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'.' || b[j] == b'_') {
                j += 1;
            }
            out.push((i..j, Tok::Number));
            i = j;
            continue;
        }
        if lang == Lang::Css && c == b'#' {
            let mut j = i + 1;
            while j < b.len() && b[j].is_ascii_hexdigit() {
                j += 1;
            }
            if j > i + 1 {
                out.push((i..j, Tok::Number));
                i = j;
                continue;
            }
        }
        if ident(c) || (c == b'$' && matches!(lang, Lang::PowerShell | Lang::Shell)) || (c == b'#' && lang == Lang::C) || (c == b'@' && lang != Lang::Css) {
            let mut j = i + 1;
            while j < b.len() && (ident(b[j]) || (lang == Lang::PowerShell && b[j] == b'-' && b[i] != b'$')) {
                j += 1;
            }
            let word = &text[i..j];
            let next = text[j..].trim_start_matches([' ', '\t']).chars().next();
            let tok = if lang == Lang::Html {
                Tok::Attr
            } else if lang == Lang::Css {
                if next == Some(':') && !matches!(text[j..].trim_start().get(1..2), Some(c) if c.chars().all(char::is_alphabetic)) { Tok::Attr } else { Tok::Plain }
            } else if lang == Lang::Json {
                Tok::Keyword // true / false / null
            } else if c == b'$' || c == b'@' || c == b'#' {
                Tok::Attr
            } else if is_keyword(lang, word) {
                Tok::Keyword
            } else if next == Some('(') || (lang == Lang::Rust && next == Some('!')) {
                Tok::Func
            } else if word.starts_with(|c: char| c.is_ascii_uppercase()) && word.len() > 1 {
                Tok::Type
            } else {
                Tok::Plain
            };
            if tok != Tok::Plain {
                out.push((i..j, tok));
            }
            i = j;
            continue;
        }
        i += rest.chars().next().map_or(1, char::len_utf8);
    }
    out
}

fn is_keyword(lang: Lang, word: &str) -> bool {
    if lang == Lang::Sql {
        let w = word.to_ascii_lowercase();
        lang.keywords().contains(&w.as_str())
    } else if lang == Lang::PowerShell {
        lang.keywords().iter().any(|k| k.eq_ignore_ascii_case(word))
    } else {
        lang.keywords().contains(&word)
    }
}

// ---------------------------------------------------------------- Base64

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (k, &b)| n | (b as u32) << (16 - 8 * k));
        for k in 0..4 {
            if k <= chunk.len() {
                out.push(B64[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Decodes standard or URL-safe Base64 (whitespace and missing padding allowed).
/// None if it isn't valid Base64 or doesn't decode to text.
pub fn base64_decode_text(s: &str) -> Option<String> {
    let mut bits = 0u32;
    let mut nbits = 0;
    let mut out = Vec::new();
    let s = s.trim().trim_end_matches('=');
    if s.is_empty() {
        return None;
    }
    for c in s.bytes().filter(|c| !c.is_ascii_whitespace()) {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        bits = bits << 6 | v as u32;
        nbits += 6;
        if nbits >= 8 {
            nbits -= 8;
            out.push((bits >> nbits) as u8);
        }
    }
    if nbits >= 6 {
        return None; // a lone leftover character is never valid
    }
    String::from_utf8(out).ok()
}

// ---------------------------------------------------------------- find / replace

/// Byte ranges of `needle` in `text`, ignoring case for A-Z (other characters must match exactly).
pub fn find_all(text: &str, needle: &str) -> Vec<Range<usize>> {
    let (t, n) = (text.as_bytes(), needle.as_bytes());
    let mut out = Vec::new();
    if n.is_empty() || n.len() > t.len() {
        return out;
    }
    let mut i = 0;
    while i + n.len() <= t.len() {
        if t[i..i + n.len()].eq_ignore_ascii_case(n) {
            out.push(i..i + n.len());
            i += n.len();
        } else {
            i += 1;
        }
    }
    out
}

pub fn replace_all(text: &str, needle: &str, with: &str) -> (String, usize) {
    let found = find_all(text, needle);
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for r in &found {
        out.push_str(&text[last..r.start]);
        out.push_str(with);
        last = r.end;
    }
    out.push_str(&text[last..]);
    (out, found.len())
}

// ---------------------------------------------------------------- Windows paths

/// A single Windows path like `C:\Users\me\file.txt` or `\\server\share`, quotes removed.
/// Local paths must exist (network paths aren't checked: that can hang for seconds).
pub fn windows_path(text: &str) -> Option<String> {
    let t = text.trim().trim_matches('"');
    if t.contains('\n') || t.len() < 3 {
        return None;
    }
    let b = t.as_bytes();
    let local = b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/');
    let unc = t.starts_with("\\\\") && t.len() > 2 && !t[2..].starts_with('\\');
    if unc || (local && std::path::Path::new(t).exists()) { Some(t.to_string()) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trip() {
        for s in ["", "f", "fo", "foo", "foob", "héllo wörld"] {
            let enc = base64_encode(s.as_bytes());
            if !s.is_empty() {
                assert_eq!(base64_decode_text(&enc).as_deref(), Some(s));
            }
        }
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_decode_text("Zm9v\nYmE"), Some("fooba".into()));
        assert_eq!(base64_decode_text("not base64!"), None);
        assert_eq!(base64_decode_text("/w=="), None); // valid Base64, but not text
    }

    #[test]
    fn find_and_replace_ignore_case() {
        assert_eq!(find_all("Foo foo fOO", "foo").len(), 3);
        assert_eq!(replace_all("Foo bar foo", "foo", "x"), ("x bar x".into(), 2));
        assert_eq!(replace_all("aaa", "a", "aa").0, "aaaaaa"); // replacement isn't searched again
        assert_eq!(find_all("é É", "é").len(), 1); // non-ASCII must match exactly
    }

    #[test]
    fn detects_common_languages() {
        assert_eq!(detect("def main():\n    print(\"hi\")\n    return None\n"), Some(Lang::Python));
        assert_eq!(detect("fn main() {\n    let mut x = Vec::new();\n    println!(\"{x:?}\");\n}"), Some(Lang::Rust));
        assert_eq!(detect("const add = (a, b) => a + b;\nconsole.log(add(1, 2));"), Some(Lang::JavaScript));
        assert_eq!(detect("<div class=\"a\">hi</div>"), Some(Lang::Html));
        assert_eq!(detect(".btn {\n  color: red;\n  padding: 4px;\n}"), Some(Lang::Css));
        assert_eq!(detect("{\"a\": [1, 2]}"), Some(Lang::Json));
        assert_eq!(detect("SELECT name FROM users WHERE id = 1;"), Some(Lang::Sql));
        assert_eq!(detect("Let me know if you can make it to the meeting from 3 to 4."), None);
        assert_eq!(detect("https://example.com/a?b=c"), None);
    }

    #[test]
    fn highlights_keywords_strings_comments() {
        let code = "let s = \"hi\"; // note";
        let toks: Vec<_> = spans(code, Lang::Rust).into_iter().map(|(r, t)| (&code[r], t)).collect();
        assert_eq!(toks, [("let", Tok::Keyword), ("\"hi\"", Tok::Str), ("// note", Tok::Comment)]);
    }

    #[test]
    fn colors_css_and_js_inside_html() {
        let html = "<style>p { color: red; }</style><script>const x = 1;</script><p>const</p>";
        let toks: Vec<_> = spans(html, Lang::Html).into_iter().map(|(r, t)| (&html[r], t)).collect();
        assert!(toks.contains(&("color", Tok::Attr)));
        assert!(toks.contains(&("const", Tok::Keyword)));
        assert!(toks.contains(&("1", Tok::Number)));
        assert!(toks.contains(&("</script", Tok::Tag)));
        // "const" in normal page text stays plain.
        assert_eq!(toks.iter().filter(|(s, _)| *s == "const").count(), 1);
    }

    #[test]
    fn recognizes_paths() {
        let dir = std::env::temp_dir();
        let d = dir.to_string_lossy();
        assert_eq!(windows_path(&format!("\"{d}\"")).as_deref(), Some(d.as_ref()));
        assert_eq!(windows_path("\\\\server\\share"), Some("\\\\server\\share".into()));
        assert_eq!(windows_path("C:\\definitely\\not\\here.txt"), None);
        assert_eq!(windows_path("hello"), None);
    }
}
