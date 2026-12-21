use super::widths::Widths;
use super::*;
use syn::{GenericParam, parse_quote};

fn lane_width(
    widths: &mut Widths,
    ty: &mut Type,
    input: Option<Expr>,
    id: bool,
) -> syn::Result<Expr> {
    let dsl = quote!(::rcs::dsl::build);
    if let Type::Path(path) = ty
        && path.path.segments.last().is_some_and(|s| s.ident == "U")
    {
        let n = widths.exponent(path, input)?;
        return Ok(n);
    }
    if id {
        return Err(syn::Error::new_spanned(ty, "#[component_id] requires U<N>"));
    }
    Ok(parse_quote!(<#ty as #dsl::AdviceValue>::N))
}

pub(super) fn expand_advice(variant: syn::Ident, mut f: ItemFn) -> syn::Result<TokenStream> {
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
    let mut state = None;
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
        state = Some(param.ident.clone());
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
    for (i, arg) in args.enumerate() {
        let FnArg::Typed(x) = arg else {
            return Err(syn::Error::new_spanned(arg, "expected a free function"));
        };
        let mut id = false;
        for attr in &x.attrs {
            if attr.path().is_ident("component_id") {
                attr.meta.require_path_only()?;
                if id {
                    return Err(syn::Error::new_spanned(attr, "duplicate component_id"));
                }
                id = true;
                checks.push(quote! {
                    assert_eq!(args[#i].n(), builder.component_id_n(), "component ID width for {}", stringify!(#name));
                });
            }
        }
        x.attrs.retain(|attr| !attr.path().is_ident("component_id"));
        let (ty, borrow) = match x.ty.as_mut() {
            Type::Reference(r) if r.mutability.is_none() => (&mut *r.elem, quote!(&)),
            ty => (ty, quote!()),
        };
        inputs.push(lane_width(
            &mut widths,
            ty,
            Some(parse_quote!(args[#i])),
            id,
        )?);
        calls.push(quote!(#borrow #dsl::decode_advice::<#ty>(__inputs[#i])));
    }
    let count = inputs.len();
    let (outputs, len, write) = match &mut f.sig.output {
        ReturnType::Default => (quote!([]), quote!(0), quote!()),
        ReturnType::Type(_, ty) => match ty.as_mut() {
            Type::Tuple(t) => {
                let ns: Vec<_> = t
                    .elems
                    .iter_mut()
                    .map(|ty| lane_width(&mut widths, ty, None, false))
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
                let n = lane_width(&mut widths, &mut a.elem, None, false)?;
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
                let n = lane_width(&mut widths, ty, None, false)?;
                (
                    quote!([#n]),
                    quote!(1),
                    quote!(#dsl::encode_advice(__result,__outputs[0]);),
                )
            }
        },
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
    Ok(quote!{
        #f
        #capability
        #[allow(non_camel_case_types)]
        #vis struct #name {}
        impl #name {
            #[allow(non_snake_case)]
            pub fn apply(builder:&mut #dsl::Builder,args:[#dsl::AffineUN;#count])->[#dsl::AffineUN;#len]{
                #(#checks)*
                #(#infer)*
                builder.advise(#dsl::Advice{
                    path:concat!(module_path!(),"::",stringify!(#name)),
                    requirement:#requirement, widths:vec![#(#params,)* #(#extra,)*],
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
