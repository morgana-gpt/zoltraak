use proc_macro::TokenStream;
use quote::quote;
use syn::{Fields, ItemStruct, parse_quote};

pub fn derive(mut item: ItemStruct) -> TokenStream {
    let Fields::Named(fields) = &item.fields else {
        return syn::Error::new_spanned(item, "Lanes requires named fields")
            .into_compile_error()
            .into();
    };
    let name = &item.ident;
    let build = quote!(::rcs::dsl::build);
    let handles = quote!(#build::affine::Handles);
    let lanes = quote!(#build::Lanes);
    let mut names = Vec::new();
    let mut types = Vec::new();
    for field in &fields.named {
        let ty = &field.ty;
        item.generics
            .make_where_clause()
            .predicates
            .push(parse_quote!(#ty: #lanes));
        names.push(field.ident.as_ref().unwrap());
        types.push(ty);
    }
    let (generics, args, bounds) = item.generics.split_for_impl();
    quote! {
        impl #generics #handles for #name #args #bounds {
            fn flatten(self, out: &mut ::std::vec::Vec<#build::AffineUN>) {
                #(#handles::flatten(self.#names, out);)*
            }
            fn take(src: &mut ::std::vec::IntoIter<#build::AffineUN>) -> Self {
                Self { #(#names: <#types as #handles>::take(src)),* }
            }
        }

        impl #generics #lanes for #name #args #bounds {
            const COUNT: usize = 0 #(+ <#types as #lanes>::COUNT)*;
            const BITS: usize = 0 #(+ <#types as #lanes>::BITS)*;
            const INPUT_WORDS: usize = 0 #(+ <#types as #lanes>::INPUT_WORDS)*;
            fn append_widths(out: &mut ::std::vec::Vec<usize>) {
                #(<#types as #lanes>::append_widths(out);)*
            }
        }
    }
    .into()
}
