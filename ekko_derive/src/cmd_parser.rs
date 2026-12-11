extern crate proc_macro;

use syn::{spanned::Spanned, Data, DeriveInput, Error, LitStr};

use proc_macro::{TokenStream};

use quote::quote;

pub fn impl_cmd_parse(ast: &DeriveInput) -> TokenStream {
    let mut generated = quote! {};

    let struct_name = &ast.ident;
    let mut program = String::new();
    let mut flags= Vec::new();


    // Traverse through all the attributes on the structure.
    for attr in &ast.attrs {

        // Found the attribute #[program(...)]
        if attr.path().is_ident("program") {

            let res = attr.parse_nested_meta(|meta| {
                // Match `name = "..."`
                if meta.path.is_ident("name") {
                    let value = meta.value()?; // Consumes `=`
                    let lit: LitStr = value.parse()?; // Parses the value
                    program = lit.value();
                    if program.is_empty() {
                        let err = Error::new(meta.path.span(), "A program name is required");
                        return Err(err)

                    }
                    return Ok(());
                }

                // Match `flags = "..."`
                if meta.path.is_ident("flags") {
                    let value = meta.value()?; // Consumes `=`
                    let lit: LitStr = value.parse()?; // Parses the value
                    flags.push(lit.value());
                    return Ok(());
                }
                Err(meta.error("expected `name = \"...\"`"))
            });

            if let Err(err) = res {
                return err.to_compile_error().into();
            }
        }
    }

    let mut field_name = None;
    let mut is_literal = false;
    if let Data::Struct(ref data_struct) = ast.data {
        // Iterate over the fields of the struct
        for field in &data_struct.fields {

            // Parse through all the attributes
            for attr in &field.attrs {

                // match the #[arg] macro on the fields
                if attr.path().is_ident("arg") {

                    // This field has the #[arg] macro. Capture it
                    field_name = field
                        .ident
                        .as_ref();

                    // Process the macro now.
                    match &attr.meta {
                        // this is matching #[args]. We do nothing.
                        syn::Meta::Path(_) => (),

                        // This is matching #[args(...)]
                        syn::Meta::List(_) => {

                            // Parse all the attributes in the macro.
                            let res = attr.parse_nested_meta(|meta| {
                                // Match the #[arg(literal) part of the macro
                                if meta.path.is_ident("literal") {
                                    is_literal = true;
                                    return Ok(());
                                }
                                let path = &meta.path;

                                Err(meta.error(format!(
                                    "unsupported argument `{}` in #[args(...)]",
                                    quote::quote!(#path)
                                )))
                            });

                            if let Err(err) = res {
                                return err.to_compile_error().into();
                            }
                        },

                        // This is matching #[args = "..."]
                        syn::Meta::NameValue(_) => {
                            return syn::Error::new_spanned(attr, "expected `#[args]` or `#[args(...)]`")
                                .to_compile_error()
                                .into();
                        }
                    }


                }

            }
        }
    }


    // If there is a field name, which there should always be, generate a constructor.
    if let Some(field_name) = field_name {
        let expanded = quote! {
            /// Constructor for the command.
            impl<'a> #struct_name<'a> {
                pub fn new(#field_name: &'a str) -> Self {
                    Self { #field_name }
                }
            }
        };
        generated.extend(expanded);
    }

    // Now, we generate the implementation for TaskCommand.
    let expanded = quote! {
        // Using anonymous here to allow multiple imports
        use ::ekko_rs::command::TaskCommand as _;

        /// Implements the TaskCommand trait.
        impl<'a> ::ekko_rs::command::TaskCommand for #struct_name<'a> {
            fn invocation(&self) -> ::ekko_rs::command::Invocation<'_> {

                // Inject the flags from the macro
                // This is repetition inside the vector
                let mut arguments = vec![#(#flags), *];

                // Split the script, or keep it as string, and inject it into the arguments
                if !#is_literal {
                    let mut split = self.#field_name.split_ascii_whitespace().collect();
                    arguments.append(&mut split);
                } else {
                    arguments.push(self.#field_name);
                }

                // Build the final model
                ::ekko_rs::command::Invocation {
                    program: #program,
                    args: arguments
                }
            }
        }
    };

    generated.extend(expanded);
    generated.into()
}
