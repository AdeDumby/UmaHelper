//! Champions Meetings that are announced but not in the game's data yet,
//! read from Game8's Champions Meeting guide. Fetching is best effort: if the
//! page changes shape or can't be reached, the races already known stay.

use std::{fs, path::Path};

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

pub const FILE: &str = "upcoming_cms.json";
const URL: &str = "https://game8.co/games/Umamusume-Pretty-Derby/archives/541155";

/// One announced meeting, as the game's database numbers things.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Meeting {
    pub cup: String,
    pub track: String,
    pub dirt: bool,
    pub meters: u32,
    /// 1 right, 2 left.
    pub turn: u32,
    /// 1 straight or dirt, 2 inner, 3 outer; 0 if not said.
    pub inout: u32,
    pub season: u32,
    pub weather: u32,
    pub ground: u32,
}

const CUPS: [&str; 12] = [
    "Taurus",
    "Gemini",
    "Cancer",
    "Leo",
    "Virgo",
    "Libra",
    "Scorpio",
    "Sagittarius",
    "Capricorn",
    "Aquarius",
    "Pisces",
    "Aries",
];

fn word_at(text: &str, from: usize, list: &[(&str, u32)]) -> Option<u32> {
    let rest = &text[from..];
    list.iter()
        .filter_map(|(w, v)| rest.find(w).map(|at| (at, *v)))
        .min()
        .map(|(_, v)| v)
}

/// Turns a page into plain text: tags dropped, spaces folded.
fn plain(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let mut inside = false;
    for c in html.chars() {
        match c {
            '<' => {
                inside = true;
                out.push(' ');
            }
            '>' => inside = false,
            _ if !inside => out.push(if c == '\u{a0}' { ' ' } else { c }),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Finds every "Tokyo Turf 2,000m (Medium), Left/Outer" with the season,
/// weather and ground that follow it, and the cup named before it.
pub fn parse(text: &str) -> Vec<Meeting> {
    let text = plain(text);
    let mut found: Vec<Meeting> = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find("m (") {
        let end = from + at;
        from = end + 3;
        let head = &text[..end];
        let digits: String = head
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_digit() || *c == ',')
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let Ok(meters) = digits.replace(',', "").parse::<u32>() else {
            continue;
        };
        let before = head[..head.len() - digits.len()].trim_end();
        let (before, dirt) = if let Some(b) = before.strip_suffix("Turf") {
            (b, false)
        } else if let Some(b) = before.strip_suffix("Dirt") {
            (b, true)
        } else {
            continue;
        };
        let Some(track) = before.split_whitespace().last() else {
            continue;
        };
        let after = &text[end..text.len().min(end + 260)];
        let Some(comma) = after.find("), ") else {
            continue;
        };
        let side = &after[comma + 3..];
        let turn = if side.starts_with("Right") {
            1
        } else if side.starts_with("Left") {
            2
        } else {
            continue;
        };
        let inout = match side.get(5..).unwrap_or("") {
            s if s.starts_with("/Inner") => 2,
            s if s.starts_with("/Outer") => 3,
            _ => 0,
        };
        let seasons = [
            ("Spring", 1),
            ("Summer", 2),
            ("Fall", 3),
            ("Autumn", 3),
            ("Winter", 4),
        ];
        let weathers = [("Sunny", 1), ("Cloudy", 2), ("Rainy", 3), ("Snowy", 4)];
        let grounds = [
            ("Firm", 1),
            ("Good", 2),
            ("Yielding", 3),
            ("Soft", 4),
            ("Heavy", 4),
        ];
        let (Some(season), Some(weather), Some(ground)) = (
            word_at(after, comma, &seasons),
            word_at(after, comma, &weathers),
            word_at(after, comma, &grounds),
        ) else {
            continue;
        };
        // The cup named last before it, within a short way.
        let window = &head[head.len().saturating_sub(700)..];
        let Some(cup) = CUPS
            .iter()
            .filter_map(|c| window.rfind(&format!("{c} Cup")).map(|at| (at, *c)))
            .max()
            .map(|(_, c)| format!("{c} Cup"))
        else {
            continue;
        };
        let meeting = Meeting {
            cup,
            track: track.into(),
            dirt,
            meters,
            turn,
            inout,
            season,
            weather,
            ground,
        };
        if !found.contains(&meeting) {
            found.push(meeting);
        }
    }
    found
}

/// Downloads the guide and keeps what it announces in `dir`.
pub fn fetch(dir: &Path) -> Result<usize> {
    let mut response = ureq::get(URL)
        .header("User-Agent", "UmaHelper (github.com/AdeDumby/UmaHelper)")
        .call()?;
    let page = response
        .body_mut()
        .with_config()
        .limit(5_000_000)
        .read_to_string()?;
    let found = parse(&page);
    ensure!(!found.is_empty(), "no Champions Meetings on that page");
    fs::write(dir.join(FILE), serde_json::to_vec_pretty(&found)?)?;
    Ok(found.len())
}

pub fn load(dir: &Path) -> Vec<Meeting> {
    fs::read(dir.join(FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_announced_meetings() {
        let page = "<p>Upcoming</p><h3>Sagittarius Cup</h3> Race Conditions: Nakayama Turf 2,500m (Long), \
            Right/Inner <b>Winter Icon Winter, Sunny Sunny, Firm Ground</b> Similar Races: Arima Kinen \
            <h3>Pisces Cup</h3> Hanshin Turf 3,200m (Long), Right Spring Icon Spring, Sunny IconRainy, Heavy Ground \
            Aquarius Cup Tokyo Dirt 1,600m (Mile), Left Winter, Sunny, Firm Ground";
        let found = parse(page);
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].cup, "Sagittarius Cup");
        assert_eq!(
            (
                found[0].track.as_str(),
                found[0].meters,
                found[0].inout,
                found[0].season
            ),
            ("Nakayama", 2500, 2, 4)
        );
        assert_eq!(
            (found[1].inout, found[1].weather, found[1].ground),
            (0, 1, 4)
        );
        assert!(found[2].dirt && found[2].turn == 2);
    }

    #[test]
    fn ignores_pages_without_meetings() {
        assert!(parse("<p>Nothing here, 100m (x)</p>").is_empty());
    }
}
