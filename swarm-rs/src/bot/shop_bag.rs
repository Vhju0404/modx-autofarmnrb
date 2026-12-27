use std::collections::HashMap;
use std::sync::Arc;

use crate::bot::goback::GobackState;
use crate::bot::profile::{TrainProfile, ITEM_GOLD_BAR, ITEM_TDLT};
use crate::bot::shop_bag_helpers::{
    capture_equip_baseline_counts, find_next_droppable_slot, find_next_trash_slot,
    find_usable_tdlt_slot, has_alternate_spec_buy, is_drop_rejected_msg, is_sell_rejected_msg,
    normalize_tdlt_item_id, tdlt_buy_label, tdlt_required_gems, total_tdlt_minutes,
    DROP_CONFIRM_TIMEOUT_MS, DROP_POST_CONFIRM_VERIFY_MS, SELL_CONFIRM_TIMEOUT_MS,
    UNDROPPABLE_BLACKLIST_MS, UNSELLABLE_BLACKLIST_MS,
};
pub use crate::bot::shop_bag_helpers::{
    count_bag_item, find_any_tdlt_slot, find_bag_slot, find_charm_menu_idx, find_menu_idx,
    find_storable_slot, is_porata_id, is_protected_drop_item, is_slot_allowed_to_drop,
    is_slot_safe_trash_to_sell, is_tdlt_item_id, pick_grape_slot, pick_porata_slot,
    resolve_shop_buy_type, total_gems,
};
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::world::shared::SharedWorld;
use crate::world::xmap::Navigator;

pub const SANTA_MAP_ID: u16 = 5;
pub const SANTA_NPC_ID: i8 = 39;
pub const BA_HAT_MIT_NPC_ID: i8 = 21;
pub const GEM_FAIL_BACKOFF_MS: i64 = 1_800_000; // 30 phút (tự mở sớm ngay khi luong/luong_khoa tăng)

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BagShopTask {
    None,
    BuyTdlt,
    BuyCharm,
    BuyGoldBar,
    StoreHomeChest,
    SellTrash,
}

#[derive(Default)]
pub struct ShopBagRunner {
    last_grape_ms: i64,
    last_clan_ask_ms: i64,
    last_harvest_ms: i64,
    last_potential_ms: i64,
    last_shop_act_ms: i64,
    last_charm_bought_ms: i64,
    charm_attempt_start_ms: i64,
    charm_blocked_until_ms: i64,
    last_tdlt_use_ms: i64,
    tdlt_use_fail_slot: Option<i8>,
    tdlt_use_fail_count: u8,
    tdlt_mins_before_buy: Option<i32>,
    tdlt_slots_before_buy: Option<usize>,
    tdlt_active_buy_id: i16,
    tdlt_buy_attempts: u8,
    tdlt_tried_alt_buy_type: bool,
    tdlt_buy_sent_ms: i64,
    tdlt_attempt_start_ms: i64,
    tdlt_retry_after_ms: i64,
    tdlt_fail_luong: Option<(i32, i32)>,
    last_fusion_use_ms: i64,
    last_drop_ms: i64,
    pending_drop: Option<(i8, i16, i32, i64, bool)>, // (slot, tpl_id, qty, sent_ms, confirmed)
    undroppable_until_ms: HashMap<(i8, i16), i64>,
    pending_sell: Option<(i8, i16, i32, i64, bool)>, // (slot, tpl_id, qty, sent_ms, confirmed)
    unsellable_until_ms: HashMap<(i8, i16), i64>,
    baseline_captured: bool,
    baseline_equip_counts: HashMap<String, usize>,
    last_auto_use_global_ms: i64,
    last_use_item_ms: HashMap<i16, i64>,
    known_buff_icon: HashMap<i16, bool>,
    charm_cursor: usize,
}

impl ShopBagRunner {
    pub fn ba_hat_mit_map(gender: i8) -> u16 {
        42 + (gender.clamp(0, 2) as u16)
    }

    pub fn decide_potential(
        mode: &str,
        potential: i64,
        hp_goc: i32,
        mp_goc: i32,
        dam_goc: i32,
        t_hp: i64,
        t_ki: i64,
        t_sd: i64,
    ) -> Option<(i8, i16)> {
        if potential < 50_000 {
            return None;
        }
        let stat = match mode {
            "sd_first" => 2i8,
            "hp_ki_first" => if hp_goc <= mp_goc { 0 } else { 1 },
            "custom" => {
                if t_sd > 0 && (dam_goc as i64) < t_sd { 2 }
                else if t_hp > 0 && (hp_goc as i64) < t_hp { 0 }
                else if t_ki > 0 && (mp_goc as i64) < t_ki { 1 }
                else { return None; }
            }
            _ => {
                if (hp_goc as i64) < (dam_goc as i64) * 20 { 0 }
                else if (mp_goc as i64) < (dam_goc as i64) * 20 { 1 }
                else { 2 }
            }
        };
        let batch = if potential >= 50_000_000 { 100 } else if potential >= 2_000_000 { 10 } else { 1 };
        Some((stat, batch))
    }

    pub fn rearm_login_bag_baseline(&mut self) {
        self.baseline_captured = false;
        self.pending_sell = None;
        self.pending_drop = None;
    }

    pub fn ensure_login_bag_baseline(&mut self, st: &SessionState, world: &Arc<SharedWorld>) {
        if !self.baseline_captured && !st.bag.is_empty() && world.has_any_item_meta() {
            capture_equip_baseline_counts(st, world, &mut self.baseline_equip_counts);
            self.baseline_captured = true;
        }
    }

    pub fn tick_passive(
        &mut self,
        st: &mut SessionState,
        p: &TrainProfile,
        world: &Arc<SharedWorld>,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) {
        self.ensure_login_bag_baseline(st, world);
        if st.is_die {
            return;
        }
        // 1. Ăn Nho khi thể lực thấp
        if p.auto_eat_grape && st.max_stamina > 0 && now_ms - self.last_grape_ms >= 3000 {
            if st.stamina_percent() <= p.eat_grape_stamina_pct {
                if let Some(slot) = pick_grape_slot(st, &p.grape_preference) {
                    self.last_grape_ms = now_ms;
                    out_pkts.push(tx::use_item(0, 1, slot, -1));
                }
            }
        }
        // 2. Xin đậu bang khi cạn đậu
        if p.auto_ask_clan_bean && st.has_clan() && !st.has_bean_in_bag() && (self.last_clan_ask_ms == 0 || now_ms - self.last_clan_ask_ms >= 305_000) {
            self.last_clan_ask_ms = now_ms;
            out_pkts.push(tx::clan_ask_bean());
        }
        // 3. Thu hoạch cây đậu ở nhà
        if p.auto_harvest_pea
            && st.map_id == GobackState::home_map_for_gender(st.gender)
            && st.magic_tree.present
            && st.magic_tree.curr_peas > 0
            && now_ms - self.last_harvest_ms >= 2500
        {
            self.last_harvest_ms = now_ms;
            out_pkts.push(tx::magic_tree(1));
        }
        // 4. Tự cộng Tiềm Năng
        if p.auto_up_potential && now_ms - self.last_potential_ms >= 1600 {
            if let Some((stat, batch)) = Self::decide_potential(
                &p.potential_mode,
                st.potential,
                st.hp_goc,
                st.mp_goc,
                st.dam_goc,
                p.target_hp,
                p.target_ki,
                p.target_sd,
            ) {
                self.last_potential_ms = now_ms;
                out_pkts.push(tx::up_potential(stat, batch));
            }
        }
        // 5. Auto Hợp Thể Bông Tai Porata (1884 -> 921 -> 454): chỉ bấm khi !is_fused + giãn >= 13s chống tách ngược
        if p.auto_fusion_porata
            && !st.is_fused
            && st.map_entered_ms > 0
            && now_ms - st.map_entered_ms >= 1500
            && (self.last_fusion_use_ms == 0 || now_ms - self.last_fusion_use_ms >= 13_000)
        {
            if let Some(slot) = pick_porata_slot(st) {
                self.last_fusion_use_ms = now_ms;
                out_pkts.push(tx::use_item(0, 1, slot, -1));
            }
        }
        // 6. Auto Vứt Item theo ID ngay tại bãi (blacklist slot không vứt được để không bao giờ nghẽn slot sau)
        if let Some((slot, tpl_id, qty, sent_ms, confirmed)) = self.pending_drop {
            let cur = st.bag.iter().flatten().find(|it| it.index_ui == slot);
            let gone_or_shrunk = match cur {
                None => true,
                Some(it) => it.template_id != tpl_id || it.quantity < qty,
            };
            if gone_or_shrunk {
                self.pending_drop = None;
            } else {
                let limit = if confirmed { DROP_POST_CONFIRM_VERIFY_MS } else { DROP_CONFIRM_TIMEOUT_MS };
                if now_ms - sent_ms >= limit {
                    self.undroppable_until_ms.insert((slot, tpl_id), now_ms + UNDROPPABLE_BLACKLIST_MS);
                    self.pending_drop = None;
                }
            }
        }
        if let Some((act, wh, idx)) = st.pending_drop_confirm.take() {
            if p.auto_drop_items && wh == 1 {
                if let Some((exp_slot, tpl_id, qty, sent_ms, _)) = self.pending_drop {
                    if exp_slot == idx && now_ms - sent_ms <= 4000 && is_slot_allowed_to_drop(st, idx, p, world) {
                        self.pending_drop = Some((exp_slot, tpl_id, qty, now_ms, true));
                        self.last_drop_ms = now_ms;
                        let confirm_type = if act != 0 { 2 } else { 3 };
                        out_pkts.push(tx::use_item(confirm_type, wh, idx, -1));
                    }
                }
            }
        } else if p.auto_drop_items && !p.drop_item_ids.is_empty() && self.pending_drop.is_none() && now_ms - self.last_drop_ms >= 550 {
            if let Some((slot, tpl_id, qty)) = find_next_droppable_slot(
                st,
                p,
                world,
                &mut self.undroppable_until_ms,
                now_ms,
            ) {
                self.pending_drop = Some((slot, tpl_id, qty, now_ms, false));
                self.last_drop_ms = now_ms;
                out_pkts.push(tx::use_item(1, 1, slot, -1));
            }
        }
        // 7. Auto Sử Dụng Item theo ID (nhận biết icon buff trong item_times + retry 15s nếu gói rớt + chu kỳ dự phòng)
        if p.auto_use_items
            && !p.use_item_ids.is_empty()
            && st.map_entered_ms > 0
            && now_ms - st.map_entered_ms >= 1500
            && (self.last_auto_use_global_ms == 0 || now_ms - self.last_auto_use_global_ms >= 850)
        {
            let interval_ms = (p.use_item_interval_sec.clamp(5, 7200) as i64) * 1000;
            for &tpl_id in &p.use_item_ids {
                if is_porata_id(tpl_id) || crate::bot::nrb_inventory::is_nrb_protected_id(tpl_id, &p.nrb_pouch_item_ids) {
                    continue;
                }
                let Some(slot) = find_bag_slot(st, tpl_id) else {
                    continue;
                };
                let icon_id = world.item_icon_id(tpl_id);
                let buff_active = icon_id > 0
                    && st.item_times.get(&icon_id).map(|&exp| exp > now_ms).unwrap_or(false);
                if buff_active {
                    self.known_buff_icon.insert(tpl_id, true);
                    continue;
                }
                let last_used = self.last_use_item_ms.get(&tpl_id).copied().unwrap_or(0);
                let known_buff = self.known_buff_icon.get(&tpl_id).copied().unwrap_or(false);
                let due = if last_used == 0 {
                    true
                } else if known_buff {
                    now_ms - last_used >= 15_000
                } else {
                    now_ms - last_used >= interval_ms
                };
                if due {
                    self.last_use_item_ms.insert(tpl_id, now_ms);
                    self.last_auto_use_global_ms = now_ms;
                    out_pkts.push(tx::use_item(0, 1, slot, -1));
                    break;
                }
            }
        }
    }

    fn reset_tdlt_buy_state(&mut self) {
        self.tdlt_buy_sent_ms = 0;
        self.tdlt_attempt_start_ms = 0;
        self.tdlt_mins_before_buy = None;
        self.tdlt_slots_before_buy = None;
        self.tdlt_active_buy_id = 0;
        self.tdlt_buy_attempts = 0;
        self.tdlt_tried_alt_buy_type = false;
    }

    pub fn clear_tdlt_fail_backoff(&mut self) {
        self.tdlt_retry_after_ms = 0;
        self.tdlt_fail_luong = None;
        self.tdlt_use_fail_slot = None;
        self.tdlt_use_fail_count = 0;
        self.tdlt_tried_alt_buy_type = false;
    }

    pub fn clear_undroppable_blacklist(&mut self) {
        self.undroppable_until_ms.clear();
        self.pending_drop = None;
    }

    pub fn clear_unsellable_blacklist(&mut self) {
        self.unsellable_until_ms.clear();
        self.pending_sell = None;
    }

    pub fn clear_charm_backoff(&mut self) {
        self.charm_blocked_until_ms = 0;
        self.last_charm_bought_ms = 0;
    }

    pub fn on_server_text(&mut self, text: &str, st: &SessionState, now_ms: i64) {
        if let Some((slot, tpl_id, _, _, _)) = self.pending_drop {
            if is_drop_rejected_msg(text) {
                self.undroppable_until_ms.insert((slot, tpl_id), now_ms + UNDROPPABLE_BLACKLIST_MS);
                self.pending_drop = None;
            }
        }
        if let Some((slot, tpl_id, _, _, _)) = self.pending_sell {
            if is_sell_rejected_msg(text) {
                self.unsellable_until_ms.insert((slot, tpl_id), now_ms + UNSELLABLE_BLACKLIST_MS);
                self.pending_sell = None;
            }
        }
        if !crate::bot::kilis_zone::is_shop_blocked_msg(text) {
            return;
        }
        if self.tdlt_attempt_start_ms > 0 && self.tdlt_buy_sent_ms > 0 {
            let buy_id = if self.tdlt_active_buy_id > 0 { self.tdlt_active_buy_id } else { ITEM_TDLT };
            if !self.tdlt_tried_alt_buy_type && st.luong_khoa > 0 && has_alternate_spec_buy(st, buy_id) {
                self.tdlt_tried_alt_buy_type = true;
                self.tdlt_buy_sent_ms = 0;
                return;
            }
            self.latch_tdlt_fail(st, now_ms, GEM_FAIL_BACKOFF_MS);
            self.reset_tdlt_buy_state();
        }
        if self.charm_attempt_start_ms > 0 {
            self.charm_blocked_until_ms = now_ms + GEM_FAIL_BACKOFF_MS;
            self.last_charm_bought_ms = now_ms;
            self.charm_attempt_start_ms = 0;
            self.charm_cursor = 0;
        }
    }

    fn latch_tdlt_fail(&mut self, st: &SessionState, now_ms: i64, backoff_ms: i64) {
        self.tdlt_retry_after_ms = now_ms + backoff_ms;
        self.tdlt_fail_luong = Some((st.luong, st.luong_khoa));
    }

    pub fn detect_task(
        &mut self,
        st: &SessionState,
        p: &TrainProfile,
        world: &Arc<SharedWorld>,
        tdlt_active: bool,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> BagShopTask {
        self.ensure_login_bag_baseline(st, world);
        if tdlt_active {
            self.tdlt_use_fail_slot = None;
            self.tdlt_use_fail_count = 0;
        }
        if p.train_mode == "tdlt" && !tdlt_active {
            if let Some((fl, flk)) = self.tdlt_fail_luong {
                if st.luong > fl || st.luong_khoa > flk {
                    self.tdlt_fail_luong = None;
                    self.tdlt_retry_after_ms = 0;
                }
            }
            if self.last_tdlt_use_ms > 0 && now_ms - self.last_tdlt_use_ms < 2500 {
                return BagShopTask::None;
            }
            if let Some(slot) = find_usable_tdlt_slot(st, p.tdlt_item_id, self.tdlt_use_fail_slot, self.tdlt_use_fail_count) {
                if p.use_tdlt_if_have {
                    self.last_tdlt_use_ms = now_ms;
                    if self.tdlt_use_fail_slot == Some(slot) {
                        self.tdlt_use_fail_count = self.tdlt_use_fail_count.saturating_add(1);
                    } else {
                        self.tdlt_use_fail_slot = Some(slot);
                        self.tdlt_use_fail_count = 1;
                    }
                    out_pkts.push(tx::use_item(0, 1, slot, -1));
                }
                return BagShopTask::None;
            }
            let target_tdlt = normalize_tdlt_item_id(p.tdlt_item_id);
            let has_space_or_existing = st.free_bag_slots() > 0 || find_any_tdlt_slot(st, target_tdlt).is_some();
            if p.auto_buy_tdlt
                && now_ms >= self.tdlt_retry_after_ms
                && total_gems(st) >= tdlt_required_gems(st, target_tdlt)
                && has_space_or_existing
            {
                return BagShopTask::BuyTdlt;
            }
        }
        if p.auto_buy_gold_bar && st.xu >= p.gold_bar_threshold && st.free_bag_slots() > 0 {
            return BagShopTask::BuyGoldBar;
        }
        if p.auto_buy_charm
            && !p.charm_item_ids.is_empty()
            && now_ms >= self.charm_blocked_until_ms
            && (st.luong >= 2 || st.luong_khoa >= 2)
            && (self.last_charm_bought_ms == 0 || now_ms - self.last_charm_bought_ms >= 3_500_000)
        {
            return BagShopTask::BuyCharm;
        }
        let min_free = p.nrb_min_free_bag_slots.max(2);
        if p.auto_store_house && st.free_bag_slots() < min_free && find_storable_slot(st, p).is_some() {
            return BagShopTask::StoreHomeChest;
        }
        if p.auto_sell_trash
            && st.free_bag_slots() < min_free
            && find_next_trash_slot(
                st,
                p,
                world,
                &mut self.unsellable_until_ms,
                self.baseline_captured,
                &self.baseline_equip_counts,
                now_ms,
            )
            .is_some()
        {
            return BagShopTask::SellTrash;
        }
        BagShopTask::None
    }

    pub fn step_task(
        &mut self,
        task: BagShopTask,
        st: &mut SessionState,
        p: &TrainProfile,
        world: &Arc<SharedWorld>,
        nav: &mut Navigator,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> (bool, String) {
        match task {
            BagShopTask::None => (true, String::new()),
            BagShopTask::BuyTdlt => self.step_santa_buy(st, nav, p.tdlt_item_id, true, now_ms, out_pkts),
            BagShopTask::BuyGoldBar => {
                if st.xu < p.gold_bar_threshold {
                    st.shop_open = false;
                    return (true, "Đã mua Thỏi Vàng".into());
                }
                self.step_santa_buy(st, nav, ITEM_GOLD_BAR, false, now_ms, out_pkts)
            }
            BagShopTask::BuyCharm => self.step_buy_charm(st, p, nav, now_ms, out_pkts),
            BagShopTask::StoreHomeChest => self.step_store_home(st, p, nav, now_ms, out_pkts),
            BagShopTask::SellTrash => self.step_sell_trash(st, p, world, nav, now_ms, out_pkts),
        }
    }

    fn step_santa_buy(
        &mut self,
        st: &mut SessionState,
        nav: &mut Navigator,
        item_id: i16,
        use_after: bool,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> (bool, String) {
        let item_id = if use_after { normalize_tdlt_item_id(item_id) } else { item_id };
        let lbl = if is_tdlt_item_id(item_id) { tdlt_buy_label(item_id) } else { "Mua Thỏi Vàng" }.to_string();
        if use_after {
            if self.tdlt_retry_after_ms > now_ms {
                st.shop_open = false;
                self.reset_tdlt_buy_state();
                return (true, lbl);
            }
            let cur_mins = total_tdlt_minutes(st);
            let cur_slots = st.bag.iter().flatten().filter(|it| it.quantity > 0 && is_tdlt_item_id(it.template_id)).count();
            let usable = find_usable_tdlt_slot(st, item_id, self.tdlt_use_fail_slot, self.tdlt_use_fail_count);
            let bought_new_time = self.tdlt_buy_sent_ms > 0
                && (self.tdlt_mins_before_buy.map(|b| cur_mins > b).unwrap_or(false)
                    || (usable.is_some() && self.tdlt_slots_before_buy.map(|b| cur_slots > b).unwrap_or(false)));
            let already_usable = self.tdlt_buy_sent_ms == 0 && usable.is_some();
            if bought_new_time || already_usable {
                self.tdlt_use_fail_slot = None;
                self.tdlt_use_fail_count = 0;
                self.last_tdlt_use_ms = now_ms;
                self.tdlt_fail_luong = None;
                self.tdlt_retry_after_ms = 0;
                self.reset_tdlt_buy_state();
                st.shop_open = false;
                if let Some(slot) = usable.or_else(|| find_any_tdlt_slot(st, item_id)) {
                    out_pkts.push(tx::use_item(0, 1, slot, -1));
                }
                return (true, lbl);
            }
            let has_space = st.free_bag_slots() > 0 || find_any_tdlt_slot(st, item_id).is_some();
            if total_gems(st) < tdlt_required_gems(st, item_id) || !has_space {
                self.latch_tdlt_fail(st, now_ms, GEM_FAIL_BACKOFF_MS);
                self.reset_tdlt_buy_state();
                st.shop_open = false;
                return (true, lbl);
            }
        }
        if st.map_id != SANTA_MAP_ID {
            st.shop_open = false;
            self.reset_tdlt_buy_state();
            nav.goto(SANTA_MAP_ID, st.map_id);
            return (false, format!("Đi Santa ({})", lbl));
        }
        if use_after {
            if self.tdlt_attempt_start_ms == 0 {
                self.tdlt_attempt_start_ms = now_ms;
            } else if now_ms - self.tdlt_attempt_start_ms >= 25_000 {
                self.latch_tdlt_fail(st, now_ms, 60_000);
                self.reset_tdlt_buy_state();
                st.shop_open = false;
                return (true, lbl);
            }
        }
        if now_ms - self.last_shop_act_ms < 650 {
            return (false, lbl);
        }
        if st.shop_open {
            let mut buy_target_id = item_id;
            if use_after {
                if self.tdlt_buy_sent_ms > 0 {
                    if now_ms - self.tdlt_buy_sent_ms < 2500 {
                        return (false, lbl);
                    }
                    if self.tdlt_buy_attempts < 2 {
                        // Thử lại 1 lần nếu gói buy_item đầu bị server bỏ qua im lặng (không có lỗi ngọc/bảo vệ)
                        self.tdlt_buy_sent_ms = 0;
                        self.last_shop_act_ms = now_ms;
                        return (false, lbl);
                    }
                    self.latch_tdlt_fail(st, now_ms, GEM_FAIL_BACKOFF_MS);
                    self.reset_tdlt_buy_state();
                    st.shop_open = false;
                    return (true, lbl);
                }
                // Khớp Mod PC AutoTrainModule: nếu lần 1 mua 1523/1524 im lặng (không phải đổi buy_type=3) mà túi chưa có sẵn 521 -> lần 2 mua 521 trước
                if self.tdlt_buy_attempts >= 1 && !self.tdlt_tried_alt_buy_type && item_id != ITEM_TDLT && find_bag_slot(st, ITEM_TDLT).is_none() {
                    buy_target_id = ITEM_TDLT;
                }
                self.tdlt_mins_before_buy = Some(total_tdlt_minutes(st));
                self.tdlt_slots_before_buy = Some(st.bag.iter().flatten().filter(|it| it.quantity > 0 && is_tdlt_item_id(it.template_id)).count());
                self.tdlt_active_buy_id = buy_target_id;
                self.tdlt_buy_attempts = self.tdlt_buy_attempts.saturating_add(1);
                self.tdlt_buy_sent_ms = now_ms;
            }
            self.last_shop_act_ms = now_ms;
            let btype = if use_after && self.tdlt_tried_alt_buy_type {
                3
            } else {
                resolve_shop_buy_type(st, buy_target_id, if use_after { 1 } else { 0 })
            };
            out_pkts.push(tx::buy_item(btype, buy_target_id, 0));
            return (false, lbl);
        }
        if let Some(menu) = st.menu.take() {
            // Chừa 1.2s settle sau khi bấm mở Cửa hàng Santa (đo thực tế SV1: gửi buy_item quá gấp dễ bị server bỏ qua im lặng)
            self.last_shop_act_ms = now_ms + 550;
            let idx = find_menu_idx(&menu.options, &["cua hang", "shop", "mua"]).unwrap_or(0);
            out_pkts.push(tx::confirm_menu(menu.npc_id, idx as i8));
            return (false, lbl);
        }
        if let Some((nx, ny)) = st.npcs.iter().find(|n| n.template_id == SANTA_NPC_ID).map(|n| (n.x, n.y)) {
            if (st.cx - nx).abs() > 60 {
                let _ = crate::world::nav_move::teleport_to(st, nx, ny, true, out_pkts);
            } else {
                self.last_shop_act_ms = now_ms;
                st.last_opened_npc_id = SANTA_NPC_ID as i16;
                out_pkts.push(tx::open_menu(SANTA_NPC_ID as i16));
            }
        }
        (false, lbl)
    }

    fn step_buy_charm(
        &mut self,
        st: &mut SessionState,
        p: &TrainProfile,
        nav: &mut Navigator,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> (bool, String) {
        let lbl = format!("Mua Bùa ({})", p.charm_duration);
        if self.charm_blocked_until_ms > now_ms {
            st.shop_open = false;
            self.charm_attempt_start_ms = 0;
            self.charm_cursor = 0;
            return (true, lbl);
        }
        let map = Self::ba_hat_mit_map(st.gender);
        if st.map_id != map {
            st.shop_open = false;
            self.charm_attempt_start_ms = 0;
            self.charm_cursor = 0;
            nav.goto(map, st.map_id);
            return (false, lbl);
        }
        if self.charm_attempt_start_ms == 0 {
            self.charm_attempt_start_ms = now_ms;
        } else if now_ms - self.charm_attempt_start_ms >= 25_000 {
            self.last_charm_bought_ms = now_ms;
            self.charm_blocked_until_ms = now_ms + 60_000;
            self.charm_attempt_start_ms = 0;
            self.charm_cursor = 0;
            st.shop_open = false;
            return (true, lbl);
        }
        if now_ms - self.last_shop_act_ms < 650 {
            return (false, lbl);
        }
        if st.shop_open {
            if self.charm_cursor >= p.charm_item_ids.len() {
                self.charm_cursor = 0;
                self.charm_attempt_start_ms = 0;
                self.last_charm_bought_ms = now_ms;
                st.shop_open = false;
                return (true, lbl);
            }
            let cid = p.charm_item_ids[self.charm_cursor];
            self.charm_cursor += 1;
            self.last_shop_act_ms = now_ms;
            let btype = resolve_shop_buy_type(st, cid, 1);
            out_pkts.push(tx::buy_item(btype, cid, 0));
            return (false, lbl);
        }
        if let Some(menu) = st.menu.take() {
            self.last_shop_act_ms = now_ms;
            if let Some(idx) = find_charm_menu_idx(&menu.options, &p.charm_duration) {
                out_pkts.push(tx::confirm_menu(menu.npc_id, idx as i8));
            }
            return (false, lbl);
        }
        if let Some((nx, ny)) = st.npcs.iter().find(|n| n.template_id == BA_HAT_MIT_NPC_ID).map(|n| (n.x, n.y)) {
            if (st.cx - nx).abs() > 60 {
                let _ = crate::world::nav_move::teleport_to(st, nx, ny, true, out_pkts);
            } else {
                self.last_shop_act_ms = now_ms;
                st.last_opened_npc_id = BA_HAT_MIT_NPC_ID as i16;
                out_pkts.push(tx::open_menu(BA_HAT_MIT_NPC_ID as i16));
            }
        }
        (false, lbl)
    }

    fn step_store_home(
        &mut self,
        st: &SessionState,
        p: &TrainProfile,
        nav: &mut Navigator,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> (bool, String) {
        let lbl = "Cất SKH/Sao vào Rương".to_string();
        let home = GobackState::home_map_for_gender(st.gender);
        if st.map_id != home {
            nav.goto(home, st.map_id);
            return (false, lbl);
        }
        let Some(slot) = find_storable_slot(st, p) else {
            return (true, lbl);
        };
        if now_ms - self.last_shop_act_ms < 550 {
            return (false, lbl);
        }
        self.last_shop_act_ms = now_ms;
        out_pkts.push(tx::get_item(1, slot)); // BAG_BOX = 1
        (false, lbl)
    }

    fn step_sell_trash(
        &mut self,
        st: &mut SessionState,
        p: &TrainProfile,
        world: &Arc<SharedWorld>,
        nav: &mut Navigator,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> (bool, String) {
        let lbl = "Bán rác hành trang".to_string();
        self.ensure_login_bag_baseline(st, world);
        if !p.auto_sell_trash {
            st.shop_open = false;
            self.pending_sell = None;
            return (true, lbl);
        }
        if let Some((slot, tpl_id, qty, sent_ms, _)) = self.pending_sell {
            let cur = st.bag.iter().flatten().find(|it| it.index_ui == slot);
            let gone_or_shrunk = match cur {
                None => true,
                Some(it) => it.template_id != tpl_id || it.quantity < qty,
            };
            if gone_or_shrunk {
                self.pending_sell = None;
            } else if now_ms - sent_ms >= SELL_CONFIRM_TIMEOUT_MS {
                self.unsellable_until_ms.insert((slot, tpl_id), now_ms + UNSELLABLE_BLACKLIST_MS);
                self.pending_sell = None;
            }
        }
        let min_free = p.nrb_min_free_bag_slots.max(2);
        if self.pending_sell.is_none() && st.free_bag_slots() >= min_free {
            st.shop_open = false;
            return (true, lbl);
        }
        if st.map_id != SANTA_MAP_ID {
            st.shop_open = false;
            self.pending_sell = None;
            nav.goto(SANTA_MAP_ID, st.map_id);
            return (false, lbl);
        }
        if now_ms - self.last_shop_act_ms < 600 {
            return (false, lbl);
        }
        if let Some((stype, sid)) = st.pending_sale_confirm.take() {
            if let Some((exp_slot, tpl_id, qty, _, _)) = self.pending_sell {
                if stype == 1 && sid == exp_slot as i16 {
                    self.pending_sell = Some((exp_slot, tpl_id, qty, now_ms, true));
                    self.last_shop_act_ms = now_ms;
                    out_pkts.push(tx::sale_item(1, stype, sid));
                    return (false, lbl);
                }
            }
        }
        if self.pending_sell.is_some() {
            return (false, lbl);
        }
        let Some((slot, tpl_id, qty)) = find_next_trash_slot(
            st,
            p,
            world,
            &mut self.unsellable_until_ms,
            self.baseline_captured,
            &self.baseline_equip_counts,
            now_ms,
        ) else {
            st.shop_open = false;
            return (true, lbl);
        };
        if st.shop_open {
            self.pending_sell = Some((slot, tpl_id, qty, now_ms, false));
            self.last_shop_act_ms = now_ms;
            out_pkts.push(tx::sale_item(0, 1, slot as i16));
            return (false, lbl);
        }
        if let Some(menu) = st.menu.take() {
            self.last_shop_act_ms = now_ms;
            let idx = find_menu_idx(&menu.options, &["cua hang", "shop"]).unwrap_or(0);
            out_pkts.push(tx::confirm_menu(menu.npc_id, idx as i8));
            return (false, lbl);
        }
        if let Some((nx, ny)) = st.npcs.iter().find(|n| n.template_id == SANTA_NPC_ID).map(|n| (n.x, n.y)) {
            if (st.cx - nx).abs() > 60 {
                let _ = crate::world::nav_move::teleport_to(st, nx, ny, true, out_pkts);
            } else {
                self.last_shop_act_ms = now_ms;
                st.last_opened_npc_id = SANTA_NPC_ID as i16;
                out_pkts.push(tx::open_menu(SANTA_NPC_ID as i16));
            }
        }
        (false, lbl)
    }
}

#[cfg(test)]
#[path = "shop_bag_tests.rs"]
mod tests;
