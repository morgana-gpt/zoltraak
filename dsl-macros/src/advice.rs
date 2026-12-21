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
        return widths.exponent(path, input);
    }
    Ok(parse_quote!(<#ty as #dsl::AdviceValue>::N))
}

fn port_type(ty: &Type, name: &str) -> Option<Type> {
    let Type::Path(p) = ty else { return None };
    let last = p.path.segments.last()?;
    if last.ident != name {
        return None;
    }
    let syn::PathArguments::AngleBracketed(args) = &last.arguments else {
        return None;
    };
    let syn::GenericArgument::Type(inner) = args.args.first()? else {
        return None;
    };
    Some(inner.clone())
}

pub(super) fn expand_advice(options: Options, mut f: ItemFn) -> syn::Result<TokenStream> {
    let Options { variant, config } = options;
    let cfg = &config.ident;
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
    let state_arg = state.as_ref().map(|id| quote!(__state:&mut #id,));
    if stateful {
        calls.push(quote!(__state));
    }
    let mut locals = Vec::new();
    for arg in args {
        let i = inputs.len();
        let FnArg::Typed(x) = arg else {
            return Err(syn::Error::new_spanned(arg, "expected a free function"));
        };
        if port_type(&x.ty, "Sender").is_some() {
            let index = locals.len();
            let ty = &x.ty;
            locals.push((quote::format_ident!("__local{index}"), ty.clone()));
            calls.push(quote!(<#ty>::from_port(__locals[#index].clone())));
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
                assert_eq!(args[#i].n(), #expected,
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
    }
    let count = inputs.len();
    let result_types: Vec<Type> = match &f.sig.output {
        ReturnType::Default => vec![],
        ReturnType::Type(_, ty) => match &**ty {
            Type::Tuple(t) => t.elems.iter().cloned().collect(),
            ty => vec![ty.clone()],
        },
    };
    let deferred = !locals.is_empty()
        || result_types
            .iter()
            .any(|t| port_type(t, "Sender").is_some() || port_type(t, "Pending").is_some());
    let mut local_types = vec![];
    let mut returns = vec![];
    let mut ports = vec![];
    let mut senders = vec![];
    let (outputs, len, write) = if deferred {
        if !stateful {
            return Err(syn::Error::new_spanned(
                name,
                "deferred values require stateful advice",
            ));
        }
        let tuple = matches!(&f.sig.output,ReturnType::Type(_,ty) if matches!(**ty,Type::Tuple(_)));
        let mut ns = vec![];
        for (i, ty) in result_types.iter().enumerate() {
            let index = syn::Index::from(i);
            let value = if tuple {
                quote!(__result.#index)
            } else {
                quote!(__result)
            };
            if port_type(ty, "Sender").is_some() {
                local_types.push(quote!(#dsl::Local<#ty>));
                returns.push(quote!(builder.local::<#ty>()));
                senders.push(quote!(#dsl::Port::from(#value)));
            } else {
                let j = ns.len();
                let pending = port_type(ty, "Pending");
                let mut inner = pending.clone().unwrap_or_else(|| ty.clone());
                ns.push(lane_width(&mut widths, &mut inner, None)?);
                local_types.push(quote!(#dsl::AffineUN));
                returns.push(quote!(__wires[#j]));
                ports.push(if pending.is_some() {
                    quote!(#dsl::Port::from(#value))
                } else {
                    quote!(#dsl::Port::ready(#value))
                });
            }
        }
        let n = ns.len();
        (quote!([#(#ns),*]), quote!(#n), quote!())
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
                            #(#dsl::encode_advice(__result.#fields, __outputs[#fields]);)*
                        ),
                    )
                }
                Type::Array(a) => {
                    let n = lane_width(&mut widths, &mut a.elem, None)?;
                    let len = &a.len;
                    (
                        quote!([#n;#len]),
                        quote!(#len),
                        quote!(
                            for (value,words) in __result.into_iter().zip(__outputs){
                                #dsl::encode_advice(value,words);
                            }
                        ),
                    )
                }
                ty => {
                    let n = lane_width(&mut widths, ty, None)?;
                    (
                        quote!([#n]),
                        quote!(1),
                        quote!(#dsl::encode_advice(__result,__outputs[0]);),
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
        infer.push(quote!(let #p = #x.n();));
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
    if deferred {
        let lc = locals.len();
        let sc = senders.len();
        let ids = locals.iter().map(|(id, _)| id).collect::<Vec<_>>();
        let types = locals.iter().map(|(_, ty)| ty);
        let (ret, values) = if sc == 0 {
            (quote!([#dsl::AffineUN;#len]), quote!(__wires))
        } else {
            (quote!((#(#local_types,)*)), quote!((#(#returns,)*)))
        };
        return Ok(quote!{
            #f
            #[allow(non_camel_case_types)]
            #vis struct #name {}
            impl #name {
                #[allow(non_snake_case)]
                pub fn apply<#config>(builder:&mut #dsl::Builder<#cfg>,args:[#dsl::AffineUN;#count],#(#ids:#dsl::Local<#types>,)*)->#ret{
                    #(#infer)*
                    #(#checks)*
                    let __locals=vec![#(builder.take_local(#ids)),*];
                    let __wires=builder.advise(#dsl::Advice{
                        path:concat!(module_path!(),"::",stringify!(#name)),
                        stateful:true,widths:vec![#(#params,)* #(#extra,)*],
                    },args,[#(#inputs),*],#outputs);
                    builder.deferred_site(__locals);
                    #values
                }
                #[doc(hidden)]
                pub fn invoke #generics (#state_arg __inputs:[&[u64];#count],__locals:[#dsl::Port;#lc])->([#dsl::Port;#len],[#dsl::Port;#sc]) #where_clause {
                    let __result=#name #native (#(#calls),*);
                    ([#(#ports),*],[#(#senders),*])
                }
            }
        }.into());
    }
    Ok(quote!{
        #f
        #[allow(non_camel_case_types)]
        #vis struct #name {}
        impl #name {
            #[allow(non_snake_case)]
            pub fn apply<#config>(builder:&mut #dsl::Builder<#cfg>,args:[#dsl::AffineUN;#count])->[#dsl::AffineUN;#len]{
                #(#infer)*
                #(#checks)*
                builder.advise(#dsl::Advice{
                    path:concat!(module_path!(),"::",stringify!(#name)),
                    stateful:#stateful, widths:vec![#(#params,)* #(#extra,)*],
                },args,[#(#inputs),*],#outputs)
            }
            // Keep codecs at the definition site so private and aliased types
            // never have to be named by a generated witness crate.
            #[doc(hidden)]
            #[inline(always)]
            pub fn invoke #generics (#state_arg __inputs:[&[u64];#count],__outputs:[&mut [u64];#len]) #where_clause {
                let __result=#name #native (#(#calls),*);
                #write
            }
        }
    }.into())
}
