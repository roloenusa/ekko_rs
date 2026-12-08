extern crate proc_macro;

use std::collections::{HashMap};

use syn::{spanned::Spanned, Data, DeriveInput, Error, Fields, GenericArgument, LitStr, PathArguments, Type};

use proc_macro::{TokenStream};

use quote::{format_ident, quote};

pub fn impl_token_parser(ast: &DeriveInput) -> TokenStream {
    let mut generated = quote! {};

    let enum_name = &ast.ident;
    let mut variant_to_string = HashMap::new();
    let mut variant_to_type= HashMap::new();

    // the `key=""` arg in must be unique.
    let mut keys = HashMap::new();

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
                    let e = Error::new(fields.span(), "expected exactly one field in this command variant");
                    push_error(&mut errors, e);

                } else if let Some(first_field) = fields.unnamed.first() {
                    // Match type path: `val<'a>`
                    if let Type::Path(ref type_path) = first_field.ty {
                        if let Some(segment) = type_path.path.segments.last() {
                            let type_ident = &segment.ident; // `val`
                            let mut _lifetime_str = String::from("none");

                            // Extract `<'a>` from angle-bracketed generic arguments
                            if let PathArguments::AngleBracketed(ref args) = segment.arguments {
                                for arg in &args.args {
                                    if let GenericArgument::Lifetime(ref lt) = arg {
                                        // `lt` is `syn::Lifetime` (`'a`), `lt.ident` is `a`
                                        _lifetime_str = lt.to_string();
                                    }
                                }
                            }

                            // This effectively producess the following:
                            // * variant_name: Run
                            // * type_ident: ShellCommand
                            // * lifetime: 'a
                            //
                            // Debug output so we can see what is build
                            // if cfg!(debug_assertions) {
                            //     println!("variant: {}, type: {}, lifetime: {}", variant_name, type_ident, _lifetime_str);
                            // }

                            variant_to_type.insert(variant_name, type_ident);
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

                            // Keys must be unique across.
                            if key_val.is_empty() {
                                let e = Error::new(
                                    meta.path.span(),
                                    "the key cannot be empty"
                                );
                                push_error(&mut errors, e);
                            } else if let Some(&first_span) = keys.get(&key_val) {
                                let mut e = Error::new(
                                    meta.path.span(),
                                    format!("the key \"{key_val}\" is already in use")
                                );
                                e.combine(Error::new(first_span, "First seen here"));
                                push_error(&mut errors, e);
                            } else {
                                keys.insert(key_val.clone(), meta.path.span());
                            }
                            variant_to_string.insert(variant_name, key_val);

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

    // This generates the basic `CmdToken` enum and Reserves all the keywords
    // that will be used for the commands.
    //
    // The `keys().copied()` is just syntax sugar for:
    //      let variant_ident = key_map.iter().map(|(&key, _)| key);
    let variant_ident = variant_to_string.keys().copied();
    let expanded = quote! {

        /// Enumerator that defines the Tokens the lexer
        /// uses to match against keywords of a task.
        #[derive(Clone, Debug, Eq, PartialEq, Hash)]
        pub enum CmdToken {
            #(#variant_ident), *,
        }
    };
    generated.extend(expanded);

    // This generates the arms for the `process_cmd_token` function:
    //
    // i.e. "shell" => Some(CmdToken::Run)
    let mut match_arms = Vec::new();
    for (key, val) in &variant_to_string {
        // Convert the String key into a valid Rust identifier
        let variant_ident = format_ident!("{}", key);
        match_arms.push(quote! { #val => Some(CmdToken::#variant_ident) });
    }

    // This builds the function `process_cmd_token`. We inject the arms, and a
    // `None` clause at the end so the consumer can call it as an option if there
    // are no matches.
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

    // Generate the errors for the compiler.
    if let Some(errors) = errors {
        // generated.extend(errors.into_compile_error());
        let diagnostics = errors.into_compile_error();

        generated.extend(quote!{
            impl TaskCommand for #enum_name<'_> {
                fn invocation(&self) -> Invocation<'_> {
                    unreachable!()
                }
            }


            pub fn get_cmd_struct(_cmd: CmdToken, _script: &str) -> #enum_name<'_> {
                unreachable!()
            }

            #diagnostics
        });
        return generated.into()
    }

    // This generates the implementation for the TaskCommand for the data enum.
    // This effectively maps the TaskCommand to the actual run of the task via
    // `command.invocation()`
    let invocation_arms= variant_to_string
        .keys()
        .copied()
        .map(|ident|
            quote!{ Self::#ident(command) => command.invocation() }
        );
    let expanded = quote! {

        impl TaskCommand for #enum_name<'_> {
            fn invocation(&self) -> Invocation<'_> {
                match self {
                    #(#invocation_arms), *,
                }
            }
        }
    };
    generated.extend(expanded);

    // This generates the `get_cmd_struct` function which effectively maps the
    // CmdToken to the the Command enum to initialize the command
    let mut match_arms = Vec::new();
    for (key, val) in &variant_to_type {
        // Convert the String key into a valid Rust identifier
        let v1= format_ident!("{}", key);
        let v2= format_ident!("{}", key);
        match_arms.push(quote! {
            CmdToken::#v1 => #enum_name::#v2(#val::new(script))
        });
    }
    let expanded = quote! {
        /// Returns a mapping of the CmdToken to the command with the intialized
        /// structure for the command.
        pub fn get_cmd_struct(cmd: CmdToken, script: &str) -> #enum_name<'_> {
            match cmd {
                #(#match_arms), *,
            }
        }
    };
    generated.extend(expanded);


    generated.into()
}

/// Collects all the errors generated by the macros
fn push_error(errors: &mut Option<Error>, error: Error) {
    match errors {
        Some(existing) => existing.combine(error),
        None => *errors = Some(error),
    }
}
