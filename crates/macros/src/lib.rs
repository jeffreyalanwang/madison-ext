use proc_macro::TokenStream;
use quote::quote;
use syn::punctuated::Punctuated;
use syn::token::Comma;
use syn::{Expr, parse_macro_input, parse_quote};

/// Equal to a short-circuiting logical OR of each of the provided arguments.
#[proc_macro]
pub fn any(input: TokenStream) -> TokenStream {
    let mut values: Punctuated<Expr, Comma> = parse_macro_input!(input with Punctuated::parse_terminated);
    if values.is_empty() {
        values.push(parse_quote!(false));
    }
    let values: Vec<_> = values.into_iter().collect();

    quote! {
        ( #((#values))||* )
    }.into()
}
