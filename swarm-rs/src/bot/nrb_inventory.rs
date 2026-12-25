use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::state::ItemSlot;
use crate::text::fold_vi;
use crate::world::shared::SharedWorld;

pub const ITEM_NRB_POUCH_DEFAULT: i16 = 1958;
pub const ITEM_NRB_BALL_MIN: i16 = 925;
pub const ITEM_NRB_BALL_MAX: i16 = 931;
pub const OPT_NON_TRADABLE: i16 = 30;
pub const MAP_DAO_KAME: u16 = 5;
pub const MAP_SIEU_THI: u16 = 84;
pub const MAX_TRADE_SLOTS: usize = 8;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ItemCountWire {
    pub item_id: i16,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub qty: i32,
    #[serde(default, skip_serializing_if = "is_zero_usize")]
    pub slots: usize,
}

fn is_zero_usize(v: &usize) -> bool {
    *v == 0
}

#[derive(Clone, Debug)]
pub struct TradeAssignment {
    pub session_id: String,
    pub role: String,
    pub partner_char_id: i32,
    pub partner_char_name: String,
    pub target_item_ids: Vec<i16>,
    pub stack_priority_ids: Vec<i16>,
    pub max_slots: usize,
    pub meet_map_id: u16,
    pub meet_zone_id: i8,
    pub avoid_zones: Vec<i8>,
    pub is_zone_picker: bool,
    pub pre_action: String,
    pub timeout_sec: i32,
}

impl Default for TradeAssignment {
    fn default() -> Self {
        Self {
            session_id: String::new(),
            role: "giver".into(),
            partner_char_id: 0,
            partner_char_name: String::new(),
            target_item_ids: vec![ITEM_NRB_POUCH_DEFAULT],
            stack_priority_ids: Vec::new(),
            max_slots: MAX_TRADE_SLOTS,
            meet_map_id: MAP_DAO_KAME,
            meet_zone_id: -1,
            avoid_zones: Vec::new(),
            is_zone_picker: false,
            pre_action: "none".into(),
            timeout_sec: 120,
        }
    }
}

impl TradeAssignment {
    pub fn is_giver(&self) -> bool {
        self.role == "giver"
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        let session_id = v.get("session_id").and_then(|x| x.as_str())?.trim().to_string();
        if session_id.is_empty() {
            return None;
        }
        let partner_char_id = v.get("partner_char_id").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
        let role = v.get("role").and_then(|x| x.as_str()).unwrap_or("giver").trim().to_ascii_lowercase();
        let partner_char_name = v.get("partner_char_name").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
        let mut target_item_ids: Vec<i16> = v
            .get("target_item_ids")
            .and_then(|x| x.as_array())
            .map(|a| a.iter().filter_map(|i| i.as_i64()).filter(|&i| (1..=9999).contains(&i)).map(|i| i as i16).collect())
            .unwrap_or_default();
        if target_item_ids.is_empty() {
            target_item_ids.push(ITEM_NRB_POUCH_DEFAULT);
        }
        let stack_priority_ids: Vec<i16> = v
            .get("stack_priority_ids")
            .and_then(|x| x.as_array())
            .map(|a| a.iter().filter_map(|i| i.as_i64()).filter(|&i| (1..=9999).contains(&i)).map(|i| i as i16).collect())
            .unwrap_or_default();
        let max_slots = v.get("max_slots").and_then(|x| x.as_u64()).unwrap_or(8).clamp(1, MAX_TRADE_SLOTS as u64) as usize;
        let mut meet_map_id = v.get("meet_map_id").and_then(|x| x.as_u64()).unwrap_or(MAP_DAO_KAME as u64) as u16;
        if meet_map_id != MAP_DAO_KAME && meet_map_id != MAP_SIEU_THI {
            meet_map_id = MAP_DAO_KAME;
        }
        let meet_zone_id = v.get("meet_zone_id").and_then(|x| x.as_i64()).unwrap_or(-1).clamp(-1, 99) as i8;
        let avoid_zones: Vec<i8> = v
            .get("avoid_zones")
            .and_then(|x| x.as_array())
            .map(|a| a.iter().filter_map(|i| i.as_i64()).filter(|&i| (0..=99).contains(&i)).map(|i| i as i8).collect())
            .unwrap_or_default();
        let is_zone_picker = v.get("is_zone_picker").and_then(|x| x.as_bool()).unwrap_or(false);
        let pre_action = v.get("pre_action").and_then(|x| x.as_str()).unwrap_or("none").trim().to_ascii_lowercase();
        let timeout_sec = v.get("timeout_sec").and_then(|x| x.as_i64()).unwrap_or(120).clamp(30, 600) as i32;
        Some(Self {
            session_id,
            role,
            partner_char_id,
            partner_char_name,
            target_item_ids,
            stack_priority_ids,
            max_slots,
            meet_map_id,
            meet_zone_id,
            avoid_zones,
            is_zone_picker,
            pre_action,
            timeout_sec,
        })
    }
}

/// Kiểm tra 1 tên vật phẩm trong `ItemTemplates` có phải Túi Ngọc Rồng Băng / Túi Ngọc Rồng Sao Băng hay không.
pub fn is_nrb_pouch_template_name(raw_name: &str) -> bool {
    let f = fold_vi(raw_name);
    f.contains("tui") && f.contains("ngocrong") && f.contains("bang")
}

/// Trả về danh sách ID Túi NR Băng hiệu lực (cấu hình + tự nhận diện live trong `SharedWorld`).
pub fn resolve_nrb_pouch_ids(world: &Arc<SharedWorld>, configured: &[i16], auto_detect: bool) -> Vec<i16> {
    let mut ids: Vec<i16> = configured.iter().copied().filter(|&id| id > 0).collect();
    if ids.is_empty() {
        ids.push(ITEM_NRB_POUCH_DEFAULT);
    }
    if auto_detect {
        if let Ok(meta) = world.meta.read() {
            for (&id, tpl) in &meta.items {
                if id > 0 && is_nrb_pouch_template_name(&tpl.name) && !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
    }
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// SSOT bảo vệ cứng: không bao giờ bán/vứt/tự ăn Túi NR Băng hoặc Ngọc Rồng Băng 1–7 sao.
pub fn is_nrb_protected_id(tid: i16, configured_pouches: &[i16]) -> bool {
    tid == ITEM_NRB_POUCH_DEFAULT
        || (ITEM_NRB_BALL_MIN..=ITEM_NRB_BALL_MAX).contains(&tid)
        || configured_pouches.contains(&tid)
}

/// Đếm tổng số viên Ngọc Rồng Băng 1–7 sao và bitmask 7 bit (bit 0 = 1 sao .. bit 6 = 7 sao).
pub fn count_nrb_balls(bag: &[Option<ItemSlot>], box_items: &[Option<ItemSlot>]) -> (i32, i32) {
    let mut total = 0i32;
    let mut mask = 0i32;
    for s in bag.iter().chain(box_items.iter()).flatten() {
        if (ITEM_NRB_BALL_MIN..=ITEM_NRB_BALL_MAX).contains(&s.template_id) {
            total += s.quantity.max(1);
            let bit = (s.template_id - ITEM_NRB_BALL_MIN) as u32;
            mask |= 1 << bit;
        }
    }
    (total, mask)
}

pub fn is_tradable(slot: &ItemSlot) -> bool {
    !slot.options.iter().any(|o| o.id == OPT_NON_TRADABLE)
}

pub fn is_target_item(tid: i16, targets: &[i16]) -> bool {
    targets.contains(&tid)
}

pub fn count_free_slots(items: &[Option<ItemSlot>]) -> usize {
    items.iter().filter(|s| s.is_none()).count()
}

pub fn count_matched(items: &[Option<ItemSlot>], targets: &[i16]) -> (i32, usize) {
    if targets.is_empty() {
        return (0, 0);
    }
    let mut qty = 0i32;
    let mut slots = 0usize;
    for s in items.iter().flatten() {
        if is_target_item(s.template_id, targets) && is_tradable(s) {
            qty += s.quantity.max(1);
            slots += 1;
        }
    }
    (qty, slots)
}

/// Đếm tất cả Túi NR Băng trong mảng (kể cả trường hợp có opt 30 để vẫn thống kê đúng chỉ tiêu farm 2/2).
pub fn count_all_pouches(items: &[Option<ItemSlot>], targets: &[i16]) -> (i32, usize) {
    if targets.is_empty() {
        return (0, 0);
    }
    let mut qty = 0i32;
    let mut slots = 0usize;
    for s in items.iter().flatten() {
        if is_target_item(s.template_id, targets) {
            qty += s.quantity.max(1);
            slots += 1;
        }
    }
    (qty, slots)
}

pub fn snapshot_bag_counts(bag: &[Option<ItemSlot>], targets: &[i16]) -> BTreeMap<i16, i32> {
    let mut map = BTreeMap::new();
    for s in bag.iter().flatten() {
        if is_target_item(s.template_id, targets) && is_tradable(s) {
            *map.entry(s.template_id).or_insert(0) += s.quantity.max(1);
        }
    }
    map
}

pub fn diff_transferred_items(
    before: &BTreeMap<i16, i32>,
    after: &BTreeMap<i16, i32>,
    is_giver: bool,
) -> (i32, Vec<ItemCountWire>) {
    let mut total = 0i32;
    let mut out = Vec::new();
    let mut all_ids = BTreeMap::<i16, ()>::new();
    for &k in before.keys().chain(after.keys()) {
        all_ids.insert(k, ());
    }
    for tid in all_ids.keys().copied() {
        let b = before.get(&tid).copied().unwrap_or(0);
        let a = after.get(&tid).copied().unwrap_or(0);
        let delta = if is_giver { b - a } else { a - b };
        if delta > 0 {
            total += delta;
            out.push(ItemCountWire { item_id: tid, name: String::new(), qty: delta, slots: 0 });
        }
    }
    (total, out)
}

pub fn summarize_bag_items(
    bag: &[Option<ItemSlot>],
    world: &Arc<SharedWorld>,
    max_items: usize,
) -> Vec<ItemCountWire> {
    if max_items == 0 {
        return Vec::new();
    }
    let mut map = BTreeMap::<i16, (i32, usize)>::new();
    for s in bag.iter().flatten() {
        if s.template_id < 0 || s.quantity <= 0 {
            continue;
        }
        let e = map.entry(s.template_id).or_insert((0, 0));
        e.0 += s.quantity;
        e.1 += 1;
    }
    let meta_guard = world.meta.read().ok();
    map.into_iter()
        .take(max_items)
        .map(|(item_id, (qty, slots))| {
            let name = meta_guard
                .as_ref()
                .and_then(|m| m.items.get(&item_id))
                .map(|t| t.name.clone())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| format!("Item #{}", item_id));
            ItemCountWire { item_id, name, qty, slots }
        })
        .collect()
}

pub fn summarize_matched_named(
    bag: &[Option<ItemSlot>],
    box_items: &[Option<ItemSlot>],
    targets: &[i16],
    scan_box: bool,
    resolve_name: impl Fn(i16) -> String,
) -> Vec<ItemCountWire> {
    let mut map = BTreeMap::<i16, (i32, usize)>::new();
    for s in bag.iter().flatten() {
        if is_target_item(s.template_id, targets) && is_tradable(s) {
            let e = map.entry(s.template_id).or_insert((0, 0));
            e.0 += s.quantity.max(1);
            e.1 += 1;
        }
    }
    if scan_box {
        for s in box_items.iter().flatten() {
            if is_target_item(s.template_id, targets) && is_tradable(s) {
                let e = map.entry(s.template_id).or_insert((0, 0));
                e.0 += s.quantity.max(1);
                e.1 += 1;
            }
        }
    }
    map.into_iter()
        .map(|(item_id, (qty, slots))| ItemCountWire {
            item_id,
            name: resolve_name(item_id),
            qty,
            slots,
        })
        .collect()
}

#[cfg(test)]
pub fn find_matched_bag_slots(
    bag: &[Option<ItemSlot>],
    targets: &[i16],
    rejected: &[i8],
    max_slots: usize,
) -> Vec<(usize, i8)> {
    find_matched_bag_slots_prioritized(bag, targets, &[], rejected, max_slots)
}

pub fn find_matched_bag_slots_prioritized(
    bag: &[Option<ItemSlot>],
    targets: &[i16],
    priority_ids: &[i16],
    rejected: &[i8],
    max_slots: usize,
) -> Vec<(usize, i8)> {
    let mut prio = Vec::new();
    let mut rest = Vec::new();
    for (arr_idx, opt) in bag.iter().enumerate() {
        let Some(it) = opt.as_ref() else { continue };
        if !is_target_item(it.template_id, targets) || !is_tradable(it) {
            continue;
        }
        let ui = arr_idx as i8;
        if rejected.contains(&ui) {
            continue;
        }
        if !priority_ids.is_empty() && priority_ids.contains(&it.template_id) {
            prio.push((arr_idx, ui));
        } else {
            rest.push((arr_idx, ui));
        }
    }
    prio.extend(rest);
    prio.truncate(max_slots);
    prio
}

/// Trả về danh sách ID mục tiêu đang nằm trong hành trang có thể xếp chồng tiếp (còn dư headroom stack)
/// để Go Hub không bóp nhầm `MaxSlots = 1` khi Acc Nhận còn ít ô trống nhưng đã có sẵn stack cùng ID.
pub fn collect_bag_stackable_ids(
    bag: &[Option<ItemSlot>],
    targets: &[i16],
    is_stackable: impl Fn(i16) -> bool,
) -> Vec<i16> {
    if targets.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for it in bag.iter().flatten() {
        if !is_target_item(it.template_id, targets) || !is_tradable(it) {
            continue;
        }
        let stackable = is_stackable(it.template_id) || it.quantity > 1;
        let max_safe = if it.template_id == 457 { 4500 } else { 45 };
        if stackable && it.quantity < max_safe && !out.contains(&it.template_id) {
            out.push(it.template_id);
        }
    }
    out.sort_unstable();
    out
}

pub fn find_first_matched_slot(items: &[Option<ItemSlot>], targets: &[i16], skip_slots: &[i8]) -> Option<i8> {
    for (arr_idx, opt) in items.iter().enumerate() {
        let Some(it) = opt.as_ref() else { continue };
        let slot = arr_idx as i8;
        if skip_slots.contains(&slot) {
            continue;
        }
        if is_target_item(it.template_id, targets) && is_tradable(it) {
            return Some(slot);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ItemOption;

    fn mk(tid: i16, qty: i32, idx: i8, locked: bool) -> Option<ItemSlot> {
        Some(ItemSlot {
            template_id: tid,
            quantity: qty,
            index_ui: idx,
            options: if locked { vec![ItemOption { id: OPT_NON_TRADABLE, param: 0 }] } else { vec![] },
        })
    }

    #[test]
    fn detects_nrb_pouch_names_and_protects_items() {
        assert!(is_nrb_pouch_template_name("Túi ngọc rồng băng"));
        assert!(is_nrb_pouch_template_name("Túi Ngọc Rồng Sao Băng"));
        assert!(!is_nrb_pouch_template_name("Túi mù Halloween"));
        assert!(!is_nrb_pouch_template_name("Ngọc rồng băng 1 sao"));

        assert!(is_nrb_protected_id(1958, &[1958]));
        assert!(is_nrb_protected_id(2205, &[1958, 2205]));
        assert!(is_nrb_protected_id(925, &[1958]));
        assert!(is_nrb_protected_id(931, &[1958]));
        assert!(!is_nrb_protected_id(220, &[1958]));
    }

    #[test]
    fn filters_option30_for_trade_but_counts_all_pouches_for_daily_goal() {
        let bag = vec![
            mk(1958, 1, 0, false),
            mk(1958, 1, 1, true), // opt 30: vẫn tính vào tiến độ farm nhưng không đưa vào GD
            mk(925, 1, 2, false),
            mk(931, 1, 3, false),
            None,
        ];
        assert_eq!(count_matched(&bag, &[1958]), (1, 1));
        assert_eq!(count_all_pouches(&bag, &[1958]), (2, 2));
        let (balls, mask) = count_nrb_balls(&bag, &[]);
        assert_eq!(balls, 2);
        assert_eq!(mask, (1 << 0) | (1 << 6));
    }

    #[test]
    fn summarizes_bag_items_sorted_with_names_and_bound() {
        let world = SharedWorld::load(std::path::Path::new("."));
        if let Ok(mut meta) = world.meta.write() {
            meta.items.insert(225, crate::world::shared::ItemTemplateMeta {
                id: 225, item_type: 15, gender: 3, name: "Mảnh đá vụn".into(), level: 0, str_require: 0, icon_id: 0, is_up_to_up: true,
            });
        }
        let bag = vec![
            mk(1958, 1, 0, false),
            mk(225, 4, 1, false),
            None,
            mk(225, 6, 2, false),
        ];
        let sum = summarize_bag_items(&bag, &world, 40);
        assert_eq!(sum.len(), 2);
        assert_eq!(sum[0].item_id, 225);
        assert_eq!(sum[0].name, "Mảnh đá vụn");
        assert_eq!(sum[0].qty, 10);
        assert_eq!(sum[1].item_id, 1958);
        assert_eq!(sum[1].name, "Item #1958");
        assert_eq!(summarize_bag_items(&bag, &world, 1).len(), 1);
    }
}
