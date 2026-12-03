//! The token type produced by the lexer.
//!
//! `Token` carries a lifetime because two of its variants borrow a `&str`
//! straight out of the source text instead of copying it. `Ident` and `Str`
//! are windows onto bytes the caller already owns. That borrow is why the enum
//! is `Token<'a>` and not just `Token`: a token cannot outlive the source it
//! points into, and the lifetime is how the compiler holds us to that.

use crate::command::CmdToken;

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Token<'a> {
    // Keywords.
    Group,
    Task,
    Needs,
    Cmd(CmdToken),

    // Punctuation.
    LBrace, // {
    RBrace, // }
    Dot,    // .

    // Text-bearing variants. These are what force the lifetime.
    Ident(&'a str),
    Str(&'a str),
}

// #[derive(Debug, PartialEq, Eq, Clone, Hash)]
// pub enum CmdToken {
//     // Keywords.
//     Run,
//     Brew,
// }
//


/// A byte range into the source: `start..end`, with `end` exclusive, so
/// `&src[span.start..span.end]` is the exact text the token came from.
///
/// For a string literal the span covers the whole token including the quotes,
/// while the `Token::Str` value holds only the unquoted content. The span is
/// the source extent; the token is the meaning.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Span { start, end }
    }
}

/// A token paired with where it sits in the source.
///
/// `Spanned` holds a `Token<'a>`, so the lifetime rides along: wrapping a token
/// in a span does not copy its text, the borrowed `&str` inside still points
/// into the original source.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Spanned<'a> {
    pub token: Token<'a>,
    pub span: Span,
}
