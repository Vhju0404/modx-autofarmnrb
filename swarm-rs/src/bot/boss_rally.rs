use std::sync::Arc;

use crate::bot::boss_radar::is_hostile_boss_char;
use crate::bot::combat::{
    effective_skill_range, is_skill_ready_with_pacer, pick_attack_skill, pick_range_reference_skill,
    step_move_bounded, step_tdlt_blink, SUPPORT_SKILL_IDS,
};
use crate::bot::combo::ComboRunner;
use crate::bot::fsm_trade::OutboundEvent;
use crate::bot::profile::TrainProfile;
use crate::bot::tuner::AutoPacer;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::{OtherCharState, SessionState};
use crate::world::shared::{is_offline_map, SharedWorld, SkillMeta};
use crate::world::xmap::Navigator;

pub const ZONE_POPULATE_GRACE_MS: i64 = 2_500;
pub const NO_BOSS_CONFIRM_MS: i64 = 3_500;
pub const CLEARED_EMIT_COOLDOWN_MS: i64 = 4_000;
pub const ZONE_FULL_YIELD_MS: i64 = 12_000;

/// Bộ đánh Boss hội đồng cùng map (P1.5), khớp 1-1 với C# `UpSmProBossRally`:
/// - Nhận lệnh `boss_rally` từ Go -> nhảy về đúng `(map_id, zone_id)` -> đấm Boss (`tx::attack_char`, cmd -60).
/// - Khi đứng đúng khu >= 2.5s và không còn Boss sống liên tục >= 3.5s -> gửi sự kiện `boss_cleared`.
#[derive(Default)]
pub struct BossRallyController {
    pub active: bool,
    pub map_id: u16,
    pub zone_id: i8,
    pub boss_name: String,

    entered_zone_ms: i64,
    no_boss_since_ms: i64,
    last_cleared_emit_ms: i64,
    wrong_zone_since_ms: i64,
    last_zone_req_ms: i64,
    last_attack_ms: i64,
}

impl BossRallyController {
    pub fn reset(&mut self) {
        self.active = false;
        self.map_id = 0;
        self.zone_id = -1;
        self.boss_name.clear();
        self.entered_zone_ms = 0;
        self.no_boss_since_ms = 0;
        self.last_cleared_emit_ms = 0;
        self.wrong_zone_since_ms = 0;
        self.last_zone_req_ms = 0;
        self.last_attack_ms = 0;
    }

    pub fn apply_command(
        &mut self,
        active: bool,
        map_id: u16,
        zone_id: i8,
        boss_name: String,
        cur_in_world: bool,
        cur_map: u16,
        cur_zone: i8,
        now_ms: i64,
    ) {
        if !active || zone_id < 0 {
            self.reset();
            return;
        }
        let same = self.active && self.map_id == map_id && self.zone_id == zone_id;
        self.active = true;
        self.map_id = map_id;
        self.zone_id = zone_id;
        self.boss_name = if boss_name.trim().is_empty() {
            "Boss".into()
        } else {
            boss_name.trim().to_string()
        };
        if !same {
            self.entered_zone_ms = if cur_in_world && cur_map == map_id && cur_zone == zone_id {
                now_ms
            } else {
                0
            };
            self.no_boss_since_ms = 0;
            self.last_cleared_emit_ms = 0;
            self.wrong_zone_since_ms = 0;
            self.last_zone_req_ms = 0;
        }
    }

    pub fn on_map_loaded(&mut self, map_id: u16, zone_id: i8, now_ms: i64) {
        if !self.active {
            return;
        }
        if map_id == self.map_id && zone_id == self.zone_id {
            self.entered_zone_ms = now_ms;
            self.no_boss_since_ms = 0;
            self.wrong_zone_since_ms = 0;
        } else {
            self.entered_zone_ms = 0;
            self.no_boss_since_ms = 0;
        }
    }

    pub fn evaluate_boss_cleared(
        in_target_map_and_zone: bool,
        has_living_boss: bool,
        entered_zone_ms: i64,
        no_boss_since_ms: &mut i64,
        last_cleared_emit_ms: &mut i64,
        now_ms: i64,
    ) -> bool {
        if !in_target_map_and_zone || has_living_boss {
            *no_boss_since_ms = 0;
            return false;
        }
        if entered_zone_ms <= 0 || now_ms - entered_zone_ms < ZONE_POPULATE_GRACE_MS {
            return false;
        }
        if *no_boss_since_ms == 0 {
            *no_boss_since_ms = now_ms;
            return false;
        }
        if now_ms - *no_boss_since_ms < NO_BOSS_CONFIRM_MS {
            return false;
        }
        if *last_cleared_emit_ms > 0 && now_ms - *last_cleared_emit_ms < CLEARED_EMIT_COOLDOWN_MS {
            return false;
        }
        *last_cleared_emit_ms = now_ms;
        true
    }

    pub fn find_best_boss<'a>(st: &'a SessionState) -> Option<&'a OtherCharState> {
        st.others
            .iter()
            .filter(|c| is_hostile_boss_char(c, st.char_id))
            .min_by_key(|c| {
                let dist = (st.cx - c.x).abs() as i64 + (st.cy - c.y).abs() as i64;
                (c.hp, dist)
            })
    }

    fn pick_boss_skill(
        st: &SessionState,
        p: &TrainProfile,
        world: &Arc<SharedWorld>,
        pacer: &AutoPacer,
        now_ms: i64,
    ) -> Option<SkillMeta> {
        if let Some(sk) = pick_attack_skill(st, p, world, pacer, now_ms) {
            if sk.template_id != 10 && sk.template_id != 11 {
                return Some(sk);
            }
        }
        let meta = world.meta.read().ok()?;
        let mut best: Option<(i32, SkillMeta)> = None;
        for sid in &st.skill_ids {
            let Some(sk) = meta.skills.get(sid) else { continue };
            let tid = sk.template_id;
            if SUPPORT_SKILL_IDS.contains(&tid) || tid == 10 || tid == 11 {
                continue;
            }
            if sk.skill_type != 1 && sk.skill_type != 4 {
                continue;
            }
            if !is_skill_ready_with_pacer(st, sk, &p.attack_pace_mode, pacer, now_ms) {
                continue;
            }
            let score = if sk.skill_type == 4 { 200 } else { 100 } - sk.cooldown_ms / 50;
            if best.as_ref().map(|(bs, _)| score > *bs).unwrap_or(true) {
                best = Some((score, sk.clone()));
            }
        }
        best.map(|(_, sk)| sk)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn try_tick(
        &mut self,
        st: &mut SessionState,
        p: &TrainProfile,
        world: &Arc<SharedWorld>,
        nav: &mut Navigator,
        combo: &mut ComboRunner,
        pacer: &AutoPacer,
        last_move_ms: &mut i64,
        tdlt_active: bool,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
        outbound: &mut Vec<OutboundEvent>,
    ) -> Option<(&'static str, String)> {
        if !self.active || !p.coop_boss_kill {
            return None;
        }

        if st.map_id != self.map_id {
            self.entered_zone_ms = 0;
            self.no_boss_since_ms = 0;
            self.wrong_zone_since_ms = 0;
            nav.goto(self.map_id, st.map_id);
            return Some(("BossRallyNav", format!("⚔️ Hội đồng → M{} K{}", self.map_id, self.zone_id)));
        }

        if !is_offline_map(st.map_id) && st.zone_id != self.zone_id {
            self.entered_zone_ms = 0;
            self.no_boss_since_ms = 0;
            if self.wrong_zone_since_ms == 0 {
                self.wrong_zone_since_ms = now_ms;
            }
            let retry_gap = if now_ms - self.wrong_zone_since_ms < ZONE_FULL_YIELD_MS { 2200 } else { 6000 };
            if self.last_zone_req_ms == 0 || now_ms - self.last_zone_req_ms >= retry_gap {
                self.last_zone_req_ms = now_ms;
                out_pkts.push(tx::request_change_zone(self.zone_id));
                return Some(("BossRallyZone", format!("⚔️ Vào K{} diệt {}", self.zone_id, self.boss_name)));
            }
            if now_ms - self.wrong_zone_since_ms < ZONE_FULL_YIELD_MS {
                return Some(("BossRallyZone", format!("⚔️ Đợi vào K{} diệt {}", self.zone_id, self.boss_name)));
            }
            return None;
        }

        self.wrong_zone_since_ms = 0;
        if self.entered_zone_ms == 0 {
            self.entered_zone_ms = now_ms;
        }

        // Giữ buff sinh tồn (Khiên #19, Đẻ trứng #12, Trị thương #7, Biến khỉ #13...)
        if combo.try_step(st, p, world, now_ms, out_pkts) {
            return Some(("BossRallyBuff", format!("⚔️ Buff đánh {}", self.boss_name)));
        }

        let boss = Self::find_best_boss(st).cloned();
        let Some(boss) = boss else {
            if Self::evaluate_boss_cleared(
                true,
                false,
                self.entered_zone_ms,
                &mut self.no_boss_since_ms,
                &mut self.last_cleared_emit_ms,
                now_ms,
            ) {
                outbound.push(OutboundEvent::Event {
                    kind: "boss_cleared".into(),
                    message: format!("{}|{}", self.map_id, self.zone_id),
                });
                return Some(("BossCleared", format!("✅ Boss K{} đã hẹo — chờ tách khu", self.zone_id)));
            }
            return Some(("BossRallyScan", format!("⚔️ Kiểm tra Boss {} K{}...", self.boss_name, self.zone_id)));
        };

        self.no_boss_since_ms = 0;
        let skill = Self::pick_boss_skill(st, p, world, pacer, now_ms);
        let ref_sk = skill.clone().or_else(|| pick_range_reference_skill(st, p, world));
        let (rx, ry) = ref_sk.as_ref().map(effective_skill_range).unwrap_or((48, 48));

        if (st.cx - boss.x).abs() > rx || (st.cy - boss.y).abs() > ry {
            let moved = if tdlt_active {
                step_tdlt_blink(st, last_move_ms, boss.x, boss.y, false, now_ms, out_pkts)
            } else {
                step_move_bounded(st, last_move_ms, boss.x, boss.y, 108, false, now_ms, out_pkts)
            };
            if !moved || (st.cx - boss.x).abs() > rx || (st.cy - boss.y).abs() > ry {
                let lbl = if boss.name.is_empty() { &self.boss_name } else { &boss.name };
                return Some(("BossRallyMove", format!("⚔️ Áp sát {}", lbl)));
            }
        }

        let boss_lbl = if boss.name.is_empty() { &self.boss_name } else { &boss.name };
        let Some(sk) = skill else {
            return Some(("BossRallyFight", format!("⚔️ Đấm {} ({} HP)", boss_lbl, boss.hp)));
        };
        if self.last_attack_ms > 0 && now_ms - self.last_attack_ms < 220 {
            return Some(("BossRallyFight", format!("⚔️ Đấm {} ({} HP)", boss_lbl, boss.hp)));
        }

        if st.selected_skill_tpl != sk.template_id as i16 {
            st.selected_skill_tpl = sk.template_id as i16;
            out_pkts.push(tx::select_skill(sk.template_id as i16));
        }
        st.cdir = if boss.x >= st.cx { 1 } else { -1 };
        if sk.skill_type == 4 {
            out_pkts.push(tx::new_skill_not_focus(sk.template_id, st.cx, st.cy, st.cdir, boss.x, boss.y));
        } else {
            out_pkts.push(tx::attack_char(boss.char_id, st.cdir));
        }
        st.skill_last_use_ms.insert(sk.skill_id, now_ms);
        self.last_attack_ms = now_ms;
        Some(("BossRallyFight", format!("⚔️ Đấm {} ({} HP)", boss_lbl, boss.hp)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn boss_rally_selects_lowest_hp_hostile_attacks_char_and_confirms_cleared() {
        let world = SharedWorld::load(Path::new("."));
        {
            let mut meta = world.meta.write().unwrap();
            meta.skills.insert(
                1701,
                SkillMeta {
                    skill_id: 1701,
                    template_id: 17,
                    name: "Liên hoàn".into(),
                    skill_type: 1,
                    mana_use_type: 0,
                    mana_use: 10,
                    cooldown_ms: 330,
                    dx: 120,
                    dy: 100,
                    max_fight: 1,
                    damage: 1000,
                },
            );
        }

        let mut p = TrainProfile::default();
        p.coop_boss_kill = true;
        p.attack_skill_mode = "slots".into();
        p.attack_skill_ids = vec![17];

        let mut st = SessionState::default();
        st.char_id = 10;
        st.map_id = 68;
        st.zone_id = 3;
        st.cx = 200;
        st.cy = 336;
        st.hp = 100_000;
        st.hp_max = 100_000;
        st.mp = 100_000;
        st.mp_max = 100_000;
        st.skill_ids = vec![1701];
        st.others = vec![
            OtherCharState { char_id: 500, clan_id: -1, name: "Ăn trộm 1".into(), gender: 0, type_pk: 5, hp: 5000, max_hp: 5000, x: 210, y: 336, is_die: false },
            OtherCharState { char_id: 501, clan_id: -1, name: "Kuku".into(), gender: 0, type_pk: 5, hp: 900_000, max_hp: 1_000_000, x: 240, y: 336, is_die: false },
            OtherCharState { char_id: 502, clan_id: -1, name: "Rambo".into(), gender: 0, type_pk: 5, hp: 400_000, max_hp: 1_000_000, x: 230, y: 336, is_die: false },
        ];

        let mut rally = BossRallyController::default();
        rally.apply_command(true, 68, 3, "Rambo".into(), true, 68, 3, 1000);
        let mut nav = Navigator::default();
        let mut combo = ComboRunner::default();
        let pacer = AutoPacer::default();
        let mut last_move = 0i64;
        let mut out_pkts = Vec::new();
        let mut outbound = Vec::new();

        // 1. Chọn Rambo (400k HP < Kuku 900k HP, bỏ qua Ăn trộm) và bắn tx::attack_char (cmd=-60)
        let res = rally.try_tick(&mut st, &p, &world, &mut nav, &mut combo, &pacer, &mut last_move, true, 1200, &mut out_pkts, &mut outbound);
        assert_eq!(res.as_ref().map(|(s, _)| *s), Some("BossRallyFight"));
        assert!(out_pkts.iter().any(|pkt| pkt.cmd == -60 && pkt.data[0..4] == 502i32.to_be_bytes()));

        // 2. Boss chết hết (chỉ còn Ăn trộm lành tính) -> chờ đủ grace 2.5s + confirm 3.5s -> phát `boss_cleared` đúng 1 lần!
        st.others.retain(|c| c.char_id == 500);
        out_pkts.clear();
        let _ = rally.try_tick(&mut st, &p, &world, &mut nav, &mut combo, &pacer, &mut last_move, true, 3600, &mut out_pkts, &mut outbound);
        assert!(outbound.is_empty(), "must wait 3.5s continuous clear before emitting boss_cleared");
        let _ = rally.try_tick(&mut st, &p, &world, &mut nav, &mut combo, &pacer, &mut last_move, true, 7200, &mut out_pkts, &mut outbound);
        assert_eq!(outbound.len(), 1);
        match &outbound[0] {
            OutboundEvent::Event { kind, message } => {
                assert_eq!(kind, "boss_cleared");
                assert_eq!(message, "68|3");
            }
            _ => panic!("expected boss_cleared event"),
        }
    }
}
