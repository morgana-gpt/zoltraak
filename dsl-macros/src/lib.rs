use proc_macro::TokenStream;
use quote::quote;
use syn::{
    Expr, FnArg, ItemFn, Lit, LitStr, MetaNameValue, ReturnType, Token, Type,
    parse::{Parse, ParseStream},
    parse_macro_input,
    punctuated::Punctuated,
};

mod lanes;

/// Derive the signature and packing order of a fixed-width call record.
#[proc_macro_derive(Lanes)]
pub fn lanes(input: TokenStream) -> TokenStream {
    lanes::derive(parse_macro_input!(input as syn::ItemStruct))
}

#[derive(Default)]
struct Options {
    id: Option<Expr>,
    symbol: Option<LitStr>,
    inputs: Option<Expr>,
    wtns_inputs: Option<Expr>,
    unconstr_inputs: Option<Expr>,
}

impl Parse for Options {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let mut options = Self::default();
        for arg in Punctuated::<MetaNameValue, Token![,]>::parse_terminated(input)? {
            if arg.path.is_ident("id") && options.id.is_none() {
                options.id = Some(arg.value);
            } else if arg.path.is_ident("inputs") && options.inputs.is_none() {
                options.inputs = Some(arg.value);
            } else if arg.path.is_ident("wtns_inputs") && options.wtns_inputs.is_none() {
                options.wtns_inputs = Some(arg.value);
            } else if arg.path.is_ident("unconstr_inputs") && options.unconstr_inputs.is_none() {
                options.unconstr_inputs = Some(arg.value);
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
    builder_config(sig)
}

fn builder_config(sig: &mut syn::Signature) -> syn::Result<(Type, syn::Pat)> {
    let Some(FnArg::Typed(arg)) = sig.inputs.first_mut() else {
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
    sig.generics.params.push(syn::parse_quote!(__RegistryConfig: ::rcs::dsl::build::Config));
    segment.arguments = syn::PathArguments::AngleBracketed(syn::parse_quote!(<__RegistryConfig>));
    Ok((syn::parse_quote!(__RegistryConfig), binding))
}

/// Group the allocations of one helper invocation during DSL construction.
#[proc_macro_attribute]
pub fn scoped(options: TokenStream, item: TokenStream) -> TokenStream {
    parse_macro_input!(options as syn::parse::Nothing);
    let mut function = parse_macro_input!(item as ItemFn);
    let sig = &mut function.sig;
    if sig.asyncness.is_some() || sig.constness.is_some() {
        return syn::Error::new_spanned(sig, "expected a synchronous builder helper").into_compile_error().into();
    }
    let binding = match builder_config(sig) {
        Ok((_, syn::Pat::Ident(p))) if p.by_ref.is_none() && p.subpat.is_none() => p.ident,
        Ok((_, pat)) => return syn::Error::new_spanned(pat, "name the builder parameter").into_compile_error().into(),
        Err(e) => return e.into_compile_error().into(),
    };
    let name = &sig.ident;
    let body = function.block;
    function.block = syn::parse_quote!({
        #binding.allocation_group(concat!(module_path!(), "::", stringify!(#name)), |#binding| #body)
    });
    quote!(#function).into()
}

/// Declare input widths in bits. Specifying wtns_inputs, even [], opts into
/// the program's calling convention. unconstr_inputs are executor-only.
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
    if let Some(old) = options.inputs {
        return syn::Error::new_spanned(
            old, "use unconstr_inputs for executor inputs or wtns_inputs for an incoming call",
        ).to_compile_error().into();
    }
    let (config_ty, binding) = match component_config(&mut function.sig) {
        Ok(binding) => binding,
        Err(err) => return err.to_compile_error().into(),
    };
    let run = if options.wtns_inputs.is_some() {
        function.sig.generics.make_where_clause().predicates.push(syn::parse_quote!(
            #config_ty: ::rcs::dsl::build::CallConvention
        ));
        quote!(run_called)
    } else {
        quote!(run_plain)
    };
    let widths = |e: Option<Expr>| match e {
        Some(e) => quote!(::std::vec::Vec::<usize>::from(#e)),
        None => quote!(::std::vec::Vec::new()),
    };
    let wtns = widths(options.wtns_inputs);
    let unconstr = widths(options.unconstr_inputs);
    let (generics, _, where_clause) = function.sig.generics.split_for_impl();
    quote! {
        #function
        #[doc(hidden)]
        #[allow(non_camel_case_types)]
        #visibility struct #name {}
        impl #name {
            pub const ID: &'static str = concat!(module_path!(), "::", stringify!(#name));
            pub const SYMBOL: &'static str = #symbol;
            pub const PINNED_ID: Option<usize> = #pin;
        }
        impl #generics ::rcs::dsl::registry::BuildComponent<#config_ty> for #name #where_clause {
            #[allow(unused_variables)]
            fn definition(_: &#config_ty) -> ::rcs::dsl::registry::ComponentDefinition<#config_ty> {
                |config, pass| pass.#run(config, |#binding| (#wtns, #unconstr), #name)
            }
        }
    }.into()
}

/// Declare an EVM instruction. The registry supplies opcode IDs and aliases.
#[proc_macro_attribute]
pub fn opcode(options: TokenStream, item: TokenStream) -> TokenStream {
    parse_macro_input!(options as syn::parse::Nothing);
    let f = parse_macro_input!(item as ItemFn);
    let name = &f.sig.ident;
    let vis = &f.vis;
    let attrs = &f.attrs;
    let body = &f.block;
    let ret = &f.sig.output;
    let Some(FnArg::Typed(arg)) = f.sig.inputs.first().filter(|_| f.sig.inputs.len() == 1) else {
        return syn::Error::new_spanned(&f.sig, "expected one Context argument")
            .into_compile_error()
            .into();
    };
    let pat = &arg.pat;
    let ty = &arg.ty;
    if !matches!(&**ty, Type::Path(t) if t.path.segments.last().is_some_and(|s| s.arguments.is_empty()))
        || !f.sig.generics.params.is_empty()
        || f.sig.generics.where_clause.is_some()
        || f.sig.asyncness.is_some()
        || f.sig.constness.is_some()
        || f.sig.unsafety.is_some()
        || f.sig.abi.is_some()
        || f.sig.variadic.is_some()
    {
        return syn::Error::new_spanned(&f.sig, "use fn name(ctx: Context) -> Handoff")
            .into_compile_error()
            .into();
    }
    quote! {
        #(#attrs)*
        #[::rcs::dsl::build::component(wtns_inputs = ::evm::HOT_WIDTHS)]
        #vis fn #name<__Runner: ::evm::OpcodeRunner>(b: &mut ::rcs::dsl::build::Builder<__Runner>) {
            fn __opcode_body<__Runner: ::evm::OpcodeRunner>(#pat: #ty<__Runner>) #ret #body
            let _: ::evm::Handoff = __opcode_body(::evm::Context::receive_opcode(b));
            b.wtns_return([]);
        }
    }
    .into()
}

/// Declare the function's concrete wire ABI once, next to its implementation.
///
/// A `recorded` helper has the same Rust signature as a `pure` helper.
/// WG1 evaluates it once at every reached call site, even when no result
/// is live. It must be valid on every such path. Live results occupy
/// discovery frame slots so WG2 can read them without a second call.
/// Regenerate both stages together when changing the mode.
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

/// Generate a static WG1 initializer for named integer and boolean fields.
#[proc_macro_derive(Metadata)]
pub fn metadata(input: TokenStream) -> TokenStream {
    let item = parse_macro_input!(input as syn::ItemStruct);
    let name = &item.ident;
    let syn::Fields::Named(fields) = &item.fields else {
        return syn::Error::new_spanned(item, "expected a struct with named fields").to_compile_error().into();
    };
    let mut names = Vec::new();
    let mut types = Vec::new();
    for field in &fields.named {
        let ty = &field.ty;
        if !matches!(ty, Type::Path(p) if p.path.get_ident().is_some_and(|i| matches!(
            i.to_string().as_str(), "bool" | "usize" | "u8" | "u16" | "u32" | "u64" | "u128"
                | "isize" | "i8" | "i16" | "i32" | "i64" | "i128"
        ))) {
            return syn::Error::new_spanned(ty, "derive supports integer and boolean fields. Implement Metadata manually for other types").to_compile_error().into();
        }
        names.push(field.ident.as_ref().unwrap());
        types.push(ty);
    }
    quote! {
        impl #name {
            #[doc(hidden)]
            pub const fn __from_metadata(#(#names: #types),*) -> Self { Self { #(#names),* } }
        }
        impl ::rcs::dsl::build::Metadata for #name {
            fn initializer(&self) -> String {
                let mut result = String::from("Metadata::__from_metadata(");
                #(result.push_str(&self.#names.to_string()); result.push(',');)*
                result.push(')');
                result
            }
        }
    }.into()
}
