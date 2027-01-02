use std::collections::VecDeque;
use std::sync::Arc;

use crate::bot::boss_radar::BossRadar;
use crate::bot::boss_rally::BossRallyController;
use crate::bot::combat::{
    effective_skill_range, has_any_mob_in_range, is_mob_allowed, is_tdlt_active,
    pick_range_reference_skill,
};
use crate::bot::combo::ComboRunner;
use crate::bot::fsm_combat::AirHoverState;
use crate::bot::goback::GobackState;
use crate::bot::kilis_zone::KilisZoneController;
use crate::bot::loot::{LootPicker, LootStepKind};
use crate::bot::mob_watchdog::{step_combat_move_bfs, MobWatchdog};
use crate::bot::profile::{TrainProfile, ITEM_GOLD_BAR};
use crate::bot::shop_bag::{count_bag_item, BagShopTask, ShopBagRunner};
use crate::bot::stats::TrainStatsTracker;
use crate::bot::trade::TradeEngine;
use crate::bot::tuner::AutoPacer;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::world::graph::MapGraph;
use crate::world::shared::{is_offline_map, SharedWorld};
use crate::world::xmap::Navigator;

pub use crate::bot::fsm_trade::OutboundEvent;

pub struct BotFsm {
    pub profile: TrainProfile,
    pub stats: TrainStatsTracker,
    pub pacer: AutoPacer,
    pub goback: GobackState,
    pub boss_radar: BossRadar,
    pub boss_rally: BossRallyController,
    pub combo: ComboRunner,
    pub shop_bag: ShopBagRunner,
    pub kilis_zone: KilisZoneController,
    pub loot: LootPicker,
    pub mob_watchdog: MobWatchdog,
    pub nav: Navigator,
    pub trade: TradeEngine,

    pub fsm_state: String,
    pub status_text: String,
    pub paused: bool,
    pub target_reached: bool,
    pub nrb_goal_reached: bool,
    pub done_stop_at_ms: i64,
    pub receiver_synced_once: bool,
    pub pending_sync_reason: Option<String>,

    active_shop_task: BagShopTask,
    was_dead: bool,
    last_alive_map: Option<u16>,
    last_alive_zone: i8,
    last_bean_ms: i64,
    last_zone_req_ms: i64,
    pub(crate) last_zone_switch_ms: i64,
    pending_zone_switch: bool,
    pending_zone_switch_ms: i64,
    pub(crate) last_map_load_ms: i64,
    last_boss_report_ms: i64,
    pub(crate) boss_spot_wait_until_ms: i64,
    pub(crate) last_maint_report_ms: i64,
    pub(crate) last_anti_afk_ms: i64,
    pub(crate) last_attack_ms: i64,
    last_loot_ms: i64,
    pub(crate) last_move_ms: i64,
    pub(crate) last_target_mob_id: Option<u8>,
    pub(crate) same_mob_miss_count: u8,
    pub(crate) consecutive_zero_hit_mobs: u8,
    pub(crate) combat_backoff_until_ms: i64,
    pub(crate) last_skill_switch_ms: i64,
    pub(crate) move_mob_stuck_ticks: u8,
    pub(crate) air_hover: AirHoverState,
    pub(crate) wait_mob_since_ms: i64,
    pub(crate) wrong_zone_since_ms: i64,
    pub(crate) stamina_empty_since_ms: i64,
    pub(crate) stamina_empty_reported: bool,
    entered_target_farm: bool,
    pub(crate) session_start_ms: i64,

    // Captcha retry & char-paced sender
    captcha_last_sent_ms: i64,
    captcha_retries: u8,
    last_captcha_seq: u32,
    pub(crate) captcha_chars: VecDeque<char>,
    pub(crate) captcha_next_char_ms: i64,
    pub(crate) captcha_fb: (bool, bool),

    pub outbound: Vec<OutboundEvent>,
}

impl BotFsm {
    pub fn new(profile: TrainProfile) -> Self {
        Self {
            profile,
            stats: TrainStatsTracker::default(),
            pacer: AutoPacer::default(),
            goback: GobackState::default(),
            boss_radar: BossRadar::default(),
            boss_rally: BossRallyController::default(),
            combo: ComboRunner::default(),
            shop_bag: ShopBagRunner::default(),
            kilis_zone: KilisZoneController::default(),
            loot: LootPicker::default(),
            mob_watchdog: MobWatchdog::default(),
            nav: Navigator::default(),
            trade: TradeEngine::default(),
            fsm_state: "Init".into(),
            status_text: "Khởi động".into(),
            paused: false,
            target_reached: false,
            nrb_goal_reached: false,
            done_stop_at_ms: 0,
            receiver_synced_once: false,
            pending_sync_reason: None,
            active_shop_task: BagShopTask::None,
            was_dead: false,
            last_alive_map: None,
            last_alive_zone: -1,
            last_bean_ms: 0,
            last_zone_req_ms: 0,
            last_zone_switch_ms: 0,
            pending_zone_switch: false,
            pending_zone_switch_ms: 0,
            last_map_load_ms: 0,
            last_boss_report_ms: 0,
            boss_spot_wait_until_ms: 0,
            last_maint_report_ms: 0,
            last_anti_afk_ms: 0,
            last_attack_ms: 0,
            last_loot_ms: 0,
            last_move_ms: 0,
            last_target_mob_id: None,
            same_mob_miss_count: 0,
            consecutive_zero_hit_mobs: 0,
            combat_backoff_until_ms: 0,
            last_skill_switch_ms: 0,
            move_mob_stuck_ticks: 0,
            air_hover: AirHoverState::default(),
            wait_mob_since_ms: 0,
            wrong_zone_since_ms: 0,
            stamina_empty_since_ms: 0,
            stamina_empty_reported: false,
            entered_target_farm: false,
            session_start_ms: 0,
            captcha_last_sent_ms: 0,
            captcha_retries: 0,
            last_captcha_seq: 0,
            captcha_chars: VecDeque::new(),
            captcha_next_char_ms: 0,
            captcha_fb: (false, false),
            outbound: Vec::new(),
        }
    }

    pub fn request_switch_zone(
        &mut self,
        zone_id: Option<i8>,
        avoid: &[i8],
        st: &SessionState,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) {
        if !avoid.is_empty() {
            self.profile.avoid_farm_zones = avoid.to_vec();
        }
        if !st.in_world() || st.is_die || self.trade.is_active() || self.profile.is_receiver() || self.nrb_goal_reached || self.boss_rally.active {
            return;
        }
        if zone_id.is_none() && (self.nav.is_busy() || self.active_shop_task != BagShopTask::None) {
            return;
        }
        if let Some(z) = zone_id {
            if z >= 0 && z != st.zone_id {
                self.last_zone_switch_ms = now_ms;
                out_pkts.push(tx::request_change_zone(z));
                self.set_status("ZoneSwitch", format!("Đổi khu K{}", z));
                return;
            }
        }
        let fresh_zones = st.zones_updated_ms >= st.map_entered_ms
            && st.zones_updated_ms > 0
            && now_ms - st.zones_updated_ms < 15_000;
        if !fresh_zones {
            self.pending_zone_switch = true;
            self.pending_zone_switch_ms = now_ms;
            if now_ms - self.last_zone_req_ms >= 1800 {
                self.last_zone_req_ms = now_ms;
                out_pkts.push(tx::open_ui_zone());
                self.set_status("ZoneScan", "Quét danh sách khu vắng...");
            }
            return;
        }
        self.pending_zone_switch = false;
        let picked = self
            .boss_radar
            .pick_safe_zone(st, self.profile.max_players_zone, &self.profile.avoid_farm_zones, now_ms)
            .or_else(|| {
                let cur_pl = st.count_other_players();
                self.boss_radar.pick_safe_zone(st, cur_pl, &self.profile.avoid_farm_zones, now_ms)
            });
        if let Some(safe) = picked {
            self.last_zone_switch_ms = now_ms;
            out_pkts.push(tx::request_change_zone(safe));
            self.set_status("ZoneSwitch", format!("Đổi khu vắng K{}", safe));
        } else if now_ms - self.last_zone_req_ms >= 8000 {
            self.last_zone_req_ms = now_ms;
            out_pkts.push(tx::open_ui_zone());
        }
    }

    pub fn on_server_text(
        &mut self,
        text: &str,
        st: &mut SessionState,
        world: &Arc<SharedWorld>,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) {
        self.kilis_zone.on_server_text(text, now_ms);
        self.shop_bag.on_server_text(text, st, now_ms);
        self.trade.on_server_notice(text, st, &self.profile, world, now_ms, out_pkts, &mut self.outbound);
    }

    pub fn on_map_loaded(&mut self, map_id: u16, zone_id: i8, now_ms: i64) {
        self.nav.on_map_loaded(map_id, now_ms);
        self.kilis_zone.on_map_loaded(map_id, zone_id, now_ms);
        self.loot.reset_for_map_change();
        self.mob_watchdog.reset();
        self.boss_rally.on_map_loaded(map_id, zone_id, now_ms);
        self.combo.reset();
        self.pacer.on_zone_change();
        self.last_map_load_ms = now_ms;
        self.pending_zone_switch = false;
        self.wait_mob_since_ms = 0;
        self.same_mob_miss_count = 0;
        self.move_mob_stuck_ticks = 0;
        self.air_hover = AirHoverState::default();
        self.wrong_zone_since_ms = 0;
        self.boss_spot_wait_until_ms = 0;
        if !matches!(map_id, 21 | 22 | 23) {
            self.last_alive_map = Some(map_id);
            self.last_alive_zone = zone_id;
        }
    }

    pub fn tick(
        &mut self,
        st: &mut SessionState,
        world: &Arc<SharedWorld>,
        graph: &Arc<MapGraph>,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) {
        if self.session_start_ms == 0 {
            self.session_start_ms = now_ms;
        }
        if self.paused || self.target_reached {
            return;
        }
        if !st.in_world() {
            if st.has_entered_world() && st.is_loading_map {
                self.set_status("LoadingMap", "Đang tải bản đồ");
                return;
            }
            let msg = match &st.last_dialog {
                Some(d) if !d.is_empty() => {
                    let short: String = d.chars().take(72).collect();
                    format!("Đang vào game · {}", short)
                }
                _ => "Đang vào game".into(),
            };
            self.set_status("Connecting", msg);
            return;
        }

        // Xử lý tàu vũ trụ tự động hoàn tất
        if st.transport_pending {
            if !st.transport_sent && now_ms >= st.transport_ready_at_ms {
                st.transport_sent = true;
                out_pkts.push(tx::transport_now());
            } else if now_ms >= st.transport_expire_at_ms {
                st.transport_pending = false;
            }
            self.set_status("Transport", "Đang đi tàu vũ trụ");
            return;
        }

        let bars = count_bag_item(st, ITEM_GOLD_BAR);
        self.stats.ensure_baseline(now_ms, st.power, st.potential, st.xu, bars);
        // Dùng số đòn server xác nhận thật (-9/-12/45) cho hits_per_min — không bao giờ hiện số đòn gửi ảo
        self.stats.total_hits = self.pacer.confirmed_hits as i64;
        self.stats.mobs_killed = st.mobs_killed as i64;
        self.stats.hit_accuracy_pct = self.pacer.accuracy_pct();
        self.stats.effective_cd_ms = self.pacer.last_effective_cd_ms;

        // Kiểm tra mục tiêu dừng
        if let Some(reason) = self.check_targets_reached(st, now_ms) {
            self.target_reached = true;
            self.set_status("TargetDone", reason.clone());
            self.outbound.push(OutboundEvent::Event { kind: "target_reached".into(), message: reason });
            return;
        }

        // P0: Captcha
        self.handle_captcha_feedback(st);
        if let Some(cap) = &st.captcha {
            if cap.seq != self.last_captcha_seq {
                let replaced = self.last_captcha_seq != 0;
                self.last_captcha_seq = cap.seq;
                self.captcha_retries = 0;
                self.captcha_last_sent_ms = 0;
                if replaced { self.captcha_chars.clear(); self.captcha_fb = (false, false); }
            }
            if let Some(ch) = self.captcha_chars.front().copied() {
                if now_ms >= self.captcha_next_char_ms {
                    self.captcha_chars.pop_front();
                    self.captcha_next_char_ms = now_ms + 150;
                    out_pkts.push(tx::mob_captcha_char(ch));
                    if self.captcha_chars.is_empty() { self.captcha_fb.1 = true; }
                }
            } else if self.captcha_retries < 6 && (self.captcha_last_sent_ms == 0 || now_ms - self.captcha_last_sent_ms >= 8000) {
                self.captcha_last_sent_ms = now_ms;
                self.captcha_retries += 1;
                self.outbound.push(OutboundEvent::Captcha {
                    request_id: format!("cap_{}_{}", now_ms, self.captcha_retries),
                    png_bytes: cap.png_bytes.clone(),
                });
            }
            self.set_status("Captcha", "Đang giải Captcha");
            return;
        } else {
            self.captcha_retries = 0;
            self.captcha_last_sent_ms = 0;
            self.last_captcha_seq = 0;
            self.captcha_chars.clear();
        }

        // P0b: Chết -> Hồi sinh về nhà + kích hoạt Goback
        if st.is_die || st.hp <= 0 {
            self.pacer.clear_pending();
            if !self.was_dead {
                self.was_dead = true;
                self.stats.deaths += 1;
                if let Some(lm) = self.last_alive_map {
                    if self.boss_radar.record_death(lm, self.last_alive_zone, now_ms) {
                        self.outbound.push(OutboundEvent::Event {
                            kind: "boss_spotted".into(),
                            message: format!("{}|{}|Chết lặp", lm, self.last_alive_zone),
                        });
                    }
                }
                if self.profile.goback_enabled {
                    self.goback.trigger_home_recover("dead");
                }
            }
            self.set_status("Dead", "Hồi sinh về nhà");
            out_pkts.push(tx::return_town_from_dead());
            return;
        }
        self.was_dead = false;

        // P1 Trọng tài cứng: Giao dịch gom Túi NRB / Acc Nhận chờ / Acc Farm đã xong 2/2
        if self.tick_trade_or_standby(st, world, graph, now_ms, out_pkts) {
            return;
        }

        // Ăn đậu sinh tồn
        if now_ms - self.last_bean_ms >= 10_000 {
            let need_hp = self.profile.eat_bean_hp_pct > 0 && st.hp_percent() <= self.profile.eat_bean_hp_pct;
            let need_mp = self.profile.eat_bean_mp_pct > 0 && st.mp_percent() <= self.profile.eat_bean_mp_pct;
            if (need_hp || need_mp) && st.has_bean_in_bag() {
                if let Some(tpl) = st.find_bean_template_id(world) {
                    self.last_bean_ms = now_ms;
                    out_pkts.push(tx::use_item(0, 1, -1, tpl));
                }
            }
        }

        // P0.5: Namek khẩn cấp (HP <= 45%) — tự buff Trị thương ngay cả khi đang chạy map / né Boss / chờ ổn định khu
        if self.combo.try_emergency_namek_heal(st, &self.profile, world, now_ms, out_pkts) {
            self.pacer.clear_pending_preserve_confirmed(st.last_hit_confirm_ms);
            if self.combo.last_was_namek_self_heal {
                self.outbound.push(OutboundEvent::Event {
                    kind: "namek_heal".into(),
                    message: format!("Tự hồi sinh NM (HP {}% / KI {}%)", st.hp_percent(), st.mp_percent()),
                });
            }
            self.set_status("SupportSkill", "Tự hồi sinh NM");
            return;
        }

        // Tiện ích thụ động (Nho, Xin đậu bang, Cây đậu, Tiềm năng, Bông tai Porata, Vứt/Dùng item theo ID)
        self.shop_bag.tick_passive(st, &self.profile, world, now_ms, out_pkts);

        // Phát hiện Hết thể lực không còn nho (duy trì >= 3s sau khi đã load túi) để QLTK báo rõ & tự chuyển sang acc kế tiếp
        if !self.profile.is_receiver() && !self.trade.is_active() && !self.nrb_goal_reached {
            let has_grape = crate::bot::shop_bag::pick_grape_slot(st, "auto").is_some();
            let bag_ready = !st.bag.is_empty();
            let out_of_stamina = st.max_stamina > 0
                && st.stamina <= 0
                && bag_ready
                && (!self.profile.auto_eat_grape || !has_grape);
            if out_of_stamina {
                if self.stamina_empty_since_ms == 0 {
                    self.stamina_empty_since_ms = now_ms;
                } else if !self.stamina_empty_reported && now_ms - self.stamina_empty_since_ms >= 3_000 {
                    self.stamina_empty_reported = true;
                    let reason = if !self.profile.auto_eat_grape {
                        format!("Hết thể lực (0/{}, đang tắt ăn nho)", st.max_stamina)
                    } else {
                        format!("Hết thể lực (0/{}, không còn nho)", st.max_stamina)
                    };
                    self.set_status("StaminaEmpty", reason.clone());
                    self.outbound.push(OutboundEvent::Event { kind: "stamina_empty".into(), message: reason });
                }
            } else if st.stamina > 0 {
                self.stamina_empty_since_ms = 0;
                self.stamina_empty_reported = false;
            }
        }

        // Chạy Navigator nếu đang di chuyển sang map khác
        if self.nav.is_busy() {
            self.pacer.clear_pending();
            let nav_pkts = self.nav.tick(st, graph, world, now_ms);
            out_pkts.extend(nav_pkts);
            if self.nav.is_busy() {
                return;
            }
        }

        // P1: Goback về nhà ăn Đùi Gà
        let home_map = GobackState::home_map_for_gender(st.gender);
        if self.goback.need_home_recover {
            if st.map_id != home_map {
                self.set_status("GobackHome", format!("Về nhà ({})", self.goback.recover_reason));
                self.nav.goto(home_map, st.map_id);
                return;
            }
            if st.hp_percent() < 85 || st.mp_percent() < 85 {
                self.set_status("GobackHome", "Ăn Đùi Gà hồi đầy");
                if now_ms - self.goback.last_chicken_ms >= 1100 {
                    self.goback.last_chicken_ms = now_ms;
                    out_pkts.push(tx::pick_item(-1));
                }
                return;
            }
            self.goback.need_home_recover = false;
            self.goback.recover_reason.clear();
        }

        // Hết KI + bật Goback khi hết KI (và không còn đậu) — Namek có #7 tự hồi KI nên không cần về nhà ăn gà nếu HP > 40%
        let namek_can_self_recover_mp =
            ComboRunner::has_namek_self_heal_learned(st, world) && st.hp_percent() > 40;
        if !namek_can_self_recover_mp
            && GobackState::should_recover_home_for_low_mp(
                self.profile.goback_enabled,
                self.profile.goback_on_low_mp,
                st.mp,
                st.mp_max,
                self.profile.goback_mp_abs,
                self.profile.goback_mp_pct,
            )
            && !st.has_bean_in_bag()
        {
            self.goback.remember_farm_pos(st.map_id, st.zone_id, st.cx, st.cy);
            self.goback.trigger_home_recover("low_mp");
            self.set_status("GobackHome", "Hết KI -> Về nhà ăn Đùi Gà");
            return;
        }

        // P1.5: Hội đồng diệt Boss cùng map (dồn khu -> đấm hẹo Boss -> tách khu)
        let tdlt_active = is_tdlt_active(st, now_ms);
        if self.boss_rally.active {
            if let Some((rst, rlbl)) = self.boss_rally.try_tick(
                st, &self.profile, world, &mut self.nav, &mut self.combo, &self.pacer,
                &mut self.last_move_ms, tdlt_active, now_ms, out_pkts, &mut self.outbound,
            ) {
                self.set_status(rst, rlbl);
                return;
            }
        }

        // P3: Tác vụ Shop / Rương
        if self.active_shop_task == BagShopTask::None {
            self.active_shop_task = self.shop_bag.detect_task(st, &self.profile, world, tdlt_active, now_ms, out_pkts);
        }
        if self.active_shop_task != BagShopTask::None {
            let (done, lbl) = self.shop_bag.step_task(
                self.active_shop_task,
                st,
                &self.profile,
                world,
                &mut self.nav,
                now_ms,
                out_pkts,
            );
            self.set_status("ShopBag", lbl);
            if done {
                self.active_shop_task = BagShopTask::None;
                if self.profile.goback_enabled {
                    self.goback.need_return_coords = true;
                }
            }
            return;
        }

        // P4: Điều hướng tới Map Farm / Goback
        let target_map = self.goback.resolve_target_map(&self.profile);
        if st.map_id != target_map {
            self.set_status("NavigateFarm", format!("Đi tới Map {}", target_map));
            self.nav.goto(target_map, st.map_id);
            return;
        }
        self.last_alive_map = Some(st.map_id);
        self.last_alive_zone = st.zone_id;

        // P2: Radar Boss / PK (nếu bật Hội đồng diệt Boss thì gọi đồng đội thay vì né khu Boss)
        if (self.profile.dodge_boss_pk || self.profile.coop_boss_kill) && !is_offline_map(st.map_id) {
            if let Some((hostile, is_boss)) = self.boss_radar.detect_hostile_ex(st) {
                if is_boss && self.profile.coop_boss_kill {
                    if now_ms - self.last_boss_report_ms >= 8_000 {
                        self.last_boss_report_ms = now_ms;
                        if self.profile.dodge_boss_pk && self.boss_spot_wait_until_ms == 0 {
                            self.boss_spot_wait_until_ms = now_ms + 350;
                        }
                        self.outbound.push(OutboundEvent::Event { kind: "boss_spotted".into(), message: format!("{}|{}|{}", st.map_id, st.zone_id, hostile) });
                    }
                    if self.profile.dodge_boss_pk && now_ms < self.boss_spot_wait_until_ms {
                        self.set_status("BossRallyWait", format!("⚔️ Gọi hội đồng diệt {}...", hostile));
                        return;
                    }
                }
                if self.profile.dodge_boss_pk {
                    self.boss_radar.record_boss_zone(st.map_id, st.zone_id, now_ms, 600_000);
                    if now_ms - self.last_boss_report_ms >= 10_000 {
                        self.last_boss_report_ms = now_ms;
                        self.outbound.push(OutboundEvent::Event { kind: "boss_spotted".into(), message: format!("{}|{}|{}", st.map_id, st.zone_id, hostile) });
                    }
                    if now_ms - self.last_zone_switch_ms >= 3000 { self.request_switch_zone(None, &[], st, now_ms, out_pkts); }
                    self.set_status("DodgeBoss", format!("Né {} K{}", hostile, st.zone_id));
                    return;
                }
            } else {
                self.boss_spot_wait_until_ms = 0;
            }
        }

        // P4b: Chọn khu mục tiêu / né khu đông / né khu Boss
        let desired_zone = self.goback.resolve_target_zone(&self.profile);
        if !is_offline_map(st.map_id) {
            if desired_zone >= 0 && st.zone_id != desired_zone && !self.boss_radar.is_blacklisted(st.map_id, desired_zone, now_ms) {
                if self.wrong_zone_since_ms == 0 {
                    self.wrong_zone_since_ms = now_ms;
                }
                let retry_gap = if now_ms - self.wrong_zone_since_ms < 15_000 { 2200 } else { 8000 };
                if self.last_zone_switch_ms == 0 || now_ms - self.last_zone_switch_ms >= retry_gap {
                    self.last_zone_switch_ms = now_ms;
                    self.pacer.clear_pending();
                    out_pkts.push(tx::request_change_zone(desired_zone));
                    self.set_status("ZoneSelect", format!("Vào khu K{}", desired_zone));
                    return;
                }
                // Đợi vào đúng khu mục tiêu trong 15s đầu (không spam đòn & làm nhiễu thống kê ở khu K0 cũ)
                if now_ms - self.wrong_zone_since_ms < 15_000 {
                    self.pacer.clear_pending();
                    self.set_status("ZoneSelect", format!("Đợi vào khu K{}", desired_zone));
                    return;
                }
            } else {
                self.wrong_zone_since_ms = 0;
                if self.pending_zone_switch && desired_zone < 0 && !self.profile.lock_zone {
                    if now_ms - self.pending_zone_switch_ms > 12_000 {
                        self.pending_zone_switch = false;
                    } else if st.zones_updated_ms >= st.map_entered_ms && st.zones_updated_ms > 0 && now_ms - st.zones_updated_ms < 15_000 {
                        self.pacer.clear_pending();
                        self.request_switch_zone(None, &[], st, now_ms, out_pkts);
                        return;
                    }
                }
                if desired_zone < 0 && !self.profile.lock_zone && (self.last_zone_switch_ms == 0 || now_ms - self.last_zone_switch_ms >= 5000) {
                    let in_avoid = self.profile.auto_split_zones && self.profile.avoid_farm_zones.contains(&st.zone_id);
                    let bad = self.boss_radar.is_blacklisted(st.map_id, st.zone_id, now_ms)
                        || in_avoid
                        || (self.profile.avoid_crowded && st.count_other_players() >= self.profile.max_players_zone);
                    if bad {
                        self.pacer.clear_pending();
                        self.request_switch_zone(None, &[], st, now_ms, out_pkts);
                        return;
                    }
                }
            }
        }

        // Lần đầu đặt chân đúng Map + Khu mục tiêu -> chốt mốc đo sạch từ 0 (không lẫn thời gian chạy đường/K0)
        if !self.entered_target_farm && (desired_zone < 0 || st.zone_id == desired_zone) {
            self.entered_target_farm = true;
            self.reset_stats(st, now_ms);
        }

        // Về đúng tọa độ Goback nếu cần
        if self.goback.need_return_coords {
            if let Some((gx, gy)) = self.goback.return_coords(&self.profile) {
                if (st.cx - gx).abs() > 36 || (st.cy - gy).abs() > 48 {
                    step_combat_move_bfs(st, &mut self.last_move_ms, gx, gy, true, now_ms, out_pkts);
                    self.set_status("GobackCoord", format!("Về điểm ({},{})", gx, gy));
                    return;
                }
            }
            self.goback.need_return_coords = false;
        }
        self.goback.remember_farm_pos(st.map_id, st.zone_id, st.cx, st.cy);
        if self.profile.kilis_amulet_minutes > 0 {
            if let Some(lbl) = self.kilis_zone.try_step_kilis_amulet(st, &self.profile, self.last_map_load_ms, now_ms, out_pkts) { self.set_status("KilisAmulet", lbl); return; }
        }

        let mobs_snap = self.mob_watchdog.filter_reachable(
            st.mobs
                .iter()
                .filter(|m| is_mob_allowed(m, &self.profile, world))
                .cloned()
                .collect(),
            now_ms,
        );
        let mob_refs_pre: Vec<&_> = mobs_snap.iter().collect();
        let ref_skill = pick_range_reference_skill(st, &self.profile, world);
        let (ref_rx, ref_ry) = ref_skill.as_ref().map(effective_skill_range).unwrap_or((48, 48));
        let has_mob_in_range = has_any_mob_in_range(st, &mob_refs_pre, ref_rx, ref_ry);

        // P5: Hút đồ rơi thông minh (2 tick riêng: Tick 1 áp sát <=36px, Tick 2 nhặt, xác nhận loot_rare 1 lần)
        let mut picked_loot = false;
        let (loot_kind, rare_opt) = self.loot.try_step(
            st, &self.profile, world, &mut self.stats, &mut self.last_move_ms,
            tdlt_active, has_mob_in_range, now_ms, out_pkts,
        );
        if let Some(rare) = rare_opt {
            self.outbound.push(OutboundEvent::Event { kind: "loot_rare".into(), message: format!("{} tại M{} K{}", rare, st.map_id, st.zone_id) });
        }
        if loot_kind == LootStepKind::MovedToItem { self.set_status("PickLoot", "Áp sát nhặt đồ"); return; }
        if loot_kind == LootStepKind::Picked { picked_loot = true; self.last_loot_ms = now_ms; }

        // P5b: Chiêu hỗ trợ / buff (gồm cơ chế ẩn Namek tự hồi sinh hồi HP/KI — đợi vào đúng khu & ổn định 1.2s)
        let desired_zone_now = self.goback.resolve_target_zone(&self.profile);
        let settling_zone = (self.last_map_load_ms > 0 && now_ms - self.last_map_load_ms < 1200)
            || (desired_zone_now >= 0 && st.zone_id != desired_zone_now && self.last_zone_switch_ms > 0 && now_ms - self.last_zone_switch_ms < 7500);
        if !settling_zone && self.combo.try_step(st, &self.profile, world, now_ms, out_pkts) {
            self.pacer.clear_pending_preserve_confirmed(st.last_hit_confirm_ms);
            if self.combo.last_was_namek_self_heal {
                self.outbound.push(OutboundEvent::Event {
                    kind: "namek_heal".into(),
                    message: format!("Tự hồi sinh NM (HP {}% / KI {}%)", st.hp_percent(), st.mp_percent()),
                });
            }
            let sup_text = if self.combo.charging_ttnl {
                "Gồng TTNL"
            } else if self.combo.last_was_namek_self_heal {
                "Tự hồi sinh NM"
            } else {
                "Buff hỗ trợ"
            };
            self.set_status("SupportSkill", sup_text);
            return;
        }

        // P5c: Tàn sát cả khu mượt chuẩn auto-up-sm-pro v2.6.2 (quái bay + 1HP + AIMD v2)
        self.step_combat_smart(st, world, &mobs_snap, ref_skill.as_ref(), tdlt_active, picked_loot, now_ms, out_pkts);
    }

    pub(crate) fn set_active_shop_task_none(&mut self) {
        self.active_shop_task = BagShopTask::None;
    }

    pub(crate) fn set_status(&mut self, state: &str, text: impl Into<String>) {
        self.fsm_state = state.to_string();
        self.status_text = text.into();
    }
}
