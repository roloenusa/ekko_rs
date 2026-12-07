extern crate proc_macro;

use std::{collections::HashMap};

use syn::{spanned::Spanned, Data, DeriveInput, Error, Fields, GenericArgument, LitStr, PathArguments, Type};

use proc_macro::{TokenStream};

use quote::{format_ident, quote};

pub fn impl_token_parser(ast: &DeriveInput) -> TokenStream {
    let mut generated = quote! {};

    let mut key_map = HashMap::new();

    let mut errors = None;

    if let Data::Enum(ref data_enum) = ast.data {
        // Iterate over the fields of the struct
        for variant in &data_enum.variants {

            let variant_name = &variant.ident;

            // Match tuple variant: `key(...)`
            if let Fields::Unnamed(ref fields) = variant.fields {

                // The tuple should have exactly one element.
                // Accumulate the error, and move on.
                if fields.unnamed.len() != 1 {
                    let e = Error::new(fields.span(), format!("expected exactly one field in tis command variant"));
                    push_error(&mut errors, e);
                    continue;
                }

                if let Some(first_field) = fields.unnamed.first() {
                    // Match type path: `val<'a>`
                    if let Type::Path(ref type_path) = first_field.ty {
                        if let Some(segment) = type_path.path.segments.last() {
                            let type_ident = &segment.ident; // `val`
                            let mut lifetime_str = String::from("none");

                            // Extract `<'a>` from angle-bracketed generic arguments
                            if let PathArguments::AngleBracketed(ref args) = segment.arguments {
                                for arg in &args.args {
                                    if let GenericArgument::Lifetime(ref lt) = arg {
                                        // `lt` is `syn::Lifetime` (`'a`), `lt.ident` is `a`
                                        lifetime_str = lt.to_string();
                                    }
                                }
                            }
                            println!("variant: {variant_name}, type: {type_ident}, lifetime: {lifetime_str}");
                        }
                    }
                }
            }

            // processing the #[cmd] macro for the variants
            for attr in &variant.attrs {
                // match the #[cmd] macro on the fields
                if attr.path().is_ident("cmd") {
                    let res = attr.parse_nested_meta(|meta| {

                        // match the #[cmd key=''] on the macro
                        if meta.path.is_ident("key") {
                            let value = meta.value()?;
                            let lit: LitStr = value.parse()?;
                            let key_val = lit.value();
                            key_map.insert(variant_name, key_val);

                            return Ok(());
                        }
                        Err(meta.error("unsupported argument in #[cmd(...)]"))
                    });

                    if let Err(err) = res {
                        push_error(&mut errors, err);
                    }
                }
            }
        }
    }

    let mut match_arms = Vec::new();

    for (key, val) in &key_map {
        // Convert the String key into a valid Rust identifier
        let variant_ident = format_ident!("{}", key);
        match_arms.push(quote! { #val => Some(CmdToken::#variant_ident) });
    }

    let expanded = quote! {
        /// Command Tokens. It matches the string from the the lexer
        /// with an specific tommand token.
        pub fn process_cmd_token(lex: &str) -> Option<CmdToken> {
            match lex {
                #(#match_arms),*,
                _ => None,
            }
        }
    };
    generated.extend(expanded);

    let expanded = quote! {
        /// Enumerator that defines the Tokens the lexer
        /// uses to match against keywords of a task.
        #[derive(Clone, Debug, Eq, PartialEq, Hash)]
        pub enum CmdToken {
            Run,
            Brew,
        }
    };
    generated.extend(expanded);

    // Generate the errors for the compiler.
    if let Some(errors) = errors {
        generated.extend(errors.into_compile_error());
    }

    generated.into()
}

fn push_error(errors: &mut Option<Error>, error: Error) {
    match errors {
        Some(existing) => existing.combine(error),
        None => *errors = Some(error),
    }
}
