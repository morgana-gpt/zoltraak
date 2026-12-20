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
            return quote! {
                #function
                #[doc(hidden)]
                #[allow(non_camel_case_types)]
                #visibility struct #name {}
                impl #name {
                    pub const ID: &'static str = concat!(module_path!(), "::", stringify!(#name));
                    pub const SYMBOL: &'static str = #symbol;
                    pub const PINNED_ID: Option<usize> = #pin;
                    pub fn definition(_: bool) -> ::rcs::dsl::typed::ComponentDefinition {
                        ::rcs::dsl::typed::ComponentDefinition::Build {
                            inputs: &#inputs,
                            build: #name,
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
                quote!(<RegistryConfig>(_: RegistryConfig)),
                quote!(Self::new()),
                quote!(#name(builder)),
            ),
            (Some(FnArg::Typed(config)), Some(FnArg::Typed(_)), None) => {
                let config = &config.ty;
                (
                    quote!(config: #config), quote!(config: #config), quote!(config),
                    quote!((config: #config)),
                    quote!(Self::new(config)),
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
            pub fn definition(config: #config) #output {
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

fn exponent(ty: &Type) -> syn::Result<usize> {
    if let Type::Path(p) = ty {
        if let Some(id) = p.path.get_ident() {
            match id.to_string().as_str() {
                "bool" => return Ok(0),
                "u8" => return Ok(3),
                "u16" => return Ok(4),
                "u32" => return Ok(5),
                "u64" => return Ok(6),
                "u128" => return Ok(7),
                _ => {}
            }
        }
    }
    Err(syn::Error::new_spanned(
        ty,
        "expected bool, u8, u16, u32, u64 or u128",
    ))
}

fn expand_advice(variant: syn::Ident, f: ItemFn) -> syn::Result<TokenStream> {
    let stateful = match variant.to_string().as_str() {
        "pure" => false,
        "stateful" => true,
        _ => {
            return Err(syn::Error::new_spanned(
                variant,
                "expected pure or stateful",
            ));
        }
    };
    let mut args = f.sig.inputs.iter();
    let name = &f.sig.ident;
    let vis = &f.vis;
    let (capability, requirement) = if stateful {
        // Resolve imports in the defining module. WG1 can refer to this
        // blanket-implemented supertrait even for aliased capability bounds.
        let ty = match args.next() {
            Some(FnArg::Typed(a)) => match a.ty.as_ref() {
                Type::Reference(r) if r.mutability.is_some() => Some(r.elem.as_ref()),
                _ => None,
            },
            _ => None,
        }
        .ok_or_else(|| {
            syn::Error::new_spanned(
                &f.sig,
                "stateful advice requires a mutable reference as its first argument",
            )
        })?;
        let Type::Path(path) = ty else {
            return Err(syn::Error::new_spanned(
                ty,
                "expected a generic state parameter",
            ));
        };
        let Some(param) = f
            .sig
            .generics
            .type_params()
            .find(|p| path.path.is_ident(&p.ident))
        else {
            return Err(syn::Error::new_spanned(
                ty,
                "standalone advice requires a generic state parameter, e.g. T: Log",
            ));
        };
        let mut bounds: Vec<_> = param.bounds.iter().collect();
        if let Some(clause) = &f.sig.generics.where_clause {
            for predicate in &clause.predicates {
                if let syn::WherePredicate::Type(p) = predicate {
                    if matches!(&p.bounded_ty, Type::Path(t) if t.path.is_ident(&param.ident)) {
                        bounds.extend(&p.bounds);
                    }
                }
            }
        }
        let marker = quote::format_ident!("__Wg1State_{}", name);
        (
            quote! {
                #[doc(hidden)]
                #[allow(non_camel_case_types)]
                #vis trait #marker: Sized #( + #bounds )* {}
                impl<S: Sized #( + #bounds )*> #marker for S {}
            },
            quote!(Some(concat!(module_path!(), "::", stringify!(#marker)))),
        )
    } else {
        (quote!(), quote!(None))
    };
    let mut inputs = Vec::new();
    let mut refs = Vec::new();
    for arg in args {
        let FnArg::Typed(x) = arg else {
            return Err(syn::Error::new_spanned(arg, "expected a free function"));
        };
        match x.ty.as_ref() {
            Type::Reference(r) if r.mutability.is_none() => {
                refs.push(true);
                inputs.push(exponent(&r.elem)?);
            }
            ty => {
                refs.push(false);
                inputs.push(exponent(ty)?);
            }
        }
    }
    let count = inputs.len();
    let (shape, outputs, len) = match &f.sig.output {
        ReturnType::Default => (quote!(Tuple), quote!([]), quote!(0)),
        ReturnType::Type(_, ty) => match ty.as_ref() {
            Type::Tuple(t) => {
                let ns = t
                    .elems
                    .iter()
                    .map(exponent)
                    .collect::<syn::Result<Vec<_>>>()?;
                let n = ns.len();
                (quote!(Tuple), quote!([#(#ns),*]), quote!(#n))
            }
            Type::Array(a) => {
                let n = exponent(&a.elem)?;
                let len = &a.len;
                (quote!(Array), quote!([#n; #len]), quote!(#len))
            }
            ty => {
                let n = exponent(ty)?;
                (quote!(Scalar), quote!([#n]), quote!(1))
            }
        },
    };
    let dsl = quote!(::rcs::dsl::build);
    Ok(quote!{
        #f
        #capability
        #[allow(non_camel_case_types)]
        #vis struct #name {}
        impl #name {
            pub fn apply(builder:&mut #dsl::Builder, args:[#dsl::AffineUN; #count])->[#dsl::AffineUN; #len] {
                builder.advise(#dsl::Advice {
                    path:concat!(module_path!(),"::",stringify!(#name)),
                    requirement:#requirement, inputs:&[#(#inputs),*], borrowed:&[#(#refs),*],
                    outputs:&#outputs,shape:#dsl::Shape::#shape,
                }, &args)
            }
        }
    }.into())
}

/// Keep the native function and add a build-time specialization constructor.
#[proc_macro_attribute]
pub fn affine(options: TokenStream, item: TokenStream) -> TokenStream {
    parse_macro_input!(options as syn::parse::Nothing);
    let function = parse_macro_input!(item as ItemFn);
    expand_affine(function).unwrap_or_else(|e| e.into_compile_error().into())
}

fn expand_affine(mut f: ItemFn) -> syn::Result<TokenStream> {
    if !f.sig.generics.params.is_empty() || f.sig.asyncness.is_some() || f.sig.unsafety.is_some() {
        return Err(syn::Error::new_spanned(
            &f.sig,
            "expected a safe, synchronous affine function with concrete types",
        ));
    }
    let name = &f.sig.ident;
    let vis = &f.vis;
    let dsl = quote!(::rcs::dsl::build::affine);
    let mut params = Vec::new();
    let mut keys = Vec::new();
    let mut constants = Vec::new();
    let mut arguments = Vec::new();
    let mut calls = Vec::new();
    for (index, arg) in f.sig.inputs.iter_mut().enumerate() {
        let FnArg::Typed(arg) = arg else {
            return Err(syn::Error::new_spanned(
                arg,
                "expected an affine free function",
            ));
        };
        let ty = &arg.ty;
        let mut constant = false;
        for attr in &arg.attrs {
            if attr.path().is_ident("constant") {
                if constant || !matches!(attr.meta, syn::Meta::Path(_)) {
                    return Err(syn::Error::new_spanned(
                        attr,
                        "use #[constant] once without arguments",
                    ));
                }
                constant = true;
            }
        }
        arg.attrs.retain(|attr| !attr.path().is_ident("constant"));
        if constant {
            let ident = quote::format_ident!("__affine_constant_{index}");
            params.push(quote!(#ident:#ty));
            keys.push(quote!(#ident as u128));
            constants.push(ident.clone());
            arguments.push(quote!({
                let #dsl::Shape::Scalar{ty,..}=<#ty as #dsl::Value>::shape() else {
                    panic!("affine constants must be scalars")
                };
                #dsl::Argument::Constant{ty,value:#ident.to_string()}
            }));
            calls.push(quote!(#ident));
        } else {
            arguments.push(quote!(#dsl::Argument::Input(<#ty as #dsl::Value>::shape())));
            calls.push(quote!(<#ty as #dsl::Value>::read(&mut __affine_lanes)));
        }
    }
    let ReturnType::Type(_, result) = &f.sig.output else {
        return Err(syn::Error::new_spanned(
            &f.sig,
            "an affine function must return a value",
        ));
    };
    Ok(quote! {
        #f

        #[allow(non_camel_case_types)]
        #vis struct #name {}
        impl #name {
            /// Arguments and results are flattened in declaration order.
            pub fn apply(
                builder: &mut ::rcs::dsl::build::Builder,
                inputs: impl AsRef<[::rcs::dsl::build::AffineUN]>,
                #(#params),*
            ) -> [::rcs::dsl::build::AffineUN; <#result as #dsl::Value>::LANES] {
                let definition = Self::define(builder.affine_cache(), #(#constants),*)
                    .unwrap_or_else(|error| panic!("{}", error));
                builder.apply_affine(definition, inputs.as_ref())
            }

            pub fn define(
                __affine_cache:&mut #dsl::AffineCache, #(#params),*
            )->::core::result::Result<::std::sync::Arc<#dsl::AffineDefinition>,#dsl::AffineError>{
                __affine_cache.define::<Self>(
                    &[#(#keys),*],
                    || #dsl::NativeFunction{
                        path:concat!(module_path!(),"::",stringify!(#name)),
                        arguments:vec![#(#arguments),*],
                        output:<#result as #dsl::Value>::shape(),
                    },
                    |__affine_input,__affine_output|{
                        let mut __affine_lanes=__affine_input.iter();
                        let value=#name(#(#calls),*);
                        <#result as #dsl::Value>::write(value,__affine_output);
                    }
                )
            }
        }
    }
    .into())
}
