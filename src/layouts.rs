//! Where the corners and slopes of every course are, from the community's
//! course data (the same that the Umalator race simulator uses), which is
//! downloaded to this PC, not shipped with the program.

use std::{collections::HashMap, fs, path::Path};

use anyhow::{Context, Result, ensure};
use serde_json::Value;

/// Where it is kept in the data folder.
pub const FILE: &str = "course_data.json";

pub const URL: &str =
    "https://raw.githubusercontent.com/alpha123/uma-tools/master/umalator-global/course_data.json";

/// Where a course's corners and slopes are, in metres.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    /// Start, end and number of each corner; the last is the final corner.
    pub corners: Vec<(u32, u32, u32)>,
    pub uphill: Vec<(u32, u32)>,
    pub downhill: Vec<(u32, u32)>,
}

/// The layouts of the courses, by the id of the game's `race_course_set`.
#[derive(Clone, Debug, Default)]
pub struct Layouts(HashMap<u32, Layout>);

impl Layouts {
    pub fn open(file: &Path) -> Self {
        fs::read(file)
            .ok()
            .and_then(|bytes| Self::parse(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn get(&self, course: u32) -> Option<&Layout> {
        self.0.get(&course)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let data: Value = serde_json::from_slice(bytes).context("not course data")?;
        let courses = data.as_object().context("not course data")?;
        let number = |v: &Value, key: &str| v.get(key).and_then(Value::as_i64);
        let mut all = HashMap::new();
        for (id, course) in courses {
            let Ok(id) = id.parse::<u32>() else { continue };
            let list = |key: &str| course.get(key).and_then(Value::as_array);
            let mut corners = Vec::new();
            for (n, corner) in list("corners").into_iter().flatten().enumerate() {
                let (Some(start), Some(length)) =
                    (number(corner, "start"), number(corner, "length"))
                else {
                    continue;
                };
                let (start, end) = (start.max(0) as u32, (start + length).max(0) as u32);
                corners.push((start, end, n as u32 + 1));
            }
            corners.sort_unstable();
            for (n, corner) in corners.iter_mut().enumerate() {
                corner.2 = n as u32 + 1;
            }
            let (mut uphill, mut downhill) = (Vec::new(), Vec::new());
            for slope in list("slopes").into_iter().flatten() {
                let (Some(start), Some(length), Some(grade)) = (
                    number(slope, "start"),
                    number(slope, "length"),
                    number(slope, "slope"),
                ) else {
                    continue;
                };
                let part = (start.max(0) as u32, (start + length).max(0) as u32);
                if grade > 0 {
                    uphill.push(part);
                } else if grade < 0 {
                    downhill.push(part);
                }
            }
            all.insert(
                id,
                Layout {
                    corners,
                    uphill,
                    downhill,
                },
            );
        }
        ensure!(!all.is_empty(), "no courses in that data");
        Ok(Self(all))
    }
}

/// Downloads the data to `file`, if it really is course data.
pub fn fetch(file: &Path) -> Result<()> {
    let mut response = ureq::get(URL)
        .header("User-Agent", "UmaHelper (github.com/AdeDumby/UmaHelper)")
        .call()?;
    let bytes = response
        .body_mut()
        .with_config()
        .limit(5_000_000)
        .read_to_vec()?;
    Layouts::parse(&bytes)?;
    let tmp = file.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(tmp, file)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DATA: &str = r#"{"10504":{"corners":[{"length":250,"start":375},{"length":250,"start":625}],
        "slopes":[{"length":110,"slope":20000,"start":125},{"length":400,"slope":-15000,"start":625}]},
        "junk":{}}"#;

    #[test]
    fn reads_corners_and_slopes() {
        let layouts = Layouts::parse(DATA.as_bytes()).unwrap();
        let nakayama = layouts.get(10504).unwrap();
        assert_eq!(nakayama.corners, [(375, 625, 1), (625, 875, 2)]);
        assert_eq!(nakayama.uphill, [(125, 235)]);
        assert_eq!(nakayama.downhill, [(625, 1025)]);
        assert!(layouts.get(1).is_none());
        assert!(Layouts::parse(b"{}").is_err());
    }
}
