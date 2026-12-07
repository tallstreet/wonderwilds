use super::*;
#[derive(Deserialize)]
struct Pack {
    chapters: Vec<Chapter>,
}
#[derive(Deserialize)]
struct Chapter {
    key: String,
    entry: String,
    home: String,
    gate: String,
    ready: String,
    person: String,
    practice: String,
    context: String,
    arrival: String,
    finds: Vec<Find>,
}
#[derive(Deserialize)]
struct Find {
    id: String,
    location: String,
    label: String,
    clue: String,
}
fn pack() -> &'static Pack {
    static PACK: std::sync::OnceLock<Pack> = std::sync::OnceLock::new();
    PACK.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../../../content/campaign/chapter-play.v1.json"
        ))
        .expect("bundled chapter exploration is valid")
    })
}
pub(super) fn actions(def: &CampaignDefinition) -> Vec<ActionDefinition> {
    let mut actions = def.actions.clone();
    for a in &mut actions {
        if let Some(chapter) = pack().chapters.iter().find(|chapter| chapter.entry == a.id) {
            a.dialogue = vec![Dialogue {
                speaker: chapter.person.clone(),
                text: chapter.arrival.clone(),
            }];
        }
        if pack().chapters.iter().any(|chapter| chapter.entry == a.id)
            || ["bridge_mounts", "bloom_beds"].contains(&a.id.as_str())
        {
            a.requires_flags.clear();
        }
        if a.id == "accord_lines" {
            a.requires_flags = vec!["vell_answered".into()];
        }
        let location = match a.id.as_str() {
            "harvest_gear_ridge" => Some("garland_ridge"),
            "harvest_gear_canal" => Some("courier_pond"),
            "beacon_lens_ridge" => Some("shell_beach"),
            "beacon_lens_tunnel" => Some("hidden_tide_garden"),
            _ => None,
        };
        if let Some(location) = location {
            a.location = location.into();
            a.kind = "gather".into();
        }
        if let Some(chapter) = pack().chapters.iter().find(|chapter| chapter.gate == a.id) {
            a.requires_flags
                .push(format!("explore_study_{}", chapter.key));
        }
    }
    let Some(template) = def.actions.iter().find(|a| a.id == "bridge_gather") else {
        return actions;
    };
    for chapter in &pack().chapters {
        for find in &chapter.finds {
            let mut action = template.clone();
            action.id = format!("explore_find_{}", find.id);
            action.label = find.label.clone();
            action.location = find.location.clone();
            action.mission = format!("{}-discovery", chapter.key);
            // Finds can be noticed while roaming, before taking up a local mission.
            action.requires_flags = vec!["starter_chosen".into()];
            action.forbids_flags = vec![action.id.clone()];
            action.grants_flags = vec![action.id.clone()];
            action.grant_id.clear();
            action.rewards.clear();
            action.dialogue = vec![Dialogue {
                speaker: chapter.person.clone(),
                text: find.clue.clone(),
            }];
            actions.push(action);
        }
        let mut study = template.clone();
        study.id = format!("explore_study_{}", chapter.key);
        study.label = chapter.practice.clone();
        study.location = chapter.home.clone();
        study.kind = "learn".into();
        study.learning = true;
        study.learning_context = Some(chapter.context.clone());
        study.mission = format!("{}-discovery", chapter.key);
        study.requires_flags = chapter
            .finds
            .iter()
            .map(|find| format!("explore_find_{}", find.id))
            .chain([chapter.ready.clone()])
            .collect();
        study.forbids_flags = vec![study.id.clone()];
        study.grants_flags = vec![study.id.clone()];
        study.grant_id.clear();
        study.rewards.clear();
        study.dialogue = vec![Dialogue {
            speaker: chapter.person.clone(),
            text: chapter.context.clone(),
        }];
        actions.push(study);
    }
    actions
}
