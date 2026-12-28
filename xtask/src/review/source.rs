use super::*;
use proc_macro2::Span;
use syn::{Fields, Item, spanned::Spanned};

// Source locations are relative to the enclosing Rust symbol. A reference to a
// statement inside a method keeps its offset when the method moves.
#[derive(Default)]
pub struct Sources {
    files: HashMap<String, File>,
}

#[derive(Default)]
struct File {
    symbols: HashMap<String, (usize, usize)>,
    fields: HashMap<String, Vec<(String, String)>>,
}

fn signature(text: &str, span: Span) -> String {
    text[span.byte_range()]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

impl File {
    fn add(&mut self, name: String, ident: &syn::Ident, span: Span) {
        let range = (ident.span().start().line, span.end().line);
        if self.symbols.insert(name.clone(), range).is_some() {
            self.symbols.insert(name, (0, 0)); // ambiguous
        }
    }
    fn parse(text: &str) -> Result<Self> {
        let mut file = Self::default();
        for item in syn::parse_file(text)?.items {
            match &item {
                Item::Struct(s) => {
                    let name = s.ident.to_string();
                    file.add(name.clone(), &s.ident, s.span());
                    let mut fields = vec![];
                    for field in &s.fields {
                        if let Some(id) = &field.ident {
                            file.add(format!("{name}.{id}"), id, field.span());
                            fields.push((id.to_string(), signature(text, field.ty.span())));
                        }
                    }
                    file.fields.insert(name, fields);
                }
                Item::Enum(e) => {
                    let name = e.ident.to_string();
                    file.add(name.clone(), &e.ident, e.span());
                    let mut fields = vec![];
                    for v in &e.variants {
                        let id = &v.ident;
                        file.add(format!("{name}.{id}"), id, v.span());
                        let payload = match &v.fields {
                            Fields::Unit => String::new(),
                            other => signature(text, other.span()),
                        };
                        fields.push((id.to_string(), payload));
                    }
                    file.fields.insert(name, fields);
                }
                Item::Impl(i) => {
                    let syn::Type::Path(p) = &*i.self_ty else {
                        continue;
                    };
                    let ty = &p.path.segments.last().unwrap().ident;
                    for m in &i.items {
                        if let syn::ImplItem::Fn(f) = m {
                            file.add(format!("{ty}::{}", f.sig.ident), &f.sig.ident, f.span());
                        }
                    }
                }
                Item::Trait(t) => {
                    file.add(t.ident.to_string(), &t.ident, t.span());
                    for m in &t.items {
                        let id = match m {
                            syn::TraitItem::Fn(f) => &f.sig.ident,
                            syn::TraitItem::Type(t) => &t.ident,
                            syn::TraitItem::Const(c) => &c.ident,
                            _ => continue,
                        };
                        file.add(format!("{}::{id}", t.ident), id, m.span());
                    }
                }
                _ => {
                    let id = match &item {
                        Item::Fn(f) => &f.sig.ident,
                        Item::Type(t) => &t.ident,
                        Item::Const(c) => &c.ident,
                        Item::Macro(m) if m.ident.is_some() => m.ident.as_ref().unwrap(),
                        Item::Macro(m) => &m.mac.path.segments.last().unwrap().ident,
                        Item::Mod(m) => &m.ident,
                        _ => continue,
                    };
                    file.add(id.to_string(), id, item.span());
                }
            }
        }
        Ok(file)
    }
}

impl Sources {
    fn file(&mut self, path: &str) -> Result<&File> {
        if !self.files.contains_key(path) {
            let text = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
            let file = File::parse(&text).map_err(|e| format!("{path}: {e}"))?;
            self.files.insert(path.into(), file);
        }
        Ok(&self.files[path])
    }
    pub fn resolve(&mut self, path: &str, symbol: &str) -> Result<usize> {
        let (name, offset) = match symbol.split_once('+') {
            Some((name, n)) => (name, n.parse::<usize>()?),
            None => (symbol, 0),
        };
        let &(start, end) = self
            .file(path)?
            .symbols
            .get(name)
            .ok_or_else(|| format!("Missing {path}#{name}"))?;
        if start == 0 || offset > end - start {
            return Err(format!("Invalid or ambiguous symbol {path}#{symbol}").into());
        }
        Ok(start + offset)
    }
    pub fn fields(&mut self, md: &str) -> Result<String> {
        let mut parts = md.split("\n## ");
        let mut out = parts.next().unwrap().to_owned();
        for part in parts {
            let (heading, rows) = part
                .split_once("|---|---|---|\n")
                .ok_or("missing field table")?;
            let name = heading.lines().next().unwrap();
            let path = heading
                .split_once("[Declaration](../../")
                .ok_or("missing declaration")?
                .1
                .split_once('#')
                .unwrap()
                .0;
            let fields = self
                .file(path)?
                .fields
                .get(name)
                .ok_or_else(|| format!("Missing {path}#{name}"))?
                .clone();
            let mut notes = HashMap::new();
            for row in rows.lines().filter(|r| !r.is_empty()) {
                let (key, rest) = row
                    .strip_prefix("| [")
                    .and_then(|s| s.split_once("]("))
                    .ok_or(row)?;
                let meaning = rest.splitn(3, " | ").nth(2).ok_or(row)?;
                if notes.insert(key, meaning).is_some() {
                    return Err(format!("Duplicate {name}::{key}").into());
                }
            }
            write!(out, "\n## {heading}|---|---|---|\n")?;
            for (key, ty) in fields {
                let symbol = format!("{name}.{key}");
                let line = self.resolve(path, &symbol)?;
                let note = notes
                    .remove(key.as_str())
                    .ok_or_else(|| format!("Document {symbol} in fields.md"))?;
                let sig = if ty.is_empty() {
                    "Unit variant".into()
                } else {
                    format!("`{ty}`")
                };
                writeln!(out, "| [{key}](../../{path}#L{line}) | {sig} | {note}")?;
            }
            if !notes.is_empty() {
                return Err(format!("Obsolete fields for {name}: {:?}", notes.keys()).into());
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(text: &str) -> Sources {
        let mut sources = Sources::default();
        sources
            .files
            .insert("sample.rs".into(), File::parse(text).unwrap());
        sources
    }

    #[test]
    fn symbol_offsets_move_with_the_method_and_stop_at_its_end() {
        let mut sources = fixture(
            "\nstruct A { value: u8 }\nimpl A {\n fn value(&self) -> u8 {\n self.value\n }\n}",
        );
        assert_eq!(sources.resolve("sample.rs", "A.value").unwrap(), 2);
        assert_eq!(sources.resolve("sample.rs", "A::value+1").unwrap(), 5);
        assert!(sources.resolve("sample.rs", "A::value+3").is_err());
        assert!(sources.resolve("sample.rs", "missing").is_err());
    }

    #[test]
    fn sync_preserves_meanings_and_checks_both_sides_of_the_field_list() {
        let md = "# Fields\n\n## A\n\n[Declaration](../../sample.rs#L1)\n\n| Field | Type | Meaning |\n|---|---|---|\n| [value](../../sample.rs#L4) | `u8` | Stored value. |\n";
        let mut sources = fixture("struct A {\n pub(crate) value: Vec<u32>,\n}");
        let refreshed = sources.fields(md).unwrap();
        assert!(refreshed.contains("sample.rs#L2) | `Vec<u32>` | Stored value."));
        assert_eq!(sources.fields(&refreshed).unwrap(), refreshed);
        assert!(
            fixture("struct A { value:u8, extra:u8 }")
                .fields(md)
                .is_err()
        );
        assert!(fixture("struct A {}").fields(md).is_err());
    }
}
