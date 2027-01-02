package manager

import (
	"testing"

	"auto-farm-nrb/internal/model"
	"auto-farm-nrb/internal/socket"
	"auto-farm-nrb/internal/store"
)

func TestSmartMapPickRespectsTaskAndAvoidsCrowdedStarterMaps(t *testing.T) {
	pool := []int{1, 2, 29, 68, 70, 92, 105}
	load := map[int]int{}

	// Acc NV 15 (chưa mở Nappa=20): phải chọn M29 (Tier 1) thay vì 4 map đầu M1/M2 (Tier 0), tuyệt đối không vào M68/92/105
	mLow, ok := PickSmartMapForTask(15, pool, load)
	if !ok || mLow != 29 {
		t.Fatalf("expected task 15 to pick M29 (tier 1 over starter 1/2), got %d (ok=%v)", mLow, ok)
	}

	// Acc NV 32 (đủ mở Cold): phải ưu tiên Cold M105 (Tier 4), rồi Tương Lai M92 (Tier 3) khi M105 có tải
	mHigh1, ok := PickSmartMapForTask(32, pool, load)
	if !ok || mHigh1 != 105 {
		t.Fatalf("expected task 32 first acc -> M105, got %d", mHigh1)
	}
	load[105]++
	mHigh2, ok := PickSmartMapForTask(32, pool, load)
	if !ok || mHigh2 != 92 {
		t.Fatalf("expected task 32 second acc -> M92 (balance away from loaded M105), got %d", mHigh2)
	}
	load[92]++
	mHigh3, ok := PickSmartMapForTask(32, pool, load)
	if !ok || (mHigh3 != 68 && mHigh3 != 70) {
		t.Fatalf("expected task 32 third acc -> Nappa 68/70, got %d", mHigh3)
	}

	// Acc NV 22 (mở Nappa, chưa mở TL/Cold): chỉ chọn Nappa 68/70, không vào 92/105 và không dồn về 1/2
	loadNappa := map[int]int{}
	mMid, ok := PickSmartMapForTask(22, pool, loadNappa)
	if !ok || (mMid != 68 && mMid != 70) {
		t.Fatalf("expected task 22 -> Nappa 68/70, got %d", mMid)
	}
}

func TestSmartMapAutoAssignsOnFirstTelemetryLogin(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	a1, _ := st.UpsertAccount(model.Account{Username: "u_high", Password: "p", Server: "sv7", Role: model.RoleFarm, FarmMapID: 1})
	a2, _ := st.UpsertAccount(model.Account{Username: "u_low", Password: "p", Server: "sv7", Role: model.RoleFarm, FarmMapID: 1})

	mgr := New(st, nil)
	assigned, waiting, err := mgr.ApplySmartMapPool(nil, []int{1, 29, 68, 92, 105}, true, true)
	if err != nil {
		t.Fatalf("ApplySmartMapPool: %v", err)
	}
	if assigned != 0 || waiting != 2 {
		t.Fatalf("expected 0 assigned & 2 waiting before login, got %d/%d", assigned, waiting)
	}

	// Acc 1 đăng nhập báo NV #32 -> tự đẩy lên M105 (Cold) + mở khóa khu K-1
	mgr.MaybeAssignSmartMapOnLogin(a1.ID, 32)
	got1, _ := st.GetAccountByID(a1.ID)
	if got1.TaskID != 32 || got1.FarmMapID != 105 || got1.FarmZoneID != -1 {
		t.Fatalf("expected u_high -> Task=32 Map=105 Zone=-1, got %+v", got1)
	}

	// Acc 2 đăng nhập báo NV #12 -> tự tránh M1 (4 map đầu) & M68/92/105, gán M29
	mgr.MaybeAssignSmartMapOnLogin(a2.ID, 12)
	got2, _ := st.GetAccountByID(a2.ID)
	if got2.TaskID != 12 || got2.FarmMapID != 29 {
		t.Fatalf("expected u_low -> Task=12 Map=29, got %+v", got2)
	}
}

func TestStaminaEmptyMarksRuntimePersistsAndClearsOnRecovery(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	cfg := st.GetSettings()
	cfg.AutoRotateOnNoStamina = false // tắt stop/rotate thực để kiểm state thuần trong unit test
	_, _ = st.SaveSettings(cfg)

	acc, _ := st.UpsertAccount(model.Account{Username: "u_stam", Password: "p", Server: "sv7", Role: model.RoleFarm, Enabled: true})
	mgr := New(st, nil)
	mgr.HandleStaminaEmpty(acc.ID, "Hết thể lực (0/10000, không còn nho)")
	if !mgr.HasStaminaEmpty(acc.ID) {
		t.Fatalf("expected HasStaminaEmpty=true after event")
	}
	snap := mgr.Snapshot()
	if len(snap.Accounts) != 1 || !snap.Accounts[0].Runtime.StaminaEmpty {
		t.Fatalf("expected Runtime.StaminaEmpty=true in snapshot, got %+v", snap.Accounts)
	}

	// Nạp nho / thể lực hồi lại > 0 -> tự gỡ cờ hết thể lực
	mgr.handleTelemetry(acc.ID, socket.TelemetryPayload{
		CharID:     9001,
		Stamina:    2500,
		MaxStamina: 10000,
		HasGrape:   true,
	})
	if mgr.HasStaminaEmpty(acc.ID) {
		t.Fatalf("expected HasStaminaEmpty=false after stamina recovered > 0")
	}
}
