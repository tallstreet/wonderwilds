//! Pure, deterministic Rescue Club (Clover Valley) gameplay. HTTP authentication,
//! server assessment and transactional persistence surround this boundary.
//!
//! Mission completion and practice are learning-gated: the domain only commits
//! them through `apply` with `verified_learning`, which the API supplies after a
//! server-assessed curriculum activity. The browser never invents correctness,
//! rewards or growth.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub mod affinity;
pub mod collection_evolution;
pub mod encounter;
pub mod exploration;
pub mod forms;
pub mod hm_world;
pub mod link_cable;
pub mod secrets;
pub mod social;
pub mod sound_swap;
pub mod starter;
pub mod tricks;

pub use starter::adopt_with_starter;

pub const RULES_VERSION: &str = "club-rules-1";
pub const WORLD_WIDTH: u32 = 416;
pub const WORLD_HEIGHT: u32 = 240;
pub const MAX_ABILITY_CHARGES: u32 = 4;
const XP_CAP_MULTIPLIER: u32 = 1;

fn default_ability_charges() -> u32 {
    MAX_ABILITY_CHARGES
}

fn default_one() -> u32 {
    1
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClubDefinition {
    pub version: String,
    #[serde(rename = "startScene")]
    pub start_scene: String,
    #[serde(rename = "starterFriend")]
    pub starter_friend: String,
    #[serde(rename = "patchItem")]
    pub patch_item: String,
    #[serde(rename = "pickupXp")]
    pub pickup_xp: u32,
    #[serde(rename = "giftXp")]
    pub gift_xp: u32,
    #[serde(rename = "levelXp")]
    pub level_xp: Vec<u32>,
    pub stages: Vec<Stage>,
    pub companions: BTreeMap<String, CompanionDef>,
    pub items: BTreeMap<String, ItemDef>,
    pub training: TrainingDef,
    pub scenes: BTreeMap<String, SceneDef>,
    pub missions: Vec<MissionDef>,
    #[serde(rename = "starterChoices", default)]
    pub starter_choices: Vec<String>,
    #[serde(rename = "maxAbilityCharges", default = "default_ability_charges")]
    pub max_ability_charges: u32,
    #[serde(default)]
    pub tricks: BTreeMap<String, TrickDef>,
    #[serde(default)]
    pub forms: BTreeMap<String, FormDef>,
    #[serde(default)]
    pub curios: BTreeMap<String, CurioDef>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrickDef {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub companion_type: String,
    pub description: String,
    #[serde(rename = "unlockLevel", default = "default_one")]
    pub unlock_level: u32,
    #[serde(rename = "chargeCost", default = "default_one")]
    pub charge_cost: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormDef {
    pub id: String,
    pub name: String,
    #[serde(rename = "companionId")]
    pub companion_id: String,
    pub description: String,
    #[serde(rename = "minLevel", default = "default_one")]
    pub min_level: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art: Option<String>,
    #[serde(
        rename = "badgeRequired",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub badge_required: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CurioDef {
    pub id: String,
    pub name: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShortcutDef {
    pub id: String,
    pub label: String,
    #[serde(
        rename = "requiredFriend",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub required_friend: Option<String>,
    #[serde(
        rename = "requiredType",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub required_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(
        rename = "unlockedText",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub unlocked_text: Option<String>,
    #[serde(
        rename = "rewardItem",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub reward_item: Option<String>,
    #[serde(rename = "rewardXp", default)]
    pub reward_xp: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curio: Option<String>,
    #[serde(
        rename = "obstacleKind",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub obstacle_kind: Option<String>,
    #[serde(default)]
    pub x: u32,
    #[serde(default)]
    pub y: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecretDef {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(
        rename = "requiredFriend",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub required_friend: Option<String>,
    #[serde(default)]
    pub x: u32,
    #[serde(default)]
    pub y: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stage {
    pub level: u32,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompanionDef {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub companion_type: String,
    pub home: String,
    pub description: String,
    pub ability: String,
    pub hint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default)]
    pub starter: bool,
    #[serde(default)]
    pub tricks: Vec<String>,
    #[serde(default)]
    pub forms: Vec<String>,
    #[serde(
        rename = "favoriteType",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub favorite_type: Option<String>,
    #[serde(rename = "strongAgainst", default)]
    pub strong_against: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemDef {
    pub id: String,
    pub name: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art: Option<String>,
    #[serde(rename = "giftText", default)]
    pub gift_text: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrainingDef {
    pub xp: u32,
    pub title: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneDef {
    pub id: String,
    pub name: String,
    pub region: String,
    pub spawn: [u32; 2],
    #[serde(default)]
    pub arrivals: BTreeMap<String, [u32; 2]>,
    #[serde(default)]
    pub entities: Vec<EntityDef>,
    #[serde(default)]
    pub shortcuts: Vec<ShortcutDef>,
    #[serde(default)]
    pub secrets: Vec<SecretDef>,
    #[serde(rename = "wildCompanions", default)]
    pub wild_companions: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntityDef {
    pub id: String,
    pub kind: String,
    pub x: u32,
    pub y: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dialogue: Option<String>,
}

impl EntityDef {
    pub fn display_name(&self) -> String {
        self.name
            .clone()
            .or_else(|| self.label.clone())
            .unwrap_or_else(|| self.id.clone())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClueDef {
    pub id: String,
    pub scene: String,
    pub entity: String,
    pub prompt: String,
    pub solved: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friend: Option<String>,
    #[serde(
        rename = "wrongFriend",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub wrong_friend: Option<String>,
    #[serde(rename = "needsItem", default, skip_serializing_if = "Option::is_none")]
    pub needs_item: Option<String>,
    #[serde(
        rename = "missingItem",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub missing_item: Option<String>,
    pub dialogue: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MissionDef {
    pub id: String,
    pub kind: String,
    pub order: u32,
    pub title: String,
    pub area: String,
    pub resident: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    #[serde(default)]
    pub nodes: Vec<String>,
    #[serde(default)]
    pub clues: Vec<ClueDef>,
    #[serde(
        rename = "requiredFriend",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub required_friend: Option<String>,
    #[serde(
        rename = "wrongFriend",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub wrong_friend: Option<String>,
    #[serde(default)]
    pub requires: Vec<String>,
    #[serde(rename = "requiresAny", default)]
    pub requires_any: Vec<String>,
    #[serde(rename = "trainingSessions", default)]
    pub training_sessions: u32,
    pub steps: Vec<String>,
    pub dialogue: MissionDialogue,
    pub reward: MissionReward,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MissionDialogue {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intro: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<String>,
    #[serde(rename = "completeTitle")]
    pub complete_title: String,
    pub complete: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked: Option<String>,
    #[serde(rename = "finishedObjective", default)]
    pub finished_objective: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MissionReward {
    pub xp: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patch: Option<String>,
    #[serde(rename = "patchName", default)]
    pub patch_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recruit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gift: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Position {
    pub x: u32,
    pub y: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TrustEncounterState {
    pub companion_id: String,
    pub scene: String,
    pub trust: u32,
    pub trust_goal: u32,
    #[serde(default)]
    pub step: u32,
    #[serde(default)]
    pub mood: String,
    #[serde(default)]
    pub hints_used: u32,
    #[serde(default)]
    pub learning_completed: bool,
    #[serde(default)]
    pub log: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ClubState {
    pub content_version: String,
    pub rules_version: String,
    pub scene: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<Position>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrival_from: Option<String>,
    pub active_friend: String,
    pub friends: BTreeMap<String, u32>,
    pub gifts: BTreeMap<String, u32>,
    pub harvested: BTreeMap<String, BTreeSet<String>>,
    pub discovered: BTreeSet<String>,
    pub started: BTreeSet<String>,
    pub completed: BTreeSet<String>,
    #[serde(default)]
    pub clues: BTreeSet<String>,
    pub training_sessions: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracked: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partner_friend: Option<String>,
    #[serde(default = "default_ability_charges")]
    pub ability_charges: u32,
    #[serde(default)]
    pub equipped_tricks: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub unlocked_forms: BTreeMap<String, BTreeSet<String>>,
    #[serde(default)]
    pub equipped_forms: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_encounter: Option<TrustEncounterState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_sound_swap: Option<sound_swap::SoundSwapState>,
    #[serde(default)]
    pub unlocked_shortcuts: BTreeSet<String>,
    #[serde(default)]
    pub secrets_found: BTreeSet<String>,
    #[serde(default)]
    pub curios: BTreeSet<String>,
    #[serde(default)]
    pub traded_items: BTreeMap<String, u32>,
    #[serde(default)]
    pub relay_badges: BTreeSet<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClubCommand {
    Adopt {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        starter_friend: Option<String>,
    },
    Travel {
        to: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        position: Option<Position>,
    },
    Interact {
        entity_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        position: Option<Position>,
    },
    SelectFriend {
        friend_id: String,
    },
    SelectPartner {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        friend_id: Option<String>,
    },
    RestAtCamp,
    EquipTricks {
        friend_id: String,
        tricks: Vec<String>,
    },
    EquipForm {
        friend_id: String,
        form: String,
    },
    EncounterAction {
        companion_id: String,
        action: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        item_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ability_friend_id: Option<String>,
    },
    SoundSwapAction {
        mission_id: String,
        action: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        spoken: Option<String>,
    },
    UnlockShortcut {
        scene: String,
        shortcut_id: String,
    },
    RecordSecret {
        scene: String,
        secret_id: String,
    },
    Feed {
        item_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        friend_id: Option<String>,
    },
    Track {
        mission_id: String,
    },
    SetPosition {
        position: Position,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum ClubError {
    VersionMismatch,
    InvalidContent(String),
    IllegalAction,
    LearningRequired,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClubEffect {
    Dialogue {
        speaker: String,
        title: String,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        portrait: Option<String>,
    },
    Reward {
        speaker: String,
        title: String,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        portrait: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        item: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        patch: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        joined: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gift: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        quest: Option<String>,
        #[serde(default)]
        finale: bool,
        #[serde(default)]
        training: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        collected: Option<String>,
        growth: Growth,
    },
    Travel {
        area: String,
        from: String,
        title: String,
        text: String,
    },
    Notice {
        title: String,
        text: String,
    },
    Learning {
        target: LearningTarget,
        label: String,
        introduction: String,
    },
    Encounter {
        companion_id: String,
        title: String,
        text: String,
        trust: u32,
        trust_goal: u32,
        #[serde(default)]
        resolved: bool,
    },
    SoundSwap {
        mission_id: String,
        step: u32,
        total: u32,
        #[serde(default)]
        missed: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlight_index: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sound_hint: Option<String>,
        #[serde(default)]
        resolved: bool,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LearningTarget {
    Mission { mission_id: String },
    Practice { scene: String, entity_id: String },
    Encounter { companion_id: String },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Growth {
    pub friend: String,
    pub xp: u32,
    pub level: u32,
    pub level_up: bool,
    pub stage_up: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClubOutcome {
    pub state: ClubState,
    pub effect: ClubEffect,
}

/// Frozen server-resolved learning join; the learner cannot redirect its recipient.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClubLearningStep {
    pub target: LearningTarget,
    pub club_revision: u64,
    pub content_version: String,
    pub rules_version: String,
    pub recipient: String,
    pub scene: String,
    pub label: String,
    pub introduction: String,
}

pub fn adopt(def: &ClubDefinition) -> ClubState {
    starter::adopt_with_starter(def, None).unwrap_or_else(|_| ClubState {
        content_version: def.version.clone(),
        rules_version: RULES_VERSION.into(),
        scene: def.start_scene.clone(),
        position: None,
        arrival_from: None,
        active_friend: def.starter_friend.clone(),
        friends: BTreeMap::from([(def.starter_friend.clone(), 0)]),
        gifts: def.items.keys().map(|id| (id.clone(), 0)).collect(),
        harvested: BTreeMap::new(),
        discovered: BTreeSet::new(),
        started: BTreeSet::new(),
        completed: BTreeSet::new(),
        clues: BTreeSet::new(),
        training_sessions: 0,
        tracked: None,
        partner_friend: None,
        ability_charges: starter::max_ability_charges(def),
        equipped_tricks: BTreeMap::new(),
        unlocked_forms: BTreeMap::new(),
        equipped_forms: BTreeMap::new(),
        active_encounter: None,
        active_sound_swap: None,
        unlocked_shortcuts: BTreeSet::new(),
        secrets_found: BTreeSet::new(),
        curios: BTreeSet::new(),
        traded_items: BTreeMap::new(),
        relay_badges: BTreeSet::new(),
    })
}

fn xp_cap(def: &ClubDefinition) -> u32 {
    def.level_xp.last().copied().unwrap_or(0) * XP_CAP_MULTIPLIER
}

/// Level, stage name, xp within the level and xp needed for the next level.
pub fn profile_level(def: &ClubDefinition, total_xp: u32) -> (u32, String, u32, u32) {
    let next = def
        .level_xp
        .iter()
        .position(|threshold| *threshold > total_xp);
    let (level, maxed) = match next {
        None => (def.level_xp.len() as u32, true),
        Some(index) => (index as u32, false),
    };
    let level = level.max(1);
    let stage = def
        .stages
        .iter()
        .rfind(|stage| stage.level <= level)
        .map(|stage| stage.name.clone())
        .unwrap_or_default();
    let floor = if level >= 1 {
        def.level_xp.get(level as usize - 1).copied().unwrap_or(0)
    } else {
        0
    };
    let needed = if maxed {
        let last = def.level_xp.last().copied().unwrap_or(0);
        let before = def
            .level_xp
            .get(def.level_xp.len().saturating_sub(2))
            .copied()
            .unwrap_or(0);
        last.saturating_sub(before)
    } else {
        def.level_xp
            .get(level as usize)
            .copied()
            .unwrap_or(0)
            .saturating_sub(floor)
    };
    (level, stage, total_xp.saturating_sub(floor), needed)
}

fn mission_order(def: &ClubDefinition) -> Vec<&MissionDef> {
    let mut missions: Vec<&MissionDef> = def.missions.iter().collect();
    missions.sort_by_key(|mission| mission.order);
    missions
}

fn progress(state: &ClubState, mission: &MissionDef) -> usize {
    mission
        .nodes
        .iter()
        .filter(|node| {
            state
                .harvested
                .get(&mission.area)
                .is_some_and(|nodes| nodes.contains(*node))
        })
        .count()
}

fn clues_done(state: &ClubState, mission: &MissionDef) -> usize {
    mission
        .clues
        .iter()
        .filter(|clue| state.clues.contains(&clue.id))
        .count()
}

fn next_clue<'m>(state: &ClubState, mission: &'m MissionDef) -> Option<&'m ClueDef> {
    mission.clues.iter().find(|clue| {
        !state.clues.contains(&clue.id)
            && clue
                .after
                .as_ref()
                .is_none_or(|prev| state.clues.contains(prev))
    })
}

fn friend_requirement_met(state: &ClubState, mission: &MissionDef) -> bool {
    mission
        .required_friend
        .as_deref()
        .is_none_or(|friend| affinity::squad_has_friend(state, friend))
}

fn node_owner<'d>(def: &'d ClubDefinition, area: &str, node: &str) -> Option<&'d MissionDef> {
    def.missions
        .iter()
        .find(|mission| mission.area == area && mission.nodes.iter().any(|n| n == node))
}

fn done(state: &ClubState, id: &str) -> bool {
    state.completed.contains(id)
}

fn available(state: &ClubState, mission: &MissionDef) -> bool {
    hm_world::mission_available(state, mission)
}

fn collectible_items(def: &ClubDefinition) -> BTreeSet<String> {
    let mut collectible: BTreeSet<String> = def
        .scenes
        .values()
        .flat_map(|scene| scene.entities.iter())
        .filter_map(|entity| entity.item.clone())
        .collect();
    for mission in &def.missions {
        if let Some(gift) = &mission.reward.gift {
            collectible.insert(gift.clone());
        }
    }
    collectible
}

fn substitute(text: &str, current: usize, total: usize, friend: &str) -> String {
    text.replace("{current}", &current.to_string())
        .replace("{total}", &total.to_string())
        .replace("{friend}", friend)
}

pub(super) fn grow(
    def: &ClubDefinition,
    state: &mut ClubState,
    amount: u32,
    friend: &str,
) -> Result<Growth, ClubError> {
    let cap = xp_cap(def);
    let before_total = *state.friends.get(friend).unwrap_or(&0);
    let (before_level, before_stage, _, _) = profile_level(def, before_total);
    let after_total = before_total.saturating_add(amount).min(cap);
    *state
        .friends
        .get_mut(friend)
        .ok_or_else(|| ClubError::InvalidContent(format!("unjoined friend {friend}")))? =
        after_total;
    let (after_level, after_stage, _, _) = profile_level(def, after_total);
    let stage_up = after_stage != before_stage;
    collection_evolution::sync_unlocked_forms_for_friend(def, state, friend, stage_up);
    Ok(Growth {
        friend: friend.into(),
        xp: after_total - before_total,
        level: after_level,
        level_up: after_level > before_level,
        stage_up,
    })
}

pub(super) fn discover(state: &mut ClubState, item: &Option<String>) {
    if let Some(item) = item {
        state.discovered.insert(item.clone());
    }
}

/// Commit a verified mission completion. Only reached with server-assessed
/// learning evidence; the rewards are authoritative and never client-chosen.
pub fn finish_mission(
    def: &ClubDefinition,
    state: &mut ClubState,
    mission_id: &str,
) -> Result<ClubEffect, ClubError> {
    let mission = def
        .missions
        .iter()
        .find(|mission| mission.id == mission_id)
        .ok_or(ClubError::IllegalAction)?;
    if done(state, mission_id) {
        return Err(ClubError::IllegalAction);
    }
    let entity = def
        .scenes
        .get(&mission.area)
        .and_then(|scene| scene.entities.iter().find(|e| e.id == mission.resident))
        .ok_or_else(|| {
            ClubError::InvalidContent(format!("missing resident {}", mission.resident))
        })?;
    state.completed.insert(mission_id.into());
    state.started.insert(mission_id.into());
    if state.tracked.as_deref() == Some(mission_id) {
        state.tracked = None;
    }
    let reward = &mission.reward;
    let already_joined_recruit = reward
        .recruit
        .as_deref()
        .is_some_and(|recruit| state.friends.contains_key(recruit));
    if let Some(recruit) = &reward.recruit {
        state.friends.entry(recruit.clone()).or_insert(0);
    }
    let joined = if already_joined_recruit {
        None
    } else {
        collection_evolution::maybe_recruit_default_starter(
            def,
            state,
            mission_id,
            reward.recruit.clone(),
        )
    };
    collection_evolution::sync_all_unlocked_forms(def, state);
    if let Some(gift) = &reward.gift {
        let entry = state.gifts.entry(gift.clone()).or_insert(0);
        *entry = (*entry).saturating_add(1).min(9999);
    }
    discover(state, &mission.item);
    discover(state, &reward.gift);
    discover(state, &reward.item);
    if reward.patch.is_some() {
        discover(state, &Some(def.patch_item.clone()));
    }
    let current = progress(state, mission);
    let (mission_xp, squad_bonus) =
        affinity::boosted_xp_for_scene(def, state, &mission.area, reward.xp);
    let growth = grow(def, state, mission_xp, &state.active_friend.clone())?;
    if let Some(partner_id) = state.partner_friend.clone() {
        let share = affinity::partner_share_xp(growth.xp);
        if share > 0 {
            let _ = grow(def, state, share, &partner_id);
        }
    }
    let mut text = if already_joined_recruit {
        let recruit_name = reward
            .recruit
            .as_deref()
            .and_then(|id| def.companions.get(id))
            .map_or("Your friend", |c| c.name.as_str());
        format!(
            "{recruit_name} pins a patch to your satchel — since {recruit_name} is already travelling with you, your bond grew even stronger!"
        )
    } else {
        substitute(
            &mission.dialogue.complete,
            current,
            mission.nodes.len(),
            def.companions
                .get(&state.active_friend)
                .map_or("your friend", |c| c.name.as_str()),
        )
    };
    if let Some(bonus) = squad_bonus {
        text.push(' ');
        text.push_str(&bonus.notice_suffix());
    }
    if growth.level_up {
        let name = def
            .companions
            .get(&growth.friend)
            .map_or("Your friend", |c| c.name.as_str());
        text.push_str(&format!(" {name} reached level {}!", growth.level));
    }
    let complete_title = if already_joined_recruit {
        let recruit_name = reward
            .recruit
            .as_deref()
            .and_then(|id| def.companions.get(id))
            .map_or("your companion", |c| c.name.as_str());
        format!("Bond with {recruit_name} strengthened!")
    } else {
        mission.dialogue.complete_title.clone()
    };
    Ok(ClubEffect::Reward {
        speaker: entity.display_name(),
        title: complete_title,
        text,
        portrait: entity.sprite.clone(),
        item: reward.item.clone().or(if reward.patch.is_some() {
            Some(def.patch_item.clone())
        } else {
            None
        }),
        patch: reward.patch.clone(),
        joined,
        gift: reward.gift.clone(),
        quest: Some(mission_id.into()),
        finale: mission.kind == "finale",
        training: false,
        collected: None,
        growth,
    })
}

/// Commit a verified practice session at a training post.
pub fn finish_practice(
    def: &ClubDefinition,
    state: &mut ClubState,
) -> Result<ClubEffect, ClubError> {
    state.training_sessions = state.training_sessions.saturating_add(1).min(999999);
    let friend = state.active_friend.clone();
    let name = def
        .companions
        .get(&friend)
        .map_or("Your friend", |c| c.name.as_str())
        .to_owned();
    let (boosted_xp, squad_bonus) =
        affinity::boosted_xp_for_scene(def, state, &state.scene, def.training.xp);
    let remaining = xp_cap(def).saturating_sub(*state.friends.get(&friend).unwrap_or(&0));
    let earned = boosted_xp
        .saturating_add(collection_evolution::practice_xp_bonus(state))
        .min(remaining);
    let growth = grow(def, state, earned, &friend)?;
    if let Some(partner_id) = state.partner_friend.clone() {
        let share = affinity::partner_share_xp(growth.xp);
        if share > 0 {
            let _ = grow(def, state, share, &partner_id);
        }
    }
    let mut text = if earned > 0 {
        format!("{name} followed every mark and earned {earned} friendship XP.")
    } else {
        format!("{name} followed every mark like a seasoned scout.")
    };
    if earned > 0
        && let Some(bonus) = squad_bonus
    {
        text.push(' ');
        text.push_str(&bonus.notice_suffix());
    }
    Ok(ClubEffect::Reward {
        speaker: name.clone(),
        title: "Practice complete!".into(),
        text,
        portrait: def.companions.get(&friend).and_then(|c| c.art.clone()),
        item: None,
        patch: None,
        joined: None,
        gift: None,
        quest: None,
        finale: false,
        training: true,
        collected: None,
        growth,
    })
}

/// What a learning completion must commit for the frozen step, if still legal.
pub fn learning_step(
    def: &ClubDefinition,
    state: &ClubState,
    target: &LearningTarget,
    revision: u64,
) -> Result<ClubLearningStep, ClubError> {
    let recipient = state.active_friend.clone();
    match target {
        LearningTarget::Mission { mission_id } => {
            let mission = def
                .missions
                .iter()
                .find(|mission| &mission.id == mission_id)
                .ok_or(ClubError::IllegalAction)?;
            if done(state, mission_id)
                || !available(state, mission)
                || progress(state, mission) < mission.nodes.len()
                || clues_done(state, mission) < mission.clues.len()
                || !friend_requirement_met(state, mission)
            {
                return Err(ClubError::IllegalAction);
            }
            if mission.kind == "finale" && state.training_sessions < mission.training_sessions {
                return Err(ClubError::IllegalAction);
            }
            if state.scene != mission.area {
                return Err(ClubError::IllegalAction);
            }
            Ok(ClubLearningStep {
                target: target.clone(),
                club_revision: revision,
                content_version: def.version.clone(),
                rules_version: RULES_VERSION.into(),
                recipient,
                scene: mission.area.clone(),
                label: format!("Help finish “{}”", mission.title),
                introduction: format!(
                    "A little practice with your friend will finish “{}”.",
                    mission.title
                ),
            })
        }
        LearningTarget::Practice { scene, entity_id } => {
            let entity = def
                .scenes
                .get(scene)
                .and_then(|s| s.entities.iter().find(|e| &e.id == entity_id))
                .ok_or(ClubError::IllegalAction)?;
            if entity.kind != "practice" || &state.scene != scene {
                return Err(ClubError::IllegalAction);
            }
            Ok(ClubLearningStep {
                target: target.clone(),
                club_revision: revision,
                content_version: def.version.clone(),
                rules_version: RULES_VERSION.into(),
                recipient,
                scene: scene.clone(),
                label: "Pawprint practice".into(),
                introduction: "Train together at the practice post.".into(),
            })
        }
        LearningTarget::Encounter { companion_id } => {
            encounter::learning_step(def, state, companion_id, revision)
        }
    }
}

/// Apply a verified learning completion to club state. Returns the effect when
/// the frozen step is still legal; completed learning evidence is unaffected
/// when the world has moved on.
pub fn complete_learning(
    def: &ClubDefinition,
    state: &mut ClubState,
    step: &ClubLearningStep,
) -> Result<Option<ClubEffect>, ClubError> {
    complete_learning_with_support(def, state, step, true)
}

/// Apply a verified learning completion to club state, preserving whether the
/// learner completed the step independently or with learning supports.
pub fn complete_learning_with_support(
    def: &ClubDefinition,
    state: &mut ClubState,
    step: &ClubLearningStep,
    independent: bool,
) -> Result<Option<ClubEffect>, ClubError> {
    if step.content_version != def.version || step.rules_version != RULES_VERSION {
        return Err(ClubError::VersionMismatch);
    }
    match &step.target {
        LearningTarget::Mission { mission_id } => {
            let mission = def
                .missions
                .iter()
                .find(|mission| &mission.id == mission_id)
                .ok_or(ClubError::IllegalAction)?;
            if done(state, mission_id)
                || !available(state, mission)
                || progress(state, mission) < mission.nodes.len()
                || clues_done(state, mission) < mission.clues.len()
                || !friend_requirement_met(state, mission)
                || state.scene != mission.area
                || (mission.kind == "finale" && state.training_sessions < mission.training_sessions)
            {
                return Ok(None);
            }
            Ok(Some(finish_mission(def, state, mission_id)?))
        }
        LearningTarget::Practice { scene, .. } => {
            if &state.scene != scene {
                return Ok(None);
            }
            Ok(Some(finish_practice(def, state)?))
        }
        LearningTarget::Encounter { companion_id } => {
            encounter::complete_learning_with_support(def, state, companion_id, independent)
        }
    }
}

fn legal_position(position: Position) -> bool {
    position.x <= WORLD_WIDTH && position.y <= WORLD_HEIGHT
}

fn visit_resident(
    def: &ClubDefinition,
    state: &mut ClubState,
    entity: &EntityDef,
) -> Result<ClubEffect, ClubError> {
    let hosted: Vec<&MissionDef> = mission_order(def)
        .into_iter()
        .filter(|mission| mission.area == state.scene && mission.resident == entity.id)
        .collect();
    let open: Vec<&MissionDef> = hosted
        .iter()
        .copied()
        .filter(|mission| !done(state, &mission.id) && available(state, mission))
        .collect();
    let mission = open
        .iter()
        .find(|mission| state.tracked.as_deref() == Some(mission.id.as_str()))
        .copied()
        .or_else(|| open.first().copied());
    let Some(mission) = mission else {
        let blocked = hosted
            .iter()
            .find(|mission| !done(state, &mission.id) && mission.dialogue.blocked.is_some());
        let last = hosted.iter().rev().find(|mission| done(state, &mission.id));
        if let Some(done_mission) = last
            && sound_swap::is_sound_swap_mission(&done_mission.id)
        {
            let (active, effect) = sound_swap::start(&done_mission.id, &state.scene)?;
            state.active_sound_swap = Some(active);
            return Ok(effect);
        }
        let text = secrets::append_rumor(
            blocked
                .and_then(|mission| mission.dialogue.blocked.clone())
                .or_else(|| last.and_then(|mission| mission.dialogue.after.clone()))
                .or_else(|| entity.dialogue.clone())
                .unwrap_or_else(|| entity.display_name()),
            &state.scene,
            &entity.id,
            state,
        );
        return Ok(ClubEffect::Dialogue {
            speaker: entity.display_name(),
            title: entity.display_name(),
            text,
            portrait: entity.sprite.clone(),
        });
    };
    if mission.kind == "finale" && state.training_sessions < mission.training_sessions {
        let text = mission
            .dialogue
            .progress
            .clone()
            .or_else(|| mission.steps.get(1).cloned())
            .unwrap_or_default();
        state.started.insert(mission.id.clone());
        return Ok(ClubEffect::Dialogue {
            speaker: entity.display_name(),
            title: entity.display_name(),
            text,
            portrait: entity.sprite.clone(),
        });
    }
    let first = !state.started.contains(&mission.id);
    if first {
        state.started.insert(mission.id.clone());
    }
    let current = progress(state, mission);
    let solved_clues = clues_done(state, mission);
    if current < mission.nodes.len()
        || solved_clues < mission.clues.len()
        || (mission.kind == "errand"
            && mission.nodes.is_empty()
            && mission.clues.is_empty()
            && first
            && mission.dialogue.intro.is_some())
    {
        let template = if first {
            mission.dialogue.intro.clone()
        } else if !mission.clues.is_empty() {
            next_clue(state, mission)
                .map(|clue| clue.prompt.clone())
                .or_else(|| mission.dialogue.progress.clone())
        } else {
            mission.dialogue.progress.clone()
        }
        .or_else(|| mission.dialogue.intro.clone())
        .unwrap_or_else(|| mission.description.clone());
        let friend = def
            .companions
            .get(&state.active_friend)
            .map_or("your friend", |c| c.name.as_str());
        let (done_count, total_count) = if !mission.clues.is_empty() {
            (solved_clues, mission.clues.len())
        } else {
            (current, mission.nodes.len())
        };
        return Ok(ClubEffect::Dialogue {
            speaker: entity.display_name(),
            title: entity.display_name(),
            text: substitute(&template, done_count, total_count, friend),
            portrait: entity.sprite.clone(),
        });
    }
    if !friend_requirement_met(state, mission) {
        let friend = def
            .companions
            .get(&state.active_friend)
            .map_or("your friend", |c| c.name.as_str());
        let text = mission
            .wrong_friend
            .as_deref()
            .unwrap_or("Bring the right Rescue Club friend with you to finish this mystery.");
        return Ok(ClubEffect::Dialogue {
            speaker: entity.display_name(),
            title: entity.display_name(),
            text: substitute(text, solved_clues, mission.clues.len(), friend),
            portrait: entity.sprite.clone(),
        });
    }
    if sound_swap::is_sound_swap_mission(&mission.id) {
        let (active, effect) = sound_swap::start(&mission.id, &state.scene)?;
        state.active_sound_swap = Some(active);
        return Ok(effect);
    }
    // The finish of every errand and the finale is gated on server-assessed
    // curriculum practice. No client answer or puzzle move can commit it.
    Ok(ClubEffect::Learning {
        target: LearningTarget::Mission {
            mission_id: mission.id.clone(),
        },
        label: format!("Help finish “{}”", mission.title),
        introduction: format!(
            "A little practice with your friend will finish “{}”.",
            mission.title
        ),
    })
}

fn try_clue_interact(
    def: &ClubDefinition,
    state: &mut ClubState,
    entity: &EntityDef,
) -> Result<Option<ClubEffect>, ClubError> {
    let mut candidates: Vec<&MissionDef> = mission_order(def)
        .into_iter()
        .filter(|mission| {
            !done(state, &mission.id)
                && state.started.contains(&mission.id)
                && available(state, mission)
                && !mission.clues.is_empty()
        })
        .collect();
    if let Some(tracked) = state.tracked.as_deref() {
        let tracked_hosted_here = def.missions.iter().any(|mission| {
            mission.id == tracked
                && !done(state, &mission.id)
                && available(state, mission)
                && mission.area == state.scene
                && mission.resident == entity.id
                && !mission.clues.iter().any(|clue| {
                    clue.scene == state.scene
                        && clue.entity == entity.id
                        && !state.clues.contains(&clue.id)
                        && clue
                            .after
                            .as_ref()
                            .is_none_or(|prev| state.clues.contains(prev))
                })
        });
        if tracked_hosted_here {
            return Ok(None);
        }
        if let Some(pos) = candidates.iter().position(|m| m.id == tracked) {
            let mission = candidates.remove(pos);
            candidates.insert(0, mission);
        }
    }
    let matched = candidates.into_iter().find_map(|mission| {
        mission
            .clues
            .iter()
            .find(|clue| {
                clue.scene == state.scene
                    && clue.entity == entity.id
                    && !state.clues.contains(&clue.id)
                    && clue
                        .after
                        .as_ref()
                        .is_none_or(|prev| state.clues.contains(prev))
            })
            .map(|clue| (mission, clue))
    });
    let Some((mission, clue)) = matched else {
        return Ok(None);
    };
    let active_name = def
        .companions
        .get(&state.active_friend)
        .map_or("your friend", |c| c.name.as_str());
    if let Some(required_friend) = &clue.friend
        && !affinity::squad_has_friend(state, required_friend)
    {
        let hint = clue.wrong_friend.as_deref().unwrap_or(
            "{friend} can’t quite uncover this clue alone. Try bringing a different Rescue Club friend!",
        );
        return Ok(Some(ClubEffect::Dialogue {
            speaker: entity.display_name(),
            title: mission.title.clone(),
            text: substitute(
                hint,
                clues_done(state, mission),
                mission.clues.len(),
                active_name,
            ),
            portrait: entity.sprite.clone(),
        }));
    }
    if let Some(item_id) = &clue.needs_item
        && state.gifts.get(item_id).copied().unwrap_or(0) == 0
    {
        let hint = clue
            .missing_item
            .as_deref()
            .unwrap_or("You need a spare regional treat in your satchel first.");
        return Ok(Some(ClubEffect::Dialogue {
            speaker: entity.display_name(),
            title: mission.title.clone(),
            text: substitute(
                hint,
                clues_done(state, mission),
                mission.clues.len(),
                active_name,
            ),
            portrait: entity.sprite.clone(),
        }));
    }
    if let Some(item_id) = &clue.needs_item
        && let Some(entry) = state.gifts.get_mut(item_id)
    {
        *entry = entry.saturating_sub(1);
    }
    state.clues.insert(clue.id.clone());
    let (mut clue_xp, squad_bonus) =
        affinity::boosted_xp_for_scene(def, state, &state.scene, def.pickup_xp);
    if squad_bonus.is_some() && affinity::spend_ability_charge(state) {
        clue_xp = clue_xp.saturating_add(affinity::FIELD_ABILITY_BONUS_XP);
    }
    let clue_growth = grow(def, state, clue_xp, &state.active_friend.clone())?;
    if let Some(partner_id) = state.partner_friend.clone() {
        let share = affinity::partner_share_xp(clue_growth.xp);
        if share > 0 {
            let _ = grow(def, state, share, &partner_id);
        }
    }
    let solved = clues_done(state, mission);
    let total = mission.clues.len();
    Ok(Some(ClubEffect::Dialogue {
        speaker: entity.display_name(),
        title: format!("Clue found ({solved}/{total})"),
        text: substitute(&clue.dialogue, solved, total, active_name),
        portrait: entity.sprite.clone(),
    }))
}

fn collect(
    def: &ClubDefinition,
    state: &mut ClubState,
    entity: &EntityDef,
) -> Result<ClubEffect, ClubError> {
    let item_id = entity.item.clone().ok_or(ClubError::IllegalAction)?;
    let nodes = state.harvested.entry(state.scene.clone()).or_default();
    if nodes.contains(&entity.id) {
        return Ok(ClubEffect::Notice {
            title: "Already collected".into(),
            text: "You gathered the treasure from this spot.".into(),
        });
    }
    nodes.insert(entity.id.clone());
    let owner = node_owner(def, &state.scene, &entity.id);
    let reserved = owner.is_some_and(|mission| !done(state, &mission.id));
    let yield_count = if reserved {
        0
    } else {
        let count = collection_evolution::harvest_yield(state);
        let entry = state.gifts.entry(item_id.clone()).or_insert(0);
        *entry = (*entry).saturating_add(count).min(9999);
        count
    };
    state.discovered.insert(item_id.clone());
    let item = def
        .items
        .get(&item_id)
        .ok_or_else(|| ClubError::InvalidContent(format!("missing item {item_id}")))?;
    let mut detail = if let Some(mission) = owner.filter(|mission| !done(state, &mission.id)) {
        format!(
            " You’ve gathered {} of {}.",
            progress(state, mission),
            mission.nodes.len()
        )
    } else if yield_count > 1 {
        " Double Harvest found an extra one for your satchel!".to_owned()
    } else {
        " Give it to a friend from your satchel.".to_owned()
    };
    let (mut pickup_xp, squad_bonus) =
        affinity::boosted_xp_for_scene(def, state, &state.scene, def.pickup_xp);
    pickup_xp = pickup_xp.saturating_add(collection_evolution::pickup_xp_bonus(state));
    if let Some(bonus) = squad_bonus {
        if affinity::spend_ability_charge(state) {
            pickup_xp = pickup_xp.saturating_add(affinity::FIELD_ABILITY_BONUS_XP);
            detail.push_str(&format!(
                " {} ({} used {}, {}/{} charges left.)",
                bonus.notice_suffix(),
                bonus.friend_name,
                bonus.ability,
                state.ability_charges,
                starter::max_ability_charges(def)
            ));
        } else {
            detail.push_str(&format!(
                " {} Rest at camp to refill ability charges.",
                bonus.notice_suffix()
            ));
        }
    }
    let growth = grow(def, state, pickup_xp, &state.active_friend.clone())?;
    if let Some(partner_id) = state.partner_friend.clone() {
        let share = affinity::partner_share_xp(growth.xp);
        if share > 0 {
            let _ = grow(def, state, share, &partner_id);
        }
    }
    Ok(ClubEffect::Reward {
        speaker: "Field satchel".into(),
        title: format!("{} found!", item.name),
        text: format!("{}{detail}", item.description),
        portrait: None,
        item: Some(item_id),
        patch: None,
        joined: None,
        gift: None,
        quest: None,
        finale: false,
        training: false,
        collected: Some(entity.id.clone()),
        growth,
    })
}

fn feed(
    def: &ClubDefinition,
    s: &mut ClubState,
    item_id: &str,
    friend_id: &Option<String>,
) -> Result<ClubEffect, ClubError> {
    let friend = friend_id.clone().unwrap_or_else(|| s.active_friend.clone());
    if !s.friends.contains_key(&friend) {
        return Err(ClubError::IllegalAction);
    }
    if !collectible_items(def).contains(item_id) {
        return Ok(ClubEffect::Notice {
            title: "A club keepsake".into(),
            text: "This award stays in your satchel.".into(),
        });
    }
    let item = def
        .items
        .get(item_id)
        .ok_or_else(|| ClubError::InvalidContent(format!("missing item {item_id}")))?;
    if s.gifts.get(item_id).copied().unwrap_or(0) == 0 {
        let reserved = def.missions.iter().find(|mission| {
            mission.item.as_deref() == Some(item_id)
                && !done(s, &mission.id)
                && progress(s, mission) > 0
        });
        return Ok(ClubEffect::Notice {
            title: if reserved.is_some() {
                "Saved for your errand".into()
            } else {
                "Find another gift".into()
            },
            text: if let Some(mission) = reserved {
                format!(
                    "Your club needs this {} for “{}”.",
                    item.name.to_lowercase(),
                    mission.title
                )
            } else if let Some(area) = &item.area {
                format!(
                    "Look around {} on your next visit.",
                    def.scenes
                        .get(area)
                        .map_or("the valley", |s| s.name.as_str())
                )
            } else {
                "Keep exploring for another gift.".into()
            },
        });
    }
    let companion = def
        .companions
        .get(&friend)
        .ok_or_else(|| ClubError::InvalidContent(format!("missing friend {friend}")))?;
    let favorite = item.area.as_deref() == Some(companion.home.as_str());
    let traded = link_cable::is_traded_item(s, item_id);
    let base_xp = if favorite {
        def.gift_xp.saturating_add(def.gift_xp / 2)
    } else {
        def.gift_xp
    }
    .saturating_add(collection_evolution::feed_xp_bonus(s, &friend));
    let base_xp = link_cable::apply_traded_xp_bonus(base_xp, traded);
    let total = *s.friends.get(&friend).unwrap_or(&0);
    let earned = base_xp.min(xp_cap(def).saturating_sub(total));
    if earned == 0 {
        let (level, ..) = profile_level(def, total);
        return Ok(ClubEffect::Notice {
            title: "A seasoned friend".into(),
            text: format!(
                "{} has reached level {level}. Your gift stays in the satchel.",
                companion.name
            ),
        });
    }
    if let Some(entry) = s.gifts.get_mut(item_id) {
        *entry = entry.saturating_sub(1);
    }
    if traded {
        link_cable::consume_traded_item(s, item_id);
    }
    let growth = grow(def, s, earned, &friend)?;
    let mut text = if favorite {
        format!(
            "{} purrs with delight — {} is their favorite treat! (+{} friendship XP)",
            companion.name,
            item.name.to_lowercase(),
            earned
        )
    } else {
        substitute(
            item.gift_text
                .as_deref()
                .unwrap_or("{friend} treasures your gift and earns {xp} friendship XP."),
            0,
            0,
            &companion.name,
        )
        .replace("{xp}", &earned.to_string())
    };
    if traded {
        text.push_str(" (Link Cable +50% traded treat bonus!)");
    }
    if growth.level_up {
        text.push_str(&format!(
            " {} reached level {}!",
            companion.name, growth.level
        ));
    }
    Ok(ClubEffect::Reward {
        speaker: companion.name.clone(),
        title: if favorite {
            format!("Favorite treat for {}!", companion.name)
        } else {
            format!("A gift for {}", companion.name)
        },
        text,
        portrait: companion.art.clone(),
        item: Some(item_id.to_owned()),
        patch: None,
        joined: None,
        gift: None,
        quest: None,
        finale: false,
        training: false,
        collected: None,
        growth,
    })
}

fn track(
    def: &ClubDefinition,
    s: &mut ClubState,
    mission_id: &str,
) -> Result<ClubEffect, ClubError> {
    let journal = journal_projection(def, s);
    let entry = journal.iter().find(|entry| entry.id == mission_id);
    let Some(entry) = entry else {
        return Err(ClubError::IllegalAction);
    };
    if entry.status != "available" && entry.status != "active" {
        return Ok(ClubEffect::Notice {
            title: "Journal updated".into(),
            text: "Choose an open errand to follow.".into(),
        });
    }
    s.tracked = Some(mission_id.to_owned());
    Ok(ClubEffect::Notice {
        title: entry.title.clone(),
        text: entry.objective.clone(),
    })
}

pub fn apply(
    def: &ClubDefinition,
    state: &ClubState,
    command: &ClubCommand,
) -> Result<ClubOutcome, ClubError> {
    if state.content_version != def.version || state.rules_version != RULES_VERSION {
        return Err(ClubError::VersionMismatch);
    }
    let mut s = state.clone();
    let effect =
        match command {
            ClubCommand::Adopt { .. } => return Err(ClubError::IllegalAction),
            ClubCommand::SetPosition { position } => {
                if !legal_position(*position) {
                    return Err(ClubError::IllegalAction);
                }
                s.position = Some(*position);
                ClubEffect::Notice {
                    title: "Position saved".into(),
                    text: "Your trail position is saved.".into(),
                }
            }
            ClubCommand::Travel { to, position } => {
                if let Some(position) = position {
                    if !legal_position(*position) {
                        return Err(ClubError::IllegalAction);
                    }
                    s.position = Some(*position);
                }
                let scene = def.scenes.get(&s.scene).ok_or_else(|| {
                    ClubError::InvalidContent(format!("missing scene {}", s.scene))
                })?;
                if !scene
                    .entities
                    .iter()
                    .any(|e| e.to.as_deref() == Some(to.as_str()))
                    && !hm_world::can_travel_via_shortcut(scene, &s, to)
                {
                    return Err(ClubError::IllegalAction);
                }
                let target = def
                    .scenes
                    .get(to)
                    .ok_or_else(|| ClubError::InvalidContent(format!("missing scene {to}")))?;
                let from = s.scene.clone();
                // Nodes reserved for completed errands are consumed by their mission.
                let keep: BTreeSet<String> = s
                    .harvested
                    .get(&from)
                    .map(|nodes| {
                        nodes
                            .iter()
                            .filter(|node| {
                                node_owner(def, &from, node)
                                    .is_some_and(|mission| !done(&s, &mission.id))
                            })
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default();
                if let Some(nodes) = s.harvested.get_mut(&from) {
                    *nodes = keep;
                }
                s.scene = to.clone();
                s.arrival_from = Some(from.clone());
                s.position = None;
                s.active_encounter = None;
                s.active_sound_swap = None;
                ClubEffect::Travel {
                    area: to.clone(),
                    from,
                    title: target.name.clone(),
                    text: format!("You arrived in {}.", target.name),
                }
            }
            ClubCommand::Interact {
                entity_id,
                position,
            } => {
                if let Some(position) = position {
                    if !legal_position(*position) {
                        return Err(ClubError::IllegalAction);
                    }
                    s.position = Some(*position);
                }
                let scene = def.scenes.get(&s.scene).ok_or_else(|| {
                    ClubError::InvalidContent(format!("missing scene {}", s.scene))
                })?;
                let entity = scene
                    .entities
                    .iter()
                    .find(|e| &e.id == entity_id)
                    .ok_or(ClubError::IllegalAction)?
                    .clone();
                if entity.to.is_some() {
                    return apply(
                        def,
                        &s,
                        &ClubCommand::Travel {
                            to: entity.to.clone().unwrap_or_default(),
                            position: None,
                        },
                    );
                }
                if entity.item.is_some() {
                    collect(def, &mut s, &entity)?
                } else if entity.kind == "practice" {
                    ClubEffect::Learning {
                        target: LearningTarget::Practice {
                            scene: s.scene.clone(),
                            entity_id: entity.id.clone(),
                        },
                        label: "Pawprint practice".into(),
                        introduction: "Train together at the practice post.".into(),
                    }
                } else if entity.kind == "person" {
                    if let Some(clue_effect) = try_clue_interact(def, &mut s, &entity)? {
                        clue_effect
                    } else {
                        visit_resident(def, &mut s, &entity)?
                    }
                } else if entity.kind == "sign" {
                    if let Some(clue_effect) = try_clue_interact(def, &mut s, &entity)? {
                        clue_effect
                    } else {
                        ClubEffect::Dialogue {
                            speaker: entity.display_name(),
                            title: entity.display_name(),
                            text: secrets::append_rumor(
                                entity
                                    .dialogue
                                    .clone()
                                    .unwrap_or_else(|| entity.display_name()),
                                &s.scene,
                                &entity.id,
                                &s,
                            ),
                            portrait: entity.sprite.clone(),
                        }
                    }
                } else if entity.kind == "wild_companion" {
                    let companion_id = entity
                        .sprite
                        .as_deref()
                        .filter(|id| def.companions.contains_key(*id))
                        .unwrap_or(entity.id.as_str());
                    encounter::start_encounter(def, &mut s, companion_id)?
                } else {
                    return Err(ClubError::IllegalAction);
                }
            }
            ClubCommand::SelectFriend { friend_id } => {
                if !s.friends.contains_key(friend_id) {
                    return Err(ClubError::IllegalAction);
                }
                if s.partner_friend.as_deref() == Some(friend_id.as_str()) {
                    s.partner_friend = Some(s.active_friend.clone());
                }
                s.active_friend = friend_id.clone();
                let friend = def.companions.get(friend_id).ok_or_else(|| {
                    ClubError::InvalidContent(format!("missing friend {friend_id}"))
                })?;
                ClubEffect::Notice {
                    title: format!("{} is with you", friend.name),
                    text: format!(
                        "{} will follow you on the trail and practice by your side.",
                        friend.name
                    ),
                }
            }
            ClubCommand::SelectPartner { friend_id } => {
                starter::select_partner(def, &mut s, friend_id.as_deref())?
            }
            ClubCommand::RestAtCamp => starter::rest_at_camp(def, &mut s)?,
            ClubCommand::EquipTricks { friend_id, tricks } => {
                tricks::equip_tricks(def, &mut s, friend_id, tricks)?
            }
            ClubCommand::EquipForm { friend_id, form } => {
                forms::equip_form(def, &mut s, friend_id, form)?
            }
            ClubCommand::EncounterAction {
                companion_id,
                action,
                item_id,
                ability_friend_id,
            } => encounter::encounter_action(
                def,
                &mut s,
                companion_id,
                action,
                item_id.as_deref(),
                ability_friend_id.as_deref(),
            )?,
            ClubCommand::SoundSwapAction {
                mission_id,
                action,
                spoken,
            } => sound_swap::apply_action(def, &mut s, mission_id, action, spoken.as_deref())?,
            ClubCommand::UnlockShortcut { scene, shortcut_id } => {
                exploration::unlock_shortcut(def, &mut s, scene, shortcut_id)?
            }
            ClubCommand::RecordSecret { scene, secret_id } => {
                exploration::record_secret(def, &mut s, scene, secret_id)?
            }
            ClubCommand::Feed { item_id, friend_id } => feed(def, &mut s, item_id, friend_id)?,
            ClubCommand::Track { mission_id } => track(def, &mut s, mission_id)?,
        };
    Ok(ClubOutcome { state: s, effect })
}

// ---- Snapshot projection -------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalEntry {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub area: String,
    pub resident: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patch_name: Option<String>,
    pub status: String,
    pub objective: String,
    pub current: usize,
    pub total: usize,
    pub steps: Vec<JournalStep>,
    pub target_ids: Vec<String>,
    pub gathering: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JournalStep {
    pub text: String,
    pub done: bool,
}

pub fn journal_projection(def: &ClubDefinition, state: &ClubState) -> Vec<JournalEntry> {
    let first_open = mission_order(def)
        .into_iter()
        .find(|mission| !done(state, &mission.id) && available(state, mission))
        .map(|mission| mission.id.clone());
    mission_order(def)
        .into_iter()
        .map(|mission| {
            let finished = done(state, &mission.id);
            let met = state.started.contains(&mission.id);
            let ready = available(state, mission);
            let status = if finished {
                "complete"
            } else if !ready {
                "locked"
            } else if met
                || first_open.as_deref() == Some(mission.id.as_str())
                || mission.kind == "finale"
            {
                "active"
            } else {
                "available"
            };
            let mut target_ids = Vec::new();
            let (current, total, steps, objective);
            if mission.kind == "finale" {
                let required_done = mission.requires.iter().filter(|id| done(state, id)).count();
                let trained = state.training_sessions >= mission.training_sessions;
                current = required_done
                    + (state.training_sessions.min(mission.training_sessions)) as usize
                    + usize::from(finished);
                total = mission.requires.len() + mission.training_sessions as usize + 1;
                steps = mission
                    .steps
                    .iter()
                    .enumerate()
                    .map(|(index, text)| JournalStep {
                        text: text.clone(),
                        done: [ready, trained, finished]
                            .get(index)
                            .copied()
                            .unwrap_or(false),
                    })
                    .collect();
                objective = if finished {
                    mission
                        .dialogue
                        .finished_objective
                        .clone()
                        .unwrap_or_else(|| "Mission complete".into())
                } else if !ready {
                    mission.steps.first().cloned().unwrap_or_default()
                } else if !trained {
                    mission.steps.get(1).cloned().unwrap_or_default()
                } else {
                    mission.steps.get(2).cloned().unwrap_or_default()
                };
                if ready && !finished {
                    target_ids = if trained {
                        vec![mission.resident.clone()]
                    } else {
                        def.scenes
                            .get(&mission.area)
                            .map(|scene| {
                                scene
                                    .entities
                                    .iter()
                                    .filter(|e| e.kind == "practice")
                                    .map(|e| e.id.clone())
                                    .collect()
                            })
                            .unwrap_or_default()
                    };
                }
            } else if !mission.clues.is_empty() {
                let solved = if finished {
                    mission.clues.len()
                } else {
                    clues_done(state, mission)
                };
                let investigating = ready && met && !finished && solved < mission.clues.len();
                current = solved;
                total = mission.clues.len();
                let mut built_steps = Vec::with_capacity(mission.clues.len() + 2);
                built_steps.push(JournalStep {
                    text: mission.steps.first().cloned().unwrap_or_default(),
                    done: met || finished,
                });
                for clue in &mission.clues {
                    let clue_solved = finished || state.clues.contains(&clue.id);
                    let unlocked = clue
                        .after
                        .as_ref()
                        .is_none_or(|prev| state.clues.contains(prev));
                    let text = if clue_solved {
                        clue.solved.clone()
                    } else if met && unlocked {
                        clue.prompt.clone()
                    } else {
                        "Uncover the previous clue to reveal this step.".into()
                    };
                    built_steps.push(JournalStep {
                        text,
                        done: clue_solved,
                    });
                }
                built_steps.push(JournalStep {
                    text: mission.steps.get(2).cloned().unwrap_or_default(),
                    done: finished,
                });
                steps = built_steps;
                objective = if finished {
                    mission
                        .dialogue
                        .finished_objective
                        .clone()
                        .unwrap_or_else(|| "Mission complete".into())
                } else if !met {
                    mission.steps.first().cloned().unwrap_or_default()
                } else if investigating {
                    next_clue(state, mission)
                        .map(|clue| clue.prompt.clone())
                        .unwrap_or_else(|| mission.steps.get(1).cloned().unwrap_or_default())
                } else if !friend_requirement_met(state, mission) {
                    mission.steps.get(1).cloned().unwrap_or_default()
                } else {
                    mission.steps.get(2).cloned().unwrap_or_default()
                };
                if ready && !finished && !investigating {
                    target_ids = vec![mission.resident.clone()];
                }
            } else {
                let collected = if finished {
                    mission.nodes.len()
                } else {
                    progress(state, mission)
                };
                let gathering = ready && met && !finished && collected < mission.nodes.len();
                current = collected;
                total = mission.nodes.len();
                steps = mission
                    .steps
                    .iter()
                    .enumerate()
                    .map(|(index, text)| JournalStep {
                        text: text.clone(),
                        done: [met, collected == mission.nodes.len(), finished]
                            .get(index)
                            .copied()
                            .unwrap_or(false),
                    })
                    .collect();
                objective = if finished {
                    mission
                        .dialogue
                        .finished_objective
                        .clone()
                        .unwrap_or_else(|| "Mission complete".into())
                } else if !met {
                    mission.steps.first().cloned().unwrap_or_default()
                } else if gathering {
                    mission.steps.get(1).cloned().unwrap_or_default()
                } else {
                    mission.steps.get(2).cloned().unwrap_or_default()
                };
                if ready && !finished {
                    target_ids = if gathering {
                        mission
                            .nodes
                            .iter()
                            .filter(|node| {
                                !state
                                    .harvested
                                    .get(&mission.area)
                                    .is_some_and(|nodes| nodes.contains(*node))
                            })
                            .cloned()
                            .collect()
                    } else {
                        vec![mission.resident.clone()]
                    };
                }
            }
            JournalEntry {
                id: mission.id.clone(),
                kind: mission.kind.clone(),
                title: mission.title.clone(),
                area: mission.area.clone(),
                resident: mission.resident.clone(),
                description: mission.description.clone(),
                patch: mission.reward.patch.clone(),
                patch_name: mission.reward.patch_name.clone(),
                status: status.into(),
                objective,
                current,
                total,
                steps,
                target_ids,
                gathering: ready
                    && met
                    && !finished
                    && if !mission.clues.is_empty() {
                        current < mission.clues.len()
                    } else {
                        current < mission.nodes.len()
                    },
            }
        })
        .collect()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FriendProjection {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub companion_type: String,
    pub description: String,
    pub ability: String,
    pub hint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art: Option<String>,
    pub joined: bool,
    pub active: bool,
    #[serde(default)]
    pub partner: bool,
    pub level: u32,
    pub stage: String,
    pub total_xp: u32,
    pub xp: u32,
    pub xp_needed: u32,
    pub max_level: bool,
    #[serde(default)]
    pub equipped_tricks: Vec<String>,
    #[serde(default)]
    pub unlocked_forms: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equipped_form: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemProjection {
    pub id: String,
    pub name: String,
    pub description: String,
    pub count: u32,
    pub discovered: bool,
    pub can_give: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClubProjection {
    pub scene: String,
    pub position: Option<Position>,
    pub active_friend: String,
    pub friends: Vec<FriendProjection>,
    pub items: Vec<ItemProjection>,
    pub journal: Vec<JournalEntry>,
    pub quest: JournalEntry,
    pub patches: u32,
    pub patch_total: u32,
    pub harvested: BTreeMap<String, BTreeSet<String>>,
    pub gifts: BTreeMap<String, u32>,
    pub training_sessions: u32,
    pub finished: bool,
    pub tracked: Option<String>,
    pub partner_friend: Option<String>,
    pub ability_charges: u32,
    pub max_ability_charges: u32,
    pub equipped_tricks: BTreeMap<String, Vec<String>>,
    pub unlocked_forms: BTreeMap<String, BTreeSet<String>>,
    pub equipped_forms: BTreeMap<String, String>,
    pub active_encounter: Option<TrustEncounterState>,
    pub active_sound_swap: Option<sound_swap::SoundSwapProjection>,
    pub unlocked_shortcuts: BTreeSet<String>,
    pub secrets_found: BTreeSet<String>,
    pub curios: BTreeSet<String>,
    pub traded_items: BTreeMap<String, u32>,
    pub relay_badges: BTreeSet<String>,
}

pub fn inventory(def: &ClubDefinition, state: &ClubState) -> BTreeMap<String, u32> {
    let mut stock = state.gifts.clone();
    for mission in &def.missions {
        if done(state, &mission.id) {
            if mission.reward.patch.is_some() {
                *stock.entry(def.patch_item.clone()).or_insert(0) += 1;
            }
            if let Some(item) = &mission.reward.item {
                *stock.entry(item.clone()).or_insert(0) += 1;
            }
        } else if let Some(item) = &mission.item {
            *stock.entry(item.clone()).or_insert(0) += progress(state, mission) as u32;
        }
    }
    stock
}

pub fn upgrade_compatible(def: &ClubDefinition, state: &ClubState) -> Result<ClubState, ClubError> {
    if state.rules_version != RULES_VERSION {
        return Err(ClubError::VersionMismatch);
    }
    if state.content_version.split('.').next() != def.version.split('.').next() {
        return Err(ClubError::VersionMismatch);
    }
    if !def.scenes.contains_key(&state.scene) || !def.companions.contains_key(&state.active_friend)
    {
        return Err(ClubError::VersionMismatch);
    }
    let has_mission = |id: &String| def.missions.iter().any(|m| m.id == *id);
    let has_clue = |id: &String| {
        def.missions
            .iter()
            .any(|m| m.clues.iter().any(|c| c.id == *id))
    };
    if state
        .friends
        .keys()
        .any(|id| !def.companions.contains_key(id))
        || state
            .partner_friend
            .as_ref()
            .is_some_and(|id| !def.companions.contains_key(id))
        || state
            .equipped_tricks
            .keys()
            .any(|id| !def.companions.contains_key(id))
        || state
            .unlocked_forms
            .keys()
            .any(|id| !def.companions.contains_key(id))
        || state
            .equipped_forms
            .keys()
            .any(|id| !def.companions.contains_key(id))
        || state.active_encounter.as_ref().is_some_and(|enc| {
            !def.companions.contains_key(&enc.companion_id) || !def.scenes.contains_key(&enc.scene)
        })
        || state
            .active_sound_swap
            .as_ref()
            .is_some_and(|ss| !has_mission(&ss.mission_id) || !def.scenes.contains_key(&ss.scene))
        || state.completed.iter().any(|id| !has_mission(id))
        || state.started.iter().any(|id| !has_mission(id))
        || state.clues.iter().any(|id| !has_clue(id))
    {
        return Err(ClubError::VersionMismatch);
    }
    let mut upgraded = state.clone();
    upgraded.content_version = def.version.clone();
    upgraded.ability_charges = upgraded
        .ability_charges
        .min(starter::max_ability_charges(def));
    if upgraded.partner_friend.as_deref() == Some(upgraded.active_friend.as_str()) {
        upgraded.partner_friend = None;
    }
    collection_evolution::sync_all_unlocked_forms(def, &mut upgraded);
    // Reopen any completed finale whose expanded prerequisites are not yet satisfied.
    for mission in &def.missions {
        if mission.kind == "finale"
            && upgraded.completed.contains(&mission.id)
            && !mission
                .requires
                .iter()
                .all(|req| upgraded.completed.contains(req))
        {
            upgraded.completed.remove(&mission.id);
            upgraded.started.remove(&mission.id);
        }
    }
    Ok(upgraded)
}

pub fn snapshot(def: &ClubDefinition, state: &ClubState) -> Result<ClubProjection, ClubError> {
    if state.content_version != def.version || state.rules_version != RULES_VERSION {
        return Err(ClubError::VersionMismatch);
    }
    let stock = inventory(def, state);
    let journal = journal_projection(def, state);
    let quest = state
        .tracked
        .as_ref()
        .and_then(|tracked| {
            journal.iter().find(|entry| {
                &entry.id == tracked && ["active", "available"].contains(&entry.status.as_str())
            })
        })
        .or_else(|| journal.iter().find(|entry| entry.status == "active"))
        .or_else(|| journal.iter().find(|entry| entry.status == "available"))
        .or_else(|| journal.last())
        .cloned()
        .ok_or_else(|| ClubError::InvalidContent("no missions".into()))?;
    let friends = def
        .companions
        .keys()
        .filter(|id| secrets::is_companion_visible(id, state))
        .map(|id| {
            let companion = &def.companions[id];
            let total_xp = *state.friends.get(id).unwrap_or(&0);
            let (level, stage, xp, needed) = profile_level(def, total_xp);
            let maxed = def.level_xp.iter().all(|threshold| *threshold <= total_xp);
            FriendProjection {
                id: id.clone(),
                name: companion.name.clone(),
                companion_type: companion.companion_type.clone(),
                description: companion.description.clone(),
                ability: companion.ability.clone(),
                hint: companion.hint.clone(),
                art: companion.art.clone(),
                joined: state.friends.contains_key(id),
                active: state.active_friend == *id,
                partner: state.partner_friend.as_deref() == Some(id.as_str()),
                level,
                stage,
                total_xp,
                xp,
                xp_needed: needed,
                max_level: maxed,
                equipped_tricks: state.equipped_tricks.get(id).cloned().unwrap_or_default(),
                unlocked_forms: state
                    .unlocked_forms
                    .get(id)
                    .map(|forms| forms.iter().cloned().collect())
                    .unwrap_or_default(),
                equipped_form: state.equipped_forms.get(id).cloned(),
            }
        })
        .collect();
    let collectible = collectible_items(def);
    let items = def
        .items
        .keys()
        .map(|id| {
            let item = &def.items[id];
            let count = stock.get(id).copied().unwrap_or(0);
            ItemProjection {
                id: id.clone(),
                name: item.name.clone(),
                description: item.description.clone(),
                count,
                discovered: count > 0 || state.discovered.contains(id),
                can_give: collectible.contains(id) && state.gifts.get(id).copied().unwrap_or(0) > 0,
            }
        })
        .collect();
    let finales: Vec<&MissionDef> = def
        .missions
        .iter()
        .filter(|mission| mission.kind == "finale")
        .collect();
    let finished = if finales.is_empty() {
        !def.missions.is_empty() && def.missions.iter().all(|mission| done(state, &mission.id))
    } else {
        finales.iter().all(|mission| done(state, &mission.id))
    };
    Ok(ClubProjection {
        scene: state.scene.clone(),
        position: state.position,
        active_friend: state.active_friend.clone(),
        friends,
        items,
        journal,
        quest,
        patches: def
            .missions
            .iter()
            .filter(|mission| mission.reward.patch.is_some() && done(state, &mission.id))
            .count() as u32,
        patch_total: def
            .missions
            .iter()
            .filter(|mission| mission.reward.patch.is_some())
            .count() as u32,
        harvested: state.harvested.clone(),
        gifts: state.gifts.clone(),
        training_sessions: state.training_sessions,
        finished,
        tracked: state.tracked.clone(),
        partner_friend: state.partner_friend.clone(),
        ability_charges: state.ability_charges,
        max_ability_charges: starter::max_ability_charges(def),
        equipped_tricks: state.equipped_tricks.clone(),
        unlocked_forms: state.unlocked_forms.clone(),
        equipped_forms: state.equipped_forms.clone(),
        active_encounter: state.active_encounter.clone(),
        active_sound_swap: state
            .active_sound_swap
            .as_ref()
            .and_then(sound_swap::project),
        unlocked_shortcuts: state.unlocked_shortcuts.clone(),
        secrets_found: state.secrets_found.clone(),
        curios: state.curios.clone(),
        traded_items: state.traded_items.clone(),
        relay_badges: state.relay_badges.clone(),
    })
}

// ---- Validation ----------------------------------------------------------

pub fn validate(def: &ClubDefinition) -> Result<(), ClubError> {
    let invalid = |message: String| ClubError::InvalidContent(message);
    if def.version.is_empty() {
        return Err(invalid("missing content version".into()));
    }
    if def.level_xp.len() < 2
        || def.level_xp.first().copied() != Some(0)
        || !def.level_xp.windows(2).all(|pair| pair[0] < pair[1])
    {
        return Err(invalid(
            "levelXp must start at 0 and strictly increase".into(),
        ));
    }
    if def.stages.is_empty() || def.stages.first().map(|s| s.level) != Some(1) {
        return Err(invalid("stages must begin at level 1".into()));
    }
    let scene = def
        .scenes
        .get(&def.start_scene)
        .ok_or_else(|| invalid(format!("missing start scene {}", def.start_scene)))?;
    if !def.companions.contains_key(&def.starter_friend) {
        return Err(invalid(format!(
            "missing starter friend {}",
            def.starter_friend
        )));
    }
    if !def.items.contains_key(&def.patch_item) {
        return Err(invalid(format!("missing patch item {}", def.patch_item)));
    }
    for (id, scene) in &def.scenes {
        if id != &scene.id {
            return Err(invalid(format!("scene key {id} does not match its id")));
        }
        for entity in &scene.entities {
            if let Some(to) = &entity.to
                && !def.scenes.contains_key(to)
            {
                return Err(invalid(format!(
                    "trail {} points at missing scene {to}",
                    entity.id
                )));
            }
            if let Some(item) = &entity.item
                && !def.items.contains_key(item)
            {
                return Err(invalid(format!(
                    "pickup {} names missing item {item}",
                    entity.id
                )));
            }
        }
    }
    // Every scene must be reachable from the start scene along signed trails.
    let mut reached = BTreeSet::from([def.start_scene.clone()]);
    let mut queue = vec![&def.start_scene];
    while let Some(current) = queue.pop() {
        if let Some(scene) = def.scenes.get(current) {
            for entity in &scene.entities {
                if let Some(to) = &entity.to
                    && reached.insert(to.clone())
                {
                    queue.push(to);
                }
            }
        }
    }
    for id in def.scenes.keys() {
        if !reached.contains(id) {
            return Err(invalid(format!("scene {id} is unreachable from the start")));
        }
    }
    let mut seen = BTreeSet::new();
    let mut seen_clues = BTreeSet::new();
    for mission in &def.missions {
        if !seen.insert(mission.id.clone()) {
            return Err(invalid(format!("duplicate mission {}", mission.id)));
        }
        if !["errand", "finale"].contains(&mission.kind.as_str()) {
            return Err(invalid(format!("mission {} has unknown kind", mission.id)));
        }
        let scene = def
            .scenes
            .get(&mission.area)
            .ok_or_else(|| invalid(format!("mission {} names missing scene", mission.id)))?;
        let resident = scene
            .entities
            .iter()
            .find(|entity| entity.id == mission.resident)
            .ok_or_else(|| invalid(format!("mission {} names missing resident", mission.id)))?;
        if resident.kind != "person" {
            return Err(invalid(format!(
                "mission {} resident is not a person",
                mission.id
            )));
        }
        for node in &mission.nodes {
            let entity = scene
                .entities
                .iter()
                .find(|entity| &entity.id == node)
                .ok_or_else(|| {
                    invalid(format!("mission {} names missing node {node}", mission.id))
                })?;
            if entity.item.as_deref() != mission.item.as_deref() {
                return Err(invalid(format!(
                    "mission {} node {node} does not carry its item",
                    mission.id
                )));
            }
        }
        for required in &mission.requires {
            if !def.missions.iter().any(|mission| &mission.id == required) {
                return Err(invalid(format!(
                    "mission {} requires missing mission {required}",
                    mission.id
                )));
            }
        }
        if let Some(item) = &mission.item
            && !def.items.contains_key(item)
        {
            return Err(invalid(format!(
                "mission {} names missing item {item}",
                mission.id
            )));
        }
        let reward = &mission.reward;
        for item in [&reward.gift, &reward.item].into_iter().flatten() {
            if !def.items.contains_key(item) {
                return Err(invalid(format!(
                    "mission {} rewards missing item {item}",
                    mission.id
                )));
            }
        }
        if let Some(recruit) = &reward.recruit
            && !def.companions.contains_key(recruit)
        {
            return Err(invalid(format!(
                "mission {} recruits missing friend {recruit}",
                mission.id
            )));
        }
        if let Some(friend) = &mission.required_friend
            && !def.companions.contains_key(friend)
        {
            return Err(invalid(format!(
                "mission {} requires missing friend {friend}",
                mission.id
            )));
        }
        for clue in &mission.clues {
            if !seen_clues.insert(clue.id.clone()) {
                return Err(invalid(format!("duplicate clue {}", clue.id)));
            }
            let clue_scene = def.scenes.get(&clue.scene).ok_or_else(|| {
                invalid(format!(
                    "mission {} clue {} names missing scene {}",
                    mission.id, clue.id, clue.scene
                ))
            })?;
            let clue_entity = clue_scene
                .entities
                .iter()
                .find(|entity| entity.id == clue.entity)
                .ok_or_else(|| {
                    invalid(format!(
                        "mission {} clue {} names missing entity {}",
                        mission.id, clue.id, clue.entity
                    ))
                })?;
            if clue_entity.kind != "person" && clue_entity.kind != "sign" {
                return Err(invalid(format!(
                    "mission {} clue {} must target a person or sign",
                    mission.id, clue.id
                )));
            }
            if let Some(after) = &clue.after
                && (after == &clue.id || !mission.clues.iter().any(|other| &other.id == after))
            {
                return Err(invalid(format!(
                    "mission {} clue {} names invalid prerequisite clue {after}",
                    mission.id, clue.id
                )));
            }
            if let Some(friend) = &clue.friend
                && !def.companions.contains_key(friend)
            {
                return Err(invalid(format!(
                    "mission {} clue {} requires missing friend {friend}",
                    mission.id, clue.id
                )));
            }
            if let Some(item) = &clue.needs_item
                && !def.items.contains_key(item)
            {
                return Err(invalid(format!(
                    "mission {} clue {} requires missing item {item}",
                    mission.id, clue.id
                )));
            }
        }
        if reward.patch.is_some() != reward.patch_name.is_some() {
            return Err(invalid(format!(
                "mission {} patch needs a patch name",
                mission.id
            )));
        }
    }
    hm_world::validate_hm_world(def)?;
    let practice = scene
        .entities
        .iter()
        .any(|entity| entity.kind == "practice");
    if !practice {
        return Err(invalid("start scene has no practice post".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn definition() -> ClubDefinition {
        wonderwilds_test_content()
    }

    // Mirror of the authored content used in tests below; the real definition
    // is embedded by the content crate and validated the same way.
    fn wonderwilds_test_content() -> ClubDefinition {
        let json = include_str!("../../../../../content/club/bundled.v1.json");
        let definition: ClubDefinition = serde_json::from_str(json).expect("valid club JSON");
        validate(&definition).expect("valid club content");
        definition
    }

    fn started() -> (ClubDefinition, ClubState) {
        let def = definition();
        let state = adopt(&def);
        (def, state)
    }

    fn interact(def: &ClubDefinition, state: &ClubState, entity: &str) -> ClubOutcome {
        apply(
            def,
            state,
            &ClubCommand::Interact {
                entity_id: entity.into(),
                position: None,
            },
        )
        .expect("interact")
    }

    #[test]
    fn errand_flow_requires_learning_and_grants_rewards() {
        let (def, state) = started();
        // Meet Juniper: started, intro dialogue.
        let out = interact(&def, &state, "juniper");
        assert!(matches!(out.effect, ClubEffect::Dialogue { .. }));
        assert!(out.state.started.contains("berries"));
        // Gather the three berries.
        let mut s = out.state;
        for node in ["berry1", "berry2", "berry3"] {
            s = interact(&def, &s, node).state;
        }
        assert_eq!(progress(&s, &def.missions[0]), 3);
        // Completion is gated: interact yields a learning effect, no completion.
        let out = interact(&def, &s, "juniper");
        let ClubEffect::Learning { target, .. } = &out.effect else {
            panic!("expected learning gate");
        };
        assert!(!out.state.completed.contains("berries"));
        // finish_mission without verification is impossible through apply; the
        // verified path grants patch, XP and the gift.
        let step = learning_step(&def, &s, target, 3).expect("step");
        assert_eq!(step.recipient, s.active_friend);
        let mut committed = s.clone();
        let effect = complete_learning(&def, &mut committed, &step)
            .expect("complete")
            .expect("still legal");
        assert!(committed.completed.contains("berries"));
        assert!(matches!(effect, ClubEffect::Reward { finale: false, .. }));
        assert_eq!(committed.gifts.get("sunberry").copied().unwrap_or(0), 1);
        let projection = snapshot(&def, &committed).expect("snapshot");
        assert_eq!(projection.patches, 1);
        // Talking again shows the after dialogue, no double completion.
        let out = interact(&def, &committed, "juniper");
        assert!(matches!(out.effect, ClubEffect::Dialogue { .. }));
    }

    #[test]
    fn travel_requires_signed_trail_and_moves_scene() {
        let (def, state) = started();
        let bad = apply(
            &def,
            &state,
            &ClubCommand::Travel {
                to: "cove".into(),
                position: None,
            },
        );
        assert!(matches!(bad, Err(ClubError::IllegalAction)));
        let out = apply(
            &def,
            &state,
            &ClubCommand::Travel {
                to: "meadow".into(),
                position: Some(Position { x: 400, y: 110 }),
            },
        )
        .expect("travel");
        assert_eq!(out.state.scene, "meadow");
        assert_eq!(out.state.position, None);
        assert_eq!(out.state.arrival_from.as_deref(), Some("village"));
    }

    #[test]
    fn practice_is_learning_gated_and_counts_sessions() {
        let (def, state) = started();
        let out = interact(&def, &state, "practice-village");
        let ClubEffect::Learning { target, .. } = &out.effect else {
            panic!("expected learning gate");
        };
        let step = learning_step(&def, &state, target, 1).expect("step");
        let mut committed = state.clone();
        complete_learning(&def, &mut committed, &step)
            .expect("complete")
            .expect("legal");
        assert_eq!(committed.training_sessions, 1);
        assert!(*committed.friends.get("pip").unwrap() > 0);
    }

    #[test]
    fn finale_requires_patches_and_training() {
        let (def, mut state) = started();
        // Locked finale: nothing open at Juniper beyond berries.
        state.completed.insert("berries".into());
        state.completed.insert("chimes".into());
        state.completed.insert("lantern".into());
        state.completed.insert("orchard-harvest".into());
        state.completed.insert("glade-lights".into());
        state.training_sessions = 1;
        let out = interact(&def, &state, "juniper");
        assert!(matches!(out.effect, ClubEffect::Learning { .. }));
        // Without training, progress dialogue instead.
        state.training_sessions = 0;
        let out = interact(&def, &state, "juniper");
        assert!(matches!(out.effect, ClubEffect::Dialogue { .. }));
    }

    #[test]
    fn gifts_feed_only_unreserved_stock() {
        let (def, state) = started();
        // Pick one berry for the open errand: reserved, not a gift.
        let s = interact(&def, &state, "berry1").state;
        let denied = apply(
            &def,
            &s,
            &ClubCommand::Feed {
                item_id: "sunberry".into(),
                friend_id: None,
            },
        )
        .expect("feed");
        assert!(matches!(denied.effect, ClubEffect::Notice { .. }));
        assert_eq!(
            *denied.state.friends.get("pip").unwrap(),
            *s.friends.get("pip").unwrap()
        );
        assert_eq!(
            *denied.state.friends.get("pip").unwrap(),
            affinity::apply_stab_multiplier(def.pickup_xp) + affinity::FIELD_ABILITY_BONUS_XP
        );
    }

    #[test]
    fn unjoined_friends_and_positions_are_rejected() {
        let (def, state) = started();
        assert!(
            apply(
                &def,
                &state,
                &ClubCommand::SelectFriend {
                    friend_id: "mochi".into()
                }
            )
            .is_err()
        );
        assert!(
            apply(
                &def,
                &state,
                &ClubCommand::SetPosition {
                    position: Position { x: 999, y: 0 }
                }
            )
            .is_err()
        );
    }

    #[test]
    fn completed_mission_is_not_finished_twice() {
        let (def, mut state) = started();
        state.started.insert("berries".into());
        for node in ["berry1", "berry2", "berry3"] {
            state = interact(&def, &state, node).state;
        }
        finish_mission(&def, &mut state, "berries").expect("finish");
        assert!(finish_mission(&def, &mut state, "berries").is_err());
    }

    #[test]
    fn favorite_treat_grants_bonus_friendship_xp() {
        let (def, mut state) = started();
        state.gifts.insert("sunberry".into(), 1);
        state.gifts.insert("bellflower".into(), 1);
        let fav = apply(
            &def,
            &state,
            &ClubCommand::Feed {
                item_id: "sunberry".into(),
                friend_id: None,
            },
        )
        .expect("favorite feed");
        let regular = apply(
            &def,
            &state,
            &ClubCommand::Feed {
                item_id: "bellflower".into(),
                friend_id: None,
            },
        )
        .expect("regular feed");
        assert_eq!(
            *fav.state.friends.get("pip").unwrap(),
            def.gift_xp + def.gift_xp / 2
        );
        assert_eq!(*regular.state.friends.get("pip").unwrap(), def.gift_xp);
    }

    #[test]
    fn compatible_v1_content_expansion_preserves_existing_save() {
        let (def, mut state) = started();
        state.content_version = "1.0.0-prev".into();
        state.completed.insert("berries".into());
        let upgraded = upgrade_compatible(&def, &state).expect("compatible v1 save upgrades");
        assert_eq!(upgraded.content_version, def.version);
        assert!(upgraded.completed.contains("berries"));
        assert!(snapshot(&def, &upgraded).is_ok());

        // Returning Clover Crest holders without the new errands have the expanded finale reopened.
        let mut prior_finale = started().1;
        prior_finale.completed.insert("berries".into());
        prior_finale.completed.insert("chimes".into());
        prior_finale.completed.insert("lantern".into());
        prior_finale.completed.insert("crest".into());
        let reopened = upgrade_compatible(&def, &prior_finale).expect("prior finale upgrades");
        assert!(!reopened.completed.contains("crest"));
        assert!(reopened.completed.contains("berries"));

        let mut incompatible = state;
        incompatible.rules_version = "club-rules-999".into();
        assert!(matches!(
            upgrade_compatible(&def, &incompatible),
            Err(ClubError::VersionMismatch)
        ));
    }

    #[test]
    fn mystery_mission_enforces_clue_chain_item_trade_and_companion() {
        let (def, mut state) = started();
        state.completed.insert("berries".into());
        state.completed.insert("chimes".into());
        state.friends.insert("mochi".into(), 0);

        // Start "The Silent Picnic Bell" at Juniper.
        let out = interact(&def, &state, "juniper");
        assert!(matches!(out.effect, ClubEffect::Dialogue { .. }));
        let mut s = out.state;
        assert!(s.started.contains("bellkeeper"));

        // While investigating clues, target_ids is empty (no GPS spoiler).
        let journal = journal_projection(&def, &s);
        let bell = journal.iter().find(|e| e.id == "bellkeeper").unwrap();
        assert!(bell.gathering);
        assert!(bell.target_ids.is_empty());
        assert_eq!(bell.current, 0);
        assert_eq!(bell.total, 2);

        // Cannot bypass clue order by going straight to Finn in cove.
        s.scene = "cove".into();
        s.gifts.insert("sunberry".into(), 1);
        let premature = interact(&def, &s, "finn");
        assert!(!premature.state.clues.contains("bell-cove-trade"));
        assert_eq!(*premature.state.gifts.get("sunberry").unwrap(), 1);

        // Step 1: Talk to Willow in Honeybell Meadow to uncover clue 1.
        s.scene = "meadow".into();
        let clue1 = interact(&def, &s, "willow");
        assert!(clue1.state.clues.contains("bell-meadow-note"));
        s = clue1.state;

        // Step 2: Visit Finn at Starfall Cove WITHOUT a Sunberry -> blocked with hint.
        s.scene = "cove".into();
        s.gifts.insert("sunberry".into(), 0);
        let hungry = interact(&def, &s, "finn");
        assert!(!hungry.state.clues.contains("bell-cove-trade"));

        // Bring a Sunberry -> consumed and clue 2 solved.
        s.gifts.insert("sunberry".into(), 1);
        let traded = interact(&def, &s, "finn");
        assert!(traded.state.clues.contains("bell-cove-trade"));
        assert_eq!(*traded.state.gifts.get("sunberry").unwrap(), 0);
        s = traded.state;

        // Return to Juniper with Pip active -> Mochi is required to tune the bell.
        s.scene = "village".into();
        let wrong_friend = interact(&def, &s, "juniper");
        assert!(matches!(wrong_friend.effect, ClubEffect::Dialogue { .. }));
        assert!(
            learning_step(
                &def,
                &s,
                &LearningTarget::Mission {
                    mission_id: "bellkeeper".into()
                },
                1
            )
            .is_err()
        );

        // Switch to Mochi -> learning gate opens and completes the mission.
        s = apply(
            &def,
            &s,
            &ClubCommand::SelectFriend {
                friend_id: "mochi".into(),
            },
        )
        .expect("select mochi")
        .state;
        let ready = interact(&def, &s, "juniper");
        let ClubEffect::Learning { target, .. } = &ready.effect else {
            panic!("expected learning gate once clues and Mochi are ready");
        };
        let step = learning_step(&def, &ready.state, target, 1).expect("step");
        let mut committed = ready.state.clone();
        complete_learning(&def, &mut committed, &step)
            .expect("complete")
            .expect("legal");
        assert!(committed.completed.contains("bellkeeper"));
    }

    #[test]
    fn companion_ability_clues_require_matching_active_friend() {
        let (def, mut state) = started();
        state.completed.insert("berries".into());
        state.completed.insert("chimes".into());
        state.completed.insert("lantern".into());
        state.completed.insert("orchard-harvest".into());
        state.friends.insert("skipper".into(), 0);
        state.friends.insert("maple".into(), 0);

        // Start "The Faded Star-Chart" at Finn in cove.
        state.scene = "cove".into();
        let mut s = interact(&def, &state, "finn").state;
        assert!(s.started.contains("star-chart"));

        // Inspect orchard sign with Pip -> wrong friend hint, clue stays unsolved.
        s.scene = "orchard".into();
        let wrong = interact(&def, &s, "sign-orchard");
        assert!(!wrong.state.clues.contains("chart-orchard-sign"));

        // Switch to Maple -> solves clue 1.
        s = apply(
            &def,
            &s,
            &ClubCommand::SelectFriend {
                friend_id: "maple".into(),
            },
        )
        .expect("select maple")
        .state;
        s = interact(&def, &s, "sign-orchard").state;
        assert!(s.clues.contains("chart-orchard-sign"));

        // Inspect glade sign with Maple -> needs Skipper.
        s.scene = "glade".into();
        assert!(
            !interact(&def, &s, "sign-glade")
                .state
                .clues
                .contains("chart-glade-brook")
        );

        // Switch to Skipper -> solves clue 2.
        s = apply(
            &def,
            &s,
            &ClubCommand::SelectFriend {
                friend_id: "skipper".into(),
            },
        )
        .expect("select skipper")
        .state;
        s = interact(&def, &s, "sign-glade").state;
        assert!(s.clues.contains("chart-glade-brook"));
    }

    #[test]
    fn tracked_resident_mission_takes_priority_over_other_pending_clue() {
        let (def, mut state) = started();
        state.completed.insert("berries".into());
        state.completed.insert("chimes".into());
        state.completed.insert("lantern".into());
        state.completed.insert("orchard-harvest".into());
        state.started.insert("bellkeeper".into());
        state.clues.insert("bell-meadow-note".into());
        // Bellkeeper now has a pending Sunberry trade clue at Finn in cove,
        // while the player tracks Star-Chart (hosted by Finn).
        state.tracked = Some("star-chart".into());
        state.scene = "cove".into();

        let started_chart = interact(&def, &state, "finn");
        assert!(
            started_chart.state.started.contains("star-chart"),
            "tracking star-chart should let Finn start it instead of being blocked by bellkeeper's trade"
        );
        assert!(!started_chart.state.clues.contains("bell-cove-trade"));
    }

    #[test]
    fn bloom_garden_potion_mission_collects_dewleaf_and_rewards_patch() {
        let (def, state) = started();
        let out = interact(&def, &state, "bloom");
        assert!(matches!(out.effect, ClubEffect::Dialogue { .. }));
        assert!(out.state.started.contains("garden-potion"));

        let mut s = out.state;
        for node in ["dewleaf1", "dewleaf2", "dewleaf3"] {
            s = interact(&def, &s, node).state;
        }
        let mission = def
            .missions
            .iter()
            .find(|m| m.id == "garden-potion")
            .expect("garden-potion mission");
        assert_eq!(progress(&s, mission), 3);

        let ready = interact(&def, &s, "bloom");
        let ClubEffect::Learning { target, .. } = &ready.effect else {
            panic!("expected learning gate once all Dewleaf ingredients are gathered");
        };
        let step = learning_step(&def, &ready.state, target, 1).expect("step");
        let mut committed = ready.state.clone();
        complete_learning(&def, &mut committed, &step)
            .expect("complete")
            .expect("legal");
        assert!(committed.completed.contains("garden-potion"));
        assert_eq!(committed.gifts.get("dewleaf").copied().unwrap_or(0), 1);

        let after = interact(&def, &committed, "bloom");
        assert!(matches!(after.effect, ClubEffect::Dialogue { .. }));
    }

    #[test]
    fn legacy_club_state_json_deserializes_with_defaults_and_upgrades() {
        let def = definition();
        let legacy_json = serde_json::json!({
            "content_version": def.version,
            "rules_version": RULES_VERSION,
            "scene": "village",
            "active_friend": "pip",
            "friends": { "pip": 10 },
            "gifts": { "sunberry": 1 },
            "harvested": {},
            "discovered": ["sunberry"],
            "started": ["berries"],
            "completed": [],
            "training_sessions": 0
        });
        let loaded: ClubState = serde_json::from_value(legacy_json).expect("legacy save loads");
        assert_eq!(loaded.ability_charges, MAX_ABILITY_CHARGES);
        assert_eq!(loaded.partner_friend, None);
        assert!(loaded.equipped_tricks.is_empty());
        assert!(loaded.unlocked_forms.is_empty());
        assert!(loaded.equipped_forms.is_empty());
        assert_eq!(loaded.active_encounter, None);
        assert!(loaded.unlocked_shortcuts.is_empty());
        assert!(loaded.secrets_found.is_empty());
        assert!(loaded.curios.is_empty());
        assert!(loaded.traded_items.is_empty());
        assert!(loaded.relay_badges.is_empty());

        let upgraded = upgrade_compatible(&def, &loaded).expect("legacy save upgrades");
        let proj = snapshot(&def, &upgraded).expect("legacy snapshot projects");
        assert_eq!(proj.ability_charges, MAX_ABILITY_CHARGES);
        assert_eq!(proj.max_ability_charges, MAX_ABILITY_CHARGES);
    }

    #[test]
    fn foundation_commands_validate_and_update_state() {
        let def = definition();
        let mut state = adopt_with_starter(&def, Some("mochi")).expect("adopt mochi");
        assert_eq!(state.active_friend, "mochi");
        assert!(state.friends.contains_key("mochi"));
        assert!(adopt_with_starter(&def, Some("maple")).is_err());

        state.friends.insert("pip".into(), 0);
        state = apply(
            &def,
            &state,
            &ClubCommand::SelectPartner {
                friend_id: Some("pip".into()),
            },
        )
        .expect("select partner")
        .state;
        assert_eq!(state.partner_friend.as_deref(), Some("pip"));
        state.ability_charges = 1;
        state = apply(&def, &state, &ClubCommand::RestAtCamp)
            .expect("rest")
            .state;
        assert_eq!(state.ability_charges, MAX_ABILITY_CHARGES);

        state = apply(
            &def,
            &state,
            &ClubCommand::EquipTricks {
                friend_id: "mochi".into(),
                tricks: vec!["dream_chime".into()],
            },
        )
        .expect("equip tricks")
        .state;
        assert_eq!(
            state.equipped_tricks.get("mochi"),
            Some(&vec!["dream_chime".to_owned()])
        );

        state
            .unlocked_forms
            .entry("mochi".into())
            .or_default()
            .insert("starlight_cape".into());
        state = apply(
            &def,
            &state,
            &ClubCommand::EquipForm {
                friend_id: "mochi".into(),
                form: "starlight_cape".into(),
            },
        )
        .expect("equip form")
        .state;
        assert_eq!(
            state.equipped_forms.get("mochi").map(String::as_str),
            Some("starlight_cape")
        );

        let enc_out = apply(
            &def,
            &state,
            &ClubCommand::EncounterAction {
                companion_id: "skipper".into(),
                action: "wave".into(),
                item_id: None,
                ability_friend_id: None,
            },
        )
        .expect("encounter action");
        assert!(matches!(enc_out.effect, ClubEffect::Encounter { .. }));
        state = enc_out.state;
        let step = learning_step(
            &def,
            &state,
            &LearningTarget::Encounter {
                companion_id: "skipper".into(),
            },
            2,
        )
        .expect("encounter learning step");
        complete_learning(&def, &mut state, &step)
            .expect("complete encounter learning")
            .expect("still active");
        assert!(state.active_encounter.as_ref().unwrap().learning_completed);

        state = apply(
            &def,
            &state,
            &ClubCommand::UnlockShortcut {
                scene: "village".into(),
                shortcut_id: "meadow_bridge".into(),
            },
        )
        .expect("unlock shortcut")
        .state;
        assert!(state.unlocked_shortcuts.contains("village:meadow_bridge"));
        state = apply(
            &def,
            &state,
            &ClubCommand::RecordSecret {
                scene: "village".into(),
                secret_id: "hollow_oak".into(),
            },
        )
        .expect("record secret")
        .state;
        assert!(state.secrets_found.contains("village:hollow_oak"));
    }
}
