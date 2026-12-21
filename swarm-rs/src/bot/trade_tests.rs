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
fn regression_lands_from_sky_and_prep_home_withdraws_slot() {
    let mut eng = TradeEngine::default();
    eng.assign(
        TradeAssignment {
            session_id: "s_chest".into(),
            role: "giver".into(),
            partner_char_id: 900003,
            target_item_ids: vec![1958],
            meet_map_id: MAP_DAO_KAME,
            pre_action: "withdraw_items".into(),
            ..Default::default()
        },
        1000,
    );
    let (grid, types) = make_flat_grid(30, 16, 14);
    let mut st = SessionState::default();
    st.char_id = 800003;
    st.gender = 0;
    st.map_id = 21;
    st.map_entered_ms = 500;
    st.cx = 60;
    st.cy = 336;
    st.map_grid = Some(grid);
    st.tile_types = types;
    st.npcs.push(NpcState { template_id: 3, status: 1, x: 240, y: 336 });
    st.bag = vec![None, None, None];
    st.box_items = vec![
        Some(ItemSlot { template_id: 12, quantity: 1, index_ui: 0, options: vec![] }),
        None,
        Some(ItemSlot { template_id: 1958, quantity: 1, index_ui: 0, options: vec![] }),
    ];

    let profile = TrainProfile::default();
    let mut nav = Navigator::default();
    let graph = Arc::new(MapGraph::nro_default());
    let world = SharedWorld::load(std::path::Path::new("."));
    let mut withdrew = false;
    for step in 0..20 {
        let now = 1500 + step * 350;
        let mut pkts = Vec::new();
        let mut out = Vec::new();
        eng.tick(&mut st, &profile, &mut nav, &graph, &world, now, &mut pkts, &mut out);
        for p in &pkts {
            if p.cmd == -40 && p.data == vec![0, 2] {
                withdrew = true;
                st.bag[0] = st.box_items[2].take();
            }
        }
        if withdrew && eng.sub == TradeSub::NavMeetMap {
            break;
        }
    }
    assert!(withdrew);
    assert_eq!(eng.sub, TradeSub::NavMeetMap);
}

#[test]
fn regression_ghost_zone_recovers_after_20s() {
    let mut eng = TradeEngine::default();
    eng.assign(
        TradeAssignment {
            session_id: "s_ghost".into(),
            role: "giver".into(),
            partner_char_id: 900011,
            target_item_ids: vec![1958],
            meet_map_id: MAP_DAO_KAME,
            meet_zone_id: 7,
            is_zone_picker: false,
            ..Default::default()
        },
        1000,
    );
    let (grid, types) = make_flat_grid(40, 16, 14);
    let mut st = SessionState::default();
    st.char_id = 800011;
    st.map_id = MAP_DAO_KAME;
    st.zone_id = 7;
    st.map_entered_ms = 1000;
    st.cx = 300;
    st.cy = 336;
    st.map_grid = Some(grid);
    st.tile_types = types;
    st.others.push(OtherCharState {
        char_id: 1,
        clan_id: -1,
        name: "Other".into(),
        gender: 0,
        type_pk: 0,
        hp: 100,
        max_hp: 100,
        x: 100,
        y: 336,
        is_die: false,
    });

    let profile = TrainProfile::default();
    let mut nav = Navigator::default();
    let graph = Arc::new(MapGraph::nro_default());
    let world = SharedWorld::load(std::path::Path::new("."));
    let mut pkts = Vec::new();
    let mut out = Vec::new();
    eng.tick(&mut st, &profile, &mut nav, &graph, &world, 1500, &mut pkts, &mut out);
    eng.tick(&mut st, &profile, &mut nav, &graph, &world, 1700, &mut pkts, &mut out);
    assert_eq!(eng.sub, TradeSub::ApproachPartner);
    out.clear();
    eng.tick(&mut st, &profile, &mut nav, &graph, &world, 22_200, &mut pkts, &mut out);
    assert!(out.iter().any(|m| matches!(m, OutboundEvent::MeetZoneFailed { meet_zone_id: 7, .. })));
    assert_eq!(eng.sub, TradeSub::FindOrJoinZone);
}
