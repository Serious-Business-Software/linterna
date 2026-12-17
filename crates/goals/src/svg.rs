//! A hand-written SVG line chart for difficulty curves (rule 18): integer coordinates, no dependencies.

use std::fmt::Write as _;

const WIDTH: i64 = 640;
const HEIGHT: i64 = 400;
const LEFT: i64 = 56;
const RIGHT: i64 = 16;
const TOP: i64 = 32;
const BOTTOM: i64 = 48;
/// Series colours, in order, repeating past the last.
const COLOURS: [&str; 8] = [
    "#1f6feb", "#d1242f", "#1a7f37", "#9a6700", "#8250df", "#bf3989", "#0a7a8a", "#57606a",
];

/// Text safe inside SVG elements and attributes.
pub fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\'' => out += "&apos;",
            c => out.push(c),
        }
    }
    out
}

/// A line chart of per-mille series `(name, [(x, y)])` over one shared x range, y from 0 to 1000.
pub fn line_chart(
    title: &str,
    x_label: &str,
    y_label: &str,
    series: &[(String, Vec<(i64, u32)>)],
) -> String {
    let xs = series.iter().flat_map(|(_, s)| s.iter().map(|p| p.0));
    let (lo, hi) = (xs.clone().min().unwrap_or(0), xs.max().unwrap_or(0));
    let (w, h) = (WIDTH - LEFT - RIGHT, HEIGHT - TOP - BOTTOM);
    let x_at = |x: i64| match hi > lo {
        true => LEFT + ((i128::from(x - lo) * i128::from(w)) / i128::from(hi - lo)) as i64,
        false => LEFT + w / 2,
    };
    let y_at = |y: u32| TOP + (1000 - i64::from(y.min(1000))) * h / 1000;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{WIDTH}\" height=\"{HEIGHT}\" viewBox=\"0 0 {WIDTH} {HEIGHT}\" font-family=\"sans-serif\" font-size=\"12\">\n"
    );
    let _ = writeln!(
        svg,
        "<rect width=\"{WIDTH}\" height=\"{HEIGHT}\" fill=\"#ffffff\"/>"
    );
    let _ = writeln!(
        svg,
        "<text x=\"{LEFT}\" y=\"20\" font-size=\"14\">{}</text>",
        escape(title)
    );
    let (bottom, right) = (TOP + h, LEFT + w);
    let _ = writeln!(
        svg,
        "<path d=\"M{LEFT},{TOP} V{bottom} H{right}\" fill=\"none\" stroke=\"#57606a\"/>"
    );
    for v in [0, 500, 1000] {
        let y = y_at(v);
        let _ = writeln!(
            svg,
            "<text x=\"{}\" y=\"{}\" text-anchor=\"end\">{v}</text>",
            LEFT - 6,
            y + 4
        );
    }
    for x in [lo, hi] {
        let _ = writeln!(
            svg,
            "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\">{x}</text>",
            x_at(x),
            bottom + 16
        );
    }
    let _ = writeln!(
        svg,
        "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\">{}</text>",
        LEFT + w / 2,
        HEIGHT - 8,
        escape(x_label)
    );
    let _ = writeln!(
        svg,
        "<text transform=\"translate(14,{}) rotate(-90)\" text-anchor=\"middle\">{}</text>",
        TOP + h / 2,
        escape(y_label)
    );
    for (i, (name, points)) in series.iter().enumerate() {
        let colour = COLOURS[i % COLOURS.len()];
        let coords: Vec<String> = points
            .iter()
            .map(|&(x, y)| format!("{},{}", x_at(x), y_at(y)))
            .collect();
        let _ = writeln!(
            svg,
            "<polyline points=\"{}\" fill=\"none\" stroke=\"{colour}\" stroke-width=\"2\"/>",
            coords.join(" ")
        );
        let ly = TOP + 14 + 16 * i as i64;
        let _ = writeln!(
            svg,
            "<text x=\"{}\" y=\"{ly}\" text-anchor=\"end\" fill=\"{colour}\">{}</text>",
            right - 4,
            escape(name)
        );
    }
    svg + "</svg>\n"
}
