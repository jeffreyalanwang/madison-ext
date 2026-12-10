use proc_macro::{Punct, Spacing, TokenStream, TokenTree};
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

/// Create a `Vec` from a list of literals that can be converted to `String`.
#[proc_macro]
pub fn string_vec(input: TokenStream) -> TokenStream {
    let values: Punctuated<Expr, token::Comma> = parse_macro_input!(input with Punctuated::parse_terminated);
    let values: Vec<_> = values.into_iter().collect();

    quote! {
        vec![ #(#values.to_string()),* ]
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

    quote!{{
        let mut futs = futures::stream::FuturesOrdered::<Pin<Box<dyn Future<Output = _ > + Send>>>::default();
        #( futs.push_back(Box::pin(#values)); )*
        futures::stream::StreamExt::filter_map(futs, std::future::ready).next().await
    }}.into()
}

/// Selects the value to the left of the final `||`; otherwise, selects the expression after.
#[proc_macro]
pub fn tokens_or_default(input: TokenStream) -> TokenStream {
    let mut token_trees: Vec<_> = input.into_iter().collect();

    let Some(or_operator_rposition) = token_trees.array_windows::<3>().rposition(|[a, b, _]| {
        let TokenTree::Punct(a) = a else { return false };
        let TokenTree::Punct(b) = b else { return false };
        a.spacing() == Spacing::Joint &&
            [a, b].map(Punct::as_char) == ['|', '|']
    }) else {
        panic!("Expected a non-final `||` operator")
    };

    let default = token_trees.split_off(or_operator_rposition + 2);
    let tokens = {
        token_trees.truncate(or_operator_rposition);
        token_trees
    };

    if tokens.is_empty() {
        default.into_iter().collect()
    } else {
        tokens.into_iter().collect()
    }
}
