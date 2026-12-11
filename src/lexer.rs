use crate::{command, token::{Span, Spanned, Token}};

/// What can go wrong while lexing.
#[derive(Debug, PartialEq, Eq)]
pub enum LexError {
    /// A character that cannot start any token, with its byte offset in `src`.
    UnexpectedChar { ch: char, at: usize },
    /// A string literal opened with `"` but never closed. `at` is the byte
    /// offset of the opening quote, so the error points at where the string began.
    UnterminatedString { at: usize },
}

#[derive(Debug)]
pub enum LexType {
    Token,
    String,
    Comment,
    None,
}

/// Scan `src` into tokens, in source order.
///
/// The returned tokens borrow from `src`: the `'_` in the return type is
/// elision for "these tokens borrow from the `src` argument." Keep that borrow.
/// Do not allocate a `String` for token text; slice `&src[start..end]` instead.
pub fn lex(src: &str) -> Result<Vec<Spanned<'_>>, LexError> {

    let mut result: Vec<Spanned> = Vec::new();
    let mut curr_lex = LexType::None;
    let mut start: usize = 0;

    let mut it = src.char_indices().peekable();
    while let Some(&(i, c)) = it.peek() {
        match curr_lex {
            LexType::String => match c {
                '\\' => {
                    it.next();
                    it.next();
                }
                '"' => {
                    let token = Token::Str(&src[start + 1..i]);
                    let span = Spanned {
                        token,
                        span: Span::new(start, i + 1),
                    };
                    result.push(span);
                    curr_lex = LexType::None;
                    it.next();
                }
                c if is_line_ending(c) => {
                    return Err(LexError::UnterminatedString { at: start });
                }
                _ => {
                    it.next();
                    continue;
                }
            },

            LexType::Comment => match c {
                c if is_line_ending(c) => {
                    curr_lex = LexType::None;
                    it.next();
                }
                _ => {
                    it.next();
                    continue;
                }
            },

            LexType::Token => {
                match c {
                    // Valid character, keep processing.
                    c if is_ident_char(c) => {
                        it.next();
                        continue;
                    }

                    // Undesired character found. Process what we got, and let none handle it.
                    _ => {
                        let token = process_lex(&src[start..i]);
                        let span = Span::new(start, i);
                        result.push(Spanned { token, span });
                        curr_lex = LexType::None;
                    }
                }
            }

            LexType::None => {
                match c {
                    c if is_whitespace(c) => (),
                    c if is_line_ending(c) => (),
                    '#' => {
                        curr_lex = LexType::Comment;
                    }
                    '"' => {
                        curr_lex = LexType::String;
                        start = i;
                    }
                    '{' => result.push(Spanned {
                        token: Token::LBrace,
                        span: Span::new(i, i + 1),
                    }),
                    '}' => result.push(Spanned {
                        token: Token::RBrace,
                        span: Span::new(i, i + 1),
                    }),
                    '.' => result.push(Spanned {
                        token: Token::Dot,
                        span: Span::new(i, i + 1),
                    }),
                    c if is_ident_start_char(c) => {
                        curr_lex = LexType::Token;
                        start = i;
                    }
                    c => return Err(LexError::UnexpectedChar { ch: c, at: i }),
                }

                // None always moves the pointer forward because we dealt with it.
                it.next();
            }
        }
    }

    match curr_lex {
        LexType::Token => {
            let token = process_lex(&src[start..src.len()]);
            let span = Span::new(start, src.len());
            result.push(Spanned { token, span });
        }
        LexType::String => return Err(LexError::UnterminatedString { at: start }),
        _ => (),
    }

    Ok(result)
}

fn process_lex(lex: &str) -> Token<'_> {
    if let Some(token) = process_keywords(lex) {
        return token
    }

    if let Some(token) = process_cmds(lex) {
        return token
    }

    Token::Ident(lex)
}

fn process_keywords(lex: &str) -> Option<Token<'_>> {
    match lex {
        "group" => Some(Token::Group),
        "task" => Some(Token::Task),
        "needs" => Some(Token::Needs),
        _ => None,
    }
}

fn process_cmds(lex: &str) -> Option<Token<'_>> {
    command::process_cmd_token(lex).map(Token::Cmd)
}

/// Convert a byte offset into a 1-based `(line, column)`.
///
/// Both line and column start at 1. Column counts characters from the start of
/// the current line. This runs only on the error path, to turn a `LexError`'s
/// `at` offset into something a human can read. See stages/stage1.md Part 2.
pub fn line_col(src: &str, offset: usize) -> (usize, usize) {
    let mut col = 1;
    let mut line = 1;
    for (i, c) in src.char_indices() {
        if i >= offset {
            break;
        }

        match c {
            '\n' => {
                col = 1;
                line += 1;
            }
            _ => {
                col += 1;
            }
        };
    }

    (line, col)
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn is_ident_start_char(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_line_ending(c: char) -> bool {
    c == '\n' || c == '\r'
}

fn is_whitespace(c: char) -> bool {
    c == ' ' || c == '\t'
}

#[cfg(test)]
mod tests {
    use crate::command::CmdToken;

    use super::*;

    /// Build an expected spanned token without the struct-literal noise.
    fn sp<'a>(token: Token<'a>, start: usize, end: usize) -> Spanned<'a> {
        Spanned {
            token,
            span: Span::new(start, end),
        }
    }

    #[test]
    fn keyword_carries_its_span() {
        assert_eq!(lex("group").unwrap(), vec![sp(Token::Group, 0, 5)]);
        assert_eq!(lex("task").unwrap(), vec![sp(Token::Task, 0, 4)]);
    }

    #[test]
    fn span_starts_after_leading_whitespace() {
        assert_eq!(lex("  task").unwrap(), vec![sp(Token::Task, 2, 6)]);
    }

    #[test]
    fn spans_advance_across_tokens() {
        assert_eq!(
            lex("task build").unwrap(),
            vec![sp(Token::Task, 0, 4), sp(Token::Ident("build"), 5, 10)],
        );
    }

    #[test]
    fn punctuation_spans_are_one_byte() {
        assert_eq!(
            lex("a.b").unwrap(),
            vec![
                sp(Token::Ident("a"), 0, 1),
                sp(Token::Dot, 1, 2),
                sp(Token::Ident("b"), 2, 3),
            ],
        );
    }

    #[test]
    fn punctuations_spans_are_one_byte() {
        assert_eq!(
            lex("{ . }").unwrap(),
            vec![
                sp(Token::LBrace, 0, 1),
                sp(Token::Dot, 2, 3),
                sp(Token::RBrace, 4, 5),
            ],
        );
    }

    #[test]
    fn string_span_includes_quotes_value_does_not() {
        // r0 u1 n2 ' '3 "4 n5 p6 m7 ' '8 t9 e10 s11 t12 "13
        assert_eq!(
            lex("run \"npm test\"").unwrap(),
            vec![sp(Token::Cmd(CmdToken::Run), 0, 3), sp(Token::Str("npm test"), 4, 14)],
        );
    }

    #[test]
    fn spans_are_correct_across_a_newline() {
        // t0 a1 s2 k3 \n4 b5 u6 i7 l8 d9
        assert_eq!(
            lex("task\nbuild").unwrap(),
            vec![sp(Token::Task, 0, 4), sp(Token::Ident("build"), 5, 10)],
        );
    }

    #[test]
    fn unexpected_char_reports_its_offset() {
        assert_eq!(
            lex("task %"),
            Err(LexError::UnexpectedChar { ch: '%', at: 5 }),
        );
        // a0 \n1 %2
        assert_eq!(
            lex("a\n%"),
            Err(LexError::UnexpectedChar { ch: '%', at: 2 }),
        );
    }

    #[test]
    fn unterminated_string_points_at_the_opening_quote() {
        // r0 u1 n2 ' '3 "4 o5 o6 p7 s8
        assert_eq!(
            lex("run \"oops"),
            Err(LexError::UnterminatedString { at: 4 }),
        );
    }

    #[test]
    fn line_col_on_first_line() {
        assert_eq!(line_col("abc", 0), (1, 1));
        assert_eq!(line_col("abc", 2), (1, 3));
    }

    #[test]
    fn line_col_after_newlines() {
        // a0 \n1 b2 c3
        assert_eq!(line_col("a\nbc", 2), (2, 1));
        assert_eq!(line_col("a\nbc", 3), (2, 2));
        // a0 \n1 b2 \n3 c4
        assert_eq!(line_col("a\nb\nc", 4), (3, 1));
    }

    #[test]
    fn line_col_at_newline_and_end_of_input() {
        // offset on the newline char itself is still on the line it ends
        assert_eq!(line_col("a\nb", 1), (1, 2));
        // offset one past the last char (end of input)
        assert_eq!(line_col("abc", 3), (1, 4));
    }
}
