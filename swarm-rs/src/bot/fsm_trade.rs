use std::sync::Arc;

use crate::bot::fsm::BotFsm;
use crate::bot::nrb_inventory::{
    collect_bag_stackable_ids, count_free_slots, count_matched, resolve_nrb_pouch_ids,
    summarize_matched_named, ItemCountWire, TradeAssignment,
};
use crate::bot::profile::{TrainProfile, ITEM_GOLD_BAR};
use crate::bot::shop_bag::{count_bag_item, BagShopTask};
use crate::bot::trade::TradeSub;
use crate::proto::codec::Packet;
use crate::state::SessionState;
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;

#[derive(Debug, Clone)]
pub enum OutboundEvent {
    Event { kind: String, message: String },
    Captcha { request_id: String, png_bytes: Vec<u8> },
    InventorySynced {
        char_id: i32,
        char_name: String,
        bag_matched_qty: i32,
        bag_matched_slots: usize,
        box_matched_qty: i32,
        box_matched_slots: usize,
        bag_free: usize,
        box_free: usize,
        matched_items: Vec<ItemCountWire>,
        bag_stackable_ids: Vec<i16>,
        storage_full: bool,
        bag_blocked_full: bool,
        ready_to_sleep: bool,
        reason: String,
    },
    TradeProgress {
        session_id: String,
        stage: String,
        actual_qty: i32,
        transferred_items: Vec<ItemCountWire>,
        giver_after_bag_qty: i32,
        giver_after_bag_slots: usize,
        giver_after_box_qty: i32,
        giver_after_box_slots: usize,
        giver_bag_free: i32,
        receiver_after_bag: i32,
        receiver_after_box: i32,
        receiver_bag_matched_slots: usize,
        receiver_bag_free: i32,
        receiver_box_free: i32,
        reason: String,
    },
    MeetZoneLocked {
        session_id: String,
        meet_map_id: u16,
        meet_zone_id: i8,
        zone_players: usize,
        zone_max: usize,
    },
    MeetZoneFailed {
        session_id: String,
        meet_map_id: u16,
        meet_zone_id: i8,
        reason: String,
    },
}

impl OutboundEvent {
    pub fn inventory_synced(
        st: &SessionState,
        profile: &TrainProfile,
        world: &Arc<SharedWorld>,
        storage_full: bool,
        bag_blocked_full: bool,
        reason: &str,
    ) -> Self {
        let targets = resolve_nrb_pouch_ids(world, &profile.nrb_pouch_item_ids, profile.auto_detect_nrb_pouch);
        let (bag_qty, bag_slots) = count_matched(&st.bag, &targets);
        let (box_qty, box_slots) = count_matched(&st.box_items, &targets);
        let bag_free = count_free_slots(&st.bag);
        let box_free = count_free_slots(&st.box_items);
        let matched = summarize_matched_named(&st.bag, &st.box_items, &targets, profile.scan_box, |id| world.item_name(id));
        let stack_ids = collect_bag_stackable_ids(&st.bag, &targets, |id| world.item_is_stackable(id));
        Self::InventorySynced {
            char_id: st.char_id,
            char_name: st.char_name.clone(),
            bag_matched_qty: bag_qty,
            bag_matched_slots: bag_slots,
            box_matched_qty: box_qty,
            box_matched_slots: box_slots,
            bag_free,
            box_free,
            matched_items: matched,
            bag_stackable_ids: stack_ids,
            storage_full,
            bag_blocked_full,
            ready_to_sleep: false,
            reason: reason.to_string(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn trade_progress(
        session_id: &str,
        stage: &str,
        actual_qty: i32,
        transferred_items: Vec<ItemCountWire>,
        giver_after_bag_qty: i32,
        giver_after_box_qty: i32,
        giver_bag_free: i32,
        receiver_after_bag: i32,
        receiver_after_box: i32,
        receiver_bag_free: i32,
        receiver_box_free: i32,
        reason: &str,
    ) -> Self {
        Self::trade_progress_with_slots(
            session_id,
            stage,
            actual_qty,
            transferred_items,
            giver_after_bag_qty,
            0,
            giver_after_box_qty,
            0,
            giver_bag_free,
            receiver_after_bag,
            receiver_after_box,
            0,
            receiver_bag_free,
            receiver_box_free,
            reason,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn trade_progress_with_slots(
        session_id: &str,
        stage: &str,
        actual_qty: i32,
        transferred_items: Vec<ItemCountWire>,
        giver_after_bag_qty: i32,
        giver_after_bag_slots: usize,
        giver_after_box_qty: i32,
        giver_after_box_slots: usize,
        giver_bag_free: i32,
        receiver_after_bag: i32,
        receiver_after_box: i32,
        receiver_bag_matched_slots: usize,
        receiver_bag_free: i32,
        receiver_box_free: i32,
        reason: &str,
    ) -> Self {
        Self::TradeProgress {
            session_id: session_id.to_string(),
            stage: stage.to_string(),
            actual_qty,
            transferred_items,
            giver_after_bag_qty,
            giver_after_bag_slots,
            giver_after_box_qty,
            giver_after_box_slots,
            giver_bag_free,
            receiver_after_bag,
            receiver_after_box,
            receiver_bag_matched_slots,
            receiver_bag_free,
            receiver_box_free,
            reason: reason.to_string(),
        }
    }
}

impl BotFsm {
    pub fn apply_profile(&mut self, profile: TrainProfile) {
        let (old_map, old_zone) = (self.goback.resolve_target_map(&self.profile), self.goback.resolve_target_zone(&self.profile));
        let (old_kilis, old_tdlt, old_tid) = (self.profile.kilis_amulet_minutes, self.profile.auto_buy_tdlt, self.profile.tdlt_item_id);
        let (old_ch, old_ch_dur, old_ch_ids) = (self.profile.auto_buy_charm, self.profile.charm_duration.clone(), self.profile.charm_item_ids.clone());
        let (old_auto_drop, old_drop_ids) = (self.profile.auto_drop_items, self.profile.drop_item_ids.clone());
        let (old_auto_sell, old_min_stars) = (self.profile.auto_sell_trash, self.profile.min_keep_stars);
        self.profile = profile;
        if self.profile.kilis_amulet_minutes != old_kilis { self.kilis_zone.clear_fail_backoff(); }
        if self.profile.auto_buy_tdlt != old_tdlt || self.profile.tdlt_item_id != old_tid { self.shop_bag.clear_tdlt_fail_backoff(); }
        if self.profile.auto_buy_charm != old_ch || self.profile.charm_duration != old_ch_dur || self.profile.charm_item_ids != old_ch_ids { self.shop_bag.clear_charm_backoff(); }
        if self.profile.auto_drop_items != old_auto_drop || self.profile.drop_item_ids != old_drop_ids { self.shop_bag.clear_undroppable_blacklist(); }
        if self.profile.auto_sell_trash != old_auto_sell || self.profile.min_keep_stars != old_min_stars { self.shop_bag.clear_unsellable_blacklist(); }
        let (new_map, new_zone) = (self.goback.resolve_target_map(&self.profile), self.goback.resolve_target_zone(&self.profile));
        if new_map != old_map {
            self.nav.cancel();
            self.goback.need_return_coords = false;
            self.last_zone_switch_ms = 0; self.wrong_zone_since_ms = 0; self.pacer.clear_pending();
        } else if new_zone != old_zone {
            self.last_zone_switch_ms = 0; self.wrong_zone_since_ms = 0; self.pacer.clear_pending();
        }
    }

    pub fn should_done_stop(&self, now_ms: i64) -> bool {
        self.done_stop_at_ms > 0 && now_ms >= self.done_stop_at_ms
    }

    pub fn handle_trade_assign(&mut self, a: TradeAssignment, st: &SessionState, world: &Arc<SharedWorld>, now_ms: i64) {
        self.done_stop_at_ms = 0;
        if self.trade.sub == TradeSub::VerifyingResult {
            self.outbound.push(OutboundEvent::inventory_synced(st, &self.profile, world, false, false, "trade_preempt_sync"));
        }
        self.nav.cancel();
        self.clear_active_shop_for_trade();
        self.trade.assign(a, now_ms);
        self.fsm_state = self.trade.fsm_tag().to_string();
        self.status_text = self.trade.status.clone();
    }

    pub fn handle_trade_zone_update(&mut self, sid: &str, map_id: u16, zone_id: i8, avoid_zones: &[i8], cur_zone: i8, now_ms: i64) {
        self.trade.on_zone_update(sid, map_id, zone_id, avoid_zones, cur_zone, now_ms);
    }

    pub fn handle_trade_cancel(&mut self, sid: &str, reason: &str, st: &mut SessionState, pkts: &mut Vec<Packet>) {
        self.trade.on_cancel(sid, reason, st, pkts);
        if !self.trade.is_active() {
            self.fsm_state = if self.profile.is_receiver() { "Standby".into() } else { "FarmResume".into() };
            self.status_text = self.trade.status.clone();
        }
    }

    pub fn handle_post_trade_action(&mut self, action: &str, reason: &str, now_ms: i64) {
        match action {
            "done_stop" | "sleep" => {
                self.done_stop_at_ms = now_ms + 700;
                self.fsm_state = if action == "sleep" { "Sleep".into() } else { "Done".into() };
                self.status_text = if reason.is_empty() { "Hoàn tất — chuẩn bị đóng phiên".into() } else { reason.to_string() };
            }
            "resume_farm" => {
                self.done_stop_at_ms = 0;
                self.nrb_goal_reached = false;
                self.fsm_state = "FarmResume".into();
                self.status_text = if reason.is_empty() { "Quay lại farm NR Băng".into() } else { reason.to_string() };
            }
            "stay_for_next" | "standby" => {
                self.done_stop_at_ms = 0;
                self.fsm_state = "Standby".into();
                self.status_text = if reason.is_empty() { "Chờ lượt GD kế tiếp".into() } else { reason.to_string() };
            }
            _ => {}
        }
    }

    pub fn handle_sync_inventory(&mut self, reason: &str, st: &SessionState, world: &Arc<SharedWorld>) {
        if !st.in_world() || st.char_id <= 0 || !st.box_synced {
            self.pending_sync_reason = Some(reason.to_string());
            return;
        }
        self.pending_sync_reason = None;
        self.outbound.push(OutboundEvent::inventory_synced(st, &self.profile, world, false, false, reason));
    }

    pub fn handle_nrb_goal_reached(&mut self, auto_gom: bool) {
        self.nrb_goal_reached = true;
        self.boss_rally.reset();
        self.nav.cancel();
        self.clear_active_shop_for_trade();
        self.fsm_state = "NrbDone".into();
        self.status_text = if auto_gom {
            "Đủ 2/2 Túi NRB — chờ gom về Acc Nhận".into()
        } else {
            "Đủ 2/2 Túi NRB hôm nay".into()
        };
    }

    pub fn handle_boss_rally(
        &mut self,
        active: bool,
        map_id: u16,
        zone_id: i8,
        boss_name: String,
        st: &SessionState,
        now_ms: i64,
    ) {
        if self.profile.is_receiver() || self.nrb_goal_reached {
            return;
        }
        self.boss_rally.apply_command(active, map_id, zone_id, boss_name, st.in_world(), st.map_id, st.zone_id, now_ms);
        self.boss_spot_wait_until_ms = 0;
        if active {
            self.nav.cancel();
            self.clear_active_shop_for_trade();
            self.pacer.clear_pending();
        } else {
            self.last_zone_switch_ms = 0;
        }
    }

    /// P1 trọng tài cứng: trả `true` nếu phiên đang thuộc Acc Nhận, đang giao dịch gom hoặc đã xong chỉ tiêu 2/2.
    pub fn tick_trade_or_standby(
        &mut self,
        st: &mut SessionState,
        world: &Arc<SharedWorld>,
        graph: &Arc<MapGraph>,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> bool {
        if let Some(reason) = self.pending_sync_reason.clone() {
            if st.in_world() && st.char_id > 0 && st.box_synced {
                self.pending_sync_reason = None;
                self.outbound.push(OutboundEvent::inventory_synced(st, &self.profile, world, false, false, &reason));
            }
        }
        if self.profile.is_receiver() && !self.receiver_synced_once && st.in_world() && st.char_id > 0 && st.box_synced {
            self.receiver_synced_once = true;
            self.outbound.push(OutboundEvent::inventory_synced(st, &self.profile, world, false, false, "receiver_initial"));
        }

        if self.trade.is_active() {
            self.pacer.clear_pending();
            self.trade.tick(st, &self.profile, &mut self.nav, graph, world, now_ms, out_pkts, &mut self.outbound);
            if self.trade.is_active() {
                self.fsm_state = self.trade.fsm_tag().to_string();
                self.status_text = self.trade.status.clone();
                return true;
            }
            if !self.trade.status.is_empty() {
                self.status_text = self.trade.status.clone();
            }
        }

        if self.profile.is_receiver() {
            self.trade.ensure_grounded_idle(st, now_ms, out_pkts);
            if self.done_stop_at_ms == 0 {
                self.fsm_state = "Standby".into();
                if self.status_text.is_empty() || self.status_text == "Khởi động" || self.status_text == "Đang vào game" {
                    self.status_text = format!("Acc Nhận sẵn sàng (M{} K{})", st.map_id, st.zone_id);
                }
            }
            return true;
        }

        if self.nrb_goal_reached {
            self.trade.ensure_grounded_idle(st, now_ms, out_pkts);
            self.fsm_state = "NrbDone".into();
            return true;
        }
        false
    }

    pub(crate) fn clear_active_shop_for_trade(&mut self) {
        self.set_active_shop_task_none();
    }

    pub fn reset_stats(&mut self, st: &mut SessionState, now_ms: i64) {
        st.total_hits = 0;
        st.mobs_killed = 0;
        self.pacer.reset_stats();
        let bars = count_bag_item(st, ITEM_GOLD_BAR);
        self.stats.reset(now_ms, st.power, st.potential, st.xu, bars);
    }

    pub fn capture_goback(&mut self, st: &SessionState) {
        if !st.in_world() {
            return;
        }
        self.goback.capture_explicit(&mut self.profile, st.map_id, st.zone_id, st.cx, st.cy);
        self.outbound.push(OutboundEvent::Event {
            kind: "goback_captured".into(),
            message: format!("{}|{}|{}|{}", st.map_id, st.zone_id, st.cx, st.cy),
        });
    }

    pub fn submit_captcha_answer(&mut self, answer: String) {
        self.captcha_chars.clear();
        for ch in answer.trim().chars().take(12) {
            if !ch.is_whitespace() && !ch.is_control() {
                self.captcha_chars.push_back(ch);
            }
        }
        self.captcha_next_char_ms = 0;
        if !self.captcha_chars.is_empty() {
            self.captcha_fb = (true, false);
        }
    }

    pub(crate) fn handle_captcha_feedback(&mut self, st: &mut SessionState) {
        if let Some(ev_sub) = st.captcha_feedback_event.take() {
            if ev_sub == 2 && self.captcha_fb.0 {
                self.captcha_fb = (false, false);
                self.captcha_chars.clear();
                self.outbound.push(OutboundEvent::Event { kind: "captcha_result".into(), message: "ok".into() });
            } else if ev_sub == 1 && self.captcha_fb.1 {
                self.captcha_fb = (false, false);
                self.outbound.push(OutboundEvent::Event { kind: "captcha_result".into(), message: "wrong".into() });
            }
        }
    }

    pub fn handle_boss_alert(
        &mut self,
        map_id: u16,
        zone_id: i8,
        ttl_sec: i64,
        st: &SessionState,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) {
        self.boss_radar.record_boss_zone(map_id, zone_id, now_ms, ttl_sec * 1000);
        if st.in_world() && st.map_id == map_id && st.zone_id == zone_id && self.profile.dodge_boss_pk {
            self.request_switch_zone(None, &[], st, now_ms, out_pkts);
        }
    }

    pub fn report_maintenance_if_detected(&mut self, text: &str, now_ms: i64) {
        if !crate::text::is_system_maintenance_notice(text) {
            return;
        }
        if self.last_maint_report_ms != 0 && now_ms - self.last_maint_report_ms < 60_000 {
            return;
        }
        self.last_maint_report_ms = now_ms;
        let short: String = text.trim().chars().take(120).collect();
        self.outbound.push(OutboundEvent::Event {
            kind: "server_maintenance".into(),
            message: short,
        });
    }

    pub(crate) fn check_targets_reached(&self, st: &SessionState, now_ms: i64) -> Option<String> {
        if self.profile.target_power > 0 && st.power >= self.profile.target_power {
            return Some(format!("Đạt SM {} >= {}", st.power, self.profile.target_power));
        }
        if self.profile.target_gold > 0 && st.xu >= self.profile.target_gold {
            return Some(format!("Đạt Vàng {} >= {}", st.xu, self.profile.target_gold));
        }
        if self.profile.max_online_minutes > 0 {
            let limit_ms = (self.profile.max_online_minutes as i64) * 60_000;
            if now_ms - self.session_start_ms >= limit_ms {
                return Some(format!("Đạt thời gian treo {} phút", self.profile.max_online_minutes));
            }
        }
        None
    }
}

pub fn _unused_shop_ref(_t: BagShopTask) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::nrb_inventory::ITEM_NRB_POUCH_DEFAULT;

    #[test]
    fn trade_preempts_farm_and_clears_done_stop_timer() {
        let mut fsm = BotFsm::new(TrainProfile::default());
        let st = SessionState::default();
        let world = SharedWorld::load(std::path::Path::new("."));
        fsm.handle_post_trade_action("done_stop", "xong", 1000);
        assert!(fsm.should_done_stop(1800));

        // Nhận trade_assign mới phải xóa sạch done_stop_at_ms (chống đóng cửa sổ nhầm trong cửa sổ 700ms)
        fsm.handle_trade_assign(
            TradeAssignment {
                session_id: "gom_2".into(),
                role: "giver".into(),
                partner_char_id: 888001,
                target_item_ids: vec![ITEM_NRB_POUCH_DEFAULT],
                ..Default::default()
            },
            &st,
            &world,
            1500,
        );
        assert!(!fsm.should_done_stop(2500));
        assert!(fsm.trade.is_active());
    }
}
