use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::bot::combat::{should_pick_ground_item, step_tdlt_blink};
use crate::bot::mob_watchdog::step_combat_move_bfs;
use crate::bot::profile::TrainProfile;
use crate::bot::stats::TrainStatsTracker;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::world::shared::SharedWorld;

pub const MELEE_PICK_RANGE_PX: i16 = 36;
pub const MAX_ATTEMPTS_PER_ITEM: u8 = 3;
pub const MAX_RARE_MOVE_ATTEMPTS: u8 = 4;
pub const MAX_RARE_CHASE_MS: i64 = 2500;
pub const ITEM_BLACKLIST_MS: i64 = 15_000;
pub const PICK_COOLDOWN_MS: i64 = 380;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LootStepKind {
    None,
    MovedToItem,
    Picked,
}

/// Bộ nhặt đồ hợp nhất (SSOT) khớp 1-1 với C# `UpSmProLootPicker`:
/// - Tầm nhặt trực tiếp <= 36px (khớp `GameScr.cs:4328`).
/// - Tách 2 tick: Tick 1 áp sát/blink tới đúng `(it.x, it.y)` không `snap_floor` -> Tick 2 gửi `pick_item`.
/// - Chỉ phát `loot_rare` ĐÚNG 1 LẦN sau khi server xác nhận `item_map_id` đã biến mất khỏi mặt đất.
/// - Blacklist 15s sau 4 lần thử hụt cùng `item_map_id`.
#[derive(Default)]
pub struct LootPicker {
    pick_attempts: HashMap<i16, u8>,
    move_attempts: HashMap<i16, u8>,
    rare_chase_start_ms: HashMap<i16, i64>,
    blacklist_until_ms: HashMap<i16, i64>,
    reported_rare_ids: HashSet<i16>,
    counted_gem_ids: HashSet<i16>,
    last_pick_sent_ms: i64,
    pending_rare: Option<(i16, String, i64)>,
}

impl LootPicker {
    pub fn reset_for_map_change(&mut self) {
        self.pick_attempts.clear();
        self.move_attempts.clear();
        self.rare_chase_start_ms.clear();
        self.blacklist_until_ms.clear();
        self.reported_rare_ids.clear();
        self.counted_gem_ids.clear();
        self.last_pick_sent_ms = 0;
        self.pending_rare = None;
    }

    pub fn is_blacklisted(&mut self, item_map_id: i16, now_ms: i64) -> bool {
        if let Some(&until) = self.blacklist_until_ms.get(&item_map_id) {
            if now_ms >= until {
                self.blacklist_until_ms.remove(&item_map_id);
                self.pick_attempts.remove(&item_map_id);
                self.move_attempts.remove(&item_map_id);
                self.rare_chase_start_ms.remove(&item_map_id);
                return false;
            }
            return true;
        }
        false
    }

    pub fn decide_action_for_item(
        dx: i16,
        dy: i16,
        is_rare: bool,
        tdlt_active: bool,
        _prev_attempts: u8,
    ) -> LootStepKind {
        if dx <= MELEE_PICK_RANGE_PX && dy <= MELEE_PICK_RANGE_PX {
            return LootStepKind::Picked;
        }
        if is_rare {
            return LootStepKind::MovedToItem;
        }
        // Không TĐLT (farm chay): đồ thường ngoài tầm <= 36px thì bỏ qua, cấm gửi pickItem xa bị server từ chối gây giật!
        if !tdlt_active {
            return LootStepKind::None;
        }
        // Có TĐLT: hút đồ thường tại chỗ chuẩn auto-up-sm-pro, KHÔNG ngắt combat chạy đi nhặt!
        LootStepKind::Picked
    }

    fn try_confirm_pending_rare(&mut self, st: &SessionState, now_ms: i64) -> Option<String> {
        let (id, name, sent_ms) = self.pending_rare.clone()?;
        let still_on_ground = st.items.iter().any(|it| it.item_map_id == id);
        if !still_on_ground {
            self.pending_rare = None;
            if self.reported_rare_ids.insert(id) {
                return Some(name);
            }
            return None;
        }
        if now_ms - sent_ms >= 5_000 {
            self.pending_rare = None;
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    pub fn try_step(
        &mut self,
        st: &mut SessionState,
        p: &TrainProfile,
        world: &Arc<SharedWorld>,
        stats: &mut TrainStatsTracker,
        last_move_ms: &mut i64,
        tdlt_active: bool,
        has_mob_in_range: bool,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> (LootStepKind, Option<String>) {
        let mut confirmed_rare = None;
        if let Some(nm) = self.try_confirm_pending_rare(st, now_ms) {
            stats.loot_skh += 1;
            confirmed_rare = Some(nm);
        }

        if st.items.is_empty() {
            return (LootStepKind::None, confirmed_rare);
        }
        // Chuẩn auto-up-sm-pro: giãn nhịp quét 380ms ở nhánh thường (chỉ vượt nhịp nếu đang đuổi đồ hiếm)
        if self.last_pick_sent_ms > 0
            && now_ms - self.last_pick_sent_ms < PICK_COOLDOWN_MS
            && self.rare_chase_start_ms.is_empty()
        {
            return (LootStepKind::None, confirmed_rare);
        }

        let free_slots = st.free_bag_slots();
        let reserve_slots = p.nrb_min_free_bag_slots.max(1);
        let normal_max_dist = if tdlt_active {
            if has_mob_in_range { 180 } else { 10_000 }
        } else {
            MELEE_PICK_RANGE_PX as i32
        };
        let rare_max_dist = 10_000i32;

        // (item_map_id, x, y, dist, is_rare, is_gem, name)
        let mut best: Option<(i16, i16, i16, i32, bool, bool, String)> = None;
        let items_snap = st.items.clone();
        for it in &items_snap {
            if it.player_id != -1 && it.player_id != st.char_id {
                continue;
            }
            if self.is_blacklisted(it.item_map_id, now_ms) {
                continue;
            }
            let itype = world.item_type(it.template_id);
            let (want, is_rare, is_gem, consumes_slot) = should_pick_ground_item(it.template_id, itype, p);
            if !want {
                continue;
            }
            if consumes_slot && (free_slots == 0 || (free_slots <= reserve_slots && !is_rare)) {
                continue;
            }
            if !is_rare && !tdlt_active
                && ((st.cx - it.x).abs() > MELEE_PICK_RANGE_PX || (st.cy - it.y).abs() > MELEE_PICK_RANGE_PX)
            {
                continue;
            }
            let dist = (st.cx - it.x).abs() as i32 + (st.cy - it.y).abs() as i32;
            let limit = if is_rare {
                rare_max_dist
            } else if is_gem && tdlt_active {
                10_000
            } else {
                normal_max_dist
            };
            if !is_rare && !tdlt_active {
                // Đã khóa chuẩn <= 36px theo trục X/Y bên trên (chống từ chối xa khi farm chay)
            } else if dist > limit {
                continue;
            }
            let replace = match &best {
                None => true,
                Some((_, _, _, bd, br, _, _)) => (is_rare && !*br) || (is_rare == *br && dist < *bd),
            };
            if replace {
                let nm = world.item_name(it.template_id);
                best = Some((it.item_map_id, it.x, it.y, dist, is_rare, is_gem, nm));
            }
        }

        let Some((imid, ix, iy, _best_dist, is_rare, is_gem, nm)) = best else {
            return (LootStepKind::None, confirmed_rare);
        };

        let dx = (st.cx - ix).abs();
        let dy = (st.cy - iy).abs();
        let prev_attempts = self.pick_attempts.get(&imid).copied().unwrap_or(0);
        let decision = Self::decide_action_for_item(dx, dy, is_rare, tdlt_active, prev_attempts);
        if decision == LootStepKind::None {
            return (LootStepKind::None, confirmed_rare);
        }

        if decision == LootStepKind::MovedToItem {
            // Chỉ áp sát cho đồ HIẾM với cận trên cứng (2.5s / 4 nhịp) — tuyệt đối không bao giờ treo ở "Áp sát nhặt đồ"!
            let start_ms = *self.rare_chase_start_ms.entry(imid).or_insert(now_ms);
            let cur_mv = self.move_attempts.get(&imid).copied().unwrap_or(0);
            if cur_mv >= MAX_RARE_MOVE_ATTEMPTS || now_ms - start_ms >= MAX_RARE_CHASE_MS {
                self.blacklist_until_ms.insert(imid, now_ms + ITEM_BLACKLIST_MS);
                self.rare_chase_start_ms.remove(&imid);
                return (LootStepKind::None, confirmed_rare);
            }
            let snap = !crate::world::shared::is_air_map(st.map_id) && cur_mv < 2;
            let moved = if tdlt_active {
                step_tdlt_blink(st, last_move_ms, ix, iy, snap, now_ms, out_pkts)
            } else {
                step_combat_move_bfs(st, last_move_ms, ix, iy, snap, now_ms, out_pkts)
            };
            if moved {
                self.move_attempts.insert(imid, cur_mv.saturating_add(1));
                return (LootStepKind::MovedToItem, confirmed_rare);
            }
            return (LootStepKind::None, confirmed_rare);
        }

        if self.last_pick_sent_ms > 0 && now_ms - self.last_pick_sent_ms < PICK_COOLDOWN_MS {
            return (LootStepKind::None, confirmed_rare);
        }

        self.last_pick_sent_ms = now_ms;
        self.rare_chase_start_ms.remove(&imid);
        let next_tries = prev_attempts.saturating_add(1);
        self.pick_attempts.insert(imid, next_tries);
        if next_tries >= MAX_ATTEMPTS_PER_ITEM {
            self.blacklist_until_ms.insert(imid, now_ms + ITEM_BLACKLIST_MS);
        }
        out_pkts.push(tx::pick_item(imid));
        if is_gem && self.counted_gem_ids.insert(imid) {
            stats.loot_gems += 1;
        }
        if is_rare && !self.reported_rare_ids.contains(&imid) {
            let label = if nm.is_empty() { format!("Item #{}", imid) } else { nm };
            self.pending_rare = Some((imid, label, now_ms));
        }
        (LootStepKind::Picked, confirmed_rare)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ItemMapState;
    use std::path::Path;

    #[test]
    fn rare_drop_moves_then_picks_in_two_ticks_and_reports_once_after_disappearing() {
        let world = SharedWorld::load(Path::new("."));
        let p = TrainProfile::default();
        let mut stats = TrainStatsTracker::default();
        let mut picker = LootPicker::default();
        let mut last_move = 0i64;
        let mut st = SessionState::default();
        st.char_id = 10;
        st.cx = 100;
        st.cy = 336;
        st.bag = vec![None; 20];
        st.items.push(ItemMapState {
            item_map_id: 77,
            template_id: 1958, // Túi NRB (rare)
            player_id: 10,
            x: 520,
            y: 260, // đồ rớt bậc cao != floor
        });

        // Tick 1: ngoài tầm 36px -> chỉ blink/move tới (520, 260), KHÔNG gửi pick_item cùng tick và KHÔNG spam loot_rare!
        let mut out = Vec::new();
        let (k1, r1) = picker.try_step(&mut st, &p, &world, &mut stats, &mut last_move, true, false, 1000, &mut out);
        assert_eq!(k1, LootStepKind::MovedToItem);
        assert!(r1.is_none());
        assert_eq!((st.cx, st.cy), (520, 260));
        assert!(out.iter().all(|pkt| pkt.cmd != -20), "must not send pick_item on same tick as char_move");

        // Tick 2: đã sát <= 36px -> gửi pick_item(77), vẫn CHƯA phát loot_rare trước khi server xác nhận
        out.clear();
        let (k2, r2) = picker.try_step(&mut st, &p, &world, &mut stats, &mut last_move, true, false, 1100, &mut out);
        assert_eq!(k2, LootStepKind::Picked);
        assert!(r2.is_none());
        assert!(out.iter().any(|pkt| pkt.cmd == -20));

        // Nếu server từ chối nhặt (item vẫn nằm đất) -> không bao giờ phát loot_rare ảo và sau 4 lần sẽ blacklist 15s!
        for step in 0..4 {
            out.clear();
            let (_, rx) = picker.try_step(&mut st, &p, &world, &mut stats, &mut last_move, true, false, 1500 + step * 400, &mut out);
            assert!(rx.is_none());
        }
        assert!(picker.is_blacklisted(77, 3500));

        // Reset & mô phỏng server xác nhận nhặt thành công (item biến mất khỏi st.items) -> phát loot_rare ĐÚNG 1 LẦN!
        picker.reset_for_map_change();
        out.clear();
        let (k3, r3) = picker.try_step(&mut st, &p, &world, &mut stats, &mut last_move, true, false, 5000, &mut out);
        assert_eq!(k3, LootStepKind::Picked);
        assert!(r3.is_none());
        st.items.clear();
        out.clear();
        let (_, r4) = picker.try_step(&mut st, &p, &world, &mut stats, &mut last_move, true, false, 5100, &mut out);
        assert!(r4.is_some());
        let (_, r5) = picker.try_step(&mut st, &p, &world, &mut stats, &mut last_move, true, false, 5500, &mut out);
        assert!(r5.is_none(), "must emit loot_rare at most once per item_map_id");
    }

    #[test]
    fn non_tdlt_normal_loot_requires_melee_36px_and_skips_far_items() {
        assert_eq!(LootPicker::decide_action_for_item(60, 0, false, false, 0), LootStepKind::None);
        assert_eq!(LootPicker::decide_action_for_item(36, 36, false, false, 0), LootStepKind::Picked);
        assert_eq!(LootPicker::decide_action_for_item(120, 0, true, false, 0), LootStepKind::MovedToItem);
        assert_eq!(LootPicker::decide_action_for_item(60, 0, false, true, 0), LootStepKind::Picked);
    }
}
