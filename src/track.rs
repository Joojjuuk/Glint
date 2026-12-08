//! Anchor track: reads the CSV of `glint run --track`, whose header is `HEADER`.

use std::collections::HashMap;

use crate::sim::ANCHORS;

/// One track row: the anchor is at `pos` (x, y, z) at instant `t` (s).
#[derive(Debug, Clone, PartialEq)]
pub struct Motion {
    pub anchor: String,
    pub t: f64,
    pub pos: [f64; 3],
}

const HEADER: &str = "t,anchor,x,y,z";

/// Parses the track. Error = (line, message); line 0 means the whole file.
pub fn parse(source: &str) -> Result<Vec<Motion>, (usize, String)> {
    let mut lines = source.lines().enumerate().map(|(i, l)| (i + 1, l.trim()));
    match lines.next() {
        Some((_, HEADER)) => {}
        Some((n, l)) => return Err((n, format!("header must be `{HEADER}`, got `{l}`"))),
        None => return Err((0, format!("empty file; the header is `{HEADER}`"))),
    }
    let mut motions: Vec<Motion> = Vec::new();
    let mut last_t: HashMap<String, f64> = HashMap::new();
    for (n, l) in lines {
        if l.is_empty() {
            continue;
        }
        let fields: Vec<&str> = l.split(',').map(str::trim).collect();
        let [t, anchor, x, y, z] = fields[..] else {
            return Err((n, format!("expected 5 fields ({HEADER}), got {}", fields.len())));
        };
        let num = |s: &str| s.parse::<f64>().ok().filter(|v| v.is_finite());
        let (Some(t), Some(x), Some(y), Some(z)) = (num(t), num(x), num(y), num(z)) else {
            return Err((n, "t, x, y and z must be numbers".into()));
        };
        if t < 0.0 {
            return Err((n, format!("negative t ({t})")));
        }
        if !ANCHORS.contains(&anchor) {
            return Err((n, format!("unknown anchor `{anchor}`")));
        }
        if let Some(&prev) = last_t.get(anchor) {
            if t < prev {
                return Err((n, format!("t {t} out of order: anchor `{anchor}` is already at {prev}")));
            }
        }
        last_t.insert(anchor.to_string(), t);
        motions.push(Motion { anchor: anchor.to_string(), t, pos: [x, y, z] });
    }
    Ok(motions)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(source: &str) -> (usize, String) {
        parse(source).expect_err("should fail")
    }

    #[test]
    fn reads_rows_in_order() {
        let motions = parse(&format!("{HEADER}\n0,hand,1,2,3\n0.5,hand,4,5,6\n")).expect("parses");
        assert_eq!(motions.len(), 2);
        assert_eq!(motions[1], Motion { anchor: "hand".into(), t: 0.5, pos: [4.0, 5.0, 6.0] });
    }

    #[test]
    fn wrong_header_points_to_line_1() {
        assert_eq!(error("t,x,y,z\n").0, 1);
    }

    #[test]
    fn unknown_anchor_points_to_line() {
        let (n, msg) = error(&format!("{HEADER}\n0,hand,0,0,0\n0.1,nope,0,0,0\n"));
        assert_eq!(n, 3);
        assert!(msg.contains("unknown anchor `nope`"), "{msg}");
    }

    #[test]
    fn t_out_of_order_points_to_line() {
        let (n, msg) = error(&format!("{HEADER}\n0.2,hand,0,0,0\n0.1,hand,0,0,0\n"));
        assert_eq!(n, 3);
        assert!(msg.contains("out of order"), "{msg}");
    }

    #[test]
    fn order_is_per_anchor() {
        assert!(parse(&format!("{HEADER}\n0.2,hand,0,0,0\n0.1,root,0,0,0\n")).is_ok());
    }

    #[test]
    fn non_number_field_points_to_line() {
        assert_eq!(error(&format!("{HEADER}\n0,hand,a,0,0\n")).0, 2);
        assert_eq!(error(&format!("{HEADER}\n0,hand,0,0\n")).0, 2);
    }
}
