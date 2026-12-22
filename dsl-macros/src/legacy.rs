use super::*;
use quote::quote_spanned;

pub(super) fn component(
    function: ItemFn,
    inputs: Option<Expr>,
    symbol: LitStr,
    pin: impl quote::ToTokens,
) -> TokenStream {
    let name = function.sig.ident.clone();
    let visibility = &function.vis;
    let native = matches!(&function.sig.output,
        ReturnType::Type(_, ty) if matches!(ty.as_ref(),
            Type::Path(path) if path.path.segments.last().is_some_and(|segment| segment.ident == "NativeDefinition")));
    if let Some(inputs) = inputs.as_ref().filter(|_| !native) {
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
        return syn::Error::new_spanned(
            &function.sig,
            "expected a registry configuration parameter",
        )
        .to_compile_error()
        .into();
    };
    let config = &config.ty;
    let definition = match inputs {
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

        impl ::rcs::dsl::registry::BuildComponent<#config> for #name {
            #[track_caller]
            fn definition(config: &#config) -> ::rcs::dsl::registry::ComponentDefinition<#config> {
                let config = *config;
                ::rcs::dsl::registry::ComponentDefinition::from(#definition)
            }
        }
    }
    .into()
}
