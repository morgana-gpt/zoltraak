//! Infer and check widths during DSL build so callers need no feature gates.
use super::*;
use syn::{GenericArgument, Ident, PathArguments, Result, Stmt, parse_quote};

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
            return Ok(parse_quote!((#x).#method(#y).expect("invalid width arithmetic")));
        }
        _ => {}
    }
    Err(syn::Error::new_spanned(e, "expected a width expression"))
}
#[derive(Default)]
pub(super) struct Widths {
    pub params: Vec<Ident>,
    pub inferred: Vec<(Ident, Expr)>,
    pub extra: Vec<(Ident, Expr)>,
}
impl Widths {
    pub fn bit_count(&mut self, p: &mut syn::TypePath, input: Option<Expr>) -> Result<Expr> {
        let PathArguments::AngleBracketed(args) =
            &mut p.path.segments.last_mut().unwrap().arguments
        else {
            return Err(syn::Error::new_spanned(p, "expected U<N>"));
        };
        if args.args.len() != 1 {
            return Err(syn::Error::new_spanned(args, "expected one bit count"));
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
        Ok(n)
    }

    pub fn specialize(&self, generics: &mut syn::Generics) {
        for (id, _) in &self.extra {
            generics.params.push(parse_quote!(const #id:usize));
        }
        for id in self
            .params
            .iter()
            .chain(self.extra.iter().map(|(id, _)| id))
        {
            generics.make_where_clause().predicates.push(parse_quote!(
                ::rcs::dsl::build::uint::Width<#id>: ::rcs::dsl::build::uint::Storage
            ));
        }
    }
}
