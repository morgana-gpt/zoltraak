use super::widths::Widths;
use super::*;
use syn::{GenericParam, parse_quote};

pub(super) struct Options {
    variant: syn::Ident,
    config: syn::TypeParam,
}

impl Parse for Options {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let variant = input.parse()?;
        let config = if input.parse::<Option<Token![,]>>()?.is_some() && !input.is_empty() {
            let key: syn::Ident = input.parse()?;
            if key != "config" {
                return Err(syn::Error::new_spanned(key, "expected config = C: Trait"));
            }
            input.parse::<Token![=]>()?;
            let param: syn::TypeParam = input.parse()?;
            if param.bounds.is_empty() || param.default.is_some() {
                return Err(syn::Error::new_spanned(
                    param,
                    "expected a configuration trait bound",
                ));
            }
            input.parse::<Option<Token![,]>>()?;
            param
        } else {
            parse_quote!(__Config)
        };
        Ok(Self { variant, config })
    }
}

fn lane_width(widths: &mut Widths, ty: &mut Type, input: Option<Expr>) -> syn::Result<Expr> {
    let dsl = quote!(::rcs::dsl::build);
    if let Type::Path(path) = ty
        && path.path.segments.last().is_some_and(|s| s.ident == "U")
    {
        return widths.bit_count(path, input);
    }
    Ok(parse_quote!(<#ty as #dsl::AdviceValue>::BITS))
}

fn destination_type(ty: &mut Type) -> Option<&mut Type> {
    let Type::Path(p) = ty else { return None };
    let last = p.path.segments.last_mut()?;
    if last.ident != "Destination" {
        return None;
    }
    let syn::PathArguments::AngleBracketed(args) = &mut last.arguments else {
        return None;
    };
    let syn::GenericArgument::Type(inner) = args.args.first_mut()? else {
        return None;
    };
    Some(inner)
}

pub(super) fn expand_advice(options: Options, mut f: ItemFn) -> syn::Result<TokenStream> {
    let Options {
        variant,
        mut config,
    } = options;
    config.bounds.push(parse_quote!(::rcs::dsl::build::Config));
    let cfg = &config.ident;
    let ordered = variant == "ordered";
    let stateful = match variant.to_string().as_str() {
        "pure" => false,
        "stateful" | "ordered" => true,
        _ => {
            return Err(syn::Error::new_spanned(
                variant,
                "expected pure, stateful or ordered",
            ));
        }
    };
    let mut args = f.sig.inputs.iter_mut();
    let name = &f.sig.ident;
    let vis = &f.vis;
    let state = if stateful {
        let ty = match args.next() {
            Some(FnArg::Typed(a)) => match a.ty.as_ref() {
                Type::Reference(r) if r.mutability.is_some() => Some(r.elem.as_ref()),
                _ => None,
            },
            _ => None,
        }
        .ok_or_else(|| {
            syn::Error::new_spanned(
                name,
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
        Some(param.ident.clone())
    } else {
        None
    };
    let dsl = quote!(::rcs::dsl::build);
    let mut widths = Widths::default();
    for param in &f.sig.generics.params {
        match param {
            GenericParam::Const(c) if matches!(&c.ty, Type::Path(t) if t.path.is_ident("usize")) => {
                widths.params.push(c.ident.clone())
            }
            GenericParam::Type(t) if Some(&t.ident) == state.as_ref() => (),
            _ => {
                return Err(syn::Error::new_spanned(
                    param,
                    "expected a state type or const N: usize",
                ));
            }
        }
    }
    let mut checks = Vec::new();
    let mut inputs = Vec::new();
    let mut calls = Vec::new();
    let mut decoded_calls = Vec::new();
    let state_arg = state.as_ref().map(|id| quote!(__state:&mut #id,));
    if stateful {
        calls.push(quote!(__state));
        decoded_calls.push(quote!(__state));
    }
    let mut destinations = Vec::new();
    let mut destination_types = Vec::new();
    let mut native_inputs = Vec::new();
    for arg in args {
        let i = inputs.len();
        let FnArg::Typed(x) = arg else {
            return Err(syn::Error::new_spanned(arg, "expected a free function"));
        };
        if let Some(inner) = destination_type(&mut x.ty) {
            let index = destinations.len();
            destinations.push(lane_width(&mut widths, inner, None)?);
            calls.push(quote!(__destinations[#index].typed()));
            let field = syn::Index::from(index);
            destination_types.push(quote!(impl #dsl::StaticDestination));
            decoded_calls.push(quote!(#dsl::StaticDestination::bind(__destinations.#field)));
            continue;
        }
        let mut annotations = x.attrs.iter().filter(|attr| attr.path().is_ident("width"));
        if let Some(attr) = annotations.next() {
            if let Some(duplicate) = annotations.next() {
                return Err(syn::Error::new_spanned(
                    duplicate,
                    "duplicate width requirement",
                ));
            }
            let expected = attr.parse_args::<Expr>()?;
            checks.push(quote! {
                assert_eq!(args[#i].bits(), #expected,
                    "advice argument width for {} input {} (expected {})",
                    stringify!(#name), #i, stringify!(#expected));
            });
        }
        x.attrs.retain(|attr| !attr.path().is_ident("width"));
        let (ty, borrow) = match x.ty.as_mut() {
            Type::Reference(r) if r.mutability.is_none() => (&mut *r.elem, quote!(&)),
            ty => (ty, quote!()),
        };
        inputs.push(lane_width(&mut widths, ty, Some(parse_quote!(args[#i])))?);
        calls.push(quote!(#borrow #dsl::decode_advice::<#ty>(__inputs[#i])));
        let local = quote::format_ident!("__arg_{i}");
        native_inputs.push(quote!(#local: impl #dsl::StaticWords));
        decoded_calls.push(quote!(#borrow #dsl::StaticWords::read::<#ty>(&#local)));
    }
    let count = inputs.len();
    let deferred = !destinations.is_empty();
    let (outputs, len, write) = if deferred {
        if !stateful || !matches!(f.sig.output, ReturnType::Default) {
            return Err(syn::Error::new_spanned(
                name,
                "advice with Destination arguments must be stateful and use destinations for all outputs",
            ));
        }
        let n = destinations.len();
        (quote!([#(#destinations),*]), quote!(#n), quote!())
    } else {
        match &mut f.sig.output {
            ReturnType::Default => (quote!([]), quote!(0), quote!()),
            ReturnType::Type(_, ty) => match ty.as_mut() {
                Type::Tuple(t) => {
                    let ns: Vec<_> = t
                        .elems
                        .iter_mut()
                        .map(|ty| lane_width(&mut widths, ty, None))
                        .collect::<syn::Result<_>>()?;
                    let n = ns.len();
                    let fields = (0..n).map(syn::Index::from);
                    (
                        quote!([#(#ns),*]),
                        quote!(#n),
                        quote!(
                            #(__encode(__result.#fields, __outputs[#fields]);)*
                        ),
                    )
                }
                Type::Array(a) => {
                    let n = lane_width(&mut widths, &mut a.elem, None)?;
                    let len = &a.len;
                    (
                        quote!([#n;#len]),
                        quote!(#len),
                        quote!(for (value, words) in __result.into_iter().zip(__outputs) {
                            __encode(value, words);
                        }),
                    )
                }
                ty => {
                    let n = lane_width(&mut widths, ty, None)?;
                    (
                        quote!([#n]),
                        quote!(1),
                        quote!(__encode(__result,__outputs[0]);),
                    )
                }
            },
        }
    };
    let mut infer = Vec::new();
    for p in &widths.params {
        let Some((_, x)) = widths.inferred.iter().find(|(id, _)| id == p) else {
            return Err(syn::Error::new_spanned(
                p,
                "advice widths must be bound by a U<N> input",
            ));
        };
        infer.push(quote!(let #p = #x.bits();));
    }
    widths.specialize(&mut f.sig.generics);
    // The generated adapter always takes the width constants first and the inferred state last.
    let mut adapter = f.sig.generics.clone();
    adapter.params = f
        .sig
        .generics
        .params
        .iter()
        .filter(|p| matches!(p, GenericParam::Const(_)))
        .chain(
            f.sig
                .generics
                .params
                .iter()
                .filter(|p| matches!(p, GenericParam::Type(_))),
        )
        .cloned()
        .collect();
    let (generics, _, where_clause) = adapter.split_for_impl();
    let (_, original, _) = f.sig.generics.split_for_impl();
    let native = original.as_turbofish();
    let params = &widths.params;
    let extra = widths.extra.iter().map(|(_, n)| n);
    let arg_type = if count == 0 {
        quote!(#dsl::Val)
    } else {
        quote!(impl Into<#dsl::Val>)
    };
    let mark = match (ordered, deferred) {
        (true, true) => {
            return Err(syn::Error::new_spanned(
                name,
                "ordered advice must complete its mutation immediately, use a separate deferred request",
            ));
        }
        (true, false) => Some(quote!(builder.ordered_site();)),
        (false, true) => Some(quote!(builder.deferred_site();)),
        (false, false) => None,
    };
    let output_arg = if deferred {
        quote!(__destinations:[#dsl::Port;#len])
    } else {
        quote!(__outputs:[&mut [u64];#len])
    };
    let native_output = if deferred {
        quote!(__destinations: (#(#destination_types,)*))
    } else {
        output_arg.clone()
    };
    let native_adapter = quote! {
        #[doc(hidden)]
        #[inline]
        pub fn invoke_native #generics (#state_arg #(#native_inputs,)* #native_output) #where_clause {
            #[allow(unused_imports)] use #dsl::encode_generated as __encode;
            let __result = #name #native (#(#decoded_calls),*);
            #write
        }
    };
    let mark_native = quote!(builder.native_arguments(););
    Ok(quote!{
        #f
        #[allow(non_camel_case_types)]
        #vis struct #name {}
        impl #name {
            #[allow(non_snake_case)]
            pub fn apply<#config>(builder:&mut #dsl::Builder<#cfg>,args:[#arg_type;#count])->[#dsl::Val;#len]{
                let args: [#dsl::Val; #count] = args.map(Into::into);
                #(#infer)*
                #(#checks)*
                let wires=builder.advise(#dsl::Advice{
                    path:concat!(module_path!(),"::",stringify!(#name)),
                    stateful:#stateful, widths:vec![#(#params,)* #(#extra,)*],
                },args,[#(#inputs),*],#outputs);
                #mark_native
                #mark
                wires
            }
            #native_adapter
            // Keep codecs at the definition site so private and aliased types
            // never have to be named by a generated witness crate.
            #[doc(hidden)]
            #[inline(always)]
            pub fn invoke #generics (#state_arg __inputs:[&[u64];#count],#output_arg) #where_clause {
                #[allow(unused_imports)] use #dsl::encode_advice as __encode;
                let __result=#name #native (#(#calls),*);
                #write
            }
        }
    }.into())
}
