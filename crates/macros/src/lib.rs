use proc_macro::TokenStream;
use quote::quote;
use syn::punctuated::Punctuated;
use syn::{Expr, parse_macro_input, parse_quote, token};

/// Equal to a short-circuiting logical OR of each of the provided arguments.
#[proc_macro]
pub fn any(input: TokenStream) -> TokenStream {
    let mut values: Punctuated<Expr, token::Comma> = parse_macro_input!(input with Punctuated::parse_terminated);
    if values.is_empty() {
        values.push(parse_quote!(false));
    }
    let values: Vec<_> = values.into_iter().collect();

    quote! {
        ( #((#values))||* )
    }.into()
}

/// Selects the first [Some] value from an ordered list of futures.
#[proc_macro]
pub fn filter_select_first(input: TokenStream) -> TokenStream {
    let values: Punctuated<Expr, token::Comma> = parse_macro_input!(input with Punctuated::parse_terminated);
    if values.is_empty() {
        return syn::Error::new_spanned(values, "select_first_some requires at least one argument")
            .into_compile_error()
            .into();
    }
    let values: Vec<_> = values.into_iter().collect();

    quote! {{
        let mut futs = futures::stream::FuturesOrdered::<Pin<Box<dyn Future<Output = _ > + Send>>>::default();
        #( futs.push_back(Box::pin(#values)); )*
        futures::stream::StreamExt::filter_map(futs, std::future::ready).next().await
    }}.into()
}
