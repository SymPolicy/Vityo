#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Plain,
    Keyword,
    Name,
    Literal,
    String,
    Operator,
    Punct,
    Comment,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenSpan {
    pub start: usize,
    pub end: usize,
    pub kind: TokenKind,
}

impl TokenSpan {
    fn new(start: usize, end: usize, kind: TokenKind) -> Self {
        Self { start, end, kind }
    }
}

const STYIO_KEYWORDS: &[&str] = &[
    "pipeline", "fn", "let", "state", "when", "emit", "spawn", "joined", "worker", "return", "if",
    "else", "match", "true", "false",
];

const TOML_KEYWORDS: &[&str] = &["true", "false"];

pub fn lex_styio_line(line: &str) -> Vec<TokenSpan> {
    lex_line(line, STYIO_KEYWORDS, true)
}

pub fn lex_toml_line(line: &str) -> Vec<TokenSpan> {
    lex_line(line, TOML_KEYWORDS, false)
}

fn lex_line(line: &str, keywords: &[&str], styio: bool) -> Vec<TokenSpan> {
    let mut spans = Vec::new();
    let mut index = 0;
    while index < line.len() {
        let rest = &line[index..];
        let Some(first) = rest.chars().next() else {
            break;
        };
        if first.is_whitespace() {
            index += first.len_utf8();
            continue;
        }
        if rest.starts_with("//") || (!styio && first == '#') {
            spans.push(TokenSpan::new(index, line.len(), TokenKind::Comment));
            break;
        }
        if first == '"' || first == '\'' {
            let quote = first;
            let mut end = index + first.len_utf8();
            let mut escaped = false;
            while end < line.len() {
                let ch = line[end..].chars().next().unwrap();
                end += ch.len_utf8();
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == quote {
                    break;
                }
            }
            spans.push(TokenSpan::new(index, end, TokenKind::String));
            index = end;
            continue;
        }
        if first.is_numeric() {
            let mut end = index;
            while end < line.len() {
                let ch = line[end..].chars().next().unwrap();
                if ch.is_numeric() || ch == '_' || ch == '.' {
                    end += ch.len_utf8();
                } else {
                    break;
                }
            }
            spans.push(TokenSpan::new(index, end, TokenKind::Literal));
            index = end;
            continue;
        }
        if first == '_' || first.is_alphabetic() {
            let mut end = index;
            while end < line.len() {
                let ch = line[end..].chars().next().unwrap();
                if ch == '_' || ch == '-' || ch.is_alphanumeric() {
                    end += ch.len_utf8();
                } else {
                    break;
                }
            }
            let text = &line[index..end];
            let kind = if keywords.contains(&text) {
                TokenKind::Keyword
            } else {
                TokenKind::Name
            };
            spans.push(TokenSpan::new(index, end, kind));
            index = end;
            continue;
        }
        let operators: &[&str] = if styio {
            &[
                "||>", "|>", "->", "<-", ":=", "=>", "<=", ">=", "==", "!=", "&&", "||",
            ]
        } else {
            &["==", "!=", "<=", ">="]
        };
        if let Some(operator) = operators
            .iter()
            .find(|operator| rest.starts_with(**operator))
        {
            spans.push(TokenSpan::new(
                index,
                index + operator.len(),
                TokenKind::Operator,
            ));
            index += operator.len();
            continue;
        }
        if styio && matches!(first, '|' | '-' | '<' | '>' | '=' | '+' | '*' | '/' | '%') {
            spans.push(TokenSpan::new(
                index,
                index + first.len_utf8(),
                TokenKind::Operator,
            ));
        } else if matches!(
            first,
            '(' | ')' | '{' | '}' | '[' | ']' | ',' | ';' | ':' | '.'
        ) || (!styio && first == '=')
        {
            spans.push(TokenSpan::new(
                index,
                index + first.len_utf8(),
                TokenKind::Punct,
            ));
        } else {
            spans.push(TokenSpan::new(
                index,
                index + first.len_utf8(),
                TokenKind::Plain,
            ));
        }
        index += first.len_utf8();
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(line: &str, styio: bool) -> Vec<TokenKind> {
        let spans = if styio {
            lex_styio_line(line)
        } else {
            lex_toml_line(line)
        };
        spans.into_iter().map(|span| span.kind).collect()
    }

    #[test]
    fn styio_lexes_keywords_strings_operators_and_comments() {
        let spans = lex_styio_line("let staged := source |> normalize -> \"sink\" // done");
        assert_eq!(spans[0].kind, TokenKind::Keyword);
        assert_eq!(spans[1].kind, TokenKind::Name);
        assert_eq!(spans[2].kind, TokenKind::Operator);
        assert_eq!(spans[4].kind, TokenKind::Operator);
        assert_eq!(spans[6].kind, TokenKind::Operator);
        assert_eq!(spans[7].kind, TokenKind::String);
        assert_eq!(spans[8].kind, TokenKind::Comment);
    }

    #[test]
    fn styio_offsets_are_utf8_byte_safe() {
        let line = "let café := \"雪\" |> normalize";
        let spans = lex_styio_line(line);
        for span in &spans {
            assert!(line.is_char_boundary(span.start));
            assert!(line.is_char_boundary(span.end));
            let _ = &line[span.start..span.end];
        }
        let name = spans
            .iter()
            .find(|span| span.kind == TokenKind::Name)
            .unwrap();
        assert_eq!(&line[name.start..name.end], "café");
        let string = spans
            .iter()
            .find(|span| span.kind == TokenKind::String)
            .unwrap();
        assert_eq!(&line[string.start..string.end], "\"雪\"");
    }

    #[test]
    fn toml_lexes_tables_keys_literals_and_comments() {
        let spans = lex_toml_line("[package] # 雪\n");
        assert!(spans.iter().any(|span| span.kind == TokenKind::Punct));
        assert!(spans.iter().any(|span| span.kind == TokenKind::Name));
        assert_eq!(spans.last().unwrap().kind, TokenKind::Comment);
        let spans = lex_toml_line("enabled = true # comment");
        assert_eq!(spans[0].kind, TokenKind::Name);
        assert_eq!(spans[1].kind, TokenKind::Punct);
        assert_eq!(spans[2].kind, TokenKind::Keyword);
        assert_eq!(spans[3].kind, TokenKind::Comment);
        assert_eq!(
            kinds("answer = 42", false),
            vec![TokenKind::Name, TokenKind::Punct, TokenKind::Literal]
        );
    }
}
