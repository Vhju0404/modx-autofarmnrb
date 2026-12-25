use super::*;
use crate::bot::nrb_inventory::ITEM_NRB_POUCH_DEFAULT;
use crate::state::{ItemSlot, NpcState, OtherCharState};
use crate::world::shared::{MapGrid, T_TOP};

fn make_flat_grid(tmw: u16, tmh: u16, floor_row: u16) -> (Arc<MapGrid>, Vec<i32>) {
    let total = (tmw as usize) * (tmh as usize);
    let grid = Arc::new(MapGrid { tmw, tmh, maps: vec![0; total] });
    let mut types = vec![0i32; total];
    for x in 0..tmw as usize {
        types[(floor_row as usize) * (tmw as usize) + x] = T_TOP;
    }
    (grid, types)
}

#[test]
fn strict_char_id_rejects_zero_and_mismatch() {
    let mut eng = TradeEngine::default();
    eng.assign(
        TradeAssignment {
            session_id: "s1".into(),
            role: "receiver".into(),
            partner_char_id: 777001,
            partner_char_name: "FarmA".into(),
            target_item_ids: vec![ITEM_NRB_POUCH_DEFAULT],
            ..Default::default()
        },
        1000,
    );
    assert!(eng.should_accept_invite(777001));
    assert!(!eng.should_accept_invite(777002));
    assert!(!eng.should_accept_invite(0));
}

#[test]
fn rejects_assign_without_partner_char_id() {
    let mut eng = TradeEngine::default();
    eng.assign(
        TradeAssignment {
            session_id: "s2".into(),
            partner_char_id: 0,
            partner_char_name: "OnlyName".into(),
            ..Default::default()
        },
        1000,
    );
    assert!(!eng.is_active());
}

#[test]
fn verify_partner_offer_rejects_unlisted_item() {
    assert!(verify_partner_offer_multi(&[1958], &[(1958, 1)]).is_ok());
    assert!(verify_partner_offer_multi(&[1958], &[(1958, 1), (999, 1)]).is_err());
    assert!(verify_partner_offer_multi(&[1958], &[]).is_err());
}

#[test]
fn put_item_sends_zero_wire_qty_for_non_stackable_nrb_pouch() {
    let mut eng = TradeEngine::default();
    eng.assign(
        TradeAssignment {
            session_id: "s5".into(),
            role: "giver".into(),
            partner_char_id: 777001,
            target_item_ids: vec![1958],
            max_slots: 8,
            ..Default::default()
        },
        1000,
    );
    let mut st = SessionState::default();
    st.trade.open = true;
    st.trade.partner_id = 777001;
    st.bag = vec![
        Some(ItemSlot { template_id: 1958, quantity: 1, index_ui: 0, options: vec![] }),
        Some(ItemSlot { template_id: 1958, quantity: 1, index_ui: 1, options: vec![] }),
    ];
    let profile = TrainProfile::default();
    let mut nav = Navigator::default();
    let graph = Arc::new(MapGraph::nro_default());
    let world = SharedWorld::load(std::path::Path::new("."));
    let mut pkts = Vec::new();
    let mut out = Vec::new();
    eng.tick(&mut st, &profile, &mut nav, &graph, &world, 1500, &mut pkts, &mut out);
    assert_eq!(pkts.len(), 1);
    assert_eq!(pkts[0].cmd, -86);
    assert_eq!(pkts[0].data[0], 2);
    assert_eq!(pkts[0].data[1], 0);
    let q0 = i32::from_be_bytes([pkts[0].data[2], pkts[0].data[3], pkts[0].data[4], pkts[0].data[5]]);
    assert_eq!(q0, 0);
}

#[test]
fn receiver_does_not_lock_before_partner_locks_valid_pouch() {
    let mut eng = TradeEngine::default();
    eng.assign(
        TradeAssignment {
            session_id: "s4".into(),
            role: "receiver".into(),
            partner_char_id: 666001,
            target_item_ids: vec![1958],
            ..Default::default()
        },
        1000,
    );
    let mut st = SessionState::default();
    st.trade.open = true;
    st.trade.partner_id = 666001;
    let profile = TrainProfile { role: "receiver".into(), ..Default::default() };
    let mut nav = Navigator::default();
    let graph = Arc::new(MapGraph::nro_default());
    let world = SharedWorld::load(std::path::Path::new("."));
    let mut pkts = Vec::new();
    let mut out = Vec::new();
    eng.tick(&mut st, &profile, &mut nav, &graph, &world, 1100, &mut pkts, &mut out);
    assert_eq!(eng.sub, TradeSub::WaitLockAndVerify);
    pkts.clear();
    eng.tick(&mut st, &profile, &mut nav, &graph, &world, 2100, &mut pkts, &mut out);
    assert!(pkts.is_empty());
    st.trade.friend_locked = true;
    st.trade.friend_items = vec![(999, 1)];
    eng.tick(&mut st, &profile, &mut nav, &graph, &world, 2200, &mut pkts, &mut out);
    assert!(!eng.is_active());
    assert!(!pkts.is_empty() && pkts[0].cmd == -86 && pkts[0].data[0] == 3);
}

#[test]
fn regression_chest_withdraw_waits_for_ack_under_1s_lag_and_clears_skip_on_compaction() {
    let mut eng = TradeEngine::default();
    eng.assign(
        TradeAssignment {
            session_id: "s_chest_lag".into(),
            role: "giver".into(),
            partner_char_id: 900020,
            target_item_ids: vec![1958],
            meet_map_id: MAP_DAO_KAME,
            pre_action: "withdraw_items".into(),
            ..Default::default()
        },
        1000,
    );
    let (grid, types) = make_flat_grid(30, 16, 14);
    let mut st = SessionState::default();
    st.char_id = 800020;
    st.gender = 0;
    st.map_id = 21;
    st.map_entered_ms = 500;
    st.cx = 240;
    st.cy = 336;
    st.map_grid = Some(grid);
    st.tile_types = types;
    st.npcs.push(NpcState { template_id: 3, status: 1, x: 240, y: 336 });
    st.bag = vec![None, None, None, None];
    st.box_items = vec![
        Some(ItemSlot { template_id: 1958, quantity: 2, index_ui: 0, options: vec![] }),
        Some(ItemSlot { template_id: 1958, quantity: 1, index_ui: 1, options: vec![] }),
    ];

    let profile = TrainProfile::default();
    let mut nav = Navigator::default();
    let graph = Arc::new(MapGraph::nro_default());
    let world = SharedWorld::load(std::path::Path::new("."));

    let mut pkts = Vec::new();
    let mut out = Vec::new();
    eng.tick(&mut st, &profile, &mut nav, &graph, &world, 1500, &mut pkts, &mut out);
    assert!(pkts.iter().any(|p| p.cmd == 33));

    pkts.clear();
    eng.tick(&mut st, &profile, &mut nav, &graph, &world, 2200, &mut pkts, &mut out);
    assert!(pkts.iter().any(|p| p.cmd == -40 && p.data == vec![0, 0]));

    pkts.clear();
    eng.tick(&mut st, &profile, &mut nav, &graph, &world, 3100, &mut pkts, &mut out);
    assert!(pkts.is_empty(), "must wait up to 2.5s for real server ACK instead of skipping slot 0");

    st.bag[0] = st.box_items.remove(0);
    st.box_items.push(None);
    eng.tick(&mut st, &profile, &mut nav, &graph, &world, 3300, &mut pkts, &mut out);
    pkts.clear();
    eng.tick(&mut st, &profile, &mut nav, &graph, &world, 3700, &mut pkts, &mut out);
    assert!(pkts.iter().any(|p| p.cmd == -40 && p.data == vec![0, 0]), "must withdraw compacted slot 0!");
}

#[test]
fn regression_zone_update_minus1_exits_approach_and_avoids_failed_zone() {
    let mut eng = TradeEngine::default();
    eng.assign(
        TradeAssignment {
            session_id: "s_zfail".into(),
            role: "receiver".into(),
            partner_char_id: 800021,
            target_item_ids: vec![1958],
            meet_map_id: MAP_DAO_KAME,
            meet_zone_id: 7,
            is_zone_picker: true,
            ..Default::default()
        },
        1000,
    );
    let (grid, types) = make_flat_grid(40, 16, 14);
    let mut st = SessionState::default();
    st.char_id = 900021;
    st.map_id = MAP_DAO_KAME;
    st.zone_id = 7;
    st.map_entered_ms = 500;
    st.cx = 300;
    st.cy = 336;
    st.map_grid = Some(grid);
    st.tile_types = types;

    let profile = TrainProfile { role: "receiver".into(), ..Default::default() };
    let mut nav = Navigator::default();
    let graph = Arc::new(MapGraph::nro_default());
    let world = SharedWorld::load(std::path::Path::new("."));

    let mut pkts = Vec::new();
    let mut out = Vec::new();
    eng.tick(&mut st, &profile, &mut nav, &graph, &world, 1500, &mut pkts, &mut out);
    eng.tick(&mut st, &profile, &mut nav, &graph, &world, 1700, &mut pkts, &mut out);
    assert_eq!(eng.sub, TradeSub::ApproachPartner);

    // Go sends trade_zone_update(meet_zone_id=-1, avoid_zones=[7]) -> Receiver MUST exit ApproachPartner & clear zone_locked_sent!
    eng.on_zone_update("s_zfail", MAP_DAO_KAME, -1, &[7], 7, 4000);
    assert_eq!(eng.sub, TradeSub::FindOrJoinZone);
    assert!(!eng.zone_locked_sent);

    st.zones = vec![
        crate::state::ZoneEntry { zone_id: 7, num_players: 0, max_players: 15 },
        crate::state::ZoneEntry { zone_id: 8, num_players: 1, max_players: 15 },
    ];
    st.zones_updated_ms = 4100;
    pkts.clear();
    out.clear();
    eng.tick(&mut st, &profile, &mut nav, &graph, &world, 8000, &mut pkts, &mut out);
    assert!(pkts.iter().any(|p| p.cmd == 21 && p.data.first() == Some(&8)), "must switch to K8 and never re-lock failed K7");
    assert!(out.is_empty(), "must NOT emit MeetZoneLocked for failed K7");

    // Once arrived in K8 -> settles after grounded delay and MUST emit MeetZoneLocked(K8) so partner is never stuck in MEET_NAV!
    st.zone_id = 8;
    st.map_entered_ms = 8200;
    pkts.clear();
    out.clear();
    eng.tick(&mut st, &profile, &mut nav, &graph, &world, 12_000, &mut pkts, &mut out);
    eng.tick(&mut st, &profile, &mut nav, &graph, &world, 13_300, &mut pkts, &mut out);
    assert!(out.iter().any(|m| matches!(m, OutboundEvent::MeetZoneLocked { meet_zone_id: 8, .. })), "must emit MeetZoneLocked for clean K8");
}

#[test]
fn regression_unaccepted_invites_and_server_cooldown_and_sky_yoyo_guard() {
    let mut eng = TradeEngine::default();
    eng.assign(
        TradeAssignment {
            session_id: "s_inv".into(),
            role: "giver".into(),
            partner_char_id: 900022,
            target_item_ids: vec![1958],
            meet_map_id: MAP_DAO_KAME,
            meet_zone_id: 5,
            ..Default::default()
        },
        1000,
    );
    let (grid, types) = make_flat_grid(40, 16, 14);
    let mut st = SessionState::default();
    st.char_id = 800022;
    st.map_id = MAP_DAO_KAME;
    st.zone_id = 5;
    st.map_entered_ms = 500;
    st.cx = 300;
    st.cy = 336;
    st.map_grid = Some(grid);
    st.tile_types = types;
    st.others.push(OtherCharState {
        char_id: 900022, clan_id: -1, name: "KhoSky".into(), gender: 0, type_pk: 0, hp: 100, max_hp: 100, x: 300, y: 5, is_die: false,
    });

    let profile = TrainProfile::default();
    let mut nav = Navigator::default();
    let graph = Arc::new(MapGraph::nro_default());
    let world = SharedWorld::load(std::path::Path::new("."));

    let mut pkts = Vec::new();
    let mut out = Vec::new();
    eng.tick(&mut st, &profile, &mut nav, &graph, &world, 1500, &mut pkts, &mut out);
    eng.tick(&mut st, &profile, &mut nav, &graph, &world, 1700, &mut pkts, &mut out);
    eng.on_server_notice("Bạn cần online đủ 2 phút mới có thể giao dịch", &mut st, &profile, &world, 2000, &mut pkts, &mut out);
    pkts.clear();
    eng.tick(&mut st, &profile, &mut nav, &graph, &world, 10_000, &mut pkts, &mut out);
    assert!(!pkts.iter().any(|p| p.cmd == -86), "must NOT spam giaodich(0) during server 2-min login trade block");
    assert_eq!(st.cy, 336, "must never climb to partner sky y=5");

    let mut got_zone_fail = false;
    for step in 0..5 {
        let now = 123_000 + step * 5000;
        pkts.clear();
        out.clear();
        eng.tick(&mut st, &profile, &mut nav, &graph, &world, now, &mut pkts, &mut out);
        assert_eq!(st.cy, 336, "giver must NEVER yo-yo into sky y=5");
        if out.iter().any(|m| matches!(m, OutboundEvent::MeetZoneFailed { meet_zone_id: 5, .. })) {
            got_zone_fail = true;
            break;
        }
    }
    assert!(got_zone_fail, "3 unaccepted invites must trigger MeetZoneFailed");
}

#[test]
fn regression_zone_update_avoid_list_and_stack_priority_order() {
    let mut eng = TradeEngine::default();
    eng.assign(
        TradeAssignment {
            session_id: "s_k8".into(),
            role: "giver".into(),
            partner_char_id: 900030,
            target_item_ids: vec![1958, 457],
            stack_priority_ids: vec![1958],
            max_slots: 1,
            meet_map_id: MAP_DAO_KAME,
            meet_zone_id: 7,
            ..Default::default()
        },
        1000,
    );
    eng.on_zone_update("s_k8", MAP_DAO_KAME, -1, &[7], 8, 2000);
    assert!(eng.failed_zones.contains(&7));
    assert!(!eng.failed_zones.contains(&8));

    let bag = vec![
        Some(ItemSlot { template_id: 457, quantity: 10, index_ui: 0, options: vec![] }),
        Some(ItemSlot { template_id: 1958, quantity: 5, index_ui: 1, options: vec![] }),
    ];
    let picked = find_matched_bag_slots_prioritized(&bag, &[1958, 457], &[1958], &[], 1);
    assert_eq!(picked, vec![(1, 1)]);
}
