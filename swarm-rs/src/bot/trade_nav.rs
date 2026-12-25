use std::sync::Arc;

use crate::bot::fsm::OutboundEvent;
use crate::bot::nrb_inventory::{
    count_free_slots, count_matched, find_first_matched_slot, TradeAssignment,
};
use crate::bot::profile::TrainProfile;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::world::graph::MapGraph;
use crate::world::nav_move::{teleport_to, teleport_to_capped};
use crate::world::shared::SharedWorld;
use crate::world::xmap::Navigator;

use super::{TradeEngine, TradeSub};

const POST_ARRIVAL_ZONE_DELAY_MS: i64 = 2400;
const POST_GROUNDED_ZONE_DELAY_MS: i64 = 1200;
const ZONE_SWITCH_RETRY_MS: i64 = 4500;
const ZONE_LIST_ASK_MS: i64 = 4500;
const GHOST_ZONE_TIMEOUT_MS: i64 = 18_000;
const GHOST_ZONE_PICKER_TIMEOUT_MS: i64 = 24_000;
const INVITE_INTERVAL_MS: i64 = 4500;
const POST_TRADE_INVITE_COOLDOWN_MS: i64 = 2800;
const MAX_UNACCEPTED_INVITES: u8 = 3;
const CHEST_MENU_SETTLE_MS: i64 = 600;
const CHEST_ACK_TIMEOUT_MS: i64 = 2500;
const CHEST_POST_ACK_DELAY_MS: i64 = 350;

pub(super) fn is_zone_switch_settled(now_ms: i64, map_entered_ms: i64, grounded_at_ms: i64) -> bool {
    if grounded_at_ms <= 0 {
        return false;
    }
    let since_map = if map_entered_ms > 0 {
        now_ms - map_entered_ms
    } else {
        POST_ARRIVAL_ZONE_DELAY_MS
    };
    if since_map < POST_ARRIVAL_ZONE_DELAY_MS {
        return false;
    }
    if map_entered_ms > 0 && since_map < 6000 && now_ms - grounded_at_ms < POST_GROUNDED_ZONE_DELAY_MS {
        return false;
    }
    true
}

impl TradeEngine {
    pub fn ensure_grounded_idle(&mut self, st: &mut SessionState, now_ms: i64, pkts: &mut Vec<Packet>) -> bool {
        self.ensure_grounded(st, now_ms, pkts)
    }

    pub(super) fn ensure_grounded(&mut self, st: &mut SessionState, now_ms: i64, pkts: &mut Vec<Packet>) -> bool {
        if st.is_loading_map || st.char_id <= 0 || crate::world::shared::is_air_map(st.map_id) {
            return true;
        }
        if st.map_entered_ms > 0 && now_ms - st.map_entered_ms < 450 {
            return false;
        }
        let Some(grid) = st.map_grid.as_ref() else {
            return true;
        };
        if st.tile_types.is_empty() {
            return true;
        }
        let floor_y = grid.find_floor_y(&st.tile_types, st.cx, st.cy.max(24));
        let in_sky = st.cy <= 24 || (floor_y > st.cy && floor_y - st.cy > 24);
        if !in_sky {
            if st.cx != st.cx_send || st.cy != st.cy_send {
                pkts.push(tx::char_move(false, st.cx, Some(st.cy)));
                st.cx_send = st.cx;
                st.cy_send = st.cy;
            }
            return true;
        }
        if now_ms - self.last_move_at >= 170 {
            self.last_move_at = now_ms;
            let dst_x = st.cx.clamp(24, (grid.pxw() - 24).max(24));
            teleport_to_capped(st, dst_x, floor_y, false, 96, pkts);
        }
        false
    }

    pub(super) fn tick_prep_home(
        &mut self,
        a: &TradeAssignment,
        st: &mut SessionState,
        profile: &TrainProfile,
        nav: &mut Navigator,
        graph: &Arc<MapGraph>,
        world: &Arc<SharedWorld>,
        now_ms: i64,
        pkts: &mut Vec<Packet>,
        out: &mut Vec<OutboundEvent>,
    ) {
        let home = 21 + st.gender.clamp(0, 2) as u16;
        if st.map_id != home {
            self.arrived_home_at = 0;
            self.chest_menu_sent = false;
            self.chest_skip_slots.clear();
            self.chest_last_slot = -1;
            self.chest_slot_tries = 0;
            self.chest_pending_slot = -1;
            self.chest_pending_since = 0;
            if !nav.is_busy() || nav.target_map != Some(home) {
                nav.goto(home, st.map_id);
            }
            pkts.extend(nav.tick(st, graph, world, now_ms));
            self.status = "Về nhà thao tác rương".into();
            return;
        }
        if st.is_loading_map || !self.ensure_grounded(st, now_ms, pkts) {
            self.status = "Chờ ổn định tại nhà...".into();
            return;
        }

        if !self.chest_menu_sent {
            if let Some(npc) = st.npcs.iter().find(|n| n.template_id == 3).cloned() {
                if (st.cx - npc.x).abs() > 55 || (st.cy - npc.y).abs() > 55 {
                    if now_ms - self.last_move_at >= 180 {
                        self.last_move_at = now_ms;
                        teleport_to(st, npc.x, npc.y, true, pkts);
                    }
                    self.status = "Đi tới Rương đồ tại nhà...".into();
                    return;
                }
                self.chest_menu_sent = true;
                self.chest_at = now_ms;
                st.last_opened_npc_id = 3;
                pkts.push(tx::open_menu(3));
                self.status = "Mở Rương đồ kiểm tra Túi NRB...".into();
                return;
            }
            self.chest_menu_sent = true;
            self.chest_at = now_ms;
        }
        if let Some(menu) = st.menu.take() {
            let pick_idx = menu
                .options
                .iter()
                .position(|opt| {
                    let f = crate::text::fold_vi(opt);
                    f.contains("ruong") || f.contains("mo")
                })
                .unwrap_or(0) as i8;
            pkts.push(if menu.use_cmd22 {
                tx::menu(menu.npc_id as i8, pick_idx, 0)
            } else {
                tx::confirm_menu(menu.npc_id, pick_idx)
            });
            self.chest_at = now_ms;
            self.status = "Xác nhận mở Rương đồ...".into();
            return;
        }

        let (bq, _) = count_matched(&st.bag, &a.target_item_ids);
        let (xq, _) = count_matched(&st.box_items, &a.target_item_ids);
        let sig = (bq, xq, count_free_slots(&st.bag), count_free_slots(&st.box_items));
        if self.arrived_home_at == 0 {
            self.arrived_home_at = now_ms;
            self.last_chest_progress_at = now_ms;
            self.last_chest_sig = sig;
        } else if sig != self.last_chest_sig {
            self.last_chest_sig = sig;
            self.last_chest_progress_at = now_ms;
            self.chest_pending_slot = -1;
            self.chest_pending_since = 0;
            self.chest_last_slot = -1;
            self.chest_slot_tries = 0;
            self.chest_skip_slots.clear();
            self.chest_at = now_ms;
        }
        let timed_out = now_ms - self.arrived_home_at > 45_000 || now_ms - self.last_chest_progress_at > 12_000;
        if !timed_out {
            let is_withdraw = a.pre_action == "withdraw_items";
            let action_type: i8 = if is_withdraw { 0 } else { 1 };
            if self.chest_pending_slot >= 0 {
                if now_ms - self.chest_pending_since < CHEST_ACK_TIMEOUT_MS {
                    return;
                }
                self.chest_slot_tries = self.chest_slot_tries.saturating_add(1);
                if self.chest_slot_tries >= 2 {
                    if !self.chest_skip_slots.contains(&self.chest_pending_slot) {
                        self.chest_skip_slots.push(self.chest_pending_slot);
                    }
                    self.chest_pending_slot = -1;
                    self.chest_pending_since = 0;
                    self.chest_last_slot = -1;
                    self.chest_slot_tries = 0;
                } else {
                    self.chest_pending_since = now_ms;
                    self.chest_at = now_ms;
                    pkts.push(tx::get_item(action_type, self.chest_pending_slot));
                    self.status = format!("Thử lại ô rương #{}...", self.chest_pending_slot);
                    return;
                }
            }

            let has_space = if is_withdraw {
                count_free_slots(&st.bag) > 0
            } else {
                count_free_slots(&st.box_items) > 0
            };
            let next_slot = if has_space {
                let src = if is_withdraw { &st.box_items } else { &st.bag };
                find_first_matched_slot(src, &a.target_item_ids, &self.chest_skip_slots)
            } else {
                None
            };
            if let Some(slot) = next_slot {
                let settle_ms = if self.last_chest_progress_at == self.arrived_home_at {
                    CHEST_MENU_SETTLE_MS
                } else {
                    CHEST_POST_ACK_DELAY_MS
                };
                if now_ms - self.chest_at < settle_ms {
                    return;
                }
                self.chest_at = now_ms;
                self.chest_pending_slot = slot;
                self.chest_pending_since = now_ms;
                self.chest_last_slot = slot;
                self.chest_slot_tries = 0;
                pkts.push(tx::get_item(action_type, slot));
                self.status = if is_withdraw {
                    format!("Rút Túi NRB từ rương ô #{}...", slot)
                } else {
                    format!("Cất Túi NRB vào rương ô #{}...", slot)
                };
                return;
            }
        }

        let sync_reason = if timed_out { "prep_timeout".to_string() } else { format!("prep_{}", a.pre_action) };
        out.push(OutboundEvent::inventory_synced(st, profile, world, false, false, &sync_reason));
        if a.pre_action == "withdraw_items" {
            let (after_bag_q, _) = count_matched(&st.bag, &a.target_item_ids);
            if after_bag_q <= 0 {
                self.abort("Không rút được Túi NRB từ rương vào hành trang", true, st, pkts, out);
                return;
            }
        }
        self.set_sub(TradeSub::NavMeetMap, format!("Ra điểm hẹn M{}", a.meet_map_id), now_ms);
    }

    pub(super) fn tick_zone(&mut self, a: &TradeAssignment, st: &mut SessionState, now_ms: i64, pkts: &mut Vec<Packet>, out: &mut Vec<OutboundEvent>) {
        if st.map_id != a.meet_map_id {
            self.grounded_at = 0;
            self.set_sub(TradeSub::NavMeetMap, "Quay lại điểm hẹn".into(), now_ms);
            return;
        }
        if st.is_loading_map {
            self.grounded_at = 0;
            return;
        }
        if a.meet_zone_id >= 0 && st.zone_id == a.meet_zone_id {
            self.partner_seen_at = 0;
            self.set_sub(TradeSub::ApproachPartner, format!("Đợi #{} ở K{}", a.partner_char_id, st.zone_id), now_ms);
            return;
        }

        if !self.ensure_grounded(st, now_ms, pkts) {
            self.grounded_at = 0;
            self.status = format!("Chờ hạ cánh ổn định M{}...", st.map_id);
            return;
        }
        if self.grounded_at == 0 || (st.map_entered_ms > 0 && self.grounded_at < st.map_entered_ms) {
            self.grounded_at = now_ms;
        }
        if !is_zone_switch_settled(now_ms, st.map_entered_ms, self.grounded_at) {
            self.status = format!("Ổn định map M{} trước khi đổi khu...", st.map_id);
            return;
        }

        if a.meet_zone_id >= 0 {
            if self.zone_tries >= 5 && now_ms - self.zone_sw_at >= ZONE_SWITCH_RETRY_MS {
                self.mark_failed_zone(a.meet_zone_id);
                out.push(OutboundEvent::MeetZoneFailed {
                    session_id: a.session_id.clone(),
                    meet_map_id: a.meet_map_id,
                    meet_zone_id: a.meet_zone_id,
                    reason: format!("Không vào được K{}", a.meet_zone_id),
                });
                if let Some(act) = self.active.as_mut() {
                    act.meet_zone_id = -1;
                }
                self.zone_tries = 0;
                self.pending_pick_zone = -1;
                return;
            }
            if now_ms - self.zone_sw_at >= ZONE_SWITCH_RETRY_MS {
                self.zone_sw_at = now_ms;
                self.zone_tries += 1;
                pkts.push(tx::request_change_zone(a.meet_zone_id));
            }
            self.status = format!("Vào khu hẹn K{} (thử {}/5)", a.meet_zone_id, self.zone_tries);
            return;
        }
        if !a.is_zone_picker && now_ms - self.arrived_meet_at < 4500 {
            self.status = "Chờ Acc Nhận chốt khu...".into();
            return;
        }
        let others = st.count_other_players();
        if st.zone_id >= 2
            && !self.failed_zones.contains(&st.zone_id)
            && (others <= 6 || (self.pending_pick_zone == st.zone_id && others < 12))
        {
            self.lock_meet_zone(st, now_ms, out);
            return;
        }
        if st.zones_updated_ms > self.zones_seen_ms && !st.zones.is_empty() {
            self.zones_seen_ms = st.zones_updated_ms;
            let best = st
                .zones
                .iter()
                .filter(|z| z.zone_id >= 2 && !self.failed_zones.contains(&z.zone_id) && (z.max_players <= 0 || z.num_players < z.max_players - 1))
                .min_by_key(|z| z.num_players)
                .or_else(|| {
                    st.zones
                        .iter()
                        .filter(|z| z.zone_id >= 0 && !self.failed_zones.contains(&z.zone_id) && (z.max_players <= 0 || z.num_players < z.max_players - 1))
                        .min_by_key(|z| z.num_players)
                })
                .or_else(|| {
                    st.zones
                        .iter()
                        .filter(|z| z.zone_id != st.zone_id && z.zone_id >= 0 && (z.max_players <= 0 || z.num_players < z.max_players - 1))
                        .min_by_key(|z| z.num_players)
                })
                .map(|z| z.zone_id);
            if let Some(bz) = best {
                if bz != st.zone_id {
                    if now_ms - self.zone_sw_at >= ZONE_SWITCH_RETRY_MS {
                        self.pending_pick_zone = bz;
                        self.zone_sw_at = now_ms;
                        pkts.push(tx::request_change_zone(bz));
                    }
                    return;
                }
                self.lock_meet_zone(st, now_ms, out);
                return;
            }
        }
        if now_ms - self.zone_ask_at >= ZONE_LIST_ASK_MS {
            self.zone_ask_at = now_ms;
            pkts.push(tx::open_ui_zone());
        }
        self.status = "Tìm khu vắng điểm hẹn...".into();
    }

    fn lock_meet_zone(&mut self, st: &SessionState, now_ms: i64, out: &mut Vec<OutboundEvent>) {
        if let Some(act) = self.active.as_mut() {
            act.meet_zone_id = st.zone_id;
            if !self.zone_locked_sent {
                self.zone_locked_sent = true;
                out.push(OutboundEvent::MeetZoneLocked {
                    session_id: act.session_id.clone(),
                    meet_map_id: st.map_id,
                    meet_zone_id: st.zone_id,
                    zone_players: st.others.len() + 1,
                    zone_max: 15,
                });
            }
        }
        self.partner_seen_at = 0;
        self.set_sub(TradeSub::ApproachPartner, format!("Chốt khu K{}", st.zone_id), now_ms);
    }

    pub(super) fn tick_approach(&mut self, a: &TradeAssignment, st: &mut SessionState, now_ms: i64, pkts: &mut Vec<Packet>, out: &mut Vec<OutboundEvent>) {
        if st.map_id != a.meet_map_id {
            self.set_sub(TradeSub::NavMeetMap, "Quay lại điểm hẹn".into(), now_ms);
            return;
        }
        if a.meet_zone_id >= 0 && st.zone_id != a.meet_zone_id {
            self.set_sub(TradeSub::FindOrJoinZone, format!("Vào K{}", a.meet_zone_id), now_ms);
            return;
        }
        if st.is_loading_map {
            self.status = format!("Đang tải K{}...", st.zone_id);
            return;
        }
        let giver_climbing_to_hover = a.is_giver()
            && self.partner_seen_at > 0
            && now_ms - self.partner_seen_at >= 3000
            && st.others.iter().any(|c| c.char_id == a.partner_char_id && c.y > 24);
        if !giver_climbing_to_hover && !self.ensure_grounded(st, now_ms, pkts) {
            self.status = format!("Hạ cánh K{}...", st.zone_id);
            return;
        }

        let ghost_limit = if a.is_zone_picker {
            GHOST_ZONE_PICKER_TIMEOUT_MS
        } else {
            GHOST_ZONE_TIMEOUT_MS
        };
        if !a.is_giver() {
            if let Some(grid) = st.map_grid.as_ref() {
                let mw = grid.pxw();
                if mw > 240 && (st.cx < 84 || st.cx > mw - 84) {
                    let safe_x = st.cx.clamp(120, mw - 120);
                    let safe_y = grid.find_floor_y(&st.tile_types, safe_x, st.cy.max(24));
                    if now_ms - self.last_move_at >= 180 {
                        self.last_move_at = now_ms;
                        teleport_to_capped(st, safe_x, safe_y, false, 96, pkts);
                    }
                    self.status = format!("Chỉnh vị trí đứng kho K{}", st.zone_id);
                    return;
                }
            }
            let partner = st.others.iter().find(|c| c.char_id == a.partner_char_id);
            if partner.is_some() {
                if self.partner_seen_at == 0 {
                    self.partner_seen_at = now_ms;
                }
                if !self.sent_arrived {
                    self.sent_arrived = true;
                    out.push(OutboundEvent::trade_progress(&a.session_id, "arrived", 0, vec![], 0, 0, 0, 0, 0, 0, 0, ""));
                }
                self.status = format!("Chờ #{} mời GD (K{})", a.partner_char_id, st.zone_id);
                return;
            }
            if a.meet_zone_id >= 0
                && self.partner_seen_at == 0
                && now_ms >= self.trade_blocked_until_ms
                && now_ms - self.sub_entered_at >= ghost_limit
            {
                self.trigger_ghost_zone_switch(a, st.zone_id, &format!("Khu K{} lag không thấy #{} — đổi khu khác", st.zone_id, a.partner_char_id), now_ms, out);
                return;
            }
            self.status = format!("Đợi #{} ({}) K{}", a.partner_char_id, a.partner_char_name, st.zone_id);
            return;
        }

        let partner = st.others.iter().find(|c| c.char_id == a.partner_char_id).cloned();
        let Some(p) = partner else {
            if a.meet_zone_id >= 0
                && self.partner_seen_at == 0
                && now_ms >= self.trade_blocked_until_ms
                && now_ms - self.sub_entered_at >= ghost_limit
            {
                self.trigger_ghost_zone_switch(a, st.zone_id, &format!("Khu K{} lag không thấy #{} — đổi khu khác", st.zone_id, a.partner_char_id), now_ms, out);
                return;
            }
            self.partner_seen_at = 0;
            self.invite_tries = 0;
            self.status = format!("Đợi #{} ({}) K{}", a.partner_char_id, a.partner_char_name, st.zone_id);
            return;
        };
        if self.partner_seen_at == 0 {
            self.partner_seen_at = now_ms;
        }
        if !self.sent_arrived {
            self.sent_arrived = true;
            out.push(OutboundEvent::trade_progress(&a.session_id, "arrived", 0, vec![], 0, 0, 0, 0, 0, 0, 0, ""));
        }

        let partner_floor = st
            .map_grid
            .as_ref()
            .map(|g| g.find_floor_y(&st.tile_types, p.x, p.y.max(24)))
            .unwrap_or(p.y);
        let partner_in_sky = p.y <= 24;
        let partner_hovering = !partner_in_sky && (partner_floor - p.y).abs() > 40;
        let wait_landing = (partner_in_sky || partner_hovering) && now_ms - self.partner_seen_at < 3000;
        let (dst_x, dst_y) = if partner_in_sky || !partner_hovering || wait_landing {
            (p.x, partner_floor)
        } else {
            (p.x, p.y)
        };

        if (st.cx - dst_x).abs() > 35 || (st.cy - dst_y).abs() > 35 {
            if now_ms - self.last_move_at >= 180 {
                self.last_move_at = now_ms;
                teleport_to_capped(st, dst_x, dst_y, false, 96, pkts);
            }
            self.status = format!("Áp sát #{}", p.char_id);
            return;
        }
        if partner_in_sky && wait_landing {
            self.status = format!("Chờ #{} hạ cánh...", p.char_id);
            return;
        }
        if st.cx != st.cx_send || st.cy != st.cy_send {
            let on_air = st
                .map_grid
                .as_ref()
                .map(|g| g.tile_type_at_pixel(&st.tile_types, st.cx, st.cy) == 0)
                .unwrap_or(false);
            pkts.push(tx::char_move(on_air, st.cx, Some(st.cy)));
            st.cx_send = st.cx;
            st.cy_send = st.cy;
        }
        if now_ms < self.trade_blocked_until_ms {
            let rem = ((self.trade_blocked_until_ms - now_ms) + 999) / 1000;
            self.status = format!("Chờ server mở GD (còn {}s)...", rem);
            return;
        }
        if self.last_trade_finished_at > 0 && now_ms - self.last_trade_finished_at < POST_TRADE_INVITE_COOLDOWN_MS {
            self.status = "Nghỉ nhịp sau lượt GD trước...".into();
            return;
        }
        if self.invite_tries >= MAX_UNACCEPTED_INVITES && now_ms - self.last_invite_at >= INVITE_INTERVAL_MS {
            self.trigger_ghost_zone_switch(
                a,
                st.zone_id,
                &format!("Mời GD #{} {} lần không mở bảng (lỗi ẩn NV) — đổi khu khác", a.partner_char_id, self.invite_tries),
                now_ms,
                out,
            );
            return;
        }
        if now_ms - self.last_invite_at >= INVITE_INTERVAL_MS {
            self.last_invite_at = now_ms;
            self.invite_tries = self.invite_tries.saturating_add(1);
            pkts.push(tx::giaodich(0, a.partner_char_id, -1, -1));
            if !self.sent_invited {
                self.sent_invited = true;
                out.push(OutboundEvent::trade_progress(&a.session_id, "invited", 0, vec![], 0, 0, 0, 0, 0, 0, 0, ""));
            }
        }
        self.status = format!("Mời GD #{} ({}) [{}/{}]", a.partner_char_id, p.name, self.invite_tries, MAX_UNACCEPTED_INVITES);
    }

    fn trigger_ghost_zone_switch(&mut self, a: &TradeAssignment, cur_zone: i8, reason: &str, now_ms: i64, out: &mut Vec<OutboundEvent>) {
        let failed_z = if a.meet_zone_id >= 0 { a.meet_zone_id } else { cur_zone };
        self.mark_failed_zone(failed_z);
        if cur_zone >= 0 {
            self.mark_failed_zone(cur_zone);
        }
        out.push(OutboundEvent::MeetZoneFailed {
            session_id: a.session_id.clone(),
            meet_map_id: a.meet_map_id,
            meet_zone_id: failed_z,
            reason: reason.to_string(),
        });
        if let Some(act) = self.active.as_mut() {
            act.meet_zone_id = -1;
        }
        self.zone_locked_sent = false;
        self.zone_tries = 0;
        self.pending_pick_zone = -1;
        self.partner_seen_at = 0;
        self.invite_tries = 0;
        self.set_sub(TradeSub::FindOrJoinZone, "Lag khu -> đổi khu khác".into(), now_ms);
    }
}
