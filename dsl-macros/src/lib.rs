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

/// Bind the name from the component's builder parameter in its input widths.
fn component_config(sig: &mut syn::Signature) -> syn::Result<(Type, syn::Pat)> {
    if sig.inputs.len() != 1 {
        return Err(syn::Error::new_spanned(&*sig, "expected only &mut Builder<C>; use b.config() for configuration values"));
    }
    let Some(FnArg::Typed(arg)) = sig.inputs.last_mut() else {
        return Err(syn::Error::new_spanned(&*sig, "expected a mutable builder reference"));
    };
    let Type::Reference(r) = &mut *arg.ty else {
        return Err(syn::Error::new_spanned(arg, "expected &mut Builder<C>"));
    };
    if r.mutability.is_none() {
        return Err(syn::Error::new_spanned(arg, "expected &mut Builder<C>"));
    }
    let Type::Path(path) = &mut *r.elem else {
        return Err(syn::Error::new_spanned(arg, "expected &mut Builder<C>"));
    };
    let segment = path.path.segments.last_mut().unwrap();
    let binding = (*arg.pat).clone();
    if let syn::PathArguments::AngleBracketed(args) = &segment.arguments {
        if let Some(syn::GenericArgument::Type(ty)) = args.args.last() {
            return Ok((ty.clone(), binding));
        }
        return Err(syn::Error::new_spanned(args, "expected Builder<C>"));
    }
    sig.generics.params.push(syn::parse_quote!(__RegistryConfig));
    segment.arguments = syn::PathArguments::AngleBracketed(syn::parse_quote!(<__RegistryConfig>));
    Ok((syn::parse_quote!(__RegistryConfig), binding))
}

/// Registers a typed builder function, or a constructor for a prebuilt definition.
#[proc_macro_attribute]
pub fn component(options: TokenStream, item: TokenStream) -> TokenStream {
    let options = parse_macro_input!(options as Options);
    let mut function = parse_macro_input!(item as ItemFn);
    let name = function.sig.ident.clone();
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
            let (config_ty, binding) = match component_config(&mut function.sig) {
                Ok(binding) => binding,
                Err(err) => return err.to_compile_error().into(),
            };
            let (generics, _, where_clause) = function.sig.generics.split_for_impl();
            return quote! {
                #function
                #[doc(hidden)]
                #[allow(non_camel_case_types)]
                #visibility struct #name {}
                impl #name {
                    pub const ID: &'static str = concat!(module_path!(), "::", stringify!(#name));
                    pub const SYMBOL: &'static str = #symbol;
                    pub const PINNED_ID: Option<usize> = #pin;
                }
                impl #generics ::rcs::dsl::typed::BuildComponent<#config_ty> for #name #where_clause {
                    #[allow(unused_variables)]
                    fn definition(_: &#config_ty) -> ::rcs::dsl::typed::ComponentDefinition<#config_ty> {
                        ::rcs::dsl::typed::ComponentDefinition::Build {
                            inputs: |#binding| ::std::vec::Vec::<usize>::from(#inputs),
                            build: #name,
                        }
                    }
                }
            }.into();
        }
        let mut arguments = function.sig.inputs.iter();
        let (fields, new_args, init, generics, config_ty, binding, instance, build) = match (
            arguments.next(),
            arguments.next(),
            arguments.next(),
        ) {
            (Some(FnArg::Typed(_)), None, None) => (
                quote!(), quote!(), quote!(),
                quote!(<RegistryConfig>), quote!(RegistryConfig), quote!(_),
                quote!(Self::new()),
                quote!(#name(builder)),
            ),
            (Some(FnArg::Typed(config)), Some(FnArg::Typed(_)), None) => {
                let config = &config.ty;
                (
                    quote!(config: #config), quote!(config: #config), quote!(config),
                    quote!(), quote!(#config), quote!(config),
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
            }

            impl #generics #dsl::BuildComponent<#config_ty> for #name {
                fn definition(#binding: &#config_ty) -> #dsl::ComponentDefinition<#config_ty> {
                    #dsl::ComponentDefinition::Dsl(#lower)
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
    let definition = match options.inputs {
        Some(inputs) => quote!(#name(config).with_input_count(#inputs)),
        None => quote!(#name(config)),
    };
    quote! {
        #function

        #[doc(hidden)]
        #[allow(non_camel_case_types)]
        #visibility struct #name {}
        impl #name {
            pub const ID: &'static str = concat!(module_path!(), "::", stringify!(#name));
            pub const SYMBOL: &'static str = #symbol;
            pub const PINNED_ID: ::core::option::Option<usize> = {
                #pin
            };
        }

        impl ::rcs::dsl::typed::BuildComponent<#config> for #name {
            #[track_caller]
            fn definition(config: &#config) -> ::rcs::dsl::typed::ComponentDefinition<#config> {
                let config = *config;
                ::rcs::dsl::typed::ComponentDefinition::from(#definition)
            }
        }
    }.into()
}

/// Declare the function's concrete wire ABI once, next to its implementation.
#[proc_macro_attribute]
pub fn advice(variant: TokenStream, item: TokenStream) -> TokenStream {
    let variant = parse_macro_input!(variant as advice::Options);
    let function = parse_macro_input!(item as ItemFn);
    expand_advice(variant, function).unwrap_or_else(|e| e.into_compile_error().into())
}

mod extension;

/// Generate a method trait and its forwarding implementation on Builder<C>.
#[proc_macro_attribute]
pub fn builder_extension(options: TokenStream, item: TokenStream) -> TokenStream {
    parse_macro_input!(options as syn::parse::Nothing);
    let capability = parse_macro_input!(item as syn::ItemTrait);
    extension::expand(capability).unwrap_or_else(|e| e.into_compile_error().into())
}

/// Forward a state capability to the program state during discovery.
#[proc_macro_attribute]
pub fn state_extension(options: TokenStream, item: TokenStream) -> TokenStream {
    parse_macro_input!(options as syn::parse::Nothing);
    let capability = parse_macro_input!(item as syn::ItemTrait);
    extension::state(capability).unwrap_or_else(|e| e.into_compile_error().into())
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
