extern crate proc_macro;

use std::{collections::HashMap};

use syn::{Data, DeriveInput, LitStr};

use proc_macro::{TokenStream};

use quote::{format_ident, quote};

pub fn impl_token_parser(ast: &DeriveInput) -> TokenStream {
    let mut generated = quote! {};

    // let enum_name = &ast.ident;
    // let mut program = String::new();
    // let mut flags= Vec::new();

    // // Traverse through all the attributes on the structure.
    // for attr in &ast.attrs {
    //
    //     // Found the attribute #[program(...)]
    //     if attr.path().is_ident("program") {
    //
    //         let res = attr.parse_nested_meta(|meta| {
    //             // Match `name = "..."`
    //             if meta.path.is_ident("name") {
    //                 let value = meta.value()?; // Consumes `=`
    //                 let lit: LitStr = value.parse()?; // Parses the value
    //                 program = lit.value();
    //                 return Ok(());
    //             }
    //
    //             // Match `flags = "..."`
    //             if meta.path.is_ident("flags") {
    //                 let value = meta.value()?; // Consumes `=`
    //                 let lit: LitStr = value.parse()?; // Parses the value
    //                 flags.push(lit.value());
    //                 return Ok(());
    //             }
    //             Err(meta.error("expected `name = \"...\"`"))
    //         });
    //
    //         if let Err(err) = res {
    //             return err.to_compile_error().into();
    //         }
    //     }
    // }

    let mut key_map = HashMap::new();
    if let Data::Enum(ref data_enum) = ast.data {
        // Iterate over the fields of the struct
        for field in &data_enum.variants {

            let variant_name = &field.ident;
            // println!("{}", variant_name);

            for attr in &field.attrs {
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
                        return err.to_compile_error().into();
                    }
                }
            }
        }
        // for field in &data_enum.fields {
        //
        //     // Parse through all the attributes
        //     for attr in &field.attrs {
        //
        //         // match the #[arg] macro on the fields
        //         if attr.path().is_ident("cmd") {
        //
        //             // This field has the #[arg] macro. Capture it
        //             field_name = field
        //                 .ident
        //                 .as_ref();
        //
        //             // Process the macro now.
        //             match &attr.meta {
        //                 // this is matching #[cmd]. We do nothing.
        //                 syn::Meta::Path(_) => (),
        //
        //                 // This is matching #[cmd(...)]
        //                 syn::Meta::List(_) => {
        //
        //                     // Parse all the attributes in the macro.
        //                     let res = attr.parse_nested_meta(|meta| {
        //                         println!("--- texting {:#?}", field_name);
        //                         // Match the #[arg(literal) part of the macro
        //                         if meta.path.is_ident("key") {
        //                             println!("--- found key {:#?}", field_name);
        //                             return Ok(());
        //                         }
        //                         let path = &meta.path;
        //
        //                         Err(meta.error(format!(
        //                             "unsupported argument `{}` in #[args(...)]",
        //                             quote::quote!(#path)
        //                         )))
        //                     });
        //
        //                     if let Err(err) = res {
        //                         return err.to_compile_error().into();
        //                     }
        //                 },
        //
        //                 // This is matching #[args = "..."]
        //                 syn::Meta::NameValue(_) => {
        //                     return syn::Error::new_spanned(attr, "expected `#[args]` or `#[args(...)]`")
        //                         .to_compile_error()
        //                         .into();
        //                 }
        //             }
        //
        //
        //         }
        //
        //     }
        // }
    }
    // println!("{:#?}", &key_map);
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


    // // If there is a field name, which there should always be, generate a constructor.
    // if let Some(field_name) = field_name {
    //     let expanded = quote! {
    //         /// Constructor for the command.
    //         impl<'a> #struct_name<'a> {
    //             pub fn new(#field_name: &'a str) -> Self {
    //                 Self { #field_name }
    //             }
    //         }
    //     };
    //     generated.extend(expanded);
    // }
    //
    // // Now, we generate the implementation for TaskCommand.
    // let expanded = quote! {
    //     // Using anonymous here to allow multiple imports
    //     use ::ekko_rs::command::TaskCommand as _;
    //
    //     /// Implements the TaskCommand trait.
    //     impl<'a> ::ekko_rs::command::TaskCommand for #struct_name<'a> {
    //         fn invocation(&self) -> ::ekko_rs::command::Invocation<'_> {
    //
    //             // Inject the flags from the macro
    //             // This is repetition inside the vector
    //             let mut arguments = vec![#(#flags), *];
    //
    //             // Split the script, or keep it as string, and inject it into the arguments
    //             if !#is_literal {
    //                 let mut split = self.#field_name.split(" ").collect();
    //                 arguments.append(&mut split);
    //             } else {
    //                 arguments.push(self.#field_name);
    //             }
    //
    //             // Build the final model
    //             ::ekko_rs::command::Invocation {
    //                 program: #program,
    //                 args: arguments
    //             }
    //         }
    //     }
    // };

    // generated.extend(expanded);
    generated.into()
}
