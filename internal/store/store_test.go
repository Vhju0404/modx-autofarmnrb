package store

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"auto-farm-nrb/internal/model"
)

func TestStoreVaultEncryptDecryptAndNormalize(t *testing.T) {
	dir := t.TempDir()
	st, err := New(dir)
	if err != nil {
		t.Fatalf("New store failed: %v", err)
	}

	cfg := st.GetSettings()
	cfg.CaptchaAPIKey = "secret_cap_key_123"
	cfg.TelegramToken = "123456:ABCDEF_secret"
	cfg.FlashProxy.Key = "flashuser:flashpass_secret"
	cfg.FlashProxy.Enabled = true
	cfg.WindowWidth = 90 // phải clamp lên 120
	cfg.WindowHeight = 50 // phải clamp lên 90
	cfg.AttackPaceMode = "turbo"
	cfg.MobKindFilter = "FLY"
	saved, err := st.SaveSettings(cfg)
	if err != nil {
		t.Fatalf("SaveSettings failed: %v", err)
	}
	if saved.WindowWidth != 120 || saved.WindowHeight != 90 {
		t.Fatalf("expected 120x90 clamp, got %dx%d", saved.WindowWidth, saved.WindowHeight)
	}
	if saved.MobKindFilter != "fly" {
		t.Fatalf("expected normalized mob_kind_filter=fly, got %q", saved.MobKindFilter)
	}
	if def := model.DefaultSettings(); def.TeleToMobTDLT || def.MobKindFilter != "all" || def.AttackPaceMode != "auto" {
		t.Fatalf("expected default TeleToMobTDLT=false, MobKindFilter=all, AttackPaceMode=auto, got %+v", def)
	}

	rawBytes, err := os.ReadFile(filepath.Join(dir, "settings.json"))
	if err != nil {
		t.Fatalf("read settings.json: %v", err)
	}
	rawStr := string(rawBytes)
	if strings.Contains(rawStr, "secret_cap_key_123") || strings.Contains(rawStr, "flashpass_secret") {
		t.Fatalf("secrets leaked in plaintext inside settings.json!")
	}

	// Reload from disk and verify secrets decrypt cleanly
	st2, err := New(dir)
	if err != nil {
		t.Fatalf("reload store failed: %v", err)
	}
	cfg2 := st2.GetSettings()
	if cfg2.CaptchaAPIKey != "secret_cap_key_123" || cfg2.FlashProxy.Key != "flashuser:flashpass_secret" {
		t.Fatalf("secrets failed roundtrip decrypt: cap=%q flash=%q", cfg2.CaptchaAPIKey, cfg2.FlashProxy.Key)
	}
}

func TestImportAccountsAndSessionSig(t *testing.T) {
	st, err := New(t.TempDir())
	if err != nil {
		t.Fatalf("New store failed: %v", err)
	}
	added, updated, err := st.ImportAccountsText("acc1|pass1|sv2\nacc2:pass2:3\nacc1|newpass1|sv2", "sv1", 29)
	if err != nil {
		t.Fatalf("ImportAccountsText: %v", err)
	}
	if added != 2 || updated != 1 {
		t.Fatalf("expected added=2 updated=1, got %d/%d", added, updated)
	}
	accs := st.GetAccounts()
	if len(accs) != 2 || accs[0].Password != "newpass1" || accs[1].Server != "sv3" {
		t.Fatalf("unexpected accounts: %+v", accs)
	}

	sig1 := ComputeSessionSig("acc_abc")
	sig2 := ComputeSessionSig("acc_abc")
	if len(sig1) != 16 || sig1 != sig2 {
		t.Fatalf("ComputeSessionSig invalid: %q", sig1)
	}
	if sig1 == ComputeSessionSig("acc_xyz") {
		t.Fatalf("session sig collision")
	}

	acc, err := st.UpsertAccount(model.Account{ID: accs[0].ID, Username: accs[0].Username, Server: "sv2"})
	if err != nil || acc.Password != "newpass1" {
		t.Fatalf("empty password upsert should preserve password: %v %+v", err, acc)
	}
}

func TestDefaultServers21AndUpgradeLegacy14(t *testing.T) {
	defs := DefaultServers()
	if len(defs) != 21 {
		t.Fatalf("expected 21 official servers, got %d", len(defs))
	}
	wantPorts := map[string]int{
		"sv13": 14446, "sv14": 18001, "sv15": 14445,
		"super1": 14446, "super2": 17001, "super3": 17001,
		"vip2": 18001, "u1": 14445, "naga": 14446,
	}
	byID := make(map[string]model.ServerConfig, len(defs))
	for _, s := range defs {
		byID[s.ID] = s
	}
	for id, port := range wantPorts {
		got, ok := byID[id]
		if !ok || got.Port != port {
			t.Fatalf("server %s expected port %d, got ok=%v %+v", id, port, ok, got)
		}
	}

	aliases := map[string]string{
		"15": "sv15", "Vũ trụ 15": "sv15", "super 1": "super1", "sp2": "super2",
		"s3": "super3", "VIP 2": "vip2", "Universe 1": "u1", "Naga": "naga",
	}
	for raw, want := range aliases {
		if got := NormalizeServerID(raw); got != want {
			t.Fatalf("NormalizeServerID(%q) = %q, want %q", raw, got, want)
		}
	}

	// Giả lập file servers.json cũ bản v2.5.0 (chỉ có 14 sv, sai cổng sv13/sv14 + 1 server tùy chỉnh)
	dir := t.TempDir()
	legacy := []model.ServerConfig{
		{ID: "sv1", Name: "Vũ trụ 1", Host: "dragon1.teamobi.com", Port: 14445},
		{ID: "sv13", Name: "Vũ trụ 13", Host: "dragon13.teamobi.com", Port: 14445},
		{ID: "sv14", Name: "Vũ trụ 14", Host: "dragon14.teamobi.com", Port: 14445},
		{ID: "custom1", Name: "Lậu Test", Host: "127.0.0.1", Port: 14445},
	}
	if err := writeJSONAtomic(filepath.Join(dir, "servers.json"), legacy); err != nil {
		t.Fatalf("seed legacy servers.json: %v", err)
	}
	st, err := New(dir)
	if err != nil {
		t.Fatalf("New store migrate failed: %v", err)
	}
	gotSvs := st.GetServers()
	if len(gotSvs) != 22 {
		t.Fatalf("expected 21 official + 1 custom = 22 servers after migration, got %d", len(gotSvs))
	}
	sv13, ok13 := st.GetServerByID("sv13")
	sv14, ok14 := st.GetServerByID("sv14")
	sp2, okSp2 := st.GetServerByID("super 2")
	naga, okNaga := st.GetServerByID("naga")
	cust, okCust := st.GetServerByID("custom1")
	if !ok13 || sv13.Port != 14446 || !ok14 || sv14.Port != 18001 || !okSp2 || sp2.Port != 17001 || !okNaga || naga.Port != 14446 || !okCust || cust.Host != "127.0.0.1" {
		t.Fatalf("migrated server lookup mismatch: sv13=%+v sv14=%+v sp2=%+v naga=%+v cust=%+v", sv13, sv14, sp2, naga, cust)
	}
}

func TestNormalizeDropUseItemIDsAndDailyResetTime(t *testing.T) {
	st, err := New(t.TempDir())
	if err != nil {
		t.Fatalf("New store failed: %v", err)
	}
	cfg := st.GetSettings()
	cfg.AutoFusionPorata = true
	cfg.AutoDropItems = true
	cfg.DropItemIDs = []int{0, 454, 921, 1884, 457, 521, 193, 194, 211, 212, 225, 190, 225}
	cfg.AutoUseItems = true
	cfg.UseItemIDs = []int{454, 921, 1884, 381, 382, 381}
	cfg.UseItemIntervalSec = 2 // phải về mặc định 600
	cfg.DailyResetTime = "99:99"
	saved, err := st.SaveSettings(cfg)
	if err != nil {
		t.Fatalf("SaveSettings: %v", err)
	}
	if len(saved.DropItemIDs) != 3 || saved.DropItemIDs[0] != 0 || saved.DropItemIDs[1] != 225 || saved.DropItemIDs[2] != 190 {
		t.Fatalf("expected [0 225 190] with id=0 allowed and protected IDs stripped, got: %v", saved.DropItemIDs)
	}
	if len(saved.UseItemIDs) != 2 || saved.UseItemIDs[0] != 381 || saved.UseItemIDs[1] != 382 {
		t.Fatalf("Porata leaked into UseItemIDs: %v", saved.UseItemIDs)
	}
	if saved.UseItemIntervalSec != 600 || saved.DailyResetTime != "04:00" || !saved.AutoFusionPorata {
		t.Fatalf("unexpected normalized settings: interval=%d reset=%q fusion=%v", saved.UseItemIntervalSec, saved.DailyResetTime, saved.AutoFusionPorata)
	}
}

func TestKsSkipHpPctAndImport5thColumnMapID(t *testing.T) {
	st, err := New(t.TempDir())
	if err != nil {
		t.Fatalf("New store failed: %v", err)
	}
	cfg := st.GetSettings()
	cfg.KsSkipHpPct = 50
	saved, err := st.SaveSettings(cfg)
	if err != nil || saved.KsSkipHpPct != 50 {
		t.Fatalf("expected KsSkipHpPct=50, got %d err=%v", saved.KsSkipHpPct, err)
	}
	cfg.KsSkipHpPct = 150
	saved, _ = st.SaveSettings(cfg)
	if saved.KsSkipHpPct != 0 {
		t.Fatalf("out-of-range KsSkipHpPct should reset to 0, got %d", saved.KsSkipHpPct)
	}
	added, updated, err := st.ImportAccountsText("u1|p1|super3||155\nu2|p2|super3||29\nu3|p3|super3", "super3", 0)
	if err != nil || added != 3 || updated != 0 {
		t.Fatalf("ImportAccountsText 5th col: added=%d updated=%d err=%v", added, updated, err)
	}
	accs := st.GetAccounts()
	if accs[0].FarmMapID != 155 || accs[1].FarmMapID != 29 || accs[2].FarmMapID != 0 {
		t.Fatalf("expected map IDs [155,29,0], got [%d,%d,%d]", accs[0].FarmMapID, accs[1].FarmMapID, accs[2].FarmMapID)
	}
}

func TestKilisEmptyZoneAndTdltVariants(t *testing.T) {
	st, err := New(t.TempDir())
	if err != nil {
		t.Fatalf("New store failed: %v", err)
	}
	cfg := st.GetSettings()
	if cfg.SwitchZoneWhenEmpty || cfg.KilisAmuletMinutes != 0 {
		t.Fatalf("defaults must be off: empty=%v kilis=%d", cfg.SwitchZoneWhenEmpty, cfg.KilisAmuletMinutes)
	}
	for _, valid := range []int{0, 10, 60, 530} {
		cfg.SwitchZoneWhenEmpty = true
		cfg.KilisAmuletMinutes = valid
		saved, err := st.SaveSettings(cfg)
		if err != nil || saved.KilisAmuletMinutes != valid || !saved.SwitchZoneWhenEmpty {
			t.Fatalf("valid kilis=%d failed: got %d empty=%v err=%v", valid, saved.KilisAmuletMinutes, saved.SwitchZoneWhenEmpty, err)
		}
	}
	cfg.KilisAmuletMinutes = 99
	cfg.DropItemIDs = []int{521, 1523, 1524, 555, 657, 691, 1054, 225}
	saved, err := st.SaveSettings(cfg)
	if err != nil || saved.KilisAmuletMinutes != 0 {
		t.Fatalf("invalid kilis must normalize to 0, got %d err=%v", saved.KilisAmuletMinutes, err)
	}
	for _, validTdlt := range []int{model.ItemIDTDLT, model.ItemIDTDLT2, model.ItemIDTDLT3} {
		cfg.TdltItemId = validTdlt
		sTdlt, err := st.SaveSettings(cfg)
		if err != nil || sTdlt.TdltItemId != validTdlt {
			t.Fatalf("valid tdlt_item_id=%d failed: got %d err=%v", validTdlt, sTdlt.TdltItemId, err)
		}
	}
	for _, badTdlt := range []int{-1, 0, 999, 457} {
		cfg.TdltItemId = badTdlt
		sTdlt, err := st.SaveSettings(cfg)
		if err != nil || sTdlt.TdltItemId != model.ItemIDTDLT {
			t.Fatalf("invalid tdlt_item_id=%d must normalize to 521, got %d err=%v", badTdlt, sTdlt.TdltItemId, err)
		}
	}
	if len(saved.DropItemIDs) != 1 || saved.DropItemIDs[0] != 225 {
		t.Fatalf("TDLT 521/1523/1524 must be protected from drop list, got %v", saved.DropItemIDs)
	}
	cfg.IgnorePickItemIDs = []int{1958, 925, 931, 225, 441, 225, 74}
	cfg.UseItemIDs = []int{1958, 925, 381}
	saved2, err := st.SaveSettings(cfg)
	if err != nil {
		t.Fatalf("save ignore_pick_item_ids failed: %v", err)
	}
	wantIgn := []int{1958, 925, 931, 225, 441, 74}
	if len(saved2.IgnorePickItemIDs) != len(wantIgn) {
		t.Fatalf("v1.0.8 explicit NRB ignore_pick must be preserved (deduped), want %v got %v", wantIgn, saved2.IgnorePickItemIDs)
	}
	for i, w := range wantIgn {
		if saved2.IgnorePickItemIDs[i] != w {
			t.Fatalf("ignore_pick[%d]: want %d got %d (full=%v)", i, w, saved2.IgnorePickItemIDs[i], saved2.IgnorePickItemIDs)
		}
	}
	if len(saved2.UseItemIDs) != 1 || saved2.UseItemIDs[0] != 381 {
		t.Fatalf("use_item_ids must still protect NRB IDs (925/1958), got %v", saved2.UseItemIDs)
	}
}

func TestAutoSellTrashDefaultOffAndLegacyMigration(t *testing.T) {
	def := model.DefaultSettings()
	if def.AutoSellTrash || !def.SellTrashSafetyMigrated {
		t.Fatalf("expected default AutoSellTrash=false & migrated=true, got sell=%v migrated=%v", def.AutoSellTrash, def.SellTrashSafetyMigrated)
	}

	// Giả lập settings.json cũ từ v1.0.3 (auto_sell_trash=true, chưa có sell_trash_safety_migrated)
	dir := t.TempDir()
	legacyJSON := `{"farm_map_id":29,"auto_sell_trash":true,"min_keep_stars":3,"nrb_min_free_bag_slots":2}`
	if err := os.WriteFile(filepath.Join(dir, "settings.json"), []byte(legacyJSON), 0o600); err != nil {
		t.Fatalf("seed legacy settings.json: %v", err)
	}
	st, err := New(dir)
	if err != nil {
		t.Fatalf("New store legacy migrate failed: %v", err)
	}
	if st.GetSettings().AutoSellTrash || !st.GetSettings().SellTrashSafetyMigrated {
		t.Fatalf("legacy v1.0.3 settings must auto-disable AutoSellTrash once, got %+v", st.GetSettings())
	}

	// Nếu người dùng chủ động bật lại AutoSellTrash ở v1.0.4 -> reload phải giữ nguyên true
	cfg := st.GetSettings()
	cfg.AutoSellTrash = true
	if _, err := st.SaveSettings(cfg); err != nil {
		t.Fatalf("SaveSettings explicit AutoSellTrash=true failed: %v", err)
	}
	st2, err := New(dir)
	if err != nil {
		t.Fatalf("reload store failed: %v", err)
	}
	if !st2.GetSettings().AutoSellTrash {
		t.Fatalf("deliberate v1.0.4 AutoSellTrash=true must persist across restart")
	}
}

func TestFreshStoreGettersNonNilJSONArrays(t *testing.T) {
	st, err := New(t.TempDir())
	if err != nil {
		t.Fatalf("New store failed: %v", err)
	}
	if st.GetTradeHistory() == nil {
		t.Fatalf("GetTradeHistory must return non-nil empty slice (JSON [], not null)")
	}
	if st.GetProxies() == nil {
		t.Fatalf("GetProxies must return non-nil empty slice (JSON [], not null)")
	}
	if st.GetAccounts() == nil {
		t.Fatalf("GetAccounts must return non-nil empty slice (JSON [], not null)")
	}
	if st.GetServers() == nil {
		t.Fatalf("GetServers must return non-nil slice")
	}
}
