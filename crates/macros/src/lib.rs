use proc_macro::TokenStream;
use quote::quote;
use syn::punctuated::Punctuated;
use syn::{Expr, parse_macro_input, parse_quote, token};
use crate::derive_type_mapping_partial_model::DeriveTypeMappingPartialModel;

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
        let mut futs = futures::stream::FuturesOrdered::<Pin<Box<dyn Future<Output = _ >>>>::default();
        #( futs.push_back(Box::pin(#values)); )*
        futures::stream::StreamExt::filter_map(futs, std::future::ready).next().await
    }}.into()
}

/// Derive, against the single [sea_orm::Entity] in this module,
/// a [sea_orm::PartialModelTrait] impl, intermediately mapping
/// values using into/from if an intermediate type is specified.
#[proc_macro]
pub fn partial_model_trait_impl(input: TokenStream) -> TokenStream {
    let it: DeriveTypeMappingPartialModel = parse_macro_input!(input);
    quote! {
        #it
    }.into()
}
mod derive_type_mapping_partial_model {
    use quote::quote;
    use syn::parse::{Parse, ParseStream};
    use syn::punctuated::Punctuated;
    use syn::{parse_quote, token};

    pub struct DeriveTypeMappingPartialModel {
        target: syn::Type,
        attributes: Punctuated<Attribute, token::Comma>,
    }

    struct Attribute {
        /// Should be the name in database, Model/ActiveModel, and the target type.
        name: syn::Ident,
        type_in_db: Option<syn::Type>,
        column_enum_variant: syn::Expr,
    }

    impl Parse for DeriveTypeMappingPartialModel {
        fn parse(input: ParseStream) -> syn::Result<Self> {
            Ok(Self {
                target: input.parse()?,
                attributes: {
                    let content;
                    syn::braced!(content in input);
                    Punctuated::parse_terminated(&content)?
                },
            })
        }
    }

    impl Parse for Attribute {
        fn parse(input: ParseStream) -> syn::Result<Self> {
            let name: syn::Ident = input.parse()?;
            let type_in_db = match input.parse::<Option<token::FatArrow>>()? {
                Some(_) => Some(input.parse()?),
                None => None,
            };

            let column_enum_variant = {
                let capitalized_name = {
                    let s = name.to_string();
                    let mut chars = s.chars();
                    let capitalized = match chars.next() {
                        None => String::new(),
                        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                    };
                    syn::Ident::new(&capitalized, name.span())
                };
                parse_quote!(Column::#capitalized_name)
            };

            Ok(Self { name, type_in_db, column_enum_variant })
        }
    }

    impl DeriveTypeMappingPartialModel {
        fn impl_into_active_model(&self, tokens: &mut proc_macro2::TokenStream) {
            let Self { target, attributes } = self;

            let attribute_inits = attributes.into_iter().map(|Attribute { name, type_in_db, .. }| {
                let value = quote! { self.#name };
                let db_value = match type_in_db {
                    Some(type_in_db) => quote! { #type_in_db::from(#value) },
                    None => value,
                };
                quote! {
                    #name: #db_value.into_active_value()
                }
            });

            tokens.extend(quote! {
                impl IntoActiveModel<ActiveModel> for #target {
                    fn into_active_model(self) -> ActiveModel {
                        ActiveModel {
                            #(#attribute_inits),*
                            ..Default::default()
                        }
                    }
                }
            })
        }

        fn impl_from_query_result(&self, tokens: &mut proc_macro2::TokenStream) {
            let Self { target, attributes } = self;

            let attribute_inits = attributes.into_iter().map(|Attribute { name, type_in_db, .. }| {
                let maybe_turbofish = type_in_db.as_ref().map(|type_in_db| quote! { ::<#type_in_db> });
                let maybe_try_into = type_in_db.as_ref().map(|_| quote! {
                    .try_into().map_err(|source| {
                        let db_err = sea_orm::error::DbErr::TryIntoErr { from: "_", into: "_", source: Arc::new(source) };
                        sea_orm::error::TryGetError::from(db_err)
                    })?
                });
                quote! {
                    #name: row.try_get_nullable #maybe_turbofish(pre, stringify!(#name))?#maybe_try_into
                }
            });

            tokens.extend(quote! {
                impl FromQueryResult for #target {
                    fn from_query_result(row: &QueryResult, pre: &str) -> Result<Self, DbErr> {
                        Ok(Self::from_query_result_nullable(row, pre)?)
                    }
                    fn from_query_result_nullable(row: &QueryResult, pre: &str) -> Result<Self, TryGetError> {
                        Ok(Self {
                            #(#attribute_inits),*
                        })
                    }
                }
            })
        }

        fn impl_partial_model_trait(&self, tokens: &mut proc_macro2::TokenStream) {
            let Self { target, attributes } = self;

            let attribute_selects = attributes.into_iter().map(|Attribute { name, column_enum_variant, .. }| {
                quote! {
                    let select = {
                        let col_alias = format!("{}{}", pre.unwrap_or_default(), stringify!(#name));
                        let col_expr = match nested_alias {
                            None => #column_enum_variant.into_column_as_expr(),
                            Some(nested_alias) => {
                                let expr = Expr::col((nested_alias, #column_enum_variant));
                                #column_enum_variant.select_as(expr)
                            }
                        };
                        select.column_as(col_expr, col_alias)
                    };
                }
            });

            tokens.extend(quote! {
                impl PartialModelTrait for #target {
                    fn select_cols_nested<S: QuerySelect>(
                        select: S,
                        pre: Option<&str>,
                        nested_alias: Option<&'static str>,
                    ) -> S {
                        #(#attribute_selects)*
                        select
                    }
                }
            })
        }
    }

    impl quote::ToTokens for DeriveTypeMappingPartialModel {
        fn to_tokens(&self, tokens: &mut proc_macro2::TokenStream) {
            self.impl_into_active_model(tokens);
            self.impl_from_query_result(tokens);
            self.impl_partial_model_trait(tokens);
        }
    }
}