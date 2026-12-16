//! Sparks: what an Uma can pass on to her runs, as the Inspiration tab shows
//! them, and the parents she got them from.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    /// Blue: a stat.
    Blue,
    /// Pink: a track, distance or style aptitude.
    Pink,
    /// Green: the unique skill.
    Green,
    /// White: other skills, races and scenarios.
    #[default]
    White,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Blue, Kind::Pink, Kind::Green, Kind::White];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Blue => "Stat",
            Kind::Pink => "Aptitude",
            Kind::Green => "Unique skill",
            Kind::White => "Skill / race",
        }
    }

    /// The colour of the box in the game.
    pub fn color(self) -> [u8; 3] {
        match self {
            Kind::Blue => [55, 185, 244],
            Kind::Pink => [255, 151, 198],
            Kind::Green => [162, 219, 72],
            Kind::White => [236, 235, 236],
        }
    }
}

pub const STATS: [&str; 5] = ["Speed", "Stamina", "Power", "Guts", "Wit"];
pub const APTITUDES: [&str; 10] = [
    "Turf", "Dirt", "Sprint", "Mile", "Medium", "Long", "Front", "Pace", "Late", "End",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spark {
    pub kind: Kind,
    pub name: String,
    /// 1 to 3.
    pub stars: u8,
    /// The skill it is, for those that are skills.
    #[serde(default)]
    pub skill: Option<u32>,
}

/// One group of sparks on the screen: her own, or a parent's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
    /// Her own sparks; the others belong to a parent.
    pub own: bool,
    pub sparks: Vec<Spark>,
}

/// One of the two parents ("Legacy Origin").
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parent {
    /// Which outfit she is, once told from her unique skill or chosen by hand.
    #[serde(default)]
    pub trainee: Option<u32>,
    pub sparks: Vec<Spark>,
}

impl Parent {
    /// The name of her unique skill, if that spark has been seen.
    pub fn unique(&self) -> Option<&str> {
        self.sparks
            .iter()
            .find(|s| s.kind == Kind::Green)
            .map(|s| s.name.as_str())
    }
}

/// Adds the spark, or updates the stars of the one with that name.
pub fn merge(into: &mut Vec<Spark>, spark: &Spark) {
    match into
        .iter_mut()
        .find(|s| s.kind == spark.kind && s.name.eq_ignore_ascii_case(&spark.name))
    {
        Some(old) => {
            old.stars = spark.stars;
            old.skill = spark.skill.or(old.skill);
        }
        None => into.push(spark.clone()),
    }
}

/// Puts a block's sparks with the right parent: the one with the same unique
/// skill, a new one if there is room, or else the latest.
pub fn merge_parent(parents: &mut Vec<Parent>, block: &Block) {
    let unique = block.sparks.iter().find(|s| s.kind == Kind::Green);
    let index = unique
        .and_then(|u| {
            parents
                .iter()
                .position(|p| p.unique().is_some_and(|n| n.eq_ignore_ascii_case(&u.name)))
        })
        .or_else(|| {
            // Cut off at the top: it goes with the last parent.
            (unique.is_none() && !parents.is_empty()).then(|| parents.len() - 1)
        });
    let parent = match index {
        Some(i) => &mut parents[i],
        None => {
            parents.push(Parent::default());
            parents.last_mut().expect("just pushed")
        }
    };
    for spark in &block.sparks {
        merge(&mut parent.sparks, spark);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spark(kind: Kind, name: &str, stars: u8) -> Spark {
        Spark {
            kind,
            name: name.into(),
            stars,
            skill: None,
        }
    }

    #[test]
    fn blocks_join_their_parent() {
        let mut parents = Vec::new();
        let first = Block {
            own: false,
            sparks: vec![
                spark(Kind::Blue, "Speed", 2),
                spark(Kind::Green, "Red Shift", 1),
            ],
        };
        merge_parent(&mut parents, &first);
        // The next screenshot starts mid-way, and has the same parent's green.
        let again = Block {
            own: false,
            sparks: vec![
                spark(Kind::Green, "Red Shift", 1),
                spark(Kind::White, "Moxie", 2),
            ],
        };
        merge_parent(&mut parents, &again);
        assert_eq!(parents.len(), 1);
        assert_eq!(parents[0].sparks.len(), 3);
        let other = Block {
            own: false,
            sparks: vec![spark(Kind::Green, "Budding Blossom", 3)],
        };
        merge_parent(&mut parents, &other);
        assert_eq!(parents.len(), 2);
        // A block with no green belongs to the last one.
        let cut = Block {
            own: false,
            sparks: vec![spark(Kind::White, "Head-On", 1)],
        };
        merge_parent(&mut parents, &cut);
        assert_eq!(parents.len(), 2);
        assert_eq!(parents[1].sparks.len(), 2);
    }

    #[test]
    fn restating_a_spark_updates_its_stars() {
        let mut sparks = vec![spark(Kind::White, "Moxie", 1)];
        merge(&mut sparks, &spark(Kind::White, "moxie", 3));
        assert_eq!(sparks.len(), 1);
        assert_eq!(sparks[0].stars, 3);
    }
}
