use std::collections::BTreeMap;
use std::sync::Arc;

use crate::bot::fsm::OutboundEvent;
use crate::bot::nrb_inventory::{
    count_free_slots, count_matched, diff_transferred_items, find_matched_bag_slots_prioritized,
    is_target_item, snapshot_bag_counts, TradeAssignment, MAP_DAO_KAME, MAP_SIEU_THI,
    MAX_TRADE_SLOTS,
};
use crate::bot::profile::TrainProfile;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;
use crate::world::xmap::Navigator;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TradeSub {
    Idle,
    PrepHome,
    NavMeetMap,
    FindOrJoinZone,
    ApproachPartner,
    PutItems,
    WaitLockAndVerify,
    WaitComplete,
    VerifyingResult,
}

pub struct TradeEngine {
    pub active: Option<TradeAssignment>,
    pub sub: TradeSub,
    pub status: String,
    assigned_at: i64,
    sub_entered_at: i64,
    panel_opened_at: i64,
    trade_closed_at: i64,
    arrived_meet_at: i64,
    last_invite_at: i64,
    last_move_at: i64,
    last_put_at: i64,
    lock_sent_at: i64,
    chest_at: i64,
    arrived_home_at: i64,
    last_chest_progress_at: i64,
    last_chest_sig: (i32, i32, usize, usize),
    chest_menu_sent: bool,
    chest_skip_slots: Vec<i8>,
    chest_last_slot: i8,
    chest_slot_tries: u8,
    chest_pending_slot: i8,
    chest_pending_since: i64,
    zone_ask_at: i64,
    zone_sw_at: i64,
    grounded_at: i64,
    zones_seen_ms: i64,
    pending_pick_zone: i8,
    partner_seen_at: i64,
    failed_zones: Vec<i8>,
    invite_tries: u8,
    last_trade_finished_at: i64,
    trade_blocked_until_ms: i64,
    sent_arrived: bool,
    sent_invited: bool,
    sent_lock: bool,
    sent_confirm: bool,
    zone_locked_sent: bool,
    bag_before_map: BTreeMap<i16, i32>,
    bag_before_total: i32,
    put_slots: Vec<(usize, i8)>,
    put_cursor: usize,
    put_sent_ui: Vec<i8>,
    put_qty_total: i32,
    zone_tries: i32,
}

impl Default for TradeEngine {
    fn default() -> Self {
        Self {
            active: None,
            sub: TradeSub::Idle,
            status: String::new(),
            assigned_at: 0,
            sub_entered_at: 0,
            panel_opened_at: 0,
            trade_closed_at: 0,
            arrived_meet_at: 0,
            last_invite_at: 0,
            last_move_at: 0,
            last_put_at: 0,
            lock_sent_at: 0,
            chest_at: 0,
            arrived_home_at: 0,
            last_chest_progress_at: 0,
            last_chest_sig: (0, 0, 0, 0),
            chest_menu_sent: false,
            chest_skip_slots: Vec::new(),
            chest_last_slot: -1,
            chest_slot_tries: 0,
            chest_pending_slot: -1,
            chest_pending_since: 0,
            zone_ask_at: 0,
            zone_sw_at: 0,
            grounded_at: 0,
            zones_seen_ms: 0,
            pending_pick_zone: -1,
            partner_seen_at: 0,
            failed_zones: Vec::new(),
            invite_tries: 0,
            last_trade_finished_at: 0,
            trade_blocked_until_ms: 0,
            sent_arrived: false,
            sent_invited: false,
            sent_lock: false,
            sent_confirm: false,
            zone_locked_sent: false,
            bag_before_map: BTreeMap::new(),
            bag_before_total: 0,
            put_slots: Vec::new(),
            put_cursor: 0,
            put_sent_ui: Vec::new(),
            put_qty_total: 0,
            zone_tries: 0,
        }
    }
}

pub fn verify_partner_offer_multi(target_ids: &[i16], items: &[(i16, i32)]) -> Result<i32, String> {
    if items.is_empty() {
        return Err("Đối tác khóa rỗng".into());
    }
    let mut total = 0i32;
    for &(tid, qty) in items {
        if !is_target_item(tid, target_ids) {
            return Err(format!("Vật phẩm ID {} không nằm trong danh sách Túi NR Băng", tid));
        }
        total += qty.max(1);
    }
    if total <= 0 {
        return Err("Số lượng = 0".into());
    }
    Ok(total)
}

impl TradeEngine {
    pub fn is_active(&self) -> bool {
        self.active.is_some() && self.sub != TradeSub::Idle
    }

    pub fn fsm_tag(&self) -> &'static str {
        match self.sub {
            TradeSub::Idle => "IDLE",
            TradeSub::PrepHome => "PREP_HOME",
            TradeSub::NavMeetMap | TradeSub::FindOrJoinZone => "MEET_NAV",
            _ => "TRADE_EXEC",
        }
    }

    pub fn should_accept_invite(&self, inviter_id: i32) -> bool {
        let Some(a) = self.active.as_ref() else { return false };
        if inviter_id <= 0 || a.partner_char_id <= 0 {
            return false;
        }
        inviter_id == a.partner_char_id
    }

    pub fn assign(&mut self, a: TradeAssignment, now_ms: i64) {
        if a.partner_char_id <= 0 {
            self.status = "Từ chối phiên GD: thiếu PartnerCharID khóa cứng".into();
            return;
        }
        if let Some(cur) = self.active.as_mut() {
            if cur.session_id == a.session_id && self.sub != TradeSub::Idle {
                let avoid = a.avoid_zones.clone();
                let new_zone = a.meet_zone_id;
                cur.meet_map_id = a.meet_map_id;
                cur.meet_zone_id = new_zone;
                cur.is_zone_picker = a.is_zone_picker;
                cur.max_slots = a.max_slots;
                cur.stack_priority_ids = a.stack_priority_ids;
                self.merge_failed_zones(&avoid);
                if new_zone < 0 {
                    self.zone_locked_sent = false;
                    self.pending_pick_zone = -1;
                    self.partner_seen_at = 0;
                    self.invite_tries = 0;
                    self.zone_tries = 0;
                    if self.sub == TradeSub::ApproachPartner {
                        self.set_sub(TradeSub::FindOrJoinZone, "Khu hẹn lỗi -> đổi khu mới".into(), now_ms);
                    }
                }
                return;
            }
        }
        self.clear();
        let avoid = a.avoid_zones.clone();
        let need_prep = a.pre_action == "withdraw_items" || a.pre_action == "store_items";
        let mmap = a.meet_map_id;
        let pre = a.pre_action.clone();
        self.active = Some(a);
        self.merge_failed_zones(&avoid);
        self.assigned_at = now_ms;
        if need_prep {
            let lbl = if pre == "withdraw_items" {
                "Về nhà rút Túi NRB từ rương"
            } else {
                "Về nhà cất Túi NRB vào rương"
            };
            self.set_sub(TradeSub::PrepHome, lbl.into(), now_ms);
        } else {
            self.set_sub(TradeSub::NavMeetMap, format!("Ra điểm hẹn M{}", mmap), now_ms);
        }
    }

    pub fn on_zone_update(&mut self, sid: &str, map_id: u16, zone_id: i8, avoid_zones: &[i8], cur_zone: i8, now_ms: i64) {
        let Some(a) = self.active.as_mut() else { return };
        if !sid.is_empty() && sid != a.session_id {
            return;
        }
        if map_id == MAP_DAO_KAME || map_id == MAP_SIEU_THI {
            a.meet_map_id = map_id;
        }
        a.meet_zone_id = zone_id;
        self.zone_tries = 0;
        self.merge_failed_zones(avoid_zones);
        if zone_id < 0 {
            if avoid_zones.is_empty() && cur_zone >= 0 {
                self.mark_failed_zone(cur_zone);
            }
            self.zone_locked_sent = false;
            self.pending_pick_zone = -1;
            self.partner_seen_at = 0;
            self.invite_tries = 0;
            if self.sub == TradeSub::ApproachPartner {
                self.set_sub(TradeSub::FindOrJoinZone, "Khu hẹn lỗi -> đổi khu mới".into(), now_ms);
            }
        } else if self.sub == TradeSub::ApproachPartner && cur_zone != zone_id {
            self.partner_seen_at = 0;
            self.invite_tries = 0;
            self.set_sub(TradeSub::FindOrJoinZone, format!("Sang khu hẹn K{}", zone_id), now_ms);
        }
    }

    pub fn on_server_notice(
        &mut self,
        notice: &str,
        st: &mut SessionState,
        profile: &TrainProfile,
        world: &Arc<SharedWorld>,
        now_ms: i64,
        pkts: &mut Vec<Packet>,
        out: &mut Vec<OutboundEvent>,
    ) {
        let f = crate::text::fold_vi(notice);
        if f.is_empty() {
            return;
        }
        let is_trade_wait = (f.contains("chuadu") && (f.contains("phut") || f.contains("giay")))
            || (f.contains("online") && f.contains("phut"))
            || (f.contains("giaodich") && (f.contains("giay") || f.contains("phut") || f.contains("sau")))
            || (self.is_active()
                && (f.contains("vuilongdoi") || f.contains("vuilongcho") || f.contains("haydoi"))
                && (f.contains("giay") || f.contains("phut")));
        if is_trade_wait {
            let raw_n = crate::text::extract_first_number(&f).unwrap_or(15);
            let wait_s = if f.contains("phut") {
                (raw_n * 60).clamp(15, 125)
            } else if f.contains("giay") {
                raw_n.clamp(5, 125)
            } else {
                15
            };
            let until = now_ms + (wait_s as i64) * 1000;
            if until > self.trade_blocked_until_ms {
                self.trade_blocked_until_ms = until;
            }
            self.invite_tries = 0;
            if self.assigned_at > 0 {
                self.assigned_at = until;
            }
            if let Some(a) = self.active.as_ref() {
                out.push(OutboundEvent::trade_progress(&a.session_id, "wait_cooldown", wait_s, vec![], 0, 0, 0, 0, 0, 0, 0, notice));
            }
            self.status = format!("Chờ server mở GD ({}s)...", wait_s);
            return;
        }
        let is_bag_full = f.contains("khongduchochua")
            || f.contains("hanhtrangday")
            || (f.contains("doiphuong") && f.contains("day"));
        if is_bag_full
            && self.is_active()
            && matches!(
                self.sub,
                TradeSub::ApproachPartner | TradeSub::PutItems | TradeSub::WaitLockAndVerify | TradeSub::WaitComplete
            )
        {
            out.push(OutboundEvent::inventory_synced(st, profile, world, false, false, "trade_bag_full_notice"));
            self.abort("Hành trang đối phương không đủ chỗ chứa", true, st, pkts, out);
        }
    }

    pub fn reset_on_reconnect(&mut self) {
        self.clear();
        self.last_trade_finished_at = 0;
        self.trade_blocked_until_ms = 0;
    }

    pub(super) fn mark_failed_zone(&mut self, zid: i8) {
        if zid >= 0 && !self.failed_zones.contains(&zid) {
            self.failed_zones.push(zid);
        }
    }

    fn merge_failed_zones(&mut self, zones: &[i8]) {
        for &z in zones {
            self.mark_failed_zone(z);
        }
    }

    pub fn on_cancel(&mut self, sid: &str, reason: &str, st: &mut SessionState, pkts: &mut Vec<Packet>) {
        let Some(a) = self.active.as_ref() else { return };
        if !sid.is_empty() && sid != a.session_id {
            return;
        }
        if st.trade.open {
            pkts.push(tx::giaodich(3, -1, -1, -1));
            st.trade.open = false;
        }
        self.status = if reason.is_empty() { "Hủy theo lệnh QLTK".into() } else { reason.into() };
        self.clear();
    }

    pub fn tick(
        &mut self,
        st: &mut SessionState,
        profile: &TrainProfile,
        nav: &mut Navigator,
        graph: &Arc<MapGraph>,
        world: &Arc<SharedWorld>,
        now_ms: i64,
        pkts: &mut Vec<Packet>,
        out: &mut Vec<OutboundEvent>,
    ) {
        if let Some(inv_id) = st.trade.pending_invite.take() {
            if self.should_accept_invite(inv_id) {
                pkts.push(tx::giaodich(1, inv_id, -1, -1));
            }
        }
        let Some(a) = self.active.clone() else { return };

        if self.assigned_at > 0
            && now_ms >= self.trade_blocked_until_ms
            && now_ms - self.assigned_at > (a.timeout_sec.max(30) as i64) * 1000
        {
            self.abort(&format!("Quá hạn phiên GD ({}s)", a.timeout_sec), true, st, pkts, out);
            return;
        }

        if st.trade.open && self.panel_opened_at == 0 {
            if !self.should_accept_invite(st.trade.partner_id) {
                pkts.push(tx::giaodich(3, -1, -1, -1));
                st.trade.open = false;
                self.status = format!("Chặn GD nhầm: partner #{} != #{}", st.trade.partner_id, a.partner_char_id);
                return;
            }
            self.panel_opened_at = now_ms;
            self.invite_tries = 0;
            self.sent_lock = false;
            self.sent_confirm = false;
            self.put_cursor = 0;
            self.put_sent_ui.clear();
            self.put_qty_total = 0;
            self.bag_before_map = snapshot_bag_counts(&st.bag, &a.target_item_ids);
            self.bag_before_total = self.bag_before_map.values().sum();
            out.push(OutboundEvent::trade_progress(&a.session_id, "accepted", 0, vec![], 0, 0, 0, 0, 0, 0, 0, ""));
            if a.is_giver() {
                let cap = a.max_slots.clamp(1, MAX_TRADE_SLOTS);
                self.put_slots = find_matched_bag_slots_prioritized(
                    &st.bag,
                    &a.target_item_ids,
                    &a.stack_priority_ids,
                    &st.trade.rejected_slots,
                    cap,
                );
                if self.put_slots.is_empty() {
                    self.abort("Không còn Túi NR Băng hợp lệ trong hành trang", true, st, pkts, out);
                    return;
                }
                self.set_sub(TradeSub::PutItems, format!("Bỏ {} ô Túi NRB vào GD", self.put_slots.len()), now_ms);
            } else {
                self.set_sub(TradeSub::WaitLockAndVerify, format!("Chờ #{} khóa GD", a.partner_char_id), now_ms);
            }
        }

        if st.trade.closed_event && self.sub != TradeSub::VerifyingResult {
            st.trade.closed_event = false;
            if self.panel_opened_at > 0 {
                self.trade_closed_at = now_ms;
                self.set_sub(TradeSub::VerifyingResult, "Đối soát tồn kho sau GD".into(), now_ms);
            }
        }

        if self.panel_opened_at > 0
            && matches!(self.sub, TradeSub::PutItems | TradeSub::WaitLockAndVerify | TradeSub::WaitComplete)
            && now_ms - self.panel_opened_at > 35_000
        {
            self.abort("Treo bảng GD quá 35s", true, st, pkts, out);
            return;
        }

        match self.sub {
            TradeSub::Idle => {}
            TradeSub::PrepHome => self.tick_prep_home(&a, st, profile, nav, graph, world, now_ms, pkts, out),
            TradeSub::NavMeetMap => {
                if st.map_id == a.meet_map_id && !st.is_loading_map {
                    nav.cancel();
                    self.arrived_meet_at = now_ms;
                    self.grounded_at = 0;
                    self.zone_locked_sent = false;
                    self.zone_tries = 0;
                    self.pending_pick_zone = -1;
                    self.set_sub(TradeSub::FindOrJoinZone, format!("Vào khu hẹn M{}", a.meet_map_id), now_ms);
                } else if st.map_id == a.meet_map_id {
                    nav.cancel();
                    self.status = format!("Đang tải điểm hẹn M{}...", a.meet_map_id);
                } else {
                    if !nav.is_busy() || nav.target_map != Some(a.meet_map_id) {
                        nav.goto(a.meet_map_id, st.map_id);
                    }
                    pkts.extend(nav.tick(st, graph, world, now_ms));
                    self.status = format!("Bay tới điểm hẹn M{}", a.meet_map_id);
                }
            }
            TradeSub::FindOrJoinZone => self.tick_zone(&a, st, now_ms, pkts, out),
            TradeSub::ApproachPartner => self.tick_approach(&a, st, now_ms, pkts, out),
            TradeSub::PutItems => self.tick_put(&a, st, now_ms, pkts, out),
            TradeSub::WaitLockAndVerify => self.tick_lock_verify(&a, st, now_ms, pkts, out),
            TradeSub::WaitComplete => {
                if now_ms - self.sub_entered_at > 12_000 {
                    self.abort("Quá 12s chưa đóng GD", true, st, pkts, out);
                }
            }
            TradeSub::VerifyingResult => self.tick_verify(&a, st, profile, world, now_ms, out),
        }
    }

    fn tick_put(&mut self, a: &TradeAssignment, st: &mut SessionState, now_ms: i64, pkts: &mut Vec<Packet>, out: &mut Vec<OutboundEvent>) {
        if !st.trade.open {
            if now_ms - self.panel_opened_at > 3000 {
                self.abort("Bảng GD đóng bất ngờ", true, st, pkts, out);
            }
            return;
        }
        if self.put_cursor >= self.put_slots.len() {
            if self.last_put_at > 0 && now_ms - self.last_put_at < 350 {
                return;
            }
            let valid_put = self.put_sent_ui.iter().filter(|ui| !st.trade.rejected_slots.contains(ui)).count();
            if valid_put == 0 {
                self.abort("Toàn bộ Túi bị server từ chối GD (không thể giao dịch)", true, st, pkts, out);
                return;
            }
            out.push(OutboundEvent::trade_progress(&a.session_id, "items_put", self.put_qty_total, vec![], 0, 0, 0, 0, 0, 0, 0, ""));
            self.set_sub(TradeSub::WaitLockAndVerify, format!("Đã bỏ {} ô ({} túi) -> Khóa GD", valid_put, self.put_qty_total), now_ms);
            return;
        }
        if now_ms - self.last_put_at < 350 {
            return;
        }
        let (arr_idx, ui) = self.put_slots[self.put_cursor];
        self.put_cursor += 1;
        if st.trade.rejected_slots.contains(&ui) {
            return;
        }
        if let Some(Some(it)) = st.bag.get(arr_idx) {
            if is_target_item(it.template_id, &a.target_item_ids) {
                let display_qty = it.quantity.max(1);
                let wire_qty = if it.quantity > 1 { it.quantity } else { 0 };
                self.last_put_at = now_ms;
                self.put_sent_ui.push(ui);
                self.put_qty_total += display_qty;
                pkts.push(tx::giaodich(2, -1, ui, wire_qty));
                self.status = format!("Bỏ ô {}/{} (ID {} x{})", self.put_sent_ui.len(), self.put_slots.len(), it.template_id, display_qty);
            }
        }
    }

    fn tick_lock_verify(&mut self, a: &TradeAssignment, st: &mut SessionState, now_ms: i64, pkts: &mut Vec<Packet>, out: &mut Vec<OutboundEvent>) {
        if !st.trade.open {
            if now_ms - self.panel_opened_at > 3000 {
                self.abort("Bảng GD đóng trước khi khóa", true, st, pkts, out);
            }
            return;
        }
        if !self.sent_lock {
            if !a.is_giver() {
                if !st.trade.friend_locked {
                    self.status = format!("Chờ #{} bỏ Túi & khóa GD", a.partner_char_id);
                    return;
                }
                if let Err(err) = verify_partner_offer_multi(&a.target_item_ids, &st.trade.friend_items) {
                    self.abort(&err, true, st, pkts, out);
                    return;
                }
            } else if now_ms - self.sub_entered_at < 350 {
                return;
            }
            self.sent_lock = true;
            self.lock_sent_at = now_ms;
            pkts.push(tx::giaodich(5, -1, -1, -1));
            out.push(OutboundEvent::trade_progress(&a.session_id, "locked", self.put_qty_total, vec![], 0, 0, 0, 0, 0, 0, 0, ""));
            self.status = "Đã khóa GD — chờ đối tác".into();
            return;
        }
        if !st.trade.friend_locked {
            return;
        }
        if !self.sent_confirm && now_ms - self.lock_sent_at >= 300 {
            if !a.is_giver() {
                if let Err(err) = verify_partner_offer_multi(&a.target_item_ids, &st.trade.friend_items) {
                    self.abort(&err, true, st, pkts, out);
                    return;
                }
            }
            self.sent_confirm = true;
            pkts.push(tx::giaodich(7, -1, -1, -1));
            out.push(OutboundEvent::trade_progress(&a.session_id, "confirmed", self.put_qty_total, vec![], 0, 0, 0, 0, 0, 0, 0, ""));
            self.set_sub(TradeSub::WaitComplete, "Đã xác nhận GD".into(), now_ms);
        }
    }

    fn tick_verify(&mut self, a: &TradeAssignment, st: &mut SessionState, profile: &TrainProfile, world: &Arc<SharedWorld>, now_ms: i64, out: &mut Vec<OutboundEvent>) {
        let bag_after_map = snapshot_bag_counts(&st.bag, &a.target_item_ids);
        let (delta, mut items) = diff_transferred_items(&self.bag_before_map, &bag_after_map, a.is_giver());
        for it in &mut items {
            it.name = world.item_name(it.item_id);
        }
        let (bag_after_qty, bag_after_slots) = count_matched(&st.bag, &a.target_item_ids);
        let (box_after_qty, box_after_slots) = count_matched(&st.box_items, &a.target_item_ids);
        let bag_free = count_free_slots(&st.bag) as i32;
        let box_free = count_free_slots(&st.box_items) as i32;

        let min_w = if a.is_giver() { 450 } else { 1100 };
        let max_w = if a.is_giver() { 1500 } else { 1900 };
        if now_ms - self.trade_closed_at < min_w {
            return;
        }
        if delta == 0 && now_ms - self.trade_closed_at < max_w {
            return;
        }

        if delta > 0 {
            out.push(OutboundEvent::trade_progress_with_slots(
                &a.session_id,
                "completed",
                delta,
                items,
                if a.is_giver() { bag_after_qty } else { 0 },
                if a.is_giver() { bag_after_slots } else { 0 },
                if a.is_giver() { box_after_qty } else { 0 },
                if a.is_giver() { box_after_slots } else { 0 },
                if a.is_giver() { bag_free } else { 0 },
                if a.is_giver() { 0 } else { bag_after_qty },
                if a.is_giver() { 0 } else { box_after_qty },
                if a.is_giver() { 0 } else { bag_after_slots },
                if a.is_giver() { 0 } else { bag_free },
                if a.is_giver() { 0 } else { box_free },
                "Hoàn tất GD gom Túi NR Băng",
            ));
            out.push(OutboundEvent::inventory_synced(st, profile, world, false, false, "trade_completed"));
            self.status = format!("GD xong ({} túi)", delta);
        } else {
            out.push(OutboundEvent::trade_progress(&a.session_id, "cancelled", 0, vec![], 0, 0, 0, 0, 0, 0, 0, "Không đổi tồn kho sau GD"));
        }
        self.last_trade_finished_at = now_ms;
        self.clear();
    }

    fn abort(&mut self, reason: &str, notify: bool, st: &mut SessionState, pkts: &mut Vec<Packet>, out: &mut Vec<OutboundEvent>) {
        let sid = self.active.as_ref().map(|a| a.session_id.clone()).unwrap_or_default();
        if st.trade.open {
            pkts.push(tx::giaodich(3, -1, -1, -1));
            st.trade.open = false;
        }
        if notify && !sid.is_empty() {
            out.push(OutboundEvent::trade_progress(&sid, "cancelled", 0, vec![], 0, 0, 0, 0, 0, 0, 0, reason));
        }
        self.status = reason.into();
        self.clear();
    }

    fn set_sub(&mut self, next: TradeSub, status: String, now_ms: i64) {
        self.sub = next;
        self.sub_entered_at = now_ms;
        self.status = status;
    }

    pub fn clear(&mut self) {
        self.active = None;
        self.sub = TradeSub::Idle;
        self.assigned_at = 0;
        self.panel_opened_at = 0;
        self.trade_closed_at = 0;
        self.arrived_home_at = 0;
        self.last_chest_progress_at = 0;
        self.last_chest_sig = (0, 0, 0, 0);
        self.chest_menu_sent = false;
        self.chest_skip_slots.clear();
        self.chest_last_slot = -1;
        self.chest_slot_tries = 0;
        self.chest_pending_slot = -1;
        self.chest_pending_since = 0;
        self.zone_sw_at = 0;
        self.grounded_at = 0;
        self.pending_pick_zone = -1;
        self.partner_seen_at = 0;
        self.failed_zones.clear();
        self.invite_tries = 0;
        self.sent_arrived = false;
        self.sent_invited = false;
        self.sent_lock = false;
        self.sent_confirm = false;
        self.zone_locked_sent = false;
        self.bag_before_map.clear();
        self.bag_before_total = 0;
        self.put_slots.clear();
        self.put_cursor = 0;
        self.put_sent_ui.clear();
        self.put_qty_total = 0;
    }
}

#[path = "trade_nav.rs"]
mod trade_nav;

#[cfg(test)]
#[path = "trade_tests.rs"]
mod tests;
