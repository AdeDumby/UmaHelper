//! The courses of the game's database, for the race simulator.

use anyhow::Result;
use rusqlite::Connection;

use crate::{
    layouts::{Layout, Layouts},
    race,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Course {
    pub id: u32,
    pub track_id: u32,
    pub track: String,
    pub meters: u32,
    pub dirt: bool,
    /// The database's number: 1 for the only layout, 2 inner, 3 outer.
    pub layout: u32,
    pub turn: Turn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Right,
    Left,
    Straight,
}

impl Turn {
    pub fn name(self) -> &'static str {
        match self {
            Self::Right => "Right",
            Self::Left => "Left",
            Self::Straight => "Straight",
        }
    }
}

impl Course {
    pub fn surface(&self) -> &'static str {
        if self.dirt { "Dirt" } else { "Turf" }
    }

    pub fn class(&self) -> &'static str {
        match self.meters {
            0..=1400 => "Sprint",
            1401..=1800 => "Mile",
            1801..=2400 => "Medium",
            _ => "Long",
        }
    }

    /// The distance as `trainees::GROUPS` numbers them.
    pub fn distance_group(&self) -> usize {
        match self.meters {
            0..=1400 => 0,
            1401..=1800 => 1,
            1801..=2400 => 2,
            _ => 3,
        }
    }

    /// The particular race run here, if it is known.
    pub fn event(&self) -> Option<u16> {
        race::event_for(self.track_id, self.meters, usize::from(self.dirt))
    }

    pub fn layout_name(&self) -> Option<&'static str> {
        match self.layout {
            2 => Some("Inner"),
            3 => Some("Outer"),
            4 => Some("Outer to inner"),
            _ => None,
        }
    }

    /// Where its corners and slopes are: from the downloaded course data, or
    /// failing that what has been entered by hand.
    pub fn shape(&self, layouts: &Layouts) -> Option<Layout> {
        layouts
            .get(self.id)
            .cloned()
            .or_else(|| race::layout_of(self.track_id, self.meters, usize::from(self.dirt)))
    }
}

pub fn read(db: &Connection) -> Result<Vec<Course>> {
    let mut query = db.prepare(
        "select c.id, c.race_track_id, coalesce(t.text, ''), c.distance, c.ground, c.inout, c.turn
         from race_course_set c
         left join text_data t on t.category = 34 and t.\"index\" = c.race_track_id
         order by c.race_track_id, c.ground, c.distance, c.inout",
    )?;
    let courses = query
        .query_map([], |r| {
            Ok(Course {
                id: r.get(0)?,
                track_id: r.get(1)?,
                track: r.get::<_, String>(2)?.replace(" Racecourse", ""),
                meters: r.get(3)?,
                dirt: r.get::<_, u32>(4)? == 2,
                layout: r.get(5)?,
                turn: match r.get::<_, u32>(6)? {
                    1 => Turn::Right,
                    2 => Turn::Left,
                    _ => Turn::Straight,
                },
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(courses)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_courses_and_knows_the_shape_of_one() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "create table race_course_set
               (id, race_track_id, distance, ground, inout, turn);
             insert into race_course_set values (10504, 10005, 2000, 1, 2, 1), (10508, 10005, 1200, 2, 1, 1);
             create table text_data (category, \"index\", text);
             insert into text_data values (34, 10005, 'Nakayama Racecourse');",
        )
        .unwrap();
        let courses = read(&db).unwrap();
        assert_eq!(courses.len(), 2);
        let nakayama = courses.iter().find(|c| c.id == 10504).unwrap();
        assert_eq!(nakayama.track, "Nakayama");
        assert_eq!((nakayama.class(), nakayama.surface()), ("Medium", "Turf"));
        assert_eq!(nakayama.layout_name(), Some("Inner"));
        let none = Layouts::default();
        assert!(nakayama.shape(&none).is_some());
        assert!(
            courses
                .iter()
                .find(|c| c.id == 10508)
                .unwrap()
                .shape(&none)
                .is_none()
        );
    }
}
