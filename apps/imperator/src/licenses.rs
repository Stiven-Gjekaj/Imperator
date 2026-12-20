//! The list of all licenses, as plain lines for the window.

const ASSETS: &str = include_str!("../../../assets/LICENSES.md");
const CRATES: &str = include_str!("../../../assets/CRATES.txt");

pub fn lines() -> Vec<String> {
    let mut lines = Vec::new();
    let mut text = String::new();
    for line in ASSETS.lines().chain([""]) {
        let line = line.trim();
        let alone = line.is_empty() || line.starts_with(['|', '#']);
        if alone && !text.is_empty() {
            lines.push(std::mem::take(&mut text));
            lines.push(String::new());
        }
        if let Some(row) = line.strip_prefix('|') {
            let cells = row.trim_end_matches('|').split('|');
            let cells: Vec<String> = cells.map(|cell| plain(cell.trim())).collect();
            let head = ["Asset", "Part", "---"].contains(&cells[0].as_str());
            if !head {
                lines.push(format!("{}: {}", cells[0], cells[1..].join(" / ")));
            }
        } else if line.starts_with('#') {
            lines.push(String::new());
            lines.push(plain(line.trim_start_matches('#').trim()).to_uppercase());
        } else if !line.is_empty() {
            if !text.is_empty() {
                text.push(' ');
            }
            text += &plain(line);
        }
    }
    lines.push(String::new());
    lines.extend(CRATES.lines().map(str::to_string));
    // Two empty lines together look like the end of the list.
    lines.dedup_by(|a, b| a.is_empty() && b.is_empty());
    let first = lines.iter().position(|line| !line.is_empty());
    lines.drain(..first.unwrap_or(0));
    lines
}

/// Removes the signs of Markdown, and keeps the name of a link.
fn plain(text: &str) -> String {
    let mut plain = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('[') {
        let link = rest[start..].split_once("](").and_then(|(name, after)| {
            let (_, after) = after.split_once(')')?;
            Some((&name[1..], after))
        });
        let Some((name, after)) = link else { break };
        plain += &rest[..start];
        plain += name;
        rest = after;
    }
    plain += rest;
    plain.replace('`', "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_has_no_signs_of_markdown() {
        let text = plain("See [the `site`](https://a.b), `pieces` and [more](c).");
        assert_eq!(text, "See the site, pieces and more.");
        assert_eq!(plain("a [b] c"), "a [b] c");
    }

    #[test]
    fn each_asset_and_each_crate_has_a_line() {
        let lines = lines();
        let rows = ASSETS.lines().filter(|line| line.starts_with('|')).count();
        let heads = ASSETS
            .lines()
            .filter(|line| line.starts_with("|---"))
            .count();
        let crates = CRATES.lines().count();
        let full = lines.iter().filter(|line| line.contains(": ")).count();
        assert!(full >= rows - 2 * heads + crates);
        assert!(
            lines
                .iter()
                .all(|line| !line.contains("](") && !line.starts_with('|'))
        );
    }
}
