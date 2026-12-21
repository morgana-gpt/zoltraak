use proc_macro::TokenStream;
use quote::{quote, quote_spanned};
use syn::{
    Expr, FnArg, ItemFn, Lit, LitStr, MetaNameValue, ReturnType, Token, Type,
    parse::{Parse, ParseStream},
    parse_macro_input,
    punctuated::Punctuated,
};

#[derive(Default)]
struct Options {
    id: Option<Expr>,
    symbol: Option<LitStr>,
    inputs: Option<Expr>,
}

impl Parse for Options {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let mut options = Self::default();
        for arg in Punctuated::<MetaNameValue, Token![,]>::parse_terminated(input)? {
            if arg.path.is_ident("id") && options.id.is_none() {
                options.id = Some(arg.value);
            } else if arg.path.is_ident("inputs") && options.inputs.is_none() {
                options.inputs = Some(arg.value);
            } else if arg.path.is_ident("symbol") && options.symbol.is_none() {
                let Expr::Lit(value) = arg.value else {
                    return Err(syn::Error::new_spanned(arg.value, "expected a symbol string"));
                };
                let Lit::Str(symbol) = value.lit else {
                    return Err(syn::Error::new_spanned(value, "expected a symbol string"));
                };
                options.symbol = Some(symbol);
            } else {
                return Err(syn::Error::new_spanned(arg.path, "unknown or repeated component option"));
            }
        }
        Ok(options)
    }
}

/// Registers a typed builder function, or a constructor for a prebuilt definition.
#[proc_macro_attribute]
pub fn component(options: TokenStream, item: TokenStream) -> TokenStream {
    let options = parse_macro_input!(options as Options);
    let function = parse_macro_input!(item as ItemFn);
    let name = &function.sig.ident;
    let visibility = &function.vis;
    let symbol = options.symbol.unwrap_or_else(|| LitStr::new(&name.to_string(), name.span()));
    let pin = match options.id {
        Some(id) => quote!(::core::option::Option::Some(#id)),
        None => quote!(::core::option::Option::None),
    };
    let native = matches!(&function.sig.output,
        ReturnType::Type(_, ty) if matches!(ty.as_ref(),
            Type::Path(path) if path.path.segments.last().is_some_and(|segment| segment.ident == "NativeDefinition")));
    if let Some(inputs) = options.inputs.as_ref().filter(|_| !native) {
        // An array lists the exponent of each input. Legacy generic builders
        // retain the integer word-count syntax.
        if matches!(inputs, Expr::Array(_) | Expr::Repeat(_)) {
            let (generics, config_ty, binding, build, where_clause) = match function.sig.inputs.len() {
                1 => (
                    quote!(<RegistryConfig>), quote!(RegistryConfig), quote!(_),
                    quote!(|_, builder| #name(builder)), quote!(),
                ),
                2 => {
                    let FnArg::Typed(arg) = &function.sig.inputs[0] else {
                        return syn::Error::new_spanned(&function.sig, "expected a configuration reference").to_compile_error().into();
                    };
                    let (syn::Pat::Ident(binding), Type::Reference(reference)) = (&*arg.pat, &*arg.ty) else {
                        return syn::Error::new_spanned(arg, "expected a named configuration reference, e.g. cfg: &C").to_compile_error().into();
                    };
                    if reference.mutability.is_some() || binding.by_ref.is_some()
                        || binding.subpat.is_some() || binding.mutability.is_some()
                    {
                        return syn::Error::new_spanned(arg, "expected an immutable configuration reference").to_compile_error().into();
                    }
                    let ty = &reference.elem;
                    let (generics, _, where_clause) = function.sig.generics.split_for_impl();
                    (
                        quote!(#generics), quote!(#ty), quote!(#binding),
                        quote!(#name), quote!(#where_clause),
                    )
                }
                _ => return syn::Error::new_spanned(&function.sig, "expected a builder, optionally preceded by a configuration reference").to_compile_error().into(),
            };
            return quote! {
                #function
                #[doc(hidden)]
                #[allow(non_camel_case_types)]
                #visibility struct #name {}
                impl #name {
                    pub const ID: &'static str = concat!(module_path!(), "::", stringify!(#name));
                    pub const SYMBOL: &'static str = #symbol;
                    pub const PINNED_ID: Option<usize> = #pin;
                    pub fn definition #generics (#binding: &#config_ty) -> ::rcs::dsl::typed::ComponentDefinition<#config_ty> #where_clause {
                        ::rcs::dsl::typed::ComponentDefinition::Build {
                            inputs: ::std::vec::Vec::<usize>::from(#inputs),
                            build: #build,
                        }
                    }
                }
            }.into();
        }
        let mut arguments = function.sig.inputs.iter();
        let (fields, new_args, init, definition_args, instance, build) = match (
            arguments.next(),
            arguments.next(),
            arguments.next(),
        ) {
            (Some(FnArg::Typed(_)), None, None) => (
                quote!(), quote!(), quote!(),
                quote!(<RegistryConfig>(_: &RegistryConfig)),
                quote!(Self::new()),
                quote!(#name(builder)),
            ),
            (Some(FnArg::Typed(config)), Some(FnArg::Typed(_)), None) => {
                let config = &config.ty;
                (
                    quote!(config: #config), quote!(config: #config), quote!(config),
                    quote!((config: &#config)),
                    quote!(Self::new(*config)),
                    quote!(#name(self.config, builder)),
                )
            }
            _ => return syn::Error::new_spanned(
                &function.sig,
                "expected a typed builder parameter, optionally preceded by a registry configuration parameter",
            )
            .to_compile_error()
            .into(),
        };
        let dsl = quote!(::rcs::dsl::typed);
        let contract = quote!(#dsl::Component<64, #dsl::Config>);
        let lower = quote_spanned!(name.span()=> #dsl::lower_registered_component(&#instance));
        return quote! {
            #function

            #[doc(hidden)]
            #[allow(non_camel_case_types)]
            #visibility struct #name {
                #fields
            }

            impl #contract for #name {
                const ID: &'static str = concat!(module_path!(), "::", stringify!(#name));
                const SYMBOL: &'static str = #symbol;
                const PINNED_ID: ::core::option::Option<usize> = #pin;

                fn input_word_count(&self) -> usize {
                    #inputs
                }

                fn build<'scope>(
                    &self,
                    builder: &mut impl #dsl::ComponentBuilder<'scope, 64, #dsl::Config>,
                ) {
                    #build;
                }
            }

            impl #name {
                pub const ID: &'static str = <Self as #contract>::ID;
                pub const SYMBOL: &'static str = <Self as #contract>::SYMBOL;
                pub const PINNED_ID: ::core::option::Option<usize> = <Self as #contract>::PINNED_ID;

                pub const fn new(#new_args) -> Self {
                    Self { #init }
                }

                pub fn definition #definition_args -> ::rcs::dsl::Definition {
                    #lower
                }
            }
        }
        .into();
    }
    let Some(FnArg::Typed(config)) = function.sig.inputs.first() else {
        return syn::Error::new_spanned(&function.sig, "expected a registry configuration parameter")
            .to_compile_error()
            .into();
    };
    let config = &config.ty;
    let output = &function.sig.output;
    let definition = match options.inputs {
        Some(inputs) => quote!(super::#name(config).with_input_count(#inputs)),
        None => quote!(super::#name(config)),
    };
    quote! {
        #function

        #[doc(hidden)]
        #visibility mod #name {
            #[allow(unused_imports)]
            use super::*;

            pub const ID: &'static str = module_path!();
            pub const SYMBOL: &'static str = #symbol;
            pub const PINNED_ID: ::core::option::Option<usize> = {
                #pin
            };

            #[track_caller]
            pub fn definition(config: &#config) #output {
                let config = *config;
                #definition
            }
        }
    }.into()
}

/// Declare the function's concrete wire ABI once, next to its implementation.
#[proc_macro_attribute]
pub fn advice(variant: TokenStream, item: TokenStream) -> TokenStream {
    let variant = parse_macro_input!(variant as syn::Ident);
    let function = parse_macro_input!(item as ItemFn);
    expand_advice(variant, function).unwrap_or_else(|e| e.into_compile_error().into())
}

mod advice;
mod widths;
use advice::expand_advice;

mod affine;

/// Declare a native affine helper and its DSL binding for Builder::apply.
#[proc_macro_attribute]
pub fn affine(options: TokenStream, item: TokenStream) -> TokenStream {
    let condition = if options.is_empty() {
        None
    } else {
        Some(parse_macro_input!(options as Expr))
    };
    affine::expand(parse_macro_input!(item as ItemFn), condition)
        .unwrap_or_else(|e| e.into_compile_error().into())
}
