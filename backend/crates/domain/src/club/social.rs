//! Link Cable item swap counters and Rescue Relay badge helpers.
use super::ClubState;

pub fn record_traded_item(state: &mut ClubState, item_id: &str, count: u32) {
    if item_id.is_empty() || count == 0 {
        return;
    }
    let entry = state.traded_items.entry(item_id.to_owned()).or_insert(0);
    *entry = (*entry).saturating_add(count).min(9999);
}

pub fn record_relay_badge(state: &mut ClubState, badge_id: &str) -> bool {
    if badge_id.is_empty() {
        return false;
    }
    state.relay_badges.insert(badge_id.to_owned())
}
