//! What each choice in a card's training events gives. The game's database only
//! has the events' titles; the choices come from umamusu.wiki (CC BY-SA).

use std::{collections::BTreeMap, thread, time::Duration};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::skills::{self, Skills};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    /// Empty for an event that asks nothing.
    pub text: String,
    /// As the wiki writes it, skills still being `<skill:123>`.
    pub effect: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EventInfo {
    pub note: String,
    pub choices: Vec<Choice>,
}

/// By the game's story id.
pub type Events = BTreeMap<u32, EventInfo>;

/// The most rows the wiki gives at once.
const PAGE: usize = 500;

/// Fetches every event, a page at a time. `get` performs one request.
pub fn fetch(get: impl Fn(&[(&str, &str)]) -> Result<Vec<u8>>) -> Result<Events> {
    let mut events = Events::new();
    for (table, fields, order) in [
        (
            "Game_Training_Event_Choice",
            "_pageName=page,number,text_en,description",
            "_pageName,number",
        ),
        (
            "Game_Training_Event",
            "_pageName=page,description",
            "_pageName",
        ),
    ] {
        let mut offset = 0;
        loop {
            let (limit, from) = (PAGE.to_string(), offset.to_string());
            let body = get(&[
                ("action", "cargoquery"),
                ("format", "json"),
                ("tables", table),
                ("fields", fields),
                ("order_by", order),
                ("limit", &limit),
                ("offset", &from),
            ])?;
            let rows = add(&mut events, table == "Game_Training_Event_Choice", &body)?;
            if rows < PAGE {
                break;
            }
            offset += PAGE;
            // The wiki is run by fans: never hurry.
            thread::sleep(Duration::from_millis(500));
        }
    }
    ensure!(!events.is_empty(), "the wiki listed no events");
    Ok(events)
}

/// Adds one answer's rows and says how many there were.
fn add(events: &mut Events, choices: bool, body: &[u8]) -> Result<usize> {
    let answer: Value = serde_json::from_slice(body).context("the wiki's answer isn't JSON")?;
    let rows = answer["cargoquery"]
        .as_array()
        .context("the wiki didn't answer with a list")?;
    for row in rows {
        let row = &row["title"];
        let field = |name: &str| clean(row[name].as_str().unwrap_or_default());
        let page = row["page"].as_str().unwrap_or_default();
        let Some(id) = page.rsplit('/').next().and_then(|id| id.parse().ok()) else {
            continue;
        };
        let note = field("description");
        if choices {
            let choice = Choice {
                text: field("text en"),
                effect: note,
            };
            events.entry(id).or_default().choices.push(choice);
        } else if !note.is_empty() {
            events.entry(id).or_default().note = note;
        }
    }
    Ok(rows.len())
}

/// Takes the wiki's markup out.
fn clean(text: &str) -> String {
    let mut text = text.to_owned();
    for (from, to) in [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#039;", "'"),
        ("&amp;", "&"),
        ("<br />", "\n"),
        ("<br/>", "\n"),
        ("<br>", "\n"),
        ("'''", ""),
        ("''", ""),
    ] {
        text = text.replace(from, to);
    }
    let lines: Vec<_> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    lines.join("\n")
}

/// The ids of the skills an effect mentions.
pub fn skills_in(effect: &str) -> impl Iterator<Item = u32> {
    effect
        .split("<skill:")
        .skip(1)
        .filter_map(|part| part.split('>').next()?.parse().ok())
}

/// The effect with skills by name.
pub fn readable(effect: &str, names: &Skills) -> String {
    let mut text = effect.to_owned();
    for id in skills_in(effect) {
        let tag = format!("<skill:{id}>");
        text = text.replace(&tag, &skills::name(names, id));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::Skill;

    /// Two rows as the wiki answered them.
    const ANSWER: &str = r#"{"cargoquery":[
        {"title":{"page":"Game:Training Events/830001002","number":"2",
                  "text en":"The teacups!",
                  "description":"Energy +20, Bond +5, '''Ends chain event'''"}},
        {"title":{"page":"Game:Training Events/830001003","number":"0","text en":"",
                  "description":"'''On Success:''' <skill:200511> Hint +3<br>\n'''On Failure:''' Speed +5"}}
    ]}"#;

    #[test]
    fn reads_the_wikis_rows() {
        let events = fetch(|query| {
            let choices = query.contains(&("tables", "Game_Training_Event_Choice"));
            let none = r#"{"cargoquery":[]}"#;
            Ok(if choices { ANSWER } else { none }.into())
        })
        .unwrap();
        let second = &events[&830001002].choices[0];
        assert_eq!(second.text, "The teacups!");
        assert_eq!(second.effect, "Energy +20, Bond +5, Ends chain event");

        let last = &events[&830001003].choices[0];
        assert_eq!(skills_in(&last.effect).collect::<Vec<_>>(), [200511]);
        let skill = Skill {
            fits: None,
            rarely: None,
            when: None,
            stats: None,
            icon: 0,
            name: "In Body and Mind".into(),
            description: String::new(),
            rarity: 2,
        };
        assert_eq!(
            readable(&last.effect, &Skills::from([(200511, skill)])),
            "On Success: In Body and Mind Hint +3\nOn Failure: Speed +5"
        );
    }

    #[test]
    fn an_error_page_is_not_a_list() {
        assert!(fetch(|_| Ok(r#"{"error":{}}"#.into())).is_err());
    }
}
