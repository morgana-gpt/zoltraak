use super::*;
use serde::Deserialize;

#[derive(Deserialize)]
pub struct Figure {
    pub page: String,
    pub title: String,
    #[serde(flatten)]
    chart: Chart,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Chart {
    Flow { rows: Vec<Vec<Node>>, links: String },
    Bands { bands: Vec<Vec<String>> },
}
#[derive(Deserialize)]
struct Node(String, usize, String, String);

const COLORS: [(&str, &str); 5] = [
    ("#e9eff8", "#325581"),
    ("#dcf4ed", "#096557"),
    ("#f0eafa", "#63459a"),
    ("#fff0d9", "#905115"),
    ("#eef1f3", "#495d6e"),
];

fn label(x: f64, y: usize, value: &str, width: f64, size: f64, color: &str, align: &str) -> String {
    let font = size.min(width / (value.chars().count() as f64 * 0.56));
    let weight = if color == "#16344a" { 450 } else { 650 };
    format!(
        r#"<text x="{x}" y="{y}" text-anchor="{align}" font-size="{font}" fill="{color}" font-weight="{weight}">{}</text>"#,
        esc(value)
    )
}
fn cell(x: f64, y: usize, w: f64, h: usize, color: usize, top: &str, sub: &str) -> String {
    let (bg, fg) = COLORS[color];
    let mut s = format!(
        r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="9" fill="{bg}" stroke="{fg}" stroke-opacity=".32"/>"#
    );
    s += &label(
        x + w / 2.,
        y + if sub.is_empty() { h / 2 + 5 } else { 25 },
        top,
        w - 20.,
        16.,
        fg,
        "middle",
    );
    if !sub.is_empty() {
        s += &label(x + w / 2., y + 47, sub, w - 18., 14., "#16344a", "middle")
    }
    s
}

impl Figure {
    pub fn draw(
        &self,
        index: usize,
        mut url: impl FnMut(&str) -> Result<String>,
    ) -> Result<String> {
        let mut body = String::new();
        let mut link = |anchor: &str, content: String| -> Result<()> {
            let path = url(anchor)?;
            write!(
                body,
                r#"<a href="{path}" target="_blank" rel="noopener"><title>{}</title>{content}</a>"#,
                esc(anchor)
            )?;
            Ok(())
        };
        let h = match &self.chart {
            Chart::Bands { bands } => {
                for (i, row) in bands.iter().enumerate() {
                    let [name, anchor, cells @ ..] = &row[..] else {
                        return Err(self.title.clone().into());
                    };
                    let y = 58 + i * 51;
                    let mut line = label(22., y + 26, name, 195., 14., "#24415a", "start");
                    let packed = matches!(
                        name.as_str(),
                        "Reserved bags" | "Part (start, offset, width)"
                    );
                    let mut x = 220.;
                    for (j, text) in cells.iter().enumerate() {
                        let w = if packed {
                            [288., 288., 144.][j]
                        } else {
                            720. / cells.len() as f64
                        };
                        let color = if cells.len() == 10 {
                            [0, 0, 0, 4, 1, 1, 1, 4, 2, 2][j]
                        } else {
                            j % 4
                        };
                        line += &cell(x, y, w - 5., 41, color, text, "");
                        x += w;
                    }
                    link(anchor, line)?;
                }
                70 + 51 * bands.len()
            }
            Chart::Flow { rows, links } => {
                let mut nodes = HashMap::new();
                let mut boxes = vec![];
                for (i, row) in rows.iter().enumerate() {
                    let step = 920. / row.len() as f64;
                    for (j, Node(anchor, color, title, detail)) in row.iter().enumerate() {
                        let x = 20. + step * (j as f64 + 0.5);
                        let y = 56 + i * 99;
                        let w = step - 18.;
                        nodes.insert(format!("{i}{j}"), (x, y, anchor));
                        boxes.push((anchor, cell(x - w / 2., y, w, 62, *color, title, detail)));
                    }
                }
                for edge in links.split_whitespace() {
                    let (from, to) = edge.split_once('-').ok_or(edge)?;
                    let &(x, y, _) = nodes.get(from).ok_or(edge)?;
                    let &(b, end, target) = nodes.get(to).ok_or(edge)?;
                    let (y, end) = (y + 62, end - 8);
                    let d = format!("M{x} {y} C{x} {} {b} {} {b} {end}", y + 16, end - 16);
                    link(
                        target,
                        format!(
                            r##"<path d="{d}" stroke="transparent" stroke-width="12" fill="none"/><path d="{d}" stroke="#658694" stroke-width="2.2" fill="none"/><path d="M{} {}h10l-5 8z" fill="#658694"/>"##,
                            b - 5.,
                            end - 1
                        ),
                    )?;
                }
                for (anchor, content) in boxes {
                    link(anchor, content)?
                }
                42 + 99 * rows.len()
            }
        };
        let title = label(26., 32, &self.title, 845., 17., "#17354c", "start");
        let num = label(
            904.,
            32,
            &format!("{index:02}"),
            50.,
            14.,
            "#647e8c",
            "middle",
        );
        Ok(format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" data-figure="{}-{index}" viewBox="0 0 960 {h}" width="960" height="{h}" role="group" aria-label="{}" font-family="system-ui,sans-serif"><rect width="960" height="{h}" rx="14" fill="#ffffff"/>{title}{num}{body}</svg>"##,
            self.page,
            esc(&self.title)
        ))
    }
}

// The review uses participants, calls, returns and optional blocks.
pub fn sequence(lines: &str, sources: &mut HashMap<String, String>) -> Result<String> {
    let mut lanes = vec![];
    let mut rows = vec![];
    let mut first = HashMap::new();
    for line in lines.lines().map(str::trim) {
        if line.is_empty() || line == "sequenceDiagram" {
            continue;
        }
        if let Some(lane) = line.strip_prefix("participant ") {
            lanes.push(lane.split_once(" as ").ok_or(line)?);
        } else if line == "end" || line.starts_with("opt ") {
            rows.push((line, None));
        } else {
            let (arrow, step) = line.split_once(": ").ok_or(line)?;
            let (id, text) = step.split_once(". ").ok_or(line)?;
            let (from, to) = arrow.split_once("->>").ok_or(line)?;
            let url = sources
                .remove(id)
                .ok_or_else(|| format!("Missing source for {line}"))?;
            let (from, dash) = from
                .strip_suffix('-')
                .map_or((from, "none"), |f| (f, "5 3"));
            for lane in [from, to] {
                first.entry(lane).or_insert(url.clone());
            }
            rows.push((text, Some((from, to, dash, url, id))));
        }
    }
    let h = 52 + rows.len() * 43;
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" font-family="sans-serif" font-size="14" fill="#163e58" width="1060" height="{h}" role="group" aria-label="Sequence in time order"><rect width="100%" height="100%" fill="white"/>"##
    );
    let mut positions = HashMap::new();
    for (i, &(name, title)) in lanes.iter().enumerate() {
        let x = (i as f64 + 0.5) * (640. / lanes.len() as f64);
        positions.insert(name, x);
        let url = first.get(name).ok_or(name)?;
        write!(
            svg,
            r##"<path d="M{x} 39V{h}" stroke="#c0cfd4" stroke-dasharray="4 4"/><a href="{url}"><text x="{x}" y="25" text-anchor="middle" font-size="12" font-weight="bold">{}</text></a>"##,
            esc(title)
        )?;
    }
    for (i, (text, arrow)) in rows.into_iter().enumerate() {
        let y = 65 + i * 43;
        let Some((from, to, dash, url, id)) = arrow else {
            let note = text
                .strip_prefix("opt ")
                .map_or("End of optional pass".into(), |s| format!("Optional · {s}"));
            write!(
                svg,
                r##"<text x="20" y="{}" fill="#975421">{}</text>"##,
                y + 4,
                esc(&note)
            )?;
            continue;
        };
        let a = positions.get(from).ok_or(from)?;
        let b = positions.get(to).ok_or(to)?;
        let start = if a == b { y - 12 } else { y };
        let bend = if a == b { "h31v12" } else { "" };
        let dx = if a < b { -9 } else { 9 };
        let opacity = if i % 2 == 0 { 0. } else { 0.04 };
        let baseline = y + 5;
        write!(
            svg,
            r##"<a href="{url}"><rect x="0" y="{}" width="1060" height="42" fill="#16786c" opacity="{opacity}"/>
<path d="M{a} {start}{bend}H{b}" stroke="#11786f" stroke-width="2" fill="none" stroke-dasharray="{dash}"/>
<circle cx="{a}" cy="{start}" r="3" fill="#11786f"/>
<path d="M{b} {y}l{dx} -5v10Z" fill="#11786f"/>
<text x="652" y="{baseline}" fill="#11786f">{id:0>2}</text><text x="688" y="{baseline}">{}</text></a>"##,
            y - 21,
            esc(text)
        )?;
    }
    Ok(svg + "</svg>")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence_links_each_message_to_its_numbered_source() {
        let diagram = "sequenceDiagram\nparticipant B as Build\nparticipant W as WGC\nB->>W: 1. IR & layouts\nW-->>B: 2. Done";
        let mut links = HashMap::from([("1".into(), "#build".into()), ("2".into(), "#wgc".into())]);
        let svg = sequence(diagram, &mut links).unwrap();
        assert!(links.is_empty());
        assert!(svg.contains("IR &amp; layouts"));
        assert!(svg.contains("href=\"#wgc\""));
        assert!(sequence(diagram, &mut links).is_err());
    }
}
