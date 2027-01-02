package manager

import (
	"testing"
	"time"

	"auto-farm-nrb/internal/model"
	"auto-farm-nrb/internal/socket"
	"auto-farm-nrb/internal/store"
)

func TestNrbDailyDeltaAndTradePreservesEarned(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	cfg := st.GetSettings()
	cfg.NrbTargetPouches = 2
	cfg.AutoGomEnabled = false
	cfg.AutoStopWhenDone = false
	if _, err := st.SaveSettings(cfg); err != nil {
		t.Fatalf("SaveSettings: %v", err)
	}
	acc, err := st.UpsertAccount(model.Account{
		ID:       "acc_farm_1",
		Username: "farm1",
		Password: "pw",
		Server:   "sv1",
		Role:     model.RoleFarm,
		Enabled:  true,
	})
	if err != nil {
		t.Fatalf("UpsertAccount: %v", err)
	}
	m := New(st, nil)

	// 1. Telemetry trước khi BoxSynced -> không được cộng ảo dù túi có đồ
	m.updateNrbProgressFromTelemetry(acc.ID, acc, socket.TelemetryPayload{
		BoxSynced:   false,
		NrbPouchBag: 3,
		NrbPouchBox: 0,
		Stats:       model.TrainStats{MobsKilled: 100},
	})
	snap := m.Snapshot()
	if snap.Accounts[0].Runtime.NrbPouchesToday != 0 {
		t.Fatalf("expected 0 pouches before BoxSynced, got %d", snap.Accounts[0].Runtime.NrbPouchesToday)
	}
	if snap.Accounts[0].Runtime.NrbMobsToday != 100 {
		t.Fatalf("expected 100 mobs today, got %d", snap.Accounts[0].Runtime.NrbMobsToday)
	}

	// 2. Snapshot đầu ngày có sẵn 3 túi cũ -> chỉ đặt mốc baseline, earned vẫn = 0
	m.updateNrbProgressFromTelemetry(acc.ID, acc, socket.TelemetryPayload{
		BoxSynced:   true,
		NrbPouchBag: 1,
		NrbPouchBox: 2,
		Stats:       model.TrainStats{MobsKilled: 500},
	})
	snap = m.Snapshot()
	if snap.Accounts[0].Runtime.NrbPouchesToday != 0 {
		t.Fatalf("expected 0 earned on initial baseline, got %d", snap.Accounts[0].Runtime.NrbPouchesToday)
	}

	// 3. Farm rớt túi thứ 1 (3 -> 4) -> earned = 1, chưa done
	m.updateNrbProgressFromTelemetry(acc.ID, acc, socket.TelemetryPayload{
		BoxSynced:   true,
		NrbPouchBag: 2,
		NrbPouchBox: 2,
		Stats:       model.TrainStats{MobsKilled: 2150},
	})
	if m.HasReachedNrbDailyGoal(acc.ID) {
		t.Fatalf("should not reach 2/2 goal at 1 pouch")
	}

	// 4. Gom đi 2 túi: nhịp giữa GD (TradeActive=true, total 4 -> 2) + recordNrbGommedSuccess -> sau GD total=2 -> earned PHẢI giữ đúng 1 (chống double-decrement)
	m.updateNrbProgressFromTelemetry(acc.ID, acc, socket.TelemetryPayload{
		BoxSynced:   true,
		TradeActive: true,
		NrbPouchBag: 0,
		NrbPouchBox: 2,
		Stats:       model.TrainStats{MobsKilled: 2150},
	})
	m.recordNrbGommedSuccess(acc.ID, 2)
	m.updateNrbProgressFromTelemetry(acc.ID, acc, socket.TelemetryPayload{
		BoxSynced:   true,
		TradeActive: false,
		NrbPouchBag: 0,
		NrbPouchBox: 2,
		Stats:       model.TrainStats{MobsKilled: 2150},
	})
	snap = m.Snapshot()
	if snap.Accounts[0].Runtime.NrbPouchesToday != 1 {
		t.Fatalf("expected earned to stay 1 after trading pouches away, got %d", snap.Accounts[0].Runtime.NrbPouchesToday)
	}
	if snap.Accounts[0].Runtime.NrbPouchesGommedToday != 2 {
		t.Fatalf("expected gommed=2, got %d", snap.Accounts[0].Runtime.NrbPouchesGommedToday)
	}

	// 5. Farm rớt túi thứ 2 (2 -> 3) -> earned = 2 -> NrbDailyDone = true!
	m.updateNrbProgressFromTelemetry(acc.ID, acc, socket.TelemetryPayload{
		BoxSynced:   true,
		NrbPouchBag: 1,
		NrbPouchBox: 2,
		Stats:       model.TrainStats{MobsKilled: 2600},
	})
	if !m.HasReachedNrbDailyGoal(acc.ID) {
		t.Fatalf("expected HasReachedNrbDailyGoal=true at 2/2 pouches")
	}
	snap = m.Snapshot()
	if snap.Summary.NrbDoneAccounts != 1 || snap.Summary.NrbTotalPouchesToday != 2 || snap.Summary.NrbTotalMobsToday != 2600 {
		t.Fatalf("unexpected fleet summary: %+v", snap.Summary)
	}

	// 6. Reset ngày -> về 0 sạch
	if n := m.ResetDailyNrb(acc.ID); n != 1 {
		t.Fatalf("expected ResetDailyNrb=1, got %d", n)
	}
	if m.HasReachedNrbDailyGoal(acc.ID) {
		t.Fatalf("expected goal false after ResetDailyNrb")
	}
}

func TestNormalizeAllowsExplicitNrbDropAndIgnoreWhileProtectingUse(t *testing.T) {
	cfg := model.DefaultSettings()
	cfg.NrbPouchItemIDs = []int{1958, 2201}
	cfg.IgnorePickItemIDs = []int{925, 926, 931, 1958, 225}
	cfg.DropItemIDs = []int{1958, 2201, 925, 931, 220, model.ItemIDPorata1, model.ItemIDGoldBar}
	cfg.UseItemIDs = []int{1958, 926, 381}
	norm := store.NormalizeSettings(cfg)

	// Người dùng chủ động nhập ID NRB vào Không nhặt / Tự vứt -> giữ nguyên, không khóa cứng nữa
	if len(norm.IgnorePickItemIDs) != 5 {
		t.Fatalf("expected all 5 explicit IgnorePickItemIDs preserved, got %v", norm.IgnorePickItemIDs)
	}
	if len(norm.DropItemIDs) != 5 {
		t.Fatalf("expected 5 explicit DropItemIDs (NRB+220 allowed, Porata/GoldBar blocked), got %v", norm.DropItemIDs)
	}
	for _, id := range norm.DropItemIDs {
		if id == model.ItemIDPorata1 || id == model.ItemIDGoldBar {
			t.Fatalf("protected non-NRB item %d leaked into DropItemIDs: %v", id, norm.DropItemIDs)
		}
	}
	// UseItemIDs vẫn bảo vệ túi/viên NRB khỏi bị tự mở nhầm
	for _, id := range norm.UseItemIDs {
		if id == 1958 || (id >= 925 && id <= 931) {
			t.Fatalf("NRB item %d leaked into UseItemIDs: %v", id, norm.UseItemIDs)
		}
	}
	if len(norm.UseItemIDs) != 1 || norm.UseItemIDs[0] != 381 {
		t.Fatalf("expected [381] in UseItemIDs, got %v", norm.UseItemIDs)
	}
	_ = time.Now()
}

func TestTelemetryBagItemsPropagateAndClearInSnapshot(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	acc, err := st.UpsertAccount(model.Account{Username: "u_bag", Password: "p", Server: "sv7", Role: model.RoleFarm})
	if err != nil {
		t.Fatalf("UpsertAccount: %v", err)
	}
	mgr := New(st, nil)
	mgr.handleTelemetry(acc.ID, socket.TelemetryPayload{
		CharID: 12345,
		BagItems: []model.ItemCount{
			{ItemID: 225, Name: "Mảnh đá vụn", Qty: 12},
			{ItemID: 1958, Name: "Túi ngọc rồng băng", Qty: 1},
		},
	})
	snap := mgr.Snapshot()
	if len(snap.Accounts) != 1 || len(snap.Accounts[0].Runtime.BagItems) != 2 {
		t.Fatalf("expected 2 bag_items in snapshot, got %+v", snap.Accounts)
	}
	if snap.Accounts[0].Runtime.BagItems[0].ItemID != 225 || snap.Accounts[0].Runtime.BagItems[0].Qty != 12 {
		t.Fatalf("unexpected bag_items[0]: %+v", snap.Accounts[0].Runtime.BagItems[0])
	}
	// Khi vứt sạch đồ -> telemetry bag_items rỗng phải xóa sạch khỏi snapshot
	mgr.handleTelemetry(acc.ID, socket.TelemetryPayload{CharID: 12345, BagItems: nil})
	snap2 := mgr.Snapshot()
	if len(snap2.Accounts[0].Runtime.BagItems) != 0 {
		t.Fatalf("expected bag_items cleared after drop, got %+v", snap2.Accounts[0].Runtime.BagItems)
	}
}

func TestStopAccountBlocksRogueTelemetryAndPreventsMobInflation(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	acc, err := st.UpsertAccount(model.Account{Username: "u_stop", Password: "p", Server: "sv7", Role: model.RoleFarm, Enabled: true})
	if err != nil {
		t.Fatalf("UpsertAccount: %v", err)
	}
	mgr := New(st, nil)

	// 1. Khi acc đang chạy: đếm 500 quái
	mgr.handleTelemetry(acc.ID, socket.TelemetryPayload{
		CharID: 100,
		Stats:  model.TrainStats{MobsKilled: 500, TotalHits: 700},
	})
	// Gói telemetry lệch nhất thời (MobsKilled=0 nhưng TotalHits>0) KHÔNG được reset LastSessionMobs gây nhân đôi!
	mgr.handleTelemetry(acc.ID, socket.TelemetryPayload{
		CharID: 100,
		Stats:  model.TrainStats{MobsKilled: 0, TotalHits: 701},
	})
	mgr.handleTelemetry(acc.ID, socket.TelemetryPayload{
		CharID: 100,
		Stats:  model.TrainStats{MobsKilled: 505, TotalHits: 710},
	})
	snap1 := mgr.Snapshot()
	if snap1.Accounts[0].Runtime.NrbMobsToday != 505 {
		t.Fatalf("expected exact 505 mobs without x2 inflation, got %d", snap1.Accounts[0].Runtime.NrbMobsToday)
	}

	// 2. Sau khi người dùng bấm Dừng -> telemetry/hello đến muộn từ tiến trình cũ tuyệt đối KHÔNG được bật lại Status=running hoặc cộng quái!
	mgr.StopAccount(acc.ID)
	mgr.handleHello(acc.ID, acc.Username, 999999, "sig")
	mgr.handleTelemetry(acc.ID, socket.TelemetryPayload{
		CharID: 100,
		Stats:  model.TrainStats{MobsKilled: 600, TotalHits: 800},
	})
	snap2 := mgr.Snapshot()
	if snap2.Accounts[0].Runtime.Status != "stopped" {
		t.Fatalf("expected status to remain stopped after StopAccount, got %q", snap2.Accounts[0].Runtime.Status)
	}
	if snap2.Accounts[0].Runtime.NrbMobsToday != 505 {
		t.Fatalf("stopped account must not accept rogue mob count, got %d", snap2.Accounts[0].Runtime.NrbMobsToday)
	}
}
