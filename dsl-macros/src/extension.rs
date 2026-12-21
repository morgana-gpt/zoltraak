//! Forward builder and state capabilities with static dispatch.
use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{
    Error, FnArg, GenericArgument, GenericParam, ItemTrait, PathArguments, Result, TraitItem, Type,
    parse_quote,
};

fn builder_arg(arg: &FnArg) -> bool {
    let FnArg::Typed(arg) = arg else { return false };
    let Type::Reference(r) = &*arg.ty else {
        return false;
    };
    let Type::Path(p) = &*r.elem else {
        return false;
    };
    let Some(last) = p.path.segments.last() else {
        return false;
    };
    let PathArguments::AngleBracketed(args) = &last.arguments else {
        return false;
    };
    r.mutability.is_some()
        && last.ident == "Builder"
        && matches!(args.args.last(), Some(GenericArgument::Type(Type::Path(t))) if t.path.is_ident("Self"))
}

pub fn expand(capability: ItemTrait) -> Result<TokenStream> {
    forward(capability, false)
}

pub fn state(capability: ItemTrait) -> Result<TokenStream> {
    forward(capability, true)
}

fn forward(capability: ItemTrait, state: bool) -> Result<TokenStream> {
    if !capability.generics.params.is_empty() {
        return Err(Error::new_spanned(
            &capability.generics,
            "put generic parameters on individual methods",
        ));
    }
    let vis = &capability.vis;
    let name = &capability.ident;
    let extension = format_ident!("{name}Ext");
    let mut signatures = Vec::new();
    let mut methods = Vec::new();
    for item in &capability.items {
        let TraitItem::Fn(method) = item else {
            return Err(Error::new_spanned(item, "expected a capability method"));
        };
        let mut sig = method.sig.clone();
        if state {
            if !sig
                .receiver()
                .is_some_and(|r| r.reference.is_some() && r.colon_token.is_none())
            {
                return Err(Error::new_spanned(&sig, "expected &self or &mut self"));
            }
        } else if !sig.inputs.first().is_some_and(builder_arg) {
            return Err(Error::new_spanned(
                &sig,
                "expected b: &mut Builder<Self> as the first argument",
            ));
        }
        if sig.asyncness.is_some() || sig.unsafety.is_some() {
            return Err(Error::new_spanned(
                &sig,
                "expected a safe synchronous operation",
            ));
        }
        if !state {
            sig.inputs[0] = parse_quote!(&mut self);
        }
        let mut args = Vec::new();
        for (i, arg) in sig.inputs.iter_mut().skip(1).enumerate() {
            let FnArg::Typed(arg) = arg else {
                return Err(Error::new_spanned(arg, "expected a typed argument"));
            };
            let id = match &*arg.pat {
                syn::Pat::Ident(p) => p.ident.clone(),
                _ => format_ident!("__arg{i}"),
            };
            *arg.pat = parse_quote!(#id);
            args.push(id);
        }
        let op = &sig.ident;
        let params = sig
            .generics
            .params
            .iter()
            .filter_map(|p| match p {
                GenericParam::Type(t) => Some(&t.ident),
                GenericParam::Const(c) => Some(&c.ident),
                GenericParam::Lifetime(_) => None,
            })
            .collect::<Vec<_>>();
        let generics = (!params.is_empty()).then(|| quote!(::<#(#params),*>));
        let attrs = &method.attrs;
        signatures.push(quote!(#(#attrs)* #sig;));
        let call = if state {
            quote!(<__State as #name>::#op #generics(self.state, #(#args),*))
        } else {
            quote!(<__Config as #name>::#op #generics(self, #(#args),*))
        };
        methods.push(quote! {
            #(#attrs)*
            #[inline]
            #sig {
                #call
            }
        });
    }
    if state {
        return Ok(quote! {
            #capability
            impl<__State: #name, __Dispatcher> #name for ::rcs::dsl::build::__Execution<'_, __State, __Dispatcher> {
                #(#methods)*
            }
        }.into());
    }
    Ok(quote! {
        #capability

        #vis trait #extension {
            #(#signatures)*
        }

        impl<__Config: #name> #extension for ::rcs::dsl::build::Builder<'_, __Config> {
            #(#methods)*
        }
    }
    .into())
}
