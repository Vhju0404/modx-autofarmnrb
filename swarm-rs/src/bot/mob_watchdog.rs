use std::collections::HashMap;

use crate::proto::codec::Packet;
use crate::state::{MobState, SessionState};
use crate::world::nav_move::teleport_to_capped;

/// Giám sát quái kẹt / không tiếp cận được khi farm chay (không TĐLT) hoặc địa hình bậc đá:
/// Khớp 1-1 với C# `UpSmProMobWatchdog`.
#[derive(Default)]
pub struct MobWatchdog {
    blocked_until_ms: HashMap<u8, i64>,
}

impl MobWatchdog {
    pub const MAX_MOVE_STUCK_TICKS: u8 = 14;
    pub const MAX_MISSES: u8 = 6;
    pub const BLACKLIST_MS: i64 = 12_000;

    pub fn reset(&mut self) {
        self.blocked_until_ms.clear();
    }

    pub fn blacklist(&mut self, mob_id: u8, now_ms: i64) {
        self.blacklist_for(mob_id, now_ms, Self::BLACKLIST_MS);
    }

    pub fn blacklist_for(&mut self, mob_id: u8, now_ms: i64, ttl_ms: i64) {
        self.blocked_until_ms.insert(mob_id, now_ms + ttl_ms);
    }

    pub fn unblacklist(&mut self, mob_id: u8) {
        self.blocked_until_ms.remove(&mob_id);
    }

    pub fn is_blocked(&mut self, mob_id: u8, now_ms: i64) -> bool {
        if let Some(&until) = self.blocked_until_ms.get(&mob_id) {
            if now_ms >= until {
                self.blocked_until_ms.remove(&mob_id);
                return false;
            }
            return true;
        }
        false
    }

    pub fn filter_reachable(&mut self, mobs: Vec<MobState>, now_ms: i64) -> Vec<MobState> {
        if self.blocked_until_ms.is_empty() || mobs.is_empty() {
            return mobs;
        }
        let filtered: Vec<MobState> = mobs
            .iter()
            .filter(|m| !self.is_blocked(m.mob_id, now_ms))
            .cloned()
            .collect();
        if filtered.is_empty() {
            mobs
        } else {
            filtered
        }
    }
}

/// Di chuyển áp sát quái / tọa độ bằng BFS TileGrid khi farm chay (không TĐLT):
/// Không cắt xuyên tường/bậc đá gây `RESET_POINT` và tự giảm bước `<= 48px` khi server vừa báo `RESET_POINT`.
pub fn step_combat_move_bfs_ex(
    st: &mut SessionState,
    last_move_ms: &mut i64,
    dst_x: i16,
    dst_y: i16,
    max_hop: i16,
    min_gap_ms: i64,
    snap_floor: bool,
    now_ms: i64,
    out_pkts: &mut Vec<Packet>,
) -> bool {
    if *last_move_ms > 0 && now_ms - *last_move_ms < min_gap_ms {
        return false;
    }
    *last_move_ms = now_ms;
    let hop = if st.reset_point_count >= 2 { max_hop.min(48) } else { max_hop };
    teleport_to_capped(st, dst_x, dst_y, snap_floor, hop, out_pkts)
}

pub fn step_combat_move_bfs(
    st: &mut SessionState,
    last_move_ms: &mut i64,
    dst_x: i16,
    dst_y: i16,
    snap_floor: bool,
    now_ms: i64,
    out_pkts: &mut Vec<Packet>,
) -> bool {
    step_combat_move_bfs_ex(st, last_move_ms, dst_x, dst_y, 96, 95, snap_floor, now_ms, out_pkts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::nav_move::fast_nav_move_to;

    fn mk_mob(id: u8) -> MobState {
        MobState {
            mob_id: id,
            template_id: 1,
            hp: 1000,
            max_hp: 1000,
            x: 300,
            y: 360,
            x_first: 300,
            y_first: 360,
            status: 5,
            level_boss: 0,
            is_boss: false,
            is_die: false,
        }
    }

    #[test]
    fn watchdog_blacklists_stuck_mob_temporarily_and_never_deadlocks_all() {
        let mut wd = MobWatchdog::default();
        wd.blacklist(1, 1000);
        assert!(wd.is_blocked(1, 5000));
        let rem = wd.filter_reachable(vec![mk_mob(1), mk_mob(2)], 5000);
        assert_eq!(rem.len(), 1);
        assert_eq!(rem[0].mob_id, 2);

        // Nếu mọi quái đều bị blacklist -> fallback giữ nguyên list để không đứng im
        wd.blacklist(2, 1000);
        let fallback = wd.filter_reachable(vec![mk_mob(1), mk_mob(2)], 5000);
        assert_eq!(fallback.len(), 2);

        // Hết 12s -> tự mở lại
        assert!(!wd.is_blocked(1, 13_000));
    }

    #[test]
    fn non_tdlt_fast_nav_and_combat_bfs_never_full_map_jump() {
        let mut st = SessionState::default();
        st.cx = 100;
        st.cy = 360;
        let mut out = Vec::new();
        let arrived = fast_nav_move_to(&mut st, 900, 360, false, 116, 5000, &mut out);
        assert!(!arrived);
        assert!((st.cx - 100).abs() <= 96, "non-TDLT fast_nav_move_to must cap hop <= 96px, got cx={}", st.cx);
        assert_eq!(out.len(), 1);

        let mut last_ms = 0i64;
        st.reset_point_count = 2;
        out.clear();
        let _ = step_combat_move_bfs(&mut st, &mut last_ms, 900, 360, false, 6000, &mut out);
        assert!((st.cx - 196).abs() <= 48, "after RESET_POINT must cap hop <= 48px");
    }
}
