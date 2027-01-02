use super::*;

#[test]
fn cooldown_matches_mod_pc_safe_and_turbo() {
    assert_eq!(compute_skill_cooldown_ms(0, 300, "safe_pc"), 415);
    assert_eq!(compute_skill_cooldown_ms(1, 1000, "safe_pc"), 1200);
    assert_eq!(compute_skill_cooldown_ms(7, 5000, "safe_pc"), 5500);
    assert_eq!(compute_skill_cooldown_ms(0, 300, "turbo"), 415);
}

#[test]
fn non_tdlt_fire_fast_attack_sends_single_mob_only() {
    let mut st = SessionState::default();
    st.cx = 300;
    st.cy = 336;
    st.selected_skill_tpl = 17;
    let sk = SkillMeta {
        skill_id: 1, template_id: 17, name: "Liên Hoàn".into(), skill_type: 1,
        mana_use_type: 0, mana_use: 10, cooldown_ms: 330, damage: 100, dx: 140, dy: 80, max_fight: 5,
    };
    let m0 = MobState { mob_id: 1, template_id: 1, hp: 500, max_hp: 500, x: 310, y: 336, x_first: 310, y_first: 336, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let m1 = MobState { mob_id: 2, template_id: 1, hp: 500, max_hp: 500, x: 330, y: 336, x_first: 330, y_first: 336, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let pool = [&m0, &m1];
    let mut out = Vec::new();
    fire_fast_attack(&mut st, &sk, &m0, &pool, false, false, 5_000, &mut out);
    assert_eq!(st.last_attack_mob_ids, vec![1]);
    out.clear();
    fire_fast_attack(&mut st, &sk, &m0, &pool, true, true, 5_500, &mut out);
    assert_eq!(st.last_attack_mob_ids, vec![1, 2]);
}

#[test]
fn mob_kind_filter_distinguishes_fly_and_ground() {
    assert!(is_fly_mob_type(4));
    assert!(is_fly_mob_type(5));
    assert!(!is_fly_mob_type(1));
    assert!(matches_mob_kind(4, "fly"));
    assert!(!matches_mob_kind(1, "fly"));
    assert!(matches_mob_kind(1, "ground"));
    assert!(!matches_mob_kind(5, "ground"));
    assert!(matches_mob_kind(4, "all"));
    assert!(matches_mob_kind(1, "all"));
}

#[test]
fn pick_item_reserves_nrb_free_bag_slots_for_pouch() {
    let p = TrainProfile::default();
    let (w_eq, rare_eq, _, slot_eq) = should_pick_ground_item(10, 0, &p);
    assert!(w_eq && !rare_eq && slot_eq);
    let (w_gold, _, _, slot_gold) = should_pick_ground_item(188, 9, &p);
    assert!(w_gold && !slot_gold);
    let (w_nrb, rare_nrb, _, slot_nrb) = should_pick_ground_item(1958, 27, &p);
    assert!(w_nrb && rare_nrb && slot_nrb);
}

#[test]
fn ignore_pick_and_drop_allow_explicit_nrb_ids_while_default_protects_nrb() {
    let mut p = TrainProfile::default();
    p.pick_all = true;
    p.auto_pick_gold = true;
    // Mặc định chưa nhập ID NRB -> vẫn nhặt và đánh dấu hiếm
    assert!(should_pick_ground_item(1958, 27, &p).0);
    assert!(should_pick_ground_item(925, 27, &p).0);

    // Chủ động thêm ID NRB vào ignore_pick_item_ids -> bỏ nhặt ngay!
    p.ignore_pick_item_ids = vec![225, 190, 1958, 925];
    assert!(!should_pick_ground_item(225, 27, &p).0);
    assert!(!should_pick_ground_item(190, 9, &p).0);
    assert!(!should_pick_ground_item(1958, 27, &p).0);
    assert!(!should_pick_ground_item(925, 27, &p).0);

    // Chủ động thêm 926 vào drop_item_ids + auto_drop_items -> không nhặt lại!
    p.ignore_pick_item_ids.clear();
    p.auto_drop_items = true;
    p.drop_item_ids = vec![926];
    assert!(!should_pick_ground_item(926, 27, &p).0);
    assert!(should_pick_ground_item(927, 27, &p).0);
}

#[test]
fn pick_best_mob_prefers_nearest_alive_against_ks_and_close_mob() {
    let mut st = SessionState::default();
    st.cx = 100;
    st.cy = 360;
    // Con sát nách (dist=100 <= 220) phải thắng cụm 3 con xa (dist=800) để không bị KS!
    let m_close = MobState { mob_id: 1, template_id: 1, hp: 1000, max_hp: 1000, x: 200, y: 360, x_first: 200, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let m_cluster_a = MobState { mob_id: 2, template_id: 1, hp: 1000, max_hp: 1000, x: 900, y: 360, x_first: 900, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let m_cluster_b = MobState { mob_id: 3, template_id: 1, hp: 1000, max_hp: 1000, x: 940, y: 360, x_first: 940, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let m_cluster_c = MobState { mob_id: 4, template_id: 1, hp: 1000, max_hp: 1000, x: 980, y: 360, x_first: 980, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let list = [&m_close, &m_cluster_a, &m_cluster_b, &m_cluster_c];
    assert_eq!(pick_best_mob(&st, &list, 60, 60, true).unwrap().mob_id, 1);
    assert_eq!(pick_best_mob(&st, &list, 60, 60, false).unwrap().mob_id, 1);
    // Quái trong tầm ưu tiên tuyệt đối (0 bước di chuyển)
    let m_near = MobState { mob_id: 5, template_id: 1, hp: 500, max_hp: 1000, x: 140, y: 360, x_first: 140, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let list2 = [&m_close, &m_cluster_a, &m_cluster_b, &m_cluster_c, &m_near];
    assert_eq!(pick_best_mob(&st, &list2, 60, 60, true).unwrap().mob_id, 5);
}

#[test]
fn ks_gold_hp_threshold_and_rival_gating_rules() {
    assert!(is_mob_above_ks_threshold(1000, 1000, 50));
    assert!(is_mob_above_ks_threshold(500, 1000, 50));
    assert!(!is_mob_above_ks_threshold(499, 1000, 50));
    assert!(is_mob_above_ks_threshold(1, 1000, 0));

    let mut st = SessionState::default();
    st.char_id = 123;
    st.cx = 100;
    st.cy = 360;
    let m_low = MobState { mob_id: 1, template_id: 1, hp: 400, max_hp: 1000, x: 110, y: 360, x_first: 110, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let m_half = MobState { mob_id: 2, template_id: 1, hp: 520, max_hp: 1000, x: 115, y: 360, x_first: 115, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let m_fresh = MobState { mob_id: 3, template_id: 1, hp: 1000, max_hp: 1000, x: 130, y: 360, x_first: 130, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let all = [&m_low, &m_half, &m_fresh];

    st.others.push(crate::state::OtherCharState {
        char_id: 456, clan_id: -1, name: "Rival".into(), gender: 0, type_pk: 0, hp: 10_000, max_hp: 10_000, x: 200, y: 360, is_die: false,
    });
    let (p_afk, pool_afk, ks_afk) = select_combat_target(&st, &all, 100, 100, true, 50, 5000).unwrap();
    assert!(!ks_afk);
    assert_eq!(pool_afk.len(), 3);
    assert!(matches!(p_afk.mob_id, 1 | 2));

    st.rival_attack_until_ms = 5000 + RIVAL_ATTACK_WINDOW_MS;
    let (p_ks, pool_ks, ks_on) = select_combat_target(&st, &all, 100, 100, true, 50, 6000).unwrap();
    assert!(ks_on);
    assert_eq!(pool_ks.len(), 2);
    assert!(!pool_ks.iter().any(|m| m.mob_id == 1));
    assert_eq!(p_ks.mob_id, 3);

    let m_low2 = MobState { mob_id: 4, template_id: 1, hp: 200, max_hp: 1000, x: 200, y: 360, x_first: 200, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let only_low = [&m_low, &m_low2];
    let (p_fb, _, ks_fb) = select_combat_target(&st, &only_low, 100, 100, true, 50, 6000).unwrap();
    assert!(ks_fb);
    assert_eq!(p_fb.mob_id, 4);
}
