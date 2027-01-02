use std::collections::HashMap;
use std::sync::Arc;

use crate::bot::combat::{is_skh_slot, item_star_count};
use crate::bot::kilis_zone::compact_text;
use crate::bot::profile::{
    TrainProfile, ITEM_GOLD_BAR, ITEM_NHO_TIM, ITEM_NHO_XANH, ITEM_PORATA_1, ITEM_PORATA_2,
    ITEM_PORATA_3, ITEM_TDLT, ITEM_TDLT_2, ITEM_TDLT_3,
};
use crate::state::{ItemSlot, SessionState};
use crate::text::fold_vi;
use crate::world::shared::SharedWorld;

pub const OPT_USE_MINUTES: i16 = 1;
pub const OPT_EFFECT_MINUTES: i16 = 9;
pub const OPT_POWER_BILLION: i16 = 21;
pub const OPT_NON_TRADABLE: i16 = 30;
pub const OPT_LVITEM: i16 = 72;
pub const OPT_STARSLOT: i16 = 102;
pub const OPT_MAXSTARSLOT: i16 = 107;
pub const UNDROPPABLE_BLACKLIST_MS: i64 = 300_000;
pub const UNSELLABLE_BLACKLIST_MS: i64 = 300_000;
pub const DROP_CONFIRM_TIMEOUT_MS: i64 = 1_800;
pub const DROP_POST_CONFIRM_VERIFY_MS: i64 = 1_800;
pub const SELL_CONFIRM_TIMEOUT_MS: i64 = 2_500;

/// Trả về số phút còn lại theo option thật (OPT 1 / OPT 9).
/// Nếu không có option thời gian nào -> trả None (không rõ phút, dựa vào trạng thái kích hoạt).
pub fn tdlt_remaining_minutes(slot: &ItemSlot) -> Option<i32> {
    if slot.quantity <= 0 || !is_tdlt_item_id(slot.template_id) {
        return Some(0);
    }
    let mut best: Option<i32> = None;
    for opt in &slot.options {
        if opt.id == OPT_USE_MINUTES || opt.id == OPT_EFFECT_MINUTES {
            best = Some(best.map(|b| b.max(opt.param)).unwrap_or(opt.param));
        }
    }
    best
}

pub fn total_tdlt_minutes(st: &SessionState) -> i32 {
    let mut total = 0i32;
    for it in st.bag.iter().flatten() {
        if !is_tdlt_item_id(it.template_id) {
            continue;
        }
        if let Some(m) = tdlt_remaining_minutes(it) {
            if m > 0 {
                total = total.saturating_add(m);
            }
        }
    }
    total
}

/// SSOT: item TĐLT dùng được chỉ khi không hết phút (`!= Some(0)`) và chưa quá 2 lần dùng thất bại.
pub fn is_tdlt_slot_usable(slot: &ItemSlot, exhausted_by_failed_use: bool) -> bool {
    if slot.quantity <= 0 || !is_tdlt_item_id(slot.template_id) {
        return false;
    }
    match tdlt_remaining_minutes(slot) {
        Some(0) => false,
        Some(m) if m > 0 => true,
        Some(_) => false,
        None => !exhausted_by_failed_use,
    }
}

pub fn find_usable_tdlt_slot(
    st: &SessionState,
    preferred: i16,
    fail_slot: Option<i8>,
    fail_count: u8,
) -> Option<i8> {
    let order = [preferred, ITEM_TDLT, ITEM_TDLT_2, ITEM_TDLT_3];
    for &tid in &order {
        if tid <= 0 {
            continue;
        }
        for it in st.bag.iter().flatten() {
            if it.template_id != tid {
                continue;
            }
            let exhausted = fail_slot == Some(it.index_ui) && fail_count >= 2;
            if is_tdlt_slot_usable(it, exhausted) {
                return Some(it.index_ui);
            }
        }
    }
    None
}

pub fn has_alternate_spec_buy(st: &SessionState, item_id: i16) -> bool {
    st.shop_items
        .iter()
        .any(|x| x.template_id == item_id && (x.is_buy_spec || x.buy_spec > 0))
}

pub fn is_drop_rejected_msg(text: &str) -> bool {
    let c = compact_text(text);
    c.contains("khongthevut")
        || c.contains("khongvutduoc")
        || c.contains("khongthebo")
        || c.contains("khongthehuy")
        || c.contains("vatphamsukien")
        || c.contains("cannotdrop")
}

pub fn is_sell_rejected_msg(text: &str) -> bool {
    let c = compact_text(text);
    c.contains("khongtheban")
        || c.contains("khongbanduoc")
        || c.contains("khongthebanlai")
        || c.contains("khongban")
        || c.contains("cannotsell")
}

/// Tập option trắng cơ bản duy nhất được phép xuất hiện trên trang bị rác (type 0..=4) rớt từ quái.
/// Mọi option khác (21 SM tỉ, 30 khóa, 34..36 Ấn, 41 thưởng, 50/77/103 %, 72 cấp +, 86/87 ký gửi,
/// 93/252 HSD, 102 sao đã ép, SKH 127..144/233..254, 154 ko bán lại, 208 chuyển hóa, 210..228...) đều tự động khóa bảo vệ!
pub fn is_white_trash_option_id(opt_id: i16) -> bool {
    matches!(opt_id, 0 | 6 | 7 | 14 | 22 | 23 | 27 | 28 | 47 | 73 | 107)
}

/// Bảo vệ tuyệt đối trang bị cấp cao / sự kiện: Thần Linh (555..567 lv13), Hủy Diệt (650..662 lv14),
/// Quần đi biển (691..693), Thiên Sứ (1048..1062 lv15), và mọi trang bị mới ID >= 500 hoặc yêu cầu SM >= 1 tỉ.
pub fn is_protected_equipment_template(
    tpl_id: i16,
    item_type: i8,
    level: i8,
    name: &str,
    str_require: i32,
) -> bool {
    if !(0..=4).contains(&item_type) {
        return false;
    }
    if tpl_id >= 500 || level >= 13 || str_require >= 1_000_000_000 {
        return true;
    }
    let c = compact_text(name);
    c.contains("than") || c.contains("huydiet") || c.contains("thiensu") || c.contains("dibien")
}

/// Bảo vệ trang bị đã nâng cấp (+1..+8), đã ép sao, bị khóa/ấn/ký gửi/chuyển hóa/chỉ số ẩn (dùng chung cho Drop & Sell).
pub fn has_valuable_equipment_option(it: &ItemSlot) -> bool {
    it.options.iter().any(|o| {
        matches!(
            o.id,
            OPT_POWER_BILLION
                | OPT_NON_TRADABLE
                | 34..=36
                | 41
                | 86
                | 87
                | 154
                | 208
                | 210..=219
        ) || (o.id == OPT_LVITEM && o.param > 0)
            || (o.id == OPT_STARSLOT && o.param > 0)
            || (o.id == 228 && o.param > 0)
    })
}

pub fn is_undroppable_blacklisted(
    map: &mut HashMap<(i8, i16), i64>,
    slot_idx: i8,
    tpl_id: i16,
    now_ms: i64,
) -> bool {
    if let Some(&until) = map.get(&(slot_idx, tpl_id)) {
        if now_ms >= until {
            map.remove(&(slot_idx, tpl_id));
            return false;
        }
        return true;
    }
    false
}

/// Tạo dấu vân tay ổn định (template_id + options đã sort) cho 1 món trang bị để bảo vệ Login Baseline Bag Guard.
pub fn equip_fingerprint(it: &ItemSlot) -> String {
    let mut opts: Vec<(i16, i32)> = it.options.iter().map(|o| (o.id, o.param)).collect();
    opts.sort_unstable();
    let mut fp = format!("{}:", it.template_id);
    for (idx, (id, param)) in opts.into_iter().enumerate() {
        if idx > 0 {
            fp.push(',');
        }
        fp.push_str(&format!("{}={}", id, param));
    }
    fp
}

/// Chụp multiset trang bị (type 0..=4) đang có sẵn trong hành trang lúc mới vào game (merge theo max, không bao giờ co nhỏ).
pub fn capture_equip_baseline_counts(
    st: &SessionState,
    world: &Arc<SharedWorld>,
    dst: &mut HashMap<String, usize>,
) {
    let mut cur: HashMap<String, usize> = HashMap::new();
    for it in st.bag.iter().flatten() {
        if it.quantity <= 0 {
            continue;
        }
        let Some(meta) = world.item_meta(it.template_id) else {
            continue;
        };
        if !(0..=4).contains(&meta.item_type) {
            continue;
        }
        *cur.entry(equip_fingerprint(it)).or_insert(0) += 1;
    }
    for (fp, cnt) in cur {
        let e = dst.entry(fp).or_insert(0);
        if cnt > *e {
            *e = cnt;
        }
    }
}

pub fn find_next_droppable_slot(
    st: &SessionState,
    p: &TrainProfile,
    world: &Arc<SharedWorld>,
    undroppable: &mut HashMap<(i8, i16), i64>,
    now_ms: i64,
) -> Option<(i8, i16, i32)> {
    for it in st.bag.iter().flatten() {
        if !is_slot_allowed_to_drop(st, it.index_ui, p, world) {
            continue;
        }
        if is_undroppable_blacklisted(undroppable, it.index_ui, it.template_id, now_ms) {
            continue;
        }
        return Some((it.index_ui, it.template_id, it.quantity));
    }
    None
}

pub fn resolve_shop_buy_type(st: &SessionState, item_id: i16, fallback: i8) -> i8 {
    let mut has_spec = false;
    let mut has_gold = false;
    let mut has_coin = false;
    let mut min_gold = i32::MAX;
    let mut min_spec = i32::MAX;
    for it in st.shop_items.iter().filter(|x| x.template_id == item_id) {
        if it.is_buy_spec || it.buy_spec > 0 {
            has_spec = true;
            min_spec = min_spec.min(it.buy_spec.max(1));
        }
        if it.buy_gold > 0 {
            has_gold = true;
            min_gold = min_gold.min(it.buy_gold);
        }
        if it.buy_coin > 0 { has_coin = true; }
    }
    if has_spec || has_gold || has_coin {
        if fallback == 0 {
            if has_coin { return 0; }
            if has_gold { return 1; }
            if has_spec { return 3; }
        } else {
            let need_gold = if has_gold { min_gold } else { 1 };
            let need_spec = if has_spec { min_spec } else { 1 };
            if has_spec && (!has_gold || (st.luong < need_gold && st.luong_khoa >= need_spec)) { return 3; }
            if has_gold { return 1; }
            if has_spec { return 3; }
            if has_coin { return 0; }
        }
    }
    fallback
}

pub fn total_gems(st: &SessionState) -> i32 {
    st.luong.max(0).saturating_add(st.luong_khoa.max(0))
}

pub fn is_tdlt_item_id(tpl_id: i16) -> bool {
    matches!(tpl_id, ITEM_TDLT | ITEM_TDLT_2 | ITEM_TDLT_3)
}

pub fn normalize_tdlt_item_id(tpl_id: i16) -> i16 {
    if is_tdlt_item_id(tpl_id) { tpl_id } else { ITEM_TDLT }
}

pub fn tdlt_min_gems(item_id: i16) -> i32 {
    match normalize_tdlt_item_id(item_id) {
        ITEM_TDLT_2 => 9,
        ITEM_TDLT_3 => 22,
        _ => 1,
    }
}

pub fn tdlt_required_gems(st: &SessionState, item_id: i16) -> i32 {
    let tid = normalize_tdlt_item_id(item_id);
    let mut best: Option<i32> = None;
    for it in st.shop_items.iter().filter(|x| x.template_id == tid) {
        if it.buy_gold > 0 {
            best = Some(best.map(|m| m.min(it.buy_gold)).unwrap_or(it.buy_gold));
        }
        if (it.is_buy_spec || it.buy_spec > 0) && it.buy_spec > 0 {
            best = Some(best.map(|m| m.min(it.buy_spec)).unwrap_or(it.buy_spec));
        }
    }
    best.unwrap_or_else(|| tdlt_min_gems(tid))
}

pub fn tdlt_buy_label(item_id: i16) -> &'static str {
    match normalize_tdlt_item_id(item_id) {
        ITEM_TDLT_2 => "Mua TĐLT 2 (200p)",
        ITEM_TDLT_3 => "Mua TĐLT 3 (500p)",
        _ => "Mua TĐLT (20p)",
    }
}

pub fn find_any_tdlt_slot(st: &SessionState, preferred: i16) -> Option<i8> {
    if preferred > 0 {
        if let Some(s) = find_bag_slot(st, preferred) {
            return Some(s);
        }
    }
    find_bag_slot(st, ITEM_TDLT)
        .or_else(|| find_bag_slot(st, ITEM_TDLT_2))
        .or_else(|| find_bag_slot(st, ITEM_TDLT_3))
}

pub fn find_bag_slot(st: &SessionState, template_id: i16) -> Option<i8> {
    st.bag
        .iter()
        .flatten()
        .find(|it| it.template_id == template_id && it.quantity > 0)
        .map(|it| it.index_ui)
}

pub fn count_bag_item(st: &SessionState, template_id: i16) -> i32 {
    st.bag
        .iter()
        .flatten()
        .filter(|it| it.template_id == template_id)
        .map(|it| it.quantity.max(1))
        .sum()
}

pub fn pick_grape_slot(st: &SessionState, pref: &str) -> Option<i8> {
    match pref {
        "purple" => find_bag_slot(st, ITEM_NHO_TIM).or_else(|| find_bag_slot(st, ITEM_NHO_XANH)),
        "green" => find_bag_slot(st, ITEM_NHO_XANH).or_else(|| find_bag_slot(st, ITEM_NHO_TIM)),
        _ => find_bag_slot(st, ITEM_NHO_XANH).or_else(|| find_bag_slot(st, ITEM_NHO_TIM)),
    }
}

pub fn find_storable_slot(st: &SessionState, p: &TrainProfile) -> Option<i8> {
    for it in st.bag.iter().flatten() {
        let skh = p.keep_all_skh && is_skh_slot(it);
        let star = p.min_keep_stars > 0 && item_star_count(it) >= p.min_keep_stars;
        if skh || star {
            return Some(it.index_ui);
        }
    }
    None
}

pub fn is_porata_id(tpl_id: i16) -> bool {
    matches!(tpl_id, ITEM_PORATA_1 | ITEM_PORATA_2 | ITEM_PORATA_3)
}

pub fn pick_porata_slot(st: &SessionState) -> Option<i8> {
    find_bag_slot(st, ITEM_PORATA_3)
        .or_else(|| find_bag_slot(st, ITEM_PORATA_2))
        .or_else(|| find_bag_slot(st, ITEM_PORATA_1))
}

pub fn is_protected_drop_item(tpl_id: i16, item_type: i8) -> bool {
    item_type == 6
        || matches!(
            tpl_id,
            ITEM_PORATA_1
                | ITEM_PORATA_2
                | ITEM_PORATA_3
                | ITEM_GOLD_BAR
                | ITEM_TDLT
                | ITEM_TDLT_2
                | ITEM_TDLT_3
                | ITEM_NHO_TIM
                | ITEM_NHO_XANH
                | 193
                | 194
        )
}

pub fn is_slot_allowed_to_drop(st: &SessionState, slot_idx: i8, p: &TrainProfile, world: &Arc<SharedWorld>) -> bool {
    let Some(it) = st.bag.iter().flatten().find(|it| it.index_ui == slot_idx) else {
        return false;
    };
    if it.quantity <= 0 || !p.drop_item_ids.contains(&it.template_id) {
        return false;
    }
    let Some(meta) = world.item_meta(it.template_id) else {
        return false;
    };
    let t = meta.item_type;
    // Bỏ khóa NRB khi người dùng chủ động thêm ID NRB (925..931 / 1958) vào danh sách Tự vứt; vẫn khóa chặt đồ sinh tồn/VIP/SKH.
    if is_protected_drop_item(it.template_id, t) || is_skh_slot(it) {
        return false;
    }
    if (0..=4).contains(&t)
        && (is_protected_equipment_template(it.template_id, t, meta.level, &meta.name, meta.str_require)
            || has_valuable_equipment_option(it)
            || (p.min_keep_stars > 0 && item_star_count(it) >= p.min_keep_stars))
    {
        return false;
    }
    true
}

pub fn find_droppable_slot(st: &SessionState, p: &TrainProfile, world: &Arc<SharedWorld>) -> Option<i8> {
    for it in st.bag.iter().flatten() {
        if is_slot_allowed_to_drop(st, it.index_ui, p, world) {
            return Some(it.index_ui);
        }
    }
    None
}

/// SSOT duy nhất cho bán rác Santa (fail-closed):
/// CHỈ cho bán trang bị trắng rớt quái cấp thường (type 0..=4, id < 500, level <= 12, không Thần/HD/TS,
/// không SKH, không +cấp opt 72, không sao đã ép opt 102, dưới min_keep_stars, và 100% option thuộc tập trắng cơ bản).
pub fn is_slot_safe_trash_to_sell(it: &ItemSlot, p: &TrainProfile, world: &Arc<SharedWorld>) -> bool {
    if it.quantity <= 0
        || crate::bot::nrb_inventory::is_nrb_protected_id(it.template_id, &p.nrb_pouch_item_ids)
    {
        return false;
    }
    let Some(meta) = world.item_meta(it.template_id) else {
        return false;
    };
    let t = meta.item_type;
    if !(0..=4).contains(&t) {
        return false;
    }
    if is_protected_drop_item(it.template_id, t)
        || is_protected_equipment_template(it.template_id, t, meta.level, &meta.name, meta.str_require)
        || is_skh_slot(it)
        || has_valuable_equipment_option(it)
        || item_star_count(it) >= p.min_keep_stars
    {
        return false;
    }
    if it.options.is_empty() {
        return false;
    }
    it.options
        .iter()
        .all(|o| is_white_trash_option_id(o.id) && (o.id != OPT_MAXSTARSLOT || o.param < p.min_keep_stars))
}

pub fn find_next_trash_slot(
    st: &SessionState,
    p: &TrainProfile,
    world: &Arc<SharedWorld>,
    unsellable: &mut HashMap<(i8, i16), i64>,
    baseline_captured: bool,
    baseline_equips: &HashMap<String, usize>,
    now_ms: i64,
) -> Option<(i8, i16, i32)> {
    if !baseline_captured {
        return None;
    }
    let mut rem_baseline = baseline_equips.clone();
    for it in st.bag.iter().flatten() {
        if it.quantity > 0 {
            if let Some(meta) = world.item_meta(it.template_id) {
                if (0..=4).contains(&meta.item_type) {
                    let fp = equip_fingerprint(it);
                    if let Some(rem) = rem_baseline.get_mut(&fp) {
                        if *rem > 0 {
                            *rem -= 1;
                            continue;
                        }
                    }
                }
            }
        }
        if !is_slot_safe_trash_to_sell(it, p, world) {
            continue;
        }
        if is_undroppable_blacklisted(unsellable, it.index_ui, it.template_id, now_ms) {
            continue;
        }
        return Some((it.index_ui, it.template_id, it.quantity));
    }
    None
}

pub fn find_trash_slot(st: &SessionState, p: &TrainProfile, world: &Arc<SharedWorld>) -> Option<i8> {
    st.bag
        .iter()
        .flatten()
        .find(|it| is_slot_safe_trash_to_sell(it, p, world))
        .map(|it| it.index_ui)
}

pub fn find_charm_menu_idx(options: &[String], duration: &str) -> Option<usize> {
    let dur_keys: &[&str] = match duration.trim().to_ascii_lowercase().as_str() {
        "8h" => &["8gio", "8h"],
        "1m" => &["1thang", "30ngay"],
        _ => &["1gio", "1h"],
    };
    for (i, opt) in options.iter().enumerate() {
        let c = fold_vi(opt);
        if !c.contains("bua") {
            continue;
        }
        if c.contains("thuong") || c.contains("ngaunhien") || c.contains("mienphi") || c.contains("free") || c.contains("random") {
            continue;
        }
        if dur_keys.iter().any(|k| c.contains(k)) {
            return Some(i);
        }
    }
    for (i, opt) in options.iter().enumerate() {
        let c = fold_vi(opt);
        if c.contains("cuahangbua") || (c.contains("cuahang") && c.contains("bua")) {
            return Some(i);
        }
    }
    None
}

pub fn find_menu_idx(options: &[String], hints: &[&str]) -> Option<usize> {
    for h in hints {
        let needle = fold_vi(h);
        for (i, opt) in options.iter().enumerate() {
            if fold_vi(opt).contains(&needle) {
                return Some(i);
            }
        }
    }
    None
}
