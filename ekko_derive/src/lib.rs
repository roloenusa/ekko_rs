use proc_macro::TokenStream;
use syn::{parse_macro_input, DeriveInput};

mod cmd_parser;
mod cmd_token_parser;

use cmd_parser::impl_cmd_parse;
use cmd_token_parser::impl_token_parser;

#[proc_macro_derive(CmdParser, attributes(program, arg))]
pub fn parser(input: TokenStream) -> TokenStream {
    // Parse the string representation
    let ast = parse_macro_input!(input as DeriveInput);
    impl_cmd_parse(&ast)
}

#[proc_macro_derive(TokenParser, attributes(cmd))]
pub fn token_parser(input: TokenStream) -> TokenStream {
    // Parse the string representation
    let ast = parse_macro_input!(input as DeriveInput);
    impl_token_parser(&ast)
}
