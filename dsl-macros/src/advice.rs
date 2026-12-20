use super::*;

pub(super) fn expand_advice(variant: syn::Ident, f: ItemFn) -> syn::Result<TokenStream> {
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
        state = Some(&param.ident);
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
    // The state type exists only at execution. Resolve its component ID
    // width from the selected program while constructing the component.
    let mut uses_id = false;
    let mut width = |ty: &Type| {
        if let Some(id) = state
            && let Type::Path(p) = ty
            && p.path
                .segments
                .last()
                .is_some_and(|s| s.ident == "ComponentId")
            && (p.path.segments.first().is_some_and(|s| s.ident == *id)
                || p.qself
                    .as_ref()
                    .is_some_and(|q| matches!(q.ty.as_ref(),Type::Path(t) if t.path.is_ident(id))))
        {
            uses_id = true;
            quote!(builder.config().component_id.n())
        } else {
            quote!(<#ty as #dsl::AdviceValue>::N)
        }
    };
    let mut inputs = Vec::new();
    let mut calls = Vec::new();
    let state_arg = state.map(|id| quote!(__state:&mut #id,));
    if stateful {
        calls.push(quote!(__state));
    }
    for (i, arg) in args.enumerate() {
        let FnArg::Typed(x) = arg else {
            return Err(syn::Error::new_spanned(arg, "expected a free function"));
        };
        let (ty, borrow) = match x.ty.as_ref() {
            Type::Reference(r) if r.mutability.is_none() => (&*r.elem, quote!(&)),
            ty => (ty, quote!()),
        };
        inputs.push(width(ty));
        calls.push(quote!(#borrow #dsl::decode_advice::<#ty>(__inputs[#i])));
    }
    let count = inputs.len();
    let (outputs, len, write) = match &f.sig.output {
        ReturnType::Default => (quote!([]), quote!(0), quote!()),
        ReturnType::Type(_, ty) => match ty.as_ref() {
            Type::Tuple(t) => {
                let ns: Vec<_> = t.elems.iter().map(&mut width).collect();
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
                let n = width(&a.elem);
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
                let n = width(ty);
                (
                    quote!([#n]),
                    quote!(1),
                    quote!(#dsl::encode_advice(__result,__outputs[0]);),
                )
            }
        },
    };
    let (generics, _, where_clause) = f.sig.generics.split_for_impl();
    Ok(quote!{
        #f
        #capability
        #[allow(non_camel_case_types)]
        #vis struct #name {}
        impl #name {
            pub fn apply(builder:&mut #dsl::Builder,args:[#dsl::AffineUN;#count])->[#dsl::AffineUN;#len]{
                builder.advise(#dsl::Advice{
                    path:concat!(module_path!(),"::",stringify!(#name)),
                    requirement:#requirement, uses_id:#uses_id,
                },args,[#(#inputs),*],#outputs)
            }
            // Keep codecs at the definition site so private and aliased types
            // never have to be named by a generated witness crate.
            #[doc(hidden)]
            #[inline(always)]
            pub fn invoke #generics (#state_arg __inputs:[&[u64];#count],__outputs:[&mut [u64];#len]) #where_clause {
                let __result=#name(#(#calls),*);
                #write
            }
        }
    }.into())
}
