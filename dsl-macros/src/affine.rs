//! Bind widths from bare U<N> inputs. Stable Rust receives a separate const
//! parameter for every distinct arithmetic width in the signature.
use super::*;
use syn::{GenericArgument, GenericParam, Ident, PathArguments, Result, Stmt, parse_quote};

fn scalar(ty: &Type) -> Result<String> {
    if let Type::Path(p) = ty
        && let Some(ident) = p.path.get_ident()
    {
        let name = ident.to_string();
        if matches!(
            name.as_str(),
            "u8" | "u16"
                | "u32"
                | "u64"
                | "u128"
                | "usize"
                | "i8"
                | "i16"
                | "i32"
                | "i64"
                | "i128"
                | "isize"
                | "bool"
        ) {
            return Ok(name);
        }
    }
    Err(syn::Error::new_spanned(ty, "expected an integer or bool"))
}

fn checked(e: &Expr) -> Result<Expr> {
    match e {
        Expr::Block(b) if b.block.stmts.len() == 1 => {
            if let Stmt::Expr(v, None) = &b.block.stmts[0] {
                return checked(v);
            }
        }
        Expr::Paren(p) => return checked(&p.expr),
        Expr::Path(_) => return Ok(e.clone()),
        Expr::Lit(l) if matches!(l.lit, Lit::Int(_)) => return Ok(parse_quote!((#e as usize))),
        Expr::Binary(b) => {
            let (x, y) = (checked(&b.left)?, checked(&b.right)?);
            let op = match b.op {
                syn::BinOp::Add(_) => "checked_add",
                syn::BinOp::Sub(_) => "checked_sub",
                syn::BinOp::Mul(_) => "checked_mul",
                syn::BinOp::Div(_) => "checked_div",
                _ => return Err(syn::Error::new_spanned(e, "expected +, -, * or /")),
            };
            let method = quote::format_ident!("{op}");
            return Ok(parse_quote!((#x).#method(#y).expect("invalid affine width arithmetic")));
        }
        _ => {}
    }
    Err(syn::Error::new_spanned(e, "expected a width expression"))
}
#[derive(Default)]
struct Widths {
    params: Vec<Ident>,
    inferred: Vec<(Ident, Expr)>,
    extra: Vec<(Ident, Expr)>,
}
impl Widths {
    // Produce the DSL argument type and its native layout. Replace compound
    // const expressions before emitting the native function.
    fn shape(&mut self, t: &mut Type, input: Option<Expr>) -> Result<(Type, Expr)> {
        let shape = quote!(::rcs::dsl::build::affine::Shape);
        let handle: Type = parse_quote!(::rcs::dsl::build::AffineUN);
        match t {
            Type::Tuple(tuple) => {
                let mut types = Vec::new();
                let mut shapes = Vec::new();
                for (i, elem) in tuple.elems.iter_mut().enumerate() {
                    let idx = syn::Index::from(i);
                    let (ty, s) =
                        self.shape(elem, input.as_ref().map(|x| parse_quote!(#x.#idx)))?;
                    types.push(ty);
                    shapes.push(s);
                }
                Ok((
                    parse_quote!((#(#types,)*)),
                    parse_quote!(#shape::Tuple(vec![#(#shapes),*])),
                ))
            }
            Type::Array(arr) => {
                let (ty, s) = self.shape(&mut arr.elem, input.map(|x| parse_quote!(#x[0])))?;
                let n = &arr.len;
                Ok((
                    parse_quote!([#ty;#n]),
                    parse_quote!(#shape::Array(Box::new(#s),#n)),
                ))
            }
            Type::Path(p) if p.path.segments.last().unwrap().ident == "U" => {
                let PathArguments::AngleBracketed(args) =
                    &mut p.path.segments.last_mut().unwrap().arguments
                else {
                    return Err(syn::Error::new_spanned(p, "expected U<N>"));
                };
                if args.args.len() != 1 {
                    return Err(syn::Error::new_spanned(args, "expected one exponent"));
                }
                let arg = &mut args.args[0];
                let expr: Expr = syn::parse2(quote!(#arg))?;
                let n = checked(&expr)?;
                if let Expr::Path(path) = &n
                    && let Some(ident) = path.path.get_ident()
                    && self.params.contains(ident)
                {
                    *arg = GenericArgument::Type(parse_quote!(#ident));
                    if let Some(x) = input
                        && !self.inferred.iter().any(|(k, _)| k == ident)
                    {
                        self.inferred.push((ident.clone(), x));
                    }
                } else if !matches!(expr, Expr::Lit(_)) {
                    let var = if let Some((v, _)) = self
                        .extra
                        .iter()
                        .find(|(_, e)| quote!(#e).to_string() == quote!(#n).to_string())
                    {
                        v.clone()
                    } else {
                        let v = quote::format_ident!("__WIDTH_{}", self.extra.len());
                        self.extra.push((v.clone(), n.clone()));
                        v
                    };
                    *arg = GenericArgument::Type(parse_quote!(#var));
                }
                Ok((handle, parse_quote!(::rcs::dsl::build::affine::uint(#n))))
            }
            Type::Path(_) => {
                let ty = scalar(t)?;
                let bits: Expr = if ty == "bool" {
                    parse_quote!(1usize)
                } else {
                    parse_quote!(<#t>::BITS as usize)
                };
                Ok((handle, parse_quote!(#shape::Scalar{ty:#ty,bits:#bits})))
            }
            _ => Err(syn::Error::new_spanned(
                t,
                "expected U<N>, integer, array or tuple",
            )),
        }
    }
}
fn pack<T: quote::ToTokens>(items: &[T]) -> proc_macro::TokenStream {
    if let [one] = items {
        quote!(#one).into()
    } else {
        quote!((#(#items,)* )).into()
    }
}
pub fn expand(mut f: ItemFn, condition: Option<Expr>) -> Result<TokenStream> {
    let dsl = quote!(::rcs::dsl::build);
    let af = quote!(#dsl::affine);
    let name = f.sig.ident.clone();
    let vis = f.vis.clone();
    let check = condition.map(|e| quote!(assert!(#e,"affine width precondition failed");));
    let mut widths = Widths::default();
    if f.sig.asyncness.is_some() || f.sig.unsafety.is_some() {
        return Err(syn::Error::new_spanned(
            &f.sig,
            "expected safe synchronous function",
        ));
    }
    for p in &f.sig.generics.params {
        if let GenericParam::Const(c) = p
            && matches!(&c.ty,Type::Path(t) if t.path.is_ident("usize"))
        {
            widths.params.push(c.ident.clone());
        } else {
            return Err(syn::Error::new_spanned(p, "expected const N: usize"));
        }
    }
    let mut names = Vec::new();
    let mut types: Vec<Type> = vec![];
    let mut setup = vec![];
    let mut args = vec![];
    let mut buffers: Vec<Expr> = vec![];
    for (i, param) in f.sig.inputs.iter_mut().enumerate() {
        let FnArg::Typed(a) = param else {
            return Err(syn::Error::new_spanned(param, "expected free function"));
        };
        let mut constant = false;
        for attr in &a.attrs {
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
        a.attrs.retain(|a| !a.path().is_ident("constant"));
        let var = quote::format_ident!("__arg_{i}");
        names.push(var.clone());
        let ty = &mut *a.ty;
        if constant {
            scalar(ty)?;
            types.push(ty.clone());
            args.push(quote!(#af::Argument::Constant{ty:stringify!(#ty),value:#var.to_string()}));
            continue;
        }
        if let Type::Reference(r) = ty
            && let Type::Slice(s) = &*r.elem
            && matches!(&*s.elem,Type::Path(p) if p.path.is_ident("u8"))
        {
            if r.mutability.is_some() {
                types.push(parse_quote!(usize));
                buffers.push(parse_quote!(#af::bytes(#var)));
                args.push(quote!(#af::Argument::OutputBuffer(#var)));
            } else {
                types.push(parse_quote!(#dsl::AffineUN));
                args.push(quote!(#af::Argument::Input(#af::bytes(#var.n()))));
                setup.push(quote!(inputs.push(#var);));
            }
            continue;
        }
        let (handle, shape) = widths.shape(ty, Some(parse_quote!(#var)))?;
        types.push(handle);
        args.push(quote!(#af::Argument::Input(#shape)));
        setup.push(quote!(#af::Handles::flatten(#var,&mut inputs);));
    }
    let (result, shape): (Type, Expr) = match &mut f.sig.output {
        ReturnType::Default if !buffers.is_empty() => {
            let handles: Vec<Type> = buffers
                .iter()
                .map(|_| parse_quote!(#dsl::AffineUN))
                .collect();
            (
                syn::parse(pack(&handles))?,
                parse_quote!(#af::Shape::Tuple(vec![#(#buffers),*])),
            )
        }
        ReturnType::Type(_, ty) if buffers.is_empty() => widths.shape(ty, None)?,
        _ => {
            return Err(syn::Error::new_spanned(
                &f.sig,
                "return values or use output buffers",
            ));
        }
    };
    let mut infer = vec![];
    for p in &widths.params {
        if let Some((_, x)) = widths.inferred.iter().find(|(k, _)| k == p) {
            infer.push(quote!(let #p=#x.n();));
        } else {
            names.push(p.clone());
            types.push(parse_quote!(usize));
        }
    }
    let params = &widths.params;
    let mut extra = vec![];
    for (id, expr) in &widths.extra {
        f.sig.generics.params.push(parse_quote!(const #id:usize));
        extra.push(expr);
    }
    for id in params.iter().chain(widths.extra.iter().map(|(v, _)| v)) {
        f.sig
            .generics
            .make_where_clause()
            .predicates
            .push(parse_quote!(#dsl::uint::Width<#id>:#dsl::uint::Storage));
    }
    let arg_ty: Type = syn::parse(pack(&types))?;
    let pat = if let [v] = names.as_slice() {
        quote!(#v)
    } else {
        quote!((#(#names,)*))
    };
    f.sig.ident = quote::format_ident!("native");
    Ok(quote! {
        #[allow(non_camel_case_types)]
        #vis struct #name;
        impl #name {
            #[inline(always)]
            #f
        }
        impl #af::Helper for #name {
            type Args=#arg_ty;
            type Output=#result;
            #[allow(non_snake_case)]
            fn bind(b:&mut #dsl::Builder,#pat:Self::Args)->Self::Output{
                #(#infer)*
                #check
                let mut inputs=Vec::new();
                #(#setup)*
                let native=#af::NativeFunction{
                    path:concat!(module_path!(),"::",stringify!(#name)),
                    widths:vec![#(#params,)* #(#extra,)*],
                    arguments:vec![#(#args),*],
                    output:#shape,
                };
                b.bind_helper(native,&inputs)
            }
        }
    }
    .into())
}
