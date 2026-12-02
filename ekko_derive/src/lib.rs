extern crate proc_macro;

use syn::{parse_macro_input, Attribute, Data, DeriveInput, LitStr};

use proc_macro::TokenStream;

use quote::quote;

#[proc_macro_derive(CmdParser, attributes(program))]
pub fn parser(input: TokenStream) -> TokenStream {
    // Parse the string representation
    let ast = parse_macro_input!(input as DeriveInput);
    impl_parse(&ast)
}

fn impl_parse(ast: &DeriveInput) -> TokenStream {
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

    let s = stringify!(#struct_name);
    println!("----- {s}, {}", struct_name);
    println!("----- {:#?}", program);

    // Initialize the fields in the parse call.
    let expanded = quote! {
        use ekko_rs::command::TaskCommand;
        use ekko_rs::command::Invocation;
        impl<'a> TaskCommand for #struct_name<'a> {
            fn invocation(&self) -> Invocation<'_> {
                let s = stringify!(#struct_name);
                println!("----- {s}, {}, {}", #program, "#flags");
                Invocation {
                    program: #program,
                    args: vec![#(#flags), *] // This is a repetition inside vector
                }
            }
        }
    };
    generated.extend(expanded);
    generated.into()
}
