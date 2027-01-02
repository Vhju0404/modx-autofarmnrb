use std::sync::Arc;

use crate::bot::combat::{
    compute_cluster_stand_x, effective_skill_range, fire_fast_attack, is_fly_mob, mob_anchor,
    pick_attack_skill, select_combat_target, step_move_bounded, step_tdlt_blink,
};
use crate::bot::fsm::BotFsm;
use crate::bot::mob_watchdog::{step_combat_move_bfs_ex, MobWatchdog};
use crate::bot::tuner::ShotOutcome;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::world::shared::{is_air_map, is_offline_map, SharedWorld};

pub const FLY_BESIDE_PX: i16 = 20;
pub const FLY_MELEE_RANGE_Y: i16 = 20;
pub const HOVER_KEEP_MS: i64 = 2500;
pub const HOVER_KEEP_PX: i16 = 4;
pub const MOB_MISS_BLACKLIST_MS: i64 = 3_500;
pub const MAX_SAME_MOB_MISSES: u8 = 3;

#[derive(Default, Clone, Copy)]
pub struct AirHoverState {
    pub last_x: i16,
    pub last_y: i16,
    pub last_move_ms: i64,
    pub dir: i16,
}

/// Đứng cạnh quái bay ±20px thay vì đè dx=0 lên tâm quái; flip_side=true đổi phía khi cần resync để gửi delta khác 0.
pub fn compute_flying_stand_x(cur_x: i16, anchor_x: i16, map_width: i16, flip_side: bool) -> i16 {
    let max_w = if map_width > 48 { map_width - 24 } else { 2000 };
    let mut side: i16 = if cur_x > anchor_x { 1 } else { -1 };
    if flip_side {
        side = -side;
    }
    let mut cand = anchor_x.saturating_add(side * FLY_BESIDE_PX);
    if cand < 24 || cand > max_w {
        cand = anchor_x.saturating_sub(side * FLY_BESIDE_PX);
    }
    cand.clamp(24, max_w)
}

/// Quái bay cần căn ngang trục Y <= 20px, tránh đứng dưới sàn đấm gió.
pub fn compute_effective_vertical_range(base_range_y: i16, is_fly: bool) -> i16 {
    if is_fly { base_range_y.min(FLY_MELEE_RANGE_Y) } else { base_range_y }
}

/// Quái đất luôn bám sàn gần nhất (<=48px), quái bay giữ đúng target_y.
pub fn compute_combat_stand_y(target_y: i16, floor_y: i16, is_fly: bool) -> i16 {
    if is_fly {
        return target_y;
    }
    if floor_y > 0 && (floor_y - target_y).abs() <= 48 {
        floor_y
    } else {
        target_y
    }
}

/// Riêng quái bay khi đang TĐLT Đứng im: hễ hụt 1 phát là nhả đứng im + bám lại tọa độ sống ngay.
pub fn should_resync_flying_on_miss(is_fly: bool, same_mob: bool, miss_count: u8) -> bool {
    is_fly && same_mob && miss_count >= 1
}

/// Nhích ±4px mỗi 2.5s khi lơ lửng trên không để server TeaMobi không bắn RESET_POINT kéo tụt xuống đất.
pub fn should_hover_keep_nudge(
    airborne: bool,
    cx: i16,
    cy: i16,
    last_x: i16,
    last_y: i16,
    last_air_move_ms: i64,
    now_ms: i64,
) -> bool {
    airborne && last_air_move_ms > 0 && cx == last_x && cy == last_y && now_ms - last_air_move_ms >= HOVER_KEEP_MS
}

pub fn step_air_hover_keep(
    st: &mut SessionState,
    hover: &mut AirHoverState,
    now_ms: i64,
    out_pkts: &mut Vec<Packet>,
) {
    let airborne = !is_air_map(st.map_id)
        && st.map_grid.as_ref().map(|g| {
            g.tile_type_at_pixel(&st.tile_types, st.cx, st.cy) == 0
                && st.cy < g.find_floor_y(&st.tile_types, st.cx, st.cy) - 12
        }).unwrap_or(false);
    if !airborne || st.cx != hover.last_x || st.cy != hover.last_y || hover.last_move_ms <= 0 {
        hover.last_x = st.cx;
        hover.last_y = st.cy;
        hover.last_move_ms = if airborne { now_ms } else { 0 };
        return;
    }
    if should_hover_keep_nudge(true, st.cx, st.cy, hover.last_x, hover.last_y, hover.last_move_ms, now_ms) {
        if hover.dir == 0 {
            hover.dir = HOVER_KEEP_PX;
        }
        let max_w = st.map_grid.as_ref().map(|g| (g.pxw() - 24).max(24)).unwrap_or(2000);
        let mut nx = (st.cx + hover.dir).clamp(24, max_w);
        if nx == st.cx {
            nx = (st.cx - hover.dir).clamp(24, max_w);
        }
        hover.dir = -hover.dir;
        st.cdir = if nx >= st.cx { 1 } else { -1 };
        st.cx = nx;
        st.cx_send = nx;
        st.cy_send = st.cy;
        hover.last_x = nx;
        hover.last_y = st.cy;
        hover.last_move_ms = now_ms;
        out_pkts.push(tx::char_move(true, nx, Some(st.cy)));
    }
}

impl BotFsm {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn step_combat_smart(
        &mut self,
        st: &mut SessionState,
        world: &Arc<SharedWorld>,
        mobs_snap: &[crate::state::MobState],
        ref_skill: Option<&crate::world::shared::SkillMeta>,
        tdlt_active: bool,
        picked_loot: bool,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) {
        let is_auto = self.profile.attack_pace_mode.eq_ignore_ascii_case("auto");
        let in_warmup = now_ms - st.map_entered_ms < 2000;
        let recent_rp = st.last_reset_point_ms > 0 && now_ms - st.last_reset_point_ms < 1500;
        let synced = self.pacer.sync_confirmations(
            now_ms,
            st.hit_confirm_count,
            st.last_hit_confirm_ms,
            &st.mobs,
            is_auto,
            in_warmup || recent_rp,
        );
        for oc in synced {
            match oc {
                ShotOutcome::Confirmed => {
                    self.same_mob_miss_count = 0;
                    self.consecutive_zero_hit_mobs = 0;
                }
                ShotOutcome::Unack => {
                    if self.last_target_mob_id.is_some() {
                        self.same_mob_miss_count = self.same_mob_miss_count.saturating_add(1);
                    }
                }
                ShotOutcome::Corpse => {}
            }
        }

        // Gỡ blacklist tức thì ở 0ms ngay khi server báo quái hồi sinh (cmd=-13)
        for mid in st.respawned_mob_ids.drain(..) {
            self.mob_watchdog.unblacklist(mid);
        }

        // Cầu dao chống vòng lặp "dịch qua lại rồi tự out/log lại" khi 3 quái liên tiếp 0 dame
        if self.combat_backoff_until_ms > 0 && now_ms < self.combat_backoff_until_ms {
            step_air_hover_keep(st, &mut self.air_hover, now_ms, out_pkts);
            self.set_status("CombatBackoff", "Tạm nghỉ chống kẹt (0 dame)");
            return;
        }

        if mobs_snap.is_empty() {
            let _ = self.pacer.clear_pending_preserve_confirmed(st.last_hit_confirm_ms);
            self.same_mob_miss_count = 0;
            step_air_hover_keep(st, &mut self.air_hover, now_ms, out_pkts);
            if self.wait_mob_since_ms == 0 {
                self.wait_mob_since_ms = now_ms;
            }
            if self.profile.switch_zone_when_empty {
                let (acted, switched, lbl) = self.kilis_zone.try_step_empty_zone_switch(
                    st,
                    &self.profile,
                    world,
                    &mut self.boss_radar,
                    self.goback.resolve_target_zone(&self.profile),
                    picked_loot,
                    self.last_map_load_ms,
                    now_ms,
                    out_pkts,
                );
                if acted {
                    if switched {
                        self.last_zone_switch_ms = now_ms;
                        self.pacer.clear_pending();
                    }
                    self.set_status("EmptyZone", lbl);
                    return;
                }
                if !lbl.is_empty() {
                    self.set_status("WaitMob", lbl);
                    return;
                }
            }
            if !is_offline_map(st.map_id)
                && self.profile.avoid_crowded
                && !self.profile.lock_zone
                && self.goback.resolve_target_zone(&self.profile) < 0
                && now_ms - self.wait_mob_since_ms >= 14_000
                && (self.last_zone_switch_ms == 0 || now_ms - self.last_zone_switch_ms >= 10_500)
            {
                self.wait_mob_since_ms = now_ms;
                self.request_switch_zone(None, &[], st, now_ms, out_pkts);
                return;
            }
            self.set_status("WaitMob", "Đợi quái hồi sinh");
            if self.profile.anti_afk_mode != "off" && now_ms - self.last_anti_afk_ms >= 45_000 {
                self.last_anti_afk_ms = now_ms;
                let nx = (st.cx + if st.cx > 100 { -18 } else { 18 }).max(24);
                step_move_bounded(st, &mut self.last_move_ms, nx, st.cy, 48, true, now_ms, out_pkts);
            }
            return;
        }
        self.wait_mob_since_ms = 0;

        let skill = pick_attack_skill(st, &self.profile, world, &self.pacer, now_ms);
        let (rx, ry) = skill
            .as_ref()
            .or(ref_skill)
            .map(effective_skill_range)
            .unwrap_or((48, 48));

        let use_tdlt_mode = self.profile.train_mode == "tdlt" && tdlt_active;
        let tdlt_blink = use_tdlt_mode && self.profile.tele_to_mob_tdlt;
        let tdlt_stand_still_cfg = use_tdlt_mode && !self.profile.tele_to_mob_tdlt;
        let (base_pick_rx, base_pick_ry) = if tdlt_blink {
            ((rx - 52).clamp(36, 50), (ry - 24).clamp(36, 50))
        } else {
            (rx, ry)
        };

        let mob_refs: Vec<&_> = mobs_snap.iter().collect();
        let Some((primary, attack_pool, ks_active)) = select_combat_target(
            st,
            &mob_refs,
            base_pick_rx,
            base_pick_ry,
            tdlt_blink,
            self.profile.ks_skip_hp_pct,
            now_ms,
        ) else {
            return;
        };

        let (anchor_x, anchor_y) = mob_anchor(primary);
        let live_x = if primary.x > 0 { primary.x } else { anchor_x };
        let live_y = if primary.y > 0 { primary.y } else { anchor_y };
        let same_mob = self.last_target_mob_id == Some(primary.mob_id);
        if !same_mob {
            self.move_mob_stuck_ticks = 0;
        }
        if !same_mob || (st.last_hit_confirm_ms >= self.last_attack_ms && self.last_attack_ms > 0) {
            self.same_mob_miss_count = 0;
        }
        let dist_anchor_x = (st.cx - anchor_x).abs();
        let dist_anchor_y = (st.cy - anchor_y).abs();
        let is_fly = is_fly_mob(primary, world);
        let eff_ry = compute_effective_vertical_range(ry, is_fly);
        let pick_rx = if is_fly { rx.min(32) } else { base_pick_rx };
        let pick_ry = if is_fly { eff_ry } else { base_pick_ry };

        let need_fly_resync = should_resync_flying_on_miss(is_fly, same_mob, self.same_mob_miss_count);
        let force_snap_center = (tdlt_blink || !tdlt_stand_still_cfg || need_fly_resync)
            && same_mob
            && self.same_mob_miss_count >= 1
            && (is_fly || (st.cx - live_x).abs() > 24 || (st.cy - live_y).abs() > 24);
        let release_stand_still = tdlt_stand_still_cfg
            && ((is_fly && (dist_anchor_x > rx || dist_anchor_y > eff_ry))
                || need_fly_resync
                || (same_mob
                    && self.same_mob_miss_count >= 2
                    && (dist_anchor_x > rx || dist_anchor_y > eff_ry)));
        let tdlt_stand_still = tdlt_stand_still_cfg && !release_stand_still;

        if same_mob && self.same_mob_miss_count >= MAX_SAME_MOB_MISSES {
            self.mob_watchdog.blacklist_for(primary.mob_id, now_ms, MOB_MISS_BLACKLIST_MS);
            self.consecutive_zero_hit_mobs = self.consecutive_zero_hit_mobs.saturating_add(1);
            self.same_mob_miss_count = 0;
            self.move_mob_stuck_ticks = 0;
            self.last_target_mob_id = None;
            if self.consecutive_zero_hit_mobs >= 3 {
                self.combat_backoff_until_ms = now_ms + 3_500;
                self.consecutive_zero_hit_mobs = 0;
                self.mob_watchdog.reset();
                self.pacer.on_zero_hit_breaker(now_ms);
                if !self.profile.lock_zone
                    && !is_offline_map(st.map_id)
                    && (self.last_zone_switch_ms == 0 || now_ms - self.last_zone_switch_ms >= 12_000)
                {
                    self.request_switch_zone(None, &[], st, now_ms, out_pkts);
                }
                self.set_status("CombatBackoff", "Tạm nghỉ 3.5s (0 dame 3 quái liên tiếp)");
                return;
            }
            return;
        }

        if !tdlt_stand_still {
            if force_snap_center || dist_anchor_x > pick_rx || dist_anchor_y > pick_ry {
                if picked_loot {
                    return;
                }
                let target_x = if force_snap_center { live_x } else { anchor_x };
                let target_y = if force_snap_center { live_y } else { anchor_y };
                let map_w = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(2000);
                let stand_x = if is_fly && force_snap_center {
                    compute_flying_stand_x(st.cx, target_x, map_w, true)
                } else if tdlt_blink || release_stand_still || is_fly || st.has_other_rival_unit() {
                    target_x
                } else {
                    compute_cluster_stand_x(primary, &mob_refs, rx)
                };
                let floor_y = st
                    .map_grid
                    .as_ref()
                    .map(|g| g.find_floor_y(&st.tile_types, stand_x, target_y))
                    .unwrap_or(target_y);
                let stand_y = compute_combat_stand_y(target_y, floor_y, is_fly);
                let snap_floor = !is_fly && stand_y == floor_y && self.move_mob_stuck_ticks < 2;
                let moved = if tdlt_blink || release_stand_still {
                    step_tdlt_blink(st, &mut self.last_move_ms, stand_x, stand_y, snap_floor, now_ms, out_pkts)
                } else {
                    // Luật 17: Up Chay đi bước an toàn <=96px mỗi 160ms, cấm bay 108px/95ms!
                    step_combat_move_bfs_ex(st, &mut self.last_move_ms, stand_x, stand_y, 96, 160, snap_floor, now_ms, out_pkts)
                };
                if !moved || (st.cx - target_x).abs() > rx || (st.cy - target_y).abs() > eff_ry {
                    self.move_mob_stuck_ticks = self.move_mob_stuck_ticks.saturating_add(1);
                    if self.move_mob_stuck_ticks >= MobWatchdog::MAX_MOVE_STUCK_TICKS {
                        self.mob_watchdog.blacklist_for(primary.mob_id, now_ms, MOB_MISS_BLACKLIST_MS);
                        self.move_mob_stuck_ticks = 0;
                    }
                    let _ = self.pacer.clear_pending_preserve_confirmed(st.last_hit_confirm_ms);
                    self.set_status("MoveMob", if tdlt_blink { "Blink tàn sát" } else { "Lướt tới cụm quái" });
                    return;
                }
                self.move_mob_stuck_ticks = 0;
                // Luật 17: Up Chay tách riêng bước đi và gói đánh sang 2 tick riêng biệt
                if !use_tdlt_mode {
                    self.set_status("MoveMob", "Áp sát quái");
                    return;
                }
            }
        }

        step_air_hover_keep(st, &mut self.air_hover, now_ms, out_pkts);

        let Some(skill) = skill else {
            if now_ms - self.last_attack_ms >= 1800 {
                self.set_status("Cooldown", "Hồi chiêu");
            }
            return;
        };

        let will_switch = st.selected_skill_tpl != skill.template_id as i16;
        if !use_tdlt_mode && self.last_skill_switch_ms > 0 && now_ms - self.last_skill_switch_ms < 120 {
            return;
        }
        // Luật 17: Up Chay đổi chiêu chờ đủ sàn server (>=415ms); TĐLT giữ xen chiêu nhanh 180ms!
        let min_gap = if !use_tdlt_mode {
            if will_switch && st.selected_skill_tpl >= 0 {
                self.pacer.dynamic_floor_ms.max(415)
            } else {
                220
            }
        } else if is_auto || self.profile.attack_pace_mode.eq_ignore_ascii_case("turbo") {
            180
        } else {
            240
        };
        if self.last_attack_ms > 0 && now_ms - self.last_attack_ms < min_gap {
            return;
        }

        // Luật 17: Up Chay tách select_skill sang tick riêng trước cmd 54
        if will_switch && !use_tdlt_mode {
            st.selected_skill_tpl = skill.template_id as i16;
            self.last_skill_switch_ms = now_ms;
            out_pkts.push(tx::select_skill(skill.template_id as i16));
            return;
        }

        let eff_cd = self.pacer.compute_cooldown_ms(skill.template_id, skill.cooldown_ms, &self.profile.attack_pace_mode);
        let stuck_same_mob = same_mob && self.same_mob_miss_count >= 2;
        fire_fast_attack(st, &skill, primary, &attack_pool, use_tdlt_mode, tdlt_stand_still, now_ms, out_pkts);
        let _ = self.pacer.record_attack_queued(
            now_ms,
            skill.cooldown_ms,
            eff_cd,
            st.last_attack_mob_ids.clone(),
            &st.mobs,
            is_auto,
            in_warmup || recent_rp || stuck_same_mob,
        );
        if !same_mob {
            self.same_mob_miss_count = 0;
        }
        self.last_target_mob_id = Some(primary.mob_id);
        self.last_attack_ms = now_ms;
        let tag = if tdlt_blink { "TĐLT Tàn sát" } else if use_tdlt_mode { "TĐLT Đứng im" } else { "Up Chay" };
        let ks_tag = if ks_active { format!(" · KS<{}%", self.profile.ks_skip_hp_pct) } else { String::new() };
        self.set_status("TrainCombat", format!("{}{} · {} ({}ms)", tag, ks_tag, skill.name, eff_cd));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flying_stand_and_hover_keep_behave_cleanly() {
        assert_eq!(compute_effective_vertical_range(80, true), FLY_MELEE_RANGE_Y);
        assert_eq!(compute_effective_vertical_range(80, false), 80);
        assert_eq!(compute_combat_stand_y(200, 336, true), 200);
        assert_eq!(compute_combat_stand_y(310, 336, false), 336);
        assert_eq!(compute_flying_stand_x(300, 280, 1200, false), 300);
        assert_eq!(compute_flying_stand_x(300, 280, 1200, true), 260);
        assert!(!should_hover_keep_nudge(true, 100, 200, 100, 200, 1000, 3000));
        assert!(should_hover_keep_nudge(true, 100, 200, 100, 200, 1000, 3600));
        assert!(should_resync_flying_on_miss(true, true, 1));
        assert!(!should_resync_flying_on_miss(false, true, 1));
        assert!(!should_resync_flying_on_miss(true, true, 0));
    }
}
