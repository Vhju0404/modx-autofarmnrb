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
        m.items.insert(0, ItemTemplateMeta { id: 0, item_type: 0, gender: 0, name: "Ao".into(), level: 1, str_require: 0, icon_id: 1, is_up_to_up: false });
        m.items.insert(225, ItemTemplateMeta { id: 225, item_type: 27, gender: 3, name: "Manh".into(), level: 0, str_require: 0, icon_id: 2, is_up_to_up: true });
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
        m.items.insert(381, ItemTemplateMeta { id: 381, item_type: 29, gender: 3, name: "Cuong No".into(), level: 0, str_require: 0, icon_id: 2754, is_up_to_up: true });
        m.items.insert(999, ItemTemplateMeta { id: 999, item_type: 27, gender: 3, name: "NoIcon".into(), level: 0, str_require: 0, icon_id: -1, is_up_to_up: true });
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
        m.items.insert(19, ItemTemplateMeta { id: 19, item_type: 12, gender: 3, name: "NR 6 sao".into(), level: 0, str_require: 0, icon_id: 1, is_up_to_up: false });
        m.items.insert(225, ItemTemplateMeta { id: 225, item_type: 15, gender: 3, name: "Manh da vun".into(), level: 0, str_require: 0, icon_id: 2, is_up_to_up: true });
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

#[test]
fn sell_trash_protects_huy_diet_upgraded_socketed_new_skh_and_stops_at_min_free() {
    let world = SharedWorld::load(Path::new("."));
    {
        let mut m = world.meta.write().unwrap();
        m.items.insert(0, ItemTemplateMeta { id: 0, item_type: 0, gender: 0, name: "Áo vải 3 lỗ".into(), level: 1, str_require: 0, icon_id: 1, is_up_to_up: false });
        m.items.insert(231, ItemTemplateMeta { id: 231, item_type: 0, gender: 0, name: "Áo vàng Goku".into(), level: 10, str_require: 0, icon_id: 2, is_up_to_up: false });
        m.items.insert(555, ItemTemplateMeta { id: 555, item_type: 0, gender: 0, name: "Áo Thần Linh".into(), level: 13, str_require: 0, icon_id: 3, is_up_to_up: false });
        m.items.insert(657, ItemTemplateMeta { id: 657, item_type: 2, gender: 0, name: "Găng Hủy Diệt".into(), level: 14, str_require: 0, icon_id: 4, is_up_to_up: false });
        m.items.insert(1054, ItemTemplateMeta { id: 1054, item_type: 2, gender: 0, name: "Găng Thiên Sứ".into(), level: 15, str_require: 0, icon_id: 5, is_up_to_up: false });
        m.items.insert(691, ItemTemplateMeta { id: 691, item_type: 1, gender: 0, name: "Quần đi biển".into(), level: 1, str_require: 0, icon_id: 6, is_up_to_up: false });
        m.items.insert(171, ItemTemplateMeta { id: 171, item_type: 0, gender: 2, name: "Áo khoác Xayda".into(), level: 5, str_require: 0, icon_id: 7, is_up_to_up: false });
    }
    let mut p = TrainProfile::default();
    assert!(!p.auto_sell_trash, "auto_sell_trash must default to false");
    p.auto_sell_trash = true;
    p.min_keep_stars = 3;
    p.nrb_min_free_bag_slots = 2;

    let g_hd_plus4 = ItemSlot {
        index_ui: 0,
        template_id: 657,
        quantity: 1,
        options: vec![
            ItemOption { id: 0, param: 13093 },
            ItemOption { id: 72, param: 4 },
            ItemOption { id: 21, param: 80 },
            ItemOption { id: 30, param: 0 },
        ],
    };
    let ao_tl = ItemSlot {
        index_ui: 1,
        template_id: 555,
        quantity: 1,
        options: vec![ItemOption { id: 47, param: 500 }, ItemOption { id: 21, param: 15 }],
    };
    let g_ts = ItemSlot {
        index_ui: 2,
        template_id: 1054,
        quantity: 1,
        options: vec![ItemOption { id: 0, param: 15000 }],
    };
    let quan_bien = ItemSlot {
        index_ui: 3,
        template_id: 691,
        quantity: 1,
        options: vec![ItemOption { id: 6, param: 1000 }],
    };
    let ao_goku_plus2 = ItemSlot {
        index_ui: 4,
        template_id: 231,
        quantity: 1,
        options: vec![ItemOption { id: 47, param: 255 }, ItemOption { id: 72, param: 2 }],
    };
    let ao_socketed_star = ItemSlot {
        index_ui: 5,
        template_id: 0,
        quantity: 1,
        options: vec![ItemOption { id: 47, param: 5 }, ItemOption { id: 102, param: 1 }, ItemOption { id: 107, param: 2 }],
    };
    let ao_new_skh_gohan = ItemSlot {
        index_ui: 6,
        template_id: 0,
        quantity: 1,
        options: vec![ItemOption { id: 47, param: 5 }, ItemOption { id: 233, param: 0 }],
    };
    let ao_empty_opts = ItemSlot { index_ui: 7, template_id: 0, quantity: 1, options: vec![] };
    let ao_white_1star = ItemSlot {
        index_ui: 8,
        template_id: 0,
        quantity: 1,
        options: vec![ItemOption { id: 47, param: 3 }, ItemOption { id: 107, param: 1 }],
    };
    let ao_white_3star = ItemSlot {
        index_ui: 9,
        template_id: 0,
        quantity: 1,
        options: vec![ItemOption { id: 47, param: 3 }, ItemOption { id: 107, param: 3 }],
    };

    assert!(!is_slot_safe_trash_to_sell(&g_hd_plus4, &p, &world));
    assert!(!is_slot_safe_trash_to_sell(&ao_tl, &p, &world));
    assert!(!is_slot_safe_trash_to_sell(&g_ts, &p, &world));
    assert!(!is_slot_safe_trash_to_sell(&quan_bien, &p, &world));
    assert!(!is_slot_safe_trash_to_sell(&ao_goku_plus2, &p, &world));
    assert!(!is_slot_safe_trash_to_sell(&ao_socketed_star, &p, &world));
    assert!(!is_slot_safe_trash_to_sell(&ao_new_skh_gohan, &p, &world));
    assert!(!is_slot_safe_trash_to_sell(&ao_empty_opts, &p, &world));
    assert!(!is_slot_safe_trash_to_sell(&ao_white_3star, &p, &world));
    assert!(is_slot_safe_trash_to_sell(&ao_white_1star, &p, &world));

    // Khi đã đủ 2 ô trống (min_free=2), step_sell_trash phải DỪNG NGAY không bán nốt món rác trắng còn lại!
    let mut st = SessionState::default();
    st.map_id = SANTA_MAP_ID;
    st.shop_open = true;
    st.bag = vec![Some(g_hd_plus4), Some(ao_white_1star.clone()), None, None];
    let mut runner = ShopBagRunner::default();
    let mut nav = Navigator::default();
    let mut out = Vec::new();
    let (done, _) = runner.step_task(BagShopTask::SellTrash, &mut st, &p, &world, &mut nav, 5000, &mut out);
    assert!(done, "must stop selling immediately once free_bag_slots >= min_free");
    assert!(out.is_empty(), "must not emit sale_item when bag already has enough free slots");

    // Khi chỉ còn 1 ô trống: Login Baseline Bag Guard bảo vệ 100% Áo vàng Goku (0 sao) mang sẵn từ lúc đăng nhập,
    // chỉ bán món đồ trắng MỚI RỚT thêm trong phiên (và blacklist nếu server từ chối bán)!
    let mut st2 = SessionState::default();
    st2.map_id = SANTA_MAP_ID;
    st2.shop_open = true;
    let ao_goku_login = ItemSlot {
        index_ui: 0,
        template_id: 231,
        quantity: 1,
        options: vec![ItemOption { id: 47, param: 255 }],
    };
    st2.bag = vec![Some(ao_goku_login.clone()), Some(ao_tl.clone()), None];
    let mut runner2 = ShopBagRunner::default();
    runner2.ensure_login_bag_baseline(&st2, &world);
    // Chỉ có Áo vàng Goku lúc mới login + Áo Thần Linh -> tuyệt đối không bán gì!
    let (done_base, _) = runner2.step_task(BagShopTask::SellTrash, &mut st2, &p, &world, &mut nav, 5500, &mut out);
    assert!(done_base && out.is_empty(), "login baseline Áo vàng Goku must NEVER be sold even if 0-star white");

    // Trong phiên farm nhặt thêm 1 rác trắng mới ở slot 2 (còn 0 ô trống) -> chỉ bán slot 2, giữ nguyên slot 0 Áo vàng Goku!
    let ao_new_drop = ItemSlot { index_ui: 2, ..ao_white_1star };
    st2.bag = vec![Some(ao_goku_login.clone()), Some(ao_tl.clone()), Some(ao_new_drop)];
    st2.shop_open = true;
    let (done2, _) = runner2.step_task(BagShopTask::SellTrash, &mut st2, &p, &world, &mut nav, 6000, &mut out);
    assert!(!done2);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, 7);
    assert_eq!(out[0].data, vec![0, 1, 0, 2], "must only sell newly dropped slot 2, never baseline slot 0");
    runner2.on_server_text("Không thể bán vật phẩm này", &st2, 6200);
    out.clear();
    let (done3, _) = runner2.step_task(BagShopTask::SellTrash, &mut st2, &p, &world, &mut nav, 7000, &mut out);
    assert!(done3, "unsellable slot must be blacklisted and finish SellTrash without infinite loop");
    assert!(out.is_empty());

    // Bản sao thứ 2 y hệt Áo vàng Goku lúc login -> chỉ được bán bản sao dư (slot 2), giữ chặt bản gốc (slot 0)!
    let ao_goku_dup = ItemSlot { index_ui: 2, ..ao_goku_login.clone() };
    st2.bag = vec![Some(ao_goku_login), Some(ao_tl), Some(ao_goku_dup)];
    st2.shop_open = true;
    let (done4, _) = runner2.step_task(BagShopTask::SellTrash, &mut st2, &p, &world, &mut nav, 8000, &mut out);
    assert!(!done4);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].data, vec![0, 1, 0, 2], "multiset baseline must reserve slot 0 and only touch surplus slot 2");
}

#[test]
fn explicit_drop_by_id_drops_id_zero_and_existing_login_white_equip_while_blocking_valuables() {
    let world = SharedWorld::load(Path::new("."));
    {
        let mut m = world.meta.write().unwrap();
        m.items.insert(0, ItemTemplateMeta { id: 0, item_type: 0, gender: 0, name: "Áo vải 3 lỗ".into(), level: 1, str_require: 0, icon_id: 1, is_up_to_up: false });
        m.items.insert(171, ItemTemplateMeta { id: 171, item_type: 0, gender: 2, name: "Áo khoác Xayda".into(), level: 5, str_require: 0, icon_id: 7, is_up_to_up: false });
        m.items.insert(657, ItemTemplateMeta { id: 657, item_type: 2, gender: 0, name: "Găng Hủy Diệt".into(), level: 14, str_require: 0, icon_id: 4, is_up_to_up: false });
    }
    let mut st = SessionState::default();
    st.bag = vec![
        Some(ItemSlot { index_ui: 0, template_id: 657, quantity: 1, options: vec![ItemOption { id: 0, param: 13093 }, ItemOption { id: 72, param: 4 }] }),
        Some(ItemSlot { index_ui: 1, template_id: 0, quantity: 1, options: vec![ItemOption { id: 47, param: 5 }] }),
        Some(ItemSlot { index_ui: 2, template_id: 171, quantity: 1, options: vec![ItemOption { id: 47, param: 92 }] }),
    ];
    // Parse từ JSON profile để kiểm tra id == 0 không bị rớt ở tầng profile.rs!
    let v = serde_json::json!({"settings":{"auto_drop_items":true,"drop_item_ids":[657, 0, 171]}});
    let p = TrainProfile::from_wrapper_value(&v);
    assert!(p.drop_item_ids.contains(&0), "profile must preserve id=0 (Áo vải 3 lỗ)");

    let mut runner = ShopBagRunner::default();
    runner.ensure_login_bag_baseline(&st, &world); // có sẵn lúc login!
    let mut out = Vec::new();
    runner.tick_passive(&mut st, &p, &world, 1000, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, -43);
    assert_eq!(out[0].data, vec![1, 1, 1], "must skip HD[+4] slot 0 and drop explicit id=0 at slot 1 even if present at login");
}

#[test]
fn santa_tdlt_three_variants_cost_guard_buy_packet_and_alt_spec_retry() {
    use crate::bot::profile::{ITEM_TDLT_2, ITEM_TDLT_3};
    use crate::bot::shop_bag_helpers::{normalize_tdlt_item_id, tdlt_min_gems, tdlt_required_gems};
    use crate::state::ShopItemEntry;

    assert_eq!(normalize_tdlt_item_id(ITEM_TDLT), ITEM_TDLT);
    assert_eq!(normalize_tdlt_item_id(ITEM_TDLT_2), ITEM_TDLT_2);
    assert_eq!(normalize_tdlt_item_id(ITEM_TDLT_3), ITEM_TDLT_3);
    assert_eq!(normalize_tdlt_item_id(999), ITEM_TDLT);
    assert_eq!(normalize_tdlt_item_id(0), ITEM_TDLT);
    assert_eq!((tdlt_min_gems(ITEM_TDLT), tdlt_min_gems(ITEM_TDLT_2), tdlt_min_gems(ITEM_TDLT_3)), (1, 9, 22));

    let p_bad = TrainProfile::from_wrapper_value(&serde_json::json!({"settings":{"tdlt_item_id":999}}));
    assert_eq!(p_bad.tdlt_item_id, ITEM_TDLT, "invalid tdlt_item_id must normalize to 521");

    let world = SharedWorld::load(Path::new("."));
    let mut nav = Navigator::default();

    // 1. Chọn TĐLT 2 (1523 · 9 ngọc) nhưng chỉ có 8 ngọc -> cấm đi Santa vô ích!
    let mut p = TrainProfile::from_wrapper_value(&serde_json::json!({"settings":{"train_mode":"tdlt","auto_buy_tdlt":true,"tdlt_item_id":1523}}));
    assert_eq!(p.tdlt_item_id, ITEM_TDLT_2);
    let mut st = SessionState::default();
    st.bag = vec![None, None];
    st.luong = 8;
    let mut runner = ShopBagRunner::default();
    let mut out = Vec::new();
    assert_eq!(runner.detect_task(&st, &p, &world, false, 1000, &mut out), BagShopTask::None);

    // Đủ 9 ngọc -> kích hoạt BuyTdlt và gửi đúng buy_item(1, 1523, 0)!
    st.luong = 9;
    assert_eq!(runner.detect_task(&st, &p, &world, false, 1500, &mut out), BagShopTask::BuyTdlt);
    st.map_id = SANTA_MAP_ID;
    st.shop_open = true;
    st.shop_items = vec![
        ShopItemEntry { tab: 2, template_id: ITEM_TDLT, buy_coin: 0, buy_gold: 1, is_buy_spec: false, icon_spec: 0, buy_spec: 0, options: vec![] },
        ShopItemEntry { tab: 2, template_id: ITEM_TDLT_2, buy_coin: 0, buy_gold: 9, is_buy_spec: false, icon_spec: 0, buy_spec: 0, options: vec![] },
        ShopItemEntry { tab: 2, template_id: ITEM_TDLT_3, buy_coin: 0, buy_gold: 22, is_buy_spec: false, icon_spec: 0, buy_spec: 0, options: vec![] },
    ];
    let (done, lbl) = runner.step_task(BagShopTask::BuyTdlt, &mut st, &p, &world, &mut nav, 2000, &mut out);
    assert!(!done && lbl.contains("200p"));
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, 6);
    assert_eq!(out[0].data, vec![1, (ITEM_TDLT_2 >> 8) as u8, (ITEM_TDLT_2 & 0xff) as u8]);

    // 2. Chọn TĐLT 3 (1524 · 22 ngọc): 21 ngọc chặn, 22 ngọc gửi đúng buy_item(1, 1524, 0)!
    p.tdlt_item_id = ITEM_TDLT_3;
    let mut runner3 = ShopBagRunner::default();
    st.luong = 21;
    st.luong_khoa = 0;
    out.clear();
    assert_eq!(runner3.detect_task(&st, &p, &world, false, 3000, &mut out), BagShopTask::None);
    st.luong = 22;
    assert_eq!(runner3.detect_task(&st, &p, &world, false, 3500, &mut out), BagShopTask::BuyTdlt);
    let (done3, lbl3) = runner3.step_task(BagShopTask::BuyTdlt, &mut st, &p, &world, &mut nav, 4000, &mut out);
    assert!(!done3 && lbl3.contains("500p"));
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, 6);
    assert_eq!(out[0].data, vec![1, (ITEM_TDLT_3 >> 8) as u8, (ITEM_TDLT_3 & 0xff) as u8]);

    // 3. Fallback Hồng ngọc (buy_type=3) cho 1524: không lệ thuộc ITEM_TDLT (521) cứng!
    let mut st_alt = SessionState::default();
    st_alt.map_id = SANTA_MAP_ID;
    st_alt.shop_open = true;
    st_alt.bag = vec![None, None];
    st_alt.luong = 4;
    st_alt.luong_khoa = 30;
    st_alt.shop_items = vec![
        ShopItemEntry { tab: 2, template_id: ITEM_TDLT_3, buy_coin: 0, buy_gold: 22, is_buy_spec: false, icon_spec: 0, buy_spec: 0, options: vec![] },
        ShopItemEntry { tab: 3, template_id: ITEM_TDLT_3, buy_coin: 0, buy_gold: 0, is_buy_spec: true, icon_spec: 7743, buy_spec: 22, options: vec![] },
    ];
    assert_eq!(tdlt_required_gems(&st_alt, ITEM_TDLT_3), 22);
    assert_eq!(resolve_shop_buy_type(&st_alt, ITEM_TDLT_3, 1), 3, "luong=4 < 22 & luong_khoa=30 >= 22 must choose buy_type=3 immediately");

    // Nếu shop có cả gold và spec mà acc có đủ ngọc xanh (thử buy_type=1 trước) nhưng server chặn -> on_server_text phải mở retry buy_type=3 bằng đúng active 1524!
    st_alt.luong = 25;
    let mut runner_alt = ShopBagRunner::default();
    out.clear();
    let _ = runner_alt.step_task(BagShopTask::BuyTdlt, &mut st_alt, &p, &world, &mut nav, 5000, &mut out);
    assert_eq!(out[0].data[0], 1);
    runner_alt.on_server_text("Bạn không đủ ngọc để thực hiện", &st_alt, 5200);
    out.clear();
    let _ = runner_alt.step_task(BagShopTask::BuyTdlt, &mut st_alt, &p, &world, &mut nav, 6000, &mut out);
    assert_eq!(out.len(), 1, "must retry with buy_type=3 on active 1524 instead of checking hardcoded 521");
    assert_eq!(out[0].data, vec![3, (ITEM_TDLT_3 >> 8) as u8, (ITEM_TDLT_3 & 0xff) as u8]);

    // 4. Tiếp cận Santa ở Map 5 không nhảy cóc 950px 1 gói (tránh RESET_POINT khi hết TĐLT) + thử lại 1 lần nếu server im lặng (fallback 521 khi túi chưa có 521)!
    let mut st_walk = SessionState::default();
    st_walk.map_id = SANTA_MAP_ID;
    st_walk.cx = 30;
    st_walk.cy = 408;
    st_walk.luong = 30;
    st_walk.bag = vec![None, None];
    st_walk.npcs.push(crate::state::NpcState { template_id: SANTA_NPC_ID, x: 984, y: 408, status: 1 });
    let mut runner_walk = ShopBagRunner::default();
    out.clear();
    let (done_w, _) = runner_walk.step_task(BagShopTask::BuyTdlt, &mut st_walk, &p, &world, &mut nav, 1000, &mut out);
    assert!(!done_w && out.len() == 1 && st_walk.cx <= 130, "must step <= 96px toward Santa instead of raw 954px jump, cx={}", st_walk.cx);

    // Mở shop với túi trống (chưa có 521): lần 1 gửi 1524, nếu server im lặng 2.5s -> thử lại lần 2 rơi về 521 (khớp Mod PC) trước khi latch backoff!
    st_walk.shop_open = true;
    out.clear();
    let _ = runner_walk.step_task(BagShopTask::BuyTdlt, &mut st_walk, &p, &world, &mut nav, 2000, &mut out);
    assert_eq!(out[0].data, vec![1, (ITEM_TDLT_3 >> 8) as u8, (ITEM_TDLT_3 & 0xff) as u8]);
    out.clear();
    let (done_r1, _) = runner_walk.step_task(BagShopTask::BuyTdlt, &mut st_walk, &p, &world, &mut nav, 4600, &mut out);
    assert!(!done_r1 && out.is_empty(), "first silent timeout must arm 1 retry instead of immediate 30m backoff");
    let (done_r2, _) = runner_walk.step_task(BagShopTask::BuyTdlt, &mut st_walk, &p, &world, &mut nav, 5300, &mut out);
    assert!(!done_r2 && out.len() == 1);
    assert_eq!(out[0].data, vec![1, (ITEM_TDLT >> 8) as u8, (ITEM_TDLT & 0xff) as u8], "2nd attempt with missing 521 in bag must fallback to 521");
}
