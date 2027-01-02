//! Build the standalone review and the VS Code Markdown gallery together.
use std::{collections::HashMap, fmt::Write, fs, path::Path};
mod source;
mod svg;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const PAGES: &[(&str, &str)] = &[
    ("pipeline", "Build & WGC"),
    ("fields", "IR fields"),
    ("lowering", "Addition"),
    ("kernels", "Kernels"),
    ("wg1", "WG1"),
    ("wg2", "WG2"),
    ("ir", "Handles"),
    ("claims", "Claims"),
    ("compiler", "Driver"),
    ("matrices", "V-SPARK"),
    ("witness", "Runtime"),
    ("proof", "Proof"),
];
const SEQUENCES: &[&str] = &[
    "01-compiler",
    "02-key",
    "03-matrix-checks",
    "04-scheduled-witness",
    "05-grouped-witness",
    "06-prover",
    "07-verifier",
];
const LIFETIMES: &[(&str, usize, usize, &str)] = &[
    ("Generated crates", 1, 6, "xtask/src/codegen.rs#codegen+48"),
    ("Program key", 2, 7, "src/protocol/mod.rs#Protocol::new"),
    ("Discovery records", 3, 4, "src/dsl/build/wg2.rs#ENTRY+5"),
    (
        "WG2 witness",
        4,
        6,
        "witness-runtime/src/allocation.rs#Witness",
    ),
    ("Packed words", 5, 6, "src/protocol/prover/pack.rs#pack_wg2"),
    ("Statement", 6, 7, "src/description.rs#Statement"),
    ("Header", 5, 7, "src/protocol/shape.rs#Header"),
    ("Proof bytes", 6, 7, "src/lib.rs#Proof"),
];

fn esc(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn head() -> Result<String> {
    let mut git = Path::new(".git").to_owned();
    if git.is_file() {
        let pointer = fs::read_to_string(&git)?;
        git = pointer
            .trim()
            .strip_prefix("gitdir: ")
            .ok_or("Invalid gitdir")?
            .into();
    }
    let raw = fs::read_to_string(git.join("HEAD"))?;
    let sha = if let Some(branch) = raw.trim().strip_prefix("ref: ") {
        if git.join("commondir").exists() {
            git = git.join(fs::read_to_string(git.join("commondir"))?.trim());
        }
        match fs::read_to_string(git.join(branch)) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                fs::read_to_string(git.join("packed-refs"))?
                    .lines()
                    .filter_map(|l| l.split_once(' '))
                    .find(|(_, name)| *name == branch)
                    .ok_or("Missing HEAD reference")?
                    .0
                    .into()
            }
            Err(e) => return Err(e.into()),
        }
    } else {
        raw
    };
    let sha = sha.trim();
    if !matches!(sha.len(), 40 | 64) || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid Git revision".into());
    }
    Ok(sha.into())
}

struct Review {
    sources: source::Sources,
    base: String,
    types: Vec<String>,
    figures: Vec<svg::Figure>,
    images: Vec<(String, String)>,
    sequence: usize,
    local: HashMap<String, Vec<[String; 3]>>,
    repo: String,
}
impl Review {
    fn url(&mut self, anchor: &str) -> Result<String> {
        let (file, symbol) = anchor.split_once('#').ok_or(anchor)?;
        let line = self.sources.resolve(file, symbol)?;
        Ok(format!("{}{file}#L{line}", self.base))
    }
    // Source links keep a normal GitHub fragment in the Markdown. Their
    // optional link title gives the Rust symbol to resolve for this checkout.
    fn refresh(&mut self, md: &str) -> Result<String> {
        let mut out = String::new();
        let mut rest = md;
        while let Some((prefix, tail)) = rest.split_once("](../../") {
            let (link, after) = tail.split_once(')').ok_or("Unclosed source link")?;
            out += prefix;
            out += "](../../";
            if let Some((path, title)) = link.split_once(" \"") {
                let (file, _) = path.split_once("#L").ok_or(path)?;
                let symbol = title.strip_suffix('"').ok_or(title)?;
                let n = self.sources.resolve(file, symbol)?;
                write!(out, "{file}#L{n} \"{symbol}\"")?;
            } else {
                out += link
            }
            out.push(')');
            rest = after;
        }
        Ok(out + rest)
    }
    fn href(&self, path: &str) -> Result<String> {
        let path = path.split_once(" \"").map_or(path, |p| p.0);
        if let Some(page) = path.strip_suffix(".md")
            && PAGES.iter().any(|p| p.0 == page)
        {
            return Ok(format!("#{page}"));
        }
        let file = path.strip_prefix("../../").ok_or(path)?;
        Ok(format!("{}{file}", self.base))
    }
    fn code(&self, s: &str) -> String {
        let mut out = String::from("<code>");
        let mut word = String::new();
        for c in s.chars().chain(['\0']) {
            if c.is_alphanumeric() || c == '_' {
                word.push(c);
                continue;
            }
            if !word.is_empty() {
                if word != "Output" && self.types.contains(&word) {
                    write!(out, "<a href=\"#type-{word}\">{word}</a>").unwrap();
                } else {
                    out += &word
                }
                word.clear();
            }
            if c != '\0' {
                out += &esc(&c.to_string())
            }
        }
        out + "</code>"
    }
    // Inline subset used in the guide. Parse code before interpreting its contents.
    fn inline(&self, mut s: &str) -> Result<String> {
        let mut out = String::new();
        while let Some(i) = s.find(['`', '*', '[']) {
            out += &esc(&s[..i]);
            s = &s[i..];
            if let Some((code, after)) = s.strip_prefix('`').and_then(|s| s.split_once('`')) {
                out += &self.code(code);
                s = after;
            } else if let Some((strong, after)) =
                s.strip_prefix("**").and_then(|s| s.split_once("**"))
            {
                write!(out, "<b>{}</b>", self.inline(strong)?)?;
                s = after;
            } else if let Some((label, tail)) = s.strip_prefix('[').and_then(|s| s.split_once("]("))
                && !label.contains('[')
            {
                let (path, after) = tail.split_once(')').ok_or(tail)?;
                write!(
                    out,
                    "<a href=\"{}\">{}</a>",
                    esc(&self.href(path)?),
                    self.inline(label)?
                )?;
                s = after;
            } else {
                out += &s[..1];
                s = &s[1..]
            }
        }
        Ok(out + &esc(s))
    }
    fn index(&self) -> Result<String> {
        let mut out = String::from("<div class=\"typeIndex\">");
        for ty in &self.types {
            let group = match ty.as_str() {
                "BuiltProgram" => Some("Program and component"),
                "AffineUN" => Some("Handles and expressions"),
                "AffineDefinition" => Some("Helpers and effects"),
                "Family" => Some("Constraints and storage"),
                "ExecutionPlan" => Some("WGC plans and emitters"),
                "BuildPass" => Some("Build-only state"),
                _ => None,
            };
            if let Some(title) = group {
                if ty != "BuiltProgram" {
                    out += "</div>"
                }
                write!(out, "<div><b>{title}</b>")?;
            }
            write!(out, "<a href=\"#type-{ty}\">{ty}</a>")?;
        }
        Ok(out + "</div></div>")
    }
    fn header(&mut self, revision: &str) -> Result<String> {
        let mut out = String::from(include_str!("header.html"));
        out += "<nav>";
        for (name, title) in PAGES {
            write!(out, "<a href=\"#{name}\">{}</a>", esc(title))?
        }
        write!(
            out,
            r##"</nav>
<header id="top"><h1>Compiler passes and execution</h1><small>ZOLTRAAK &nbsp; / &nbsp; {} &nbsp; / &nbsp; RUST SOURCE MAP</small></header>
<p>Read the pipeline first, look up a field in the <a href="#fields">IR listing</a>, or follow <a href="#lowering">a 64-bit addition</a> from DSL source to generated code.</p>
<details><summary>Overview of object lifetimes</summary>
<p>Read left to right for one possible run. Bars mark stages that create or use an object. Storage may survive its last use. Key setup and discovery can run independently. Verification can use a separately constructed matching key.</p>
<div class="scroll"><div class="grid"><b>Object</b>"##,
            &revision[..10]
        )?;
        for stage in [
            "Compile",
            "Key setup",
            "WG1",
            "WG2",
            "Pack",
            "Prove",
            "Verify",
        ] {
            write!(out, "<b>{stage}</b>")?
        }
        for &(label, start, end, path) in LIFETIMES {
            write!(
                out,
                r#"<a href="{}"><span style="grid-column:1">{label}</span><i style="grid-column:{}/{}"></i></a>"#,
                self.url(path)?,
                start + 1,
                end + 2
            )?;
        }
        Ok(
            out + "</div></div></details><p>Select a diagram node, row or arrow to open its Rust source on GitHub.</p>"
        )
    }
    fn inspect(&self, page: &str) -> Result<String> {
        let mut links = vec![];
        for [label, crate_name, needle] in self.local.get(page).into_iter().flatten() {
            let (file, path) = if crate_name.ends_with(".txt") {
                (
                    format!("../outputs/zoltraak-diagrams/{crate_name}"),
                    crate_name.clone(),
                )
            } else {
                let suffix = if crate_name.ends_with(".rs") {
                    ""
                } else {
                    "/src/lib.rs"
                };
                let file = format!(".local/{crate_name}{suffix}");
                let path = format!("../../{}/{file}", self.repo);
                (file, path)
            };
            if Path::new(&file).is_file()
                && let Some(i) = fs::read_to_string(file)?
                    .lines()
                    .position(|l| l.contains(needle))
            {
                links.push(format!("[{label}]({path}#L{})", i + 1));
            }
        }
        Ok(if links.is_empty() {
            String::new()
        } else {
            format!("\n\n**Inspect locally** · {}", links.join(" · "))
        })
    }
    fn page(&mut self, name: &str, md: &str) -> Result<(String, String)> {
        let mut html = format!("<section id=\"{name}\">");
        let mut gallery = String::new();
        let mut sources = HashMap::new();
        if md.contains("```mermaid") {
            for line in md.lines() {
                if let Some((id, row)) = line.strip_prefix("| ").and_then(|s| s.split_once(" | "))
                    && id.parse::<usize>().is_ok()
                {
                    let path = row
                        .split_once("](")
                        .and_then(|p| p.1.split_once(')'))
                        .ok_or(line)?
                        .0;
                    sources.insert(id.to_owned(), self.href(path)?);
                }
            }
        }
        let mut lines = md.lines().peekable();
        let mut index = 0;
        while let Some(s) = lines.next() {
            if let Some(kind) = s.strip_prefix("```") {
                let mut block = String::new();
                loop {
                    let line = lines.next().ok_or("Unclosed code block")?;
                    if line == "```" {
                        break;
                    }
                    writeln!(block, "{line}")?;
                }
                let (class, id, title, image) = match kind {
                    "rust" => {
                        write!(html, "<pre class=\"rust\">{}</pre>", esc(block.trim_end()))?;
                        writeln!(gallery, "{s}\n{block}```")?;
                        continue;
                    }
                    "text" => {
                        index += 1;
                        let f = self
                            .figures
                            .first()
                            .filter(|f| f.page == name)
                            .ok_or_else(|| format!("Missing figure {name}-{index}"))?;
                        let title = f.title.clone();
                        let f = self.figures.remove(0);
                        let image = f.draw(index, |anchor| self.url(anchor))?;
                        ("figure", format!("{name}-{index}"), title, image)
                    }
                    "mermaid" => {
                        let id = SEQUENCES.get(self.sequence).ok_or("Unexpected sequence")?;
                        self.sequence += 1;
                        (
                            "scroll",
                            id.to_string(),
                            "Sequence diagram".into(),
                            svg::sequence(&block, &mut sources)?,
                        )
                    }
                    _ => return Err(format!("Unsupported fence {s}").into()),
                };
                write!(html, "<div class=\"{class}\">{image}</div>")?;
                writeln!(gallery, "![{title}]({id}.svg)")?;
                self.images.push((id, image));
                continue;
            }
            let mut local = s.replace("](../../", &format!("](../../{}/", self.repo));
            for (page, _) in PAGES {
                local = local.replace(
                    &format!("]({page}.md)"),
                    &format!("](../../{}/docs/review/{page}.md)", self.repo),
                )
            }
            if s.starts_with("# ") {
                local += &self.inspect(name)?
            }
            writeln!(gallery, "{local}")?;
            if s.is_empty() {
                continue;
            }
            if let Some(row) = s.strip_prefix('|') {
                if !html.ends_with("</tr>") {
                    html += "<table>"
                }
                if row.trim_start().starts_with("---") {
                    continue;
                }
                html += "<tr>";
                for cell in s.trim_matches('|').split('|') {
                    write!(html, "<td>{}</td>", self.inline(cell.trim())?)?
                }
                html += "</tr>";
                if !lines.peek().is_some_and(|l| l.starts_with('|')) {
                    html += "</table>"
                }
            } else if let Some(title) = s.strip_prefix("# ") {
                write!(html, "<h2>{}</h2>", self.inline(title)?)?
            } else if let Some(title) = s.strip_prefix("## ") {
                if name == "fields" {
                    if title == "BuiltProgram" {
                        html += &self.index()?
                    }
                    write!(
                        html,
                        r##"<h3 id="type-{title}">{title} <a class="back" href="#fields">All types ↑</a></h3>"##
                    )?;
                } else {
                    write!(html, "<h3>{}</h3>", self.inline(title)?)?
                }
            } else {
                write!(
                    html,
                    "<p>{}</p>",
                    self.inline(s.strip_prefix("- ").unwrap_or(s))?
                )?
            }
        }
        if !sources.is_empty() {
            return Err(format!("Unused sources in {name}: {:?}", sources.keys()).into());
        }
        Ok((html + "</section>", gallery))
    }
}

pub fn run(root: &Path) -> Result<()> {
    std::env::set_current_dir(root)?;
    let revision = head()?;
    let mut sources = source::Sources::default();
    let fields = sources.fields(&fs::read_to_string("docs/review/fields.md")?)?;
    let mut review = Review {
        sources,
        base: format!("https://github.com/morgana-proofs/zoltraak/blob/{revision}/"),
        types: fields
            .lines()
            .filter_map(|s| s.strip_prefix("## ").map(String::from))
            .collect(),
        figures: serde_json::from_str(&fs::read_to_string("docs/review/figures.json")?)?,
        images: vec![],
        sequence: 0,
        local: serde_json::from_str(&fs::read_to_string("docs/review/gallery.json")?)?,
        repo: root
            .file_name()
            .unwrap()
            .to_string_lossy()
            .replace(' ', "%20"),
    };
    let mut html = review.header(&revision)?;
    let mut gallery = String::new();
    let mut updates = vec![];
    for &(name, _) in PAGES {
        let file = format!("docs/review/{name}.md");
        let original = fs::read_to_string(&file)?;
        let md = review.refresh(if name == "fields" { &fields } else { &original })?;
        let (section, local) = review.page(name, &md)?;
        html += &section;
        gallery += &local;
        gallery.push('\n');
        if original != md {
            updates.push((file, md))
        }
    }
    if !review.figures.is_empty() || review.sequence != SEQUENCES.len() {
        return Err("Unmatched review diagrams".into());
    }
    let output = Path::new("../outputs");
    let dir = output.join("zoltraak-diagrams");
    fs::create_dir_all(&dir)?;
    for (id, svg) in &review.images {
        fs::write(dir.join(format!("{id}.svg")), svg)?
    }
    fs::write(dir.join("review.md"), gallery)?;
    fs::write(output.join("zoltraak-review.html"), html + "</html>\n")?;
    for (file, md) in updates {
        fs::write(file, md)?
    }
    println!(
        "Generated ../outputs/zoltraak-review.html and ../outputs/zoltraak-diagrams/review.md ({} diagrams)",
        review.images.len()
    );
    Ok(())
}
