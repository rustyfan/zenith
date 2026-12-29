use super::*;
use std::fmt::Write;

fn hex([r, g, b]: Color) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn escape(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{fffe}' | '\u{ffff}'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

impl View {
    pub fn to_svg(&self) -> String {
        let [w, h] = self.size;
        let mut out = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" font-family="Segoe UI, system-ui, sans-serif" font-variant-numeric="tabular-nums">
<rect width="100%" height="100%" fill="{}"/>
"#,
            hex(BACKGROUND)
        );
        self.paint([0., 0.], &mut |[dx, dy], mark| {
            let at = |[x,y]: Point| [x+dx,y+dy];
            match mark {
                Mark::Rect([x,y], [r,b], c) => writeln!(out,
                    r#"<rect x="{:.3}" y="{:.3}" width="{:.3}" height="{:.3}" fill="{}"/>"#,
                    x+dx, y+dy, r-x, b-y, hex(*c)),
                Mark::Circle(p, radius, c) => {
                    let [x,y] = at(*p);
                    writeln!(out, r#"<circle cx="{x:.3}" cy="{y:.3}" r="{radius:.3}" fill="{}"/>"#, hex(*c))
                }
                Mark::Polygon(points, c) | Mark::Line(points, _, c) => {
                    let mut coords = String::new();
                    for &p in points {
                        let [x,y] = at(p);
                        write!(coords, "{x:.3},{y:.3} ").unwrap();
                    }
                    if let Mark::Line(_, width, _) = mark {
                        writeln!(out, r#"<polyline points="{coords}" stroke="{}" stroke-width="{width}" fill="none" stroke-linejoin="round" stroke-linecap="round"/>"#, hex(*c))
                    } else {
                        writeln!(out, r#"<polygon points="{coords}" fill="{}"/>"#, hex(*c))
                    }
                }
                Mark::Text(p, text, size, color, align) => {
                    let [x,y] = at(*p);
                    let anchor = match align {
                        Align::Left => "start",
                        Align::Center => "middle",
                        Align::Right => "end",
                    };
                    let weight = if *size >= 15. { 600 } else { 400 };
                    writeln!(out, r#"<text x="{x:.3}" y="{y:.3}" dy=".34em" font-size="{size}" font-weight="{weight}" text-anchor="{anchor}" fill="{}">{}</text>"#, hex(*color), escape(text))
                }
            }.unwrap();
        });
        out.push_str("</svg>");
        out
    }
}
