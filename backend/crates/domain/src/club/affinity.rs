//! Intuitive 5-group Affinity Wheel, real STAB (1.5x "Shines here") multiplier,
//! 2-companion squad synergy, and kid-friendly camp-refreshed ability charges.
use super::{ClubDefinition, ClubState, CompanionDef};

/// Five intuitive elemental/nature affinity groups forming a clear obstacle cycle:
/// - `Sun / Star` clears `Ice / Mist`
/// - `Tide / Mist` cools `Stone / Sun`
/// - `Grove / Fern` bridges `Tide / Stone`
/// - `Sky / Dream` lifts `Grove / Mist`
/// - `Ice / Stone` anchors `Sky / Tide`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AffinityGroup {
    SunStar,
    TideMist,
    GroveFern,
    SkyDream,
    IceStone,
}

impl AffinityGroup {
    pub const fn all() -> [Self; 5] {
        [
            Self::SunStar,
            Self::TideMist,
            Self::GroveFern,
            Self::SkyDream,
            Self::IceStone,
        ]
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::SunStar => "sun_star",
            Self::TideMist => "tide_mist",
            Self::GroveFern => "grove_fern",
            Self::SkyDream => "sky_dream",
            Self::IceStone => "ice_stone",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::SunStar => "Sun / Star",
            Self::TideMist => "Tide / Mist",
            Self::GroveFern => "Grove / Fern",
            Self::SkyDream => "Sky / Dream",
            Self::IceStone => "Ice / Stone",
        }
    }

    pub const fn verb(self) -> &'static str {
        match self {
            Self::SunStar => "clears",
            Self::TideMist => "cools",
            Self::GroveFern => "bridges",
            Self::SkyDream => "lifts",
            Self::IceStone => "anchors",
        }
    }

    pub const fn types(self) -> [&'static str; 2] {
        match self {
            Self::SunStar => ["Sun", "Star"],
            Self::TideMist => ["Tide", "Mist"],
            Self::GroveFern => ["Grove", "Fern"],
            Self::SkyDream => ["Sky", "Dream"],
            Self::IceStone => ["Ice", "Stone"],
        }
    }

    pub const fn strong_against_types(self) -> [&'static str; 2] {
        match self {
            Self::SunStar => ["Ice", "Mist"],
            Self::TideMist => ["Stone", "Sun"],
            Self::GroveFern => ["Tide", "Stone"],
            Self::SkyDream => ["Grove", "Mist"],
            Self::IceStone => ["Sky", "Tide"],
        }
    }

    pub const fn counters_label(self) -> &'static str {
        match self {
            Self::SunStar => "Ice / Mist",
            Self::TideMist => "Stone / Sun",
            Self::GroveFern => "Tide / Stone",
            Self::SkyDream => "Grove / Mist",
            Self::IceStone => "Sky / Tide",
        }
    }
}

/// Map any of the 10 companion types (case-insensitive) to its 5-group affinity.
pub fn group_for_type(companion_type: &str) -> Option<AffinityGroup> {
    match companion_type.trim().to_ascii_lowercase().as_str() {
        "sun" | "star" => Some(AffinityGroup::SunStar),
        "tide" | "mist" => Some(AffinityGroup::TideMist),
        "grove" | "fern" => Some(AffinityGroup::GroveFern),
        "sky" | "dream" => Some(AffinityGroup::SkyDream),
        "ice" | "stone" => Some(AffinityGroup::IceStone),
        _ => None,
    }
}

/// Returns true when `attacker_type` counters `obstacle_type` on the 5-group Affinity Wheel.
pub fn is_strong_against(attacker_type: &str, obstacle_type: &str) -> bool {
    let Some(group) = group_for_type(attacker_type) else {
        return false;
    };
    group
        .strong_against_types()
        .iter()
        .any(|target| target.eq_ignore_ascii_case(obstacle_type.trim()))
}

/// Returns true when a companion counters an obstacle or wild companion type via
/// either the 5-group Affinity Wheel or authored `strong_against` overrides.
pub fn companion_counters_type(companion: &CompanionDef, target_type: &str) -> bool {
    is_strong_against(&companion.companion_type, target_type)
        || companion
            .strong_against
            .iter()
            .any(|t| t.eq_ignore_ascii_case(target_type.trim()))
}

/// Returns the primary regional / obstacle affinity type for a scene.
pub fn scene_affinity_type(def: &ClubDefinition, scene_id: &str) -> Option<&'static str> {
    let known = match scene_id {
        "village" => Some("Grove"),
        "meadow" => Some("Dream"),
        "cove" => Some("Tide"),
        "orchard" | "sundial" => Some("Sun"),
        "glade" => Some("Star"),
        "fernfall" | "mossbridge" | "cedarwatch" => Some("Fern"),
        "amberwoods" | "redrock" => Some("Stone"),
        "windmills" | "bellcrest" | "skycrag" => Some("Sky"),
        "coralbay" | "mistisle" | "reedfen" => Some("Mist"),
        "frostpass" | "glacierbay" | "silverpeak" => Some("Ice"),
        _ => None,
    };
    if known.is_some() {
        return known;
    }
    if let Some(companion) = def.companions.values().find(|c| c.home == scene_id)
        && let Some(group) = group_for_type(&companion.companion_type)
    {
        return Some(
            group
                .types()
                .into_iter()
                .find(|t| t.eq_ignore_ascii_case(&companion.companion_type))
                .unwrap_or(group.types()[0]),
        );
    }
    let scene = def.scenes.get(scene_id)?;
    match scene.region.as_str() {
        "Emerald Pinewoods" => Some("Fern"),
        "Sunstone Canyons" => Some("Stone"),
        "Breezebell Highlands" => Some("Sky"),
        "Tidewater Marshes" => Some("Mist"),
        "Silverpeak Alpine" => Some("Ice"),
        "Clover Valley" => Some("Grove"),
        _ => None,
    }
}

/// Reason a squad member qualifies for the 1.5x STAB / Affinity boost.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum BoostKind {
    /// Companion is in their home scene ("Shines here").
    Home,
    /// Companion's affinity group counters the scene's obstacle type.
    AffinityCounter,
    /// Companion shares the same 5-group affinity as the scene.
    AffinityMatch,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SquadBonus {
    pub friend_id: String,
    pub friend_name: String,
    pub companion_type: String,
    pub ability: String,
    pub from_partner: bool,
    pub kind: BoostKind,
    pub verb: &'static str,
    pub scene_type: Option<&'static str>,
}

impl SquadBonus {
    pub fn notice_suffix(&self) -> String {
        let role = if self.from_partner {
            format!("{} (partner)", self.friend_name)
        } else {
            self.friend_name.clone()
        };
        match self.kind {
            BoostKind::Home => format!("Shines here! {role} boosted rewards by 1.5×."),
            BoostKind::AffinityCounter => format!(
                "Affinity boost! {role} ({}) {} {} for 1.5× rewards.",
                self.companion_type,
                self.verb,
                self.scene_type.unwrap_or("trail obstacles")
            ),
            BoostKind::AffinityMatch => format!(
                "Shines here! {role} ({}) boosted rewards by 1.5×.",
                self.companion_type
            ),
        }
    }
}

/// Returns the active squad companion IDs: `[active_friend]` or `[active_friend, partner_friend]`.
pub fn squad_ids(state: &ClubState) -> Vec<&str> {
    let mut ids = vec![state.active_friend.as_str()];
    if let Some(partner) = state.partner_friend.as_deref()
        && partner != state.active_friend
        && state.friends.contains_key(partner)
    {
        ids.push(partner);
    }
    ids
}

/// True when `friend_id` is either the active companion or the paired trail partner.
pub fn squad_has_friend(state: &ClubState, friend_id: &str) -> bool {
    squad_ids(state).contains(&friend_id)
}

fn evaluate_companion_for_scene(
    def: &ClubDefinition,
    friend_id: &str,
    from_partner: bool,
    scene_id: &str,
) -> Option<SquadBonus> {
    let companion = def.companions.get(friend_id)?;
    let group = group_for_type(&companion.companion_type)?;
    let scene_type = scene_affinity_type(def, scene_id);

    if companion.home == scene_id {
        return Some(SquadBonus {
            friend_id: friend_id.to_owned(),
            friend_name: companion.name.clone(),
            companion_type: companion.companion_type.clone(),
            ability: companion.ability.clone(),
            from_partner,
            kind: BoostKind::Home,
            verb: group.verb(),
            scene_type,
        });
    }

    if let Some(target_type) = scene_type {
        if companion_counters_type(companion, target_type) {
            return Some(SquadBonus {
                friend_id: friend_id.to_owned(),
                friend_name: companion.name.clone(),
                companion_type: companion.companion_type.clone(),
                ability: companion.ability.clone(),
                from_partner,
                kind: BoostKind::AffinityCounter,
                verb: group.verb(),
                scene_type: Some(target_type),
            });
        }
        if group_for_type(target_type) == Some(group) {
            return Some(SquadBonus {
                friend_id: friend_id.to_owned(),
                friend_name: companion.name.clone(),
                companion_type: companion.companion_type.clone(),
                ability: companion.ability.clone(),
                from_partner,
                kind: BoostKind::AffinityMatch,
                verb: group.verb(),
                scene_type: Some(target_type),
            });
        }
    }

    None
}

/// Evaluates whether the active companion or paired partner earns a 1.5x STAB / Affinity boost in `scene_id`.
pub fn evaluate_scene_bonus(
    def: &ClubDefinition,
    state: &ClubState,
    scene_id: &str,
) -> Option<SquadBonus> {
    let active_bonus = evaluate_companion_for_scene(def, &state.active_friend, false, scene_id);
    let partner_bonus = state
        .partner_friend
        .as_deref()
        .filter(|id| *id != state.active_friend && state.friends.contains_key(*id))
        .and_then(|id| evaluate_companion_for_scene(def, id, true, scene_id));

    match (active_bonus, partner_bonus) {
        (Some(a), Some(b)) => {
            if b.kind < a.kind {
                Some(b)
            } else {
                Some(a)
            }
        }
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

/// Authoritative 1.5x STAB / Affinity multiplier (rounds half up so 1 -> 2, 2 -> 3, 12 -> 18, 20 -> 30).
pub const fn apply_stab_multiplier(base: u32) -> u32 {
    base.saturating_mul(3).saturating_add(1) / 2
}

/// Computes boosted XP for an activity in `scene_id` along with the triggering `SquadBonus`.
pub fn boosted_xp_for_scene(
    def: &ClubDefinition,
    state: &ClubState,
    scene_id: &str,
    base_xp: u32,
) -> (u32, Option<SquadBonus>) {
    match evaluate_scene_bonus(def, state, scene_id) {
        Some(bonus) => (apply_stab_multiplier(base_xp), Some(bonus)),
        None => (base_xp, None),
    }
}

/// Computes boosted trust gain for a wild companion encounter (1.5x if squad shines in the scene
/// or counters the wild companion's type).
pub fn boosted_trust_for_encounter(
    def: &ClubDefinition,
    state: &ClubState,
    companion_id: &str,
    base_trust: u32,
) -> (u32, Option<SquadBonus>) {
    if let Some(bonus) = evaluate_scene_bonus(def, state, &state.scene) {
        return (apply_stab_multiplier(base_trust), Some(bonus));
    }
    if let Some(target) = def.companions.get(companion_id) {
        for (idx, friend_id) in squad_ids(state).into_iter().enumerate() {
            if let Some(member) = def.companions.get(friend_id)
                && companion_counters_type(member, &target.companion_type)
                && let Some(group) = group_for_type(&member.companion_type)
            {
                let bonus = SquadBonus {
                    friend_id: friend_id.to_owned(),
                    friend_name: member.name.clone(),
                    companion_type: member.companion_type.clone(),
                    ability: member.ability.clone(),
                    from_partner: idx > 0,
                    kind: BoostKind::AffinityCounter,
                    verb: group.verb(),
                    scene_type: None,
                };
                return (apply_stab_multiplier(base_trust), Some(bonus));
            }
        }
    }
    (base_trust, None)
}

/// Gentle XP share earned by a paired trail partner when traveling in a 2-companion squad.
pub const fn partner_share_xp(active_xp: u32) -> u32 {
    active_xp / 2
}

/// Spends 1 ability charge when available for a companion field/encounter ability.
/// Never fails or hard-locks progression when charges are 0.
pub fn spend_ability_charge(state: &mut ClubState) -> bool {
    if state.ability_charges > 0 {
        state.ability_charges -= 1;
        true
    } else {
        false
    }
}

/// Extra field-ability XP granted when a squad companion spends 1 ability charge on a matched action.
pub const FIELD_ABILITY_BONUS_XP: u32 = 2;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::{
        ClubCommand, MAX_ABILITY_CHARGES, adopt, apply, finish_mission, finish_practice,
    };

    fn test_def() -> ClubDefinition {
        serde_json::from_str(include_str!("../../../../../content/club/bundled.v1.json"))
            .expect("bundled club definition")
    }

    #[test]
    fn all_ten_companion_types_map_to_five_affinity_groups() {
        let def = test_def();
        let mut types_by_group: std::collections::BTreeMap<
            &'static str,
            std::collections::BTreeSet<&str>,
        > = std::collections::BTreeMap::new();
        for companion in def.companions.values() {
            let group = group_for_type(&companion.companion_type).unwrap_or_else(|| {
                panic!(
                    "companion {} has unmapped type {}",
                    companion.id, companion.companion_type
                )
            });
            types_by_group
                .entry(group.id())
                .or_default()
                .insert(companion.companion_type.as_str());
        }
        assert_eq!(types_by_group.len(), 5);
        for (group_id, types) in types_by_group {
            assert_eq!(
                types.len(),
                2,
                "group {group_id} should contain exactly 2 companion types"
            );
        }
    }

    #[test]
    fn affinity_wheel_obstacle_cycle_matches_specification() {
        // Sun / Star clears Ice / Mist
        assert!(is_strong_against("Sun", "Ice"));
        assert!(is_strong_against("Star", "Mist"));
        assert!(!is_strong_against("Sun", "Tide"));

        // Tide / Mist cools Stone / Sun
        assert!(is_strong_against("Tide", "Stone"));
        assert!(is_strong_against("Mist", "Sun"));
        assert!(!is_strong_against("Tide", "Grove"));

        // Grove / Fern bridges Tide / Stone
        assert!(is_strong_against("Grove", "Tide"));
        assert!(is_strong_against("Fern", "Stone"));
        assert!(!is_strong_against("Grove", "Sky"));

        // Sky / Dream lifts Grove / Mist
        assert!(is_strong_against("Sky", "Grove"));
        assert!(is_strong_against("Dream", "Mist"));
        assert!(!is_strong_against("Sky", "Ice"));

        // Ice / Stone anchors Sky / Tide
        assert!(is_strong_against("Ice", "Sky"));
        assert!(is_strong_against("Stone", "Tide"));
        assert!(!is_strong_against("Ice", "Sun"));
    }

    #[test]
    fn every_scene_has_a_deterministic_affinity_type() {
        let def = test_def();
        for scene_id in def.scenes.keys() {
            let affinity = scene_affinity_type(&def, scene_id);
            assert!(
                affinity.is_some(),
                "scene {scene_id} should have a regional affinity type"
            );
            assert!(group_for_type(affinity.unwrap()).is_some());
        }
    }

    #[test]
    fn stab_multiplier_rounds_half_up_to_1_5x() {
        assert_eq!(apply_stab_multiplier(0), 0);
        assert_eq!(apply_stab_multiplier(1), 2);
        assert_eq!(apply_stab_multiplier(2), 3);
        assert_eq!(apply_stab_multiplier(8), 12);
        assert_eq!(apply_stab_multiplier(12), 18);
        assert_eq!(apply_stab_multiplier(20), 30);
    }

    #[test]
    fn active_or_partner_triggers_real_stab_bonus_on_practice_and_mission() {
        let def = test_def();
        // Start in village with Pip (Grove, home = village) -> Home STAB!
        let mut state = adopt(&def);
        let base_practice = def.training.xp;
        let practice = finish_practice(&def, &mut state).expect("practice in home scene");
        assert_eq!(
            *state.friends.get("pip").unwrap(),
            apply_stab_multiplier(base_practice)
        );
        if let super::super::ClubEffect::Reward { text, growth, .. } = practice {
            assert_eq!(growth.xp, apply_stab_multiplier(base_practice));
            assert!(
                text.contains("1.5×"),
                "reward text should mention 1.5×: {text}"
            );
        } else {
            panic!("expected reward effect");
        }

        // Move to orchard (Sun) with Pip alone (Grove does not match or counter Sun) -> base XP.
        let mut neutral = adopt(&def);
        neutral.scene = "orchard".into();
        let neutral_practice = finish_practice(&def, &mut neutral).expect("neutral practice");
        if let super::super::ClubEffect::Reward { growth, .. } = neutral_practice {
            assert_eq!(growth.xp, base_practice);
        } else {
            panic!("expected reward effect");
        }

        // Pair Skipper (Tide -> cools Sun!) as partner in orchard -> 1.5x Affinity Counter + partner XP share!
        let mut squad = adopt(&def);
        squad.scene = "orchard".into();
        squad.friends.insert("skipper".into(), 0);
        squad = apply(
            &def,
            &squad,
            &ClubCommand::SelectPartner {
                friend_id: Some("skipper".into()),
            },
        )
        .expect("select skipper as partner")
        .state;
        let squad_practice = finish_practice(&def, &mut squad).expect("squad practice");
        let expected = apply_stab_multiplier(base_practice);
        if let super::super::ClubEffect::Reward { growth, text, .. } = squad_practice {
            assert_eq!(growth.xp, expected);
            assert!(text.contains("Skipper"), "should credit partner: {text}");
        } else {
            panic!("expected reward effect");
        }
        assert_eq!(
            *squad.friends.get("skipper").unwrap(),
            partner_share_xp(expected)
        );

        // Mission completion in village with Pip -> 1.5x mission reward XP!
        let mut mission_state = adopt(&def);
        let berries = def.missions.iter().find(|m| m.id == "berries").unwrap();
        let mission_effect =
            finish_mission(&def, &mut mission_state, "berries").expect("finish berries");
        if let super::super::ClubEffect::Reward { growth, text, .. } = mission_effect {
            assert_eq!(growth.xp, apply_stab_multiplier(berries.reward.xp));
            assert!(
                text.contains("1.5×"),
                "mission reward should mention 1.5×: {text}"
            );
        } else {
            panic!("expected reward effect");
        }
    }

    #[test]
    fn ability_charges_spend_on_field_ability_never_hard_lock_and_refresh_at_camp() {
        let def = test_def();
        let state = adopt(&def);
        assert_eq!(state.ability_charges, MAX_ABILITY_CHARGES);

        // Collecting berry1 in village with Pip (home match) spends 1 charge and grants 1.5x + ability bonus.
        let out1 = apply(
            &def,
            &state,
            &ClubCommand::Interact {
                entity_id: "berry1".into(),
                position: None,
            },
        )
        .expect("collect berry1");
        assert_eq!(out1.state.ability_charges, MAX_ABILITY_CHARGES - 1);
        let expected_charged = apply_stab_multiplier(def.pickup_xp) + FIELD_ABILITY_BONUS_XP;
        assert_eq!(*out1.state.friends.get("pip").unwrap(), expected_charged);

        // Drain charges to 0: collecting berry2 STILL succeeds (never hard-locks) with 1.5x STAB!
        let mut empty = out1.state;
        empty.ability_charges = 0;
        let before_xp = *empty.friends.get("pip").unwrap();
        let out2 = apply(
            &def,
            &empty,
            &ClubCommand::Interact {
                entity_id: "berry2".into(),
                position: None,
            },
        )
        .expect("collect berry2 with 0 charges still succeeds");
        assert_eq!(out2.state.ability_charges, 0);
        assert_eq!(
            *out2.state.friends.get("pip").unwrap(),
            before_xp + apply_stab_multiplier(def.pickup_xp)
        );

        // Rest at camp refills charges to max.
        let rested = apply(&def, &out2.state, &ClubCommand::RestAtCamp).expect("rest at camp");
        assert_eq!(rested.state.ability_charges, MAX_ABILITY_CHARGES);
    }

    #[test]
    fn partner_satisfies_companion_requirement_on_mission_and_boosts_encounter_trust() {
        let def = test_def();
        let mut state = adopt(&def);
        state.friends.insert("maple".into(), 0);
        state = apply(
            &def,
            &state,
            &ClubCommand::SelectPartner {
                friend_id: Some("maple".into()),
            },
        )
        .expect("pair maple")
        .state;
        assert!(squad_has_friend(&state, "pip"));
        assert!(squad_has_friend(&state, "maple"));
        assert!(!squad_has_friend(&state, "frost"));

        // Maple (Sun) counters Frost (Ice) in a neutral scene -> 1.5x trust (+2 instead of +1).
        state.scene = "orchard".into();
        let (trust, bonus) = boosted_trust_for_encounter(&def, &state, "frost", 1);
        assert_eq!(trust, 2);
        assert!(bonus.is_some());
    }
}
