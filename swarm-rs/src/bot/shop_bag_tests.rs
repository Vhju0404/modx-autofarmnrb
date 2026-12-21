use super::*;
use crate::bot::profile::{ITEM_PORATA_1, ITEM_PORATA_3};
use crate::proto::codec::{Packet, Writer};
use crate::proto::rx::handle_packet;
use crate::state::{ItemOption, ItemSlot};
use crate::world::shared::ItemTemplateMeta;
use std::path::Path;

#[test]
fn potential_upgrade_batching() {
    assert_eq!(ShopBagRunner::decide_potential("balanced", 80_000_000, 1000, 50_000, 2000, 0, 0, 0), Some((0, 100)));
    assert_eq!(ShopBagRunner::decide_potential("sd_first", 5_000_000, 50_000, 50_000, 2000, 0, 0, 0), Some((2, 10)));
    assert_eq!(ShopBagRunner::decide_potential("custom", 5_000_000, 200_000, 200_000, 10_000, 100_000, 100_000, 5000), None);
}

#[test]
fn porata_fusion_picks_highest_tier_and_guards_against_unfuse() {
    let world = SharedWorld::load(Path::new("."));
    let mut st = SessionState::default();
    st.char_id = 777;
    st.map_entered_ms = 1000;
    st.is_fused = false;
    st.bag = vec![
        Some(ItemSlot { index_ui: 0, template_id: ITEM_PORATA_1, quantity: 1, options: vec![] }),
        Some(ItemSlot { index_ui: 1, template_id: ITEM_PORATA_3, quantity: 1, options: vec![] }),
    ];
    let mut p = TrainProfile::default();
    p.auto_fusion_porata = true;
    let mut runner = ShopBagRunner::default();
    let mut out = Vec::new();

    runner.tick_passive(&mut st, &p, &world, 2000, &mut out);
    assert!(out.is_empty());

    runner.tick_passive(&mut st, &p, &world, 3000, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, -43);
    assert_eq!(out[0].data, vec![0, 1, 1]);

    out.clear();
    runner.tick_passive(&mut st, &p, &world, 10_000, &mut out);
    assert!(out.is_empty());

    let mut w = Writer::with_capacity(8);
    w.write_i8(4);
    w.write_i32(777);
    let replies = handle_packet(&Packet { cmd: 125, data: w.into_bytes() }, &mut st, &world, 11_000);
    assert!(st.is_fused);
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].cmd, 125);
    assert_eq!(replies[0].data, vec![4]);

    runner.tick_passive(&mut st, &p, &world, 30_000, &mut out);
    assert!(out.is_empty());

    let mut w2 = Writer::with_capacity(8);
    w2.write_i8(1);
    w2.write_i32(777);
    let _ = handle_packet(&Packet { cmd: 125, data: w2.into_bytes() }, &mut st, &world, 31_000);
    assert!(!st.is_fused);
    runner.tick_passive(&mut st, &p, &world, 32_000, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].data, vec![0, 1, 1]);
}

#[test]
fn auto_drop_protects_valuables_and_completes_cmd_minus_43_confirm() {
    let world = SharedWorld::load(Path::new("."));
    {
        let mut m = world.meta.write().unwrap();
        m.items.insert(0, ItemTemplateMeta { id: 0, item_type: 0, gender: 0, name: "Ao".into(), str_require: 0, icon_id: 1 });
        m.items.insert(225, ItemTemplateMeta { id: 225, item_type: 27, gender: 3, name: "Manh".into(), str_require: 0, icon_id: 2 });
    }
    let mut st = SessionState::default();
    st.bag = vec![
        Some(ItemSlot { index_ui: 0, template_id: ITEM_GOLD_BAR, quantity: 5, options: vec![] }),
        Some(ItemSlot { index_ui: 1, template_id: 0, quantity: 1, options: vec![ItemOption { id: 127, param: 0 }] }),
        Some(ItemSlot { index_ui: 2, template_id: 225, quantity: 3, options: vec![] }),
    ];
    let mut p = TrainProfile::default();
    p.auto_drop_items = true;
    p.drop_item_ids = vec![ITEM_GOLD_BAR, 0, 225];
    let mut runner = ShopBagRunner::default();
    let mut out = Vec::new();

    st.pending_drop_confirm = Some((1, 0, 2));
    runner.tick_passive(&mut st, &p, &world, 1500, &mut out);
    assert!(out.is_empty(), "must ignore unsolicited cmd=-43 where=0");
    st.pending_drop_confirm = Some((1, 1, 2));
    runner.tick_passive(&mut st, &p, &world, 1600, &mut out);
    assert!(out.is_empty(), "must ignore unsolicited cmd=-43 without pending_drop_slot");

    runner.tick_passive(&mut st, &p, &world, 2000, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, -43);
    assert_eq!(out[0].data, vec![1, 1, 2]);

    let mut w = Writer::with_capacity(16);
    w.write_i8(1);
    w.write_i8(1);
    w.write_i8(2);
    w.write_utf("Ban co muon vut?");
    let _ = handle_packet(&Packet { cmd: -43, data: w.into_bytes() }, &mut st, &world, 2100);
    assert_eq!(st.pending_drop_confirm, Some((1, 1, 2)));

    out.clear();
    runner.tick_passive(&mut st, &p, &world, 2200, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, -43);
    assert_eq!(out[0].data, vec![2, 1, 2]);
}

#[test]
fn auto_use_items_respects_buff_icon_and_interval() {
    let world = SharedWorld::load(Path::new("."));
    {
        let mut m = world.meta.write().unwrap();
        m.items.insert(381, ItemTemplateMeta { id: 381, item_type: 29, gender: 3, name: "Cuong No".into(), str_require: 0, icon_id: 2754 });
        m.items.insert(999, ItemTemplateMeta { id: 999, item_type: 27, gender: 3, name: "NoIcon".into(), str_require: 0, icon_id: -1 });
    }
    let mut st = SessionState::default();
    st.map_entered_ms = 1000;
    st.bag = vec![
        Some(ItemSlot { index_ui: 0, template_id: ITEM_PORATA_1, quantity: 1, options: vec![] }),
        Some(ItemSlot { index_ui: 1, template_id: 381, quantity: 5, options: vec![] }),
        Some(ItemSlot { index_ui: 2, template_id: 999, quantity: 5, options: vec![] }),
    ];
    let mut p = TrainProfile::default();
    p.auto_use_items = true;
    p.use_item_ids = vec![ITEM_PORATA_1, 381, 999];
    p.use_item_interval_sec = 30;
    let mut runner = ShopBagRunner::default();
    let mut out = Vec::new();

    runner.tick_passive(&mut st, &p, &world, 3000, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].data, vec![0, 1, 1]);

    st.item_times.insert(2754, 60_000);
    out.clear();
    runner.tick_passive(&mut st, &p, &world, 4000, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].data, vec![0, 1, 2]);

    out.clear();
    runner.tick_passive(&mut st, &p, &world, 20_000, &mut out);
    assert!(out.is_empty());

    runner.tick_passive(&mut st, &p, &world, 34_500, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].data, vec![0, 1, 2]);

    out.clear();
    runner.tick_passive(&mut st, &p, &world, 61_000, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].data, vec![0, 1, 1]);

    p.use_item_interval_sec = 600;
    out.clear();
    runner.tick_passive(&mut st, &p, &world, 70_000, &mut out);
    assert!(out.is_empty());
    runner.tick_passive(&mut st, &p, &world, 76_500, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].data, vec![0, 1, 1]);
}

#[test]
fn expired_tdlt_triggers_buy_and_undroppable_slot_does_not_starve_next_slot() {
    use crate::bot::combat::should_pick_ground_item;
    use crate::bot::shop_bag_helpers::{is_tdlt_slot_usable, tdlt_remaining_minutes};
    use crate::state::{MobState, ShopItemEntry};

    let world = SharedWorld::load(Path::new("."));
    {
        let mut m = world.meta.write().unwrap();
        m.items.insert(19, ItemTemplateMeta { id: 19, item_type: 12, gender: 3, name: "NR 6 sao".into(), str_require: 0, icon_id: 1 });
        m.items.insert(225, ItemTemplateMeta { id: 225, item_type: 15, gender: 3, name: "Manh da vun".into(), str_require: 0, icon_id: 2 });
    }

    // 1. TĐLT #521 còn 0 phút (OPT 1 = 0) phải bị coi là hết hạn -> gọi BuyTdlt dù túi đầy 0 ô trống!
    let mut st = SessionState::default();
    st.luong = 0;
    st.luong_khoa = 18;
    st.bag = vec![
        Some(ItemSlot { index_ui: 0, template_id: ITEM_TDLT, quantity: 1, options: vec![ItemOption { id: 1, param: 0 }] }),
    ];
    assert_eq!(tdlt_remaining_minutes(st.bag[0].as_ref().unwrap()), Some(0));
    assert!(!is_tdlt_slot_usable(st.bag[0].as_ref().unwrap(), false));
    let mut p = TrainProfile::default();
    p.train_mode = "tdlt".into();
    p.auto_buy_tdlt = true;
    let mut runner = ShopBagRunner::default();
    let mut out = Vec::new();
    let task = runner.detect_task(&st, &p, &world, false, 5000, &mut out);
    assert_eq!(task, BagShopTask::BuyTdlt);
    assert!(out.is_empty(), "must not spam useItem on 0-minute TDLT");

    // 2. Shop có cả bán Ngọc xanh (buy_gold) và Hồng ngọc (buy_spec) -> khi luong=0 & luong_khoa>0 ưu tiên buyType=3
    st.shop_items.push(ShopItemEntry { tab: 0, template_id: ITEM_TDLT, buy_coin: 0, buy_gold: 1, is_buy_spec: false, icon_spec: 0, buy_spec: 0, options: vec![] });
    st.shop_items.push(ShopItemEntry { tab: 1, template_id: ITEM_TDLT, buy_coin: 0, buy_gold: 0, is_buy_spec: true, icon_spec: 7743, buy_spec: 1, options: vec![] });
    assert_eq!(resolve_shop_buy_type(&st, ITEM_TDLT, 1), 3);

    // 3. Vứt đồ: slot 0 (#19) không vứt được -> timeout 1.8s bị blacklist, lập tức chuyển sang vứt slot 1 (#225)!
    st.bag = vec![
        Some(ItemSlot { index_ui: 0, template_id: 19, quantity: 1, options: vec![] }),
        Some(ItemSlot { index_ui: 1, template_id: 225, quantity: 5, options: vec![] }),
    ];
    p.auto_drop_items = true;
    p.drop_item_ids = vec![19, 225];
    p.pick_all = true;
    // Không được nhặt lại item trong drop_item_ids!
    let (want_repick, _, _, _) = should_pick_ground_item(225, 15, &p);
    assert!(!want_repick, "must not re-pick items in drop_item_ids");

    out.clear();
    runner.tick_passive(&mut st, &p, &world, 10_000, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].data, vec![1, 1, 0]); // thử slot 0

    // Server không gửi -43 sau 2s -> blacklist slot 0 và vứt ngay slot 1 (#225)
    out.clear();
    runner.tick_passive(&mut st, &p, &world, 12_100, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].data, vec![1, 1, 1]); // chuyển sang slot 1!

    // 4. Tính quái: -9 (hp=0) trước -12 + đổi mục tiêu sang quái B vẫn đếm ĐÚNG 1 mạng cho quái A (không rớt, không x2)
    let mut st2 = SessionState::default();
    st2.char_id = 99;
    st2.mobs.push(MobState { mob_id: 0, template_id: 1, hp: 500, max_hp: 500, x: 100, y: 300, x_first: 100, y_first: 300, status: 5, level_boss: 0, is_boss: false, is_die: false });
    st2.mobs.push(MobState { mob_id: 1, template_id: 1, hp: 500, max_hp: 500, x: 120, y: 300, x_first: 120, y_first: 300, status: 5, level_boss: 0, is_boss: false, is_die: false });
    st2.recent_attacked_mobs.insert(0, 1000);
    st2.recent_attacked_mobs.insert(1, 1380);
    st2.last_attack_mob_ids = vec![1]; // đã chuyển sang đánh quái 1!
    st2.last_attack_sent_ms = 1380;

    let mut b9 = vec![0u8];
    b9.extend_from_slice(&0i64.to_be_bytes());
    let _ = handle_packet(&Packet { cmd: -9, data: b9 }, &mut st2, &world, 1450);
    assert_eq!(st2.mobs_killed, 0);

    let b12 = vec![0u8];
    let _ = handle_packet(&Packet { cmd: -12, data: b12.clone() }, &mut st2, &world, 1460);
    assert_eq!(st2.mobs_killed, 1, "delayed -12 after -9(hp=0) and target switch must count exactly 1");

    // Gói -12 lặp lại cùng mob không được đếm x2
    let _ = handle_packet(&Packet { cmd: -12, data: b12 }, &mut st2, &world, 1470);
    assert_eq!(st2.mobs_killed, 1, "duplicate -12 must not double-count");
}
