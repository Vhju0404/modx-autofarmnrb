package manager

import (
	"fmt"
	"sort"
	"strings"
	"time"

	"auto-farm-nrb/internal/model"
	"auto-farm-nrb/internal/socket"
)

func (m *Manager) targetPouchesForAccount(acc model.Account, cfg model.Settings) int {
	if acc.TargetNrbPouches > 0 {
		return acc.TargetNrbPouches
	}
	return cfg.NrbTargetPouches
}

func (m *Manager) mergeDetectedNrbIDsLocked(ids []int) {
	if len(ids) == 0 {
		return
	}
	if m.detectedNrbIDs == nil {
		m.detectedNrbIDs = make(map[int]bool)
	}
	for _, id := range ids {
		if id > 0 && id <= 9999 {
			m.detectedNrbIDs[id] = true
		}
	}
}

// EffectiveNrbPouchIDs trả về tập hợp ID Túi NR Băng (cấu hình + tự nhận diện live từ ItemTemplates).
func (m *Manager) EffectiveNrbPouchIDs(cfg model.Settings) []int {
	seen := make(map[int]bool, len(cfg.NrbPouchItemIDs)+4)
	out := make([]int, 0, len(cfg.NrbPouchItemIDs)+4)
	for _, id := range cfg.NrbPouchItemIDs {
		if id > 0 && !seen[id] {
			seen[id] = true
			out = append(out, id)
		}
	}
	if cfg.AutoDetectNrbPouch {
		m.mu.RLock()
		for id := range m.detectedNrbIDs {
			if id > 0 && !seen[id] {
				seen[id] = true
				out = append(out, id)
			}
		}
		m.mu.RUnlock()
	}
	if len(out) == 0 {
		out = append(out, model.ItemIDNrbPouchDefault)
	}
	sort.Ints(out)
	return out
}

func (m *Manager) effectiveTradeSettings() model.Settings {
	cfg := m.store.GetSettings()
	cfg.TargetItemIDs = m.EffectiveNrbPouchIDs(cfg)
	return cfg
}

// HasReachedNrbDailyGoal trả về true nếu acc farm đã đủ chỉ tiêu túi NR Băng của chu kỳ hôm nay.
func (m *Manager) HasReachedNrbDailyGoal(accountID string) bool {
	if m.daily == nil {
		return false
	}
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok || acc.Role == model.RoleReceiver {
		return false
	}
	cfg := m.store.GetSettings()
	target := m.targetPouchesForAccount(acc, cfg)
	if target <= 0 {
		return false
	}
	now := time.Now()
	m.mu.Lock()
	defer m.mu.Unlock()
	rec := m.daily.ensureRecordLocked(accountID, acc.Server, now, cfg.DailyResetTime)
	return rec.NrbDailyDone || rec.NrbPouchesEarned >= target
}

func (m *Manager) isNrbDailyDoneLocked(accountID, server string, now time.Time, cfg model.Settings, target int) bool {
	if m.daily == nil || target <= 0 {
		return false
	}
	rec := m.daily.ensureRecordLocked(accountID, server, now, cfg.DailyResetTime)
	return rec.NrbDailyDone || rec.NrbPouchesEarned >= target
}

func (m *Manager) applyNrbDailyToRuntimeLocked(rt *model.AccountRuntime, acc model.Account, cfg model.Settings, now time.Time) {
	rt.Role = acc.Role
	if rt.Role == "" {
		rt.Role = model.RoleFarm
	}
	target := m.targetPouchesForAccount(acc, cfg)
	rt.NrbTargetPouches = target
	if rt.TaskID <= 0 && acc.TaskID > 0 {
		rt.TaskID = acc.TaskID
	}
	if m.daily == nil {
		return
	}
	svKey := strings.ToLower(strings.TrimSpace(acc.Server))
	cycle := m.daily.effectiveCycleLocked(svKey, now, cfg.DailyResetTime)
	if rec, ok := m.daily.state.Accounts[acc.ID]; ok && rec.CycleKey == cycle {
		rt.NrbMobsToday = rec.NrbMobsKilled
		rt.NrbPouchesToday = rec.NrbPouchesEarned
		rt.NrbPouchesGommedToday = rec.NrbPouchesGommed
		rt.NrbDailyDone = rec.NrbDailyDone || (target > 0 && rec.NrbPouchesEarned >= target)
		rt.NrbGomDone = rec.NrbGomDone
		rt.StaminaEmpty = rec.StaminaEmpty
	} else {
		rt.NrbMobsToday = 0
		rt.NrbPouchesToday = 0
		rt.NrbPouchesGommedToday = 0
		rt.NrbDailyDone = false
		rt.NrbGomDone = false
		rt.StaminaEmpty = false
	}
}

// HasStaminaEmpty trả về true nếu acc farm đã báo hết thể lực (không còn nho) trong chu kỳ hôm nay.
func (m *Manager) HasStaminaEmpty(accountID string) bool {
	if m.daily == nil {
		return false
	}
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok || acc.Role == model.RoleReceiver {
		return false
	}
	cfg := m.store.GetSettings()
	now := time.Now()
	m.mu.Lock()
	defer m.mu.Unlock()
	rec := m.daily.ensureRecordLocked(accountID, acc.Server, now, cfg.DailyResetTime)
	return rec.StaminaEmpty
}

// clearStaminaEmptyIfRecovered xóa cờ hết thể lực nếu acc vừa được nạp nho / hồi thể lực > 0.
func (m *Manager) clearStaminaEmptyIfRecovered(accountID string, acc model.Account) {
	if m.daily == nil {
		return
	}
	cfg := m.store.GetSettings()
	now := time.Now()
	m.mu.Lock()
	rec := m.daily.ensureRecordLocked(accountID, acc.Server, now, cfg.DailyResetTime)
	if rec.StaminaEmpty {
		rec.StaminaEmpty = false
		m.daily.dirty = true
		m.daily.saveLocked(true)
	}
	if rt, ok := m.runtimes[accountID]; ok {
		rt.StaminaEmpty = false
	}
	m.mu.Unlock()
}

// HandleStaminaEmpty đánh dấu trạng thái Hết thể lực trên bảng, ghi log/Telegram và (nếu bật) tự dừng + chuyển sang acc tiếp theo.
func (m *Manager) HandleStaminaEmpty(accountID, reason string) {
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok || acc.Role == model.RoleReceiver {
		return
	}
	cfg := m.store.GetSettings()
	now := time.Now()
	cleanReason := strings.TrimSpace(reason)
	if cleanReason == "" {
		cleanReason = "Hết thể lực (không còn nho)"
	}

	alreadyMarked := false
	wasHeadless := true
	inTrade := false

	m.mu.Lock()
	rt := m.getOrCreateRuntimeLocked(accountID)
	inTrade = rt.TradeActive
	wasHeadless = rt.RunningMode != "visible"
	if !inTrade {
		if m.daily != nil {
			rec := m.daily.ensureRecordLocked(accountID, acc.Server, now, cfg.DailyResetTime)
			alreadyMarked = rec.StaminaEmpty
			rec.StaminaEmpty = true
			m.daily.dirty = true
			m.daily.saveLocked(true)
		}
		rt.StaminaEmpty = true
		rt.StatusText = "Hết thể lực"
		appendAccHistoryLocked(rt, "[THỂ LỰC] "+cleanReason)
	}
	m.mu.Unlock()

	if inTrade {
		return
	}
	if !alreadyMarked {
		m.addLog("WARN", acc.Username, "⚡ [HẾT THỂ LỰC] "+cleanReason)
		m.sendTelegramAlert(fmt.Sprintf("⚡ [MOD X Farm NRB] %s: %s", acc.Username, cleanReason))
	}
	m.emitState()

	if cfg.AutoRotateOnNoStamina {
		m.stopOneInternal(accountID, "hết thể lực (không còn nho)", false)
		m.mu.Lock()
		if rt2, ex := m.runtimes[accountID]; ex {
			rt2.StaminaEmpty = true
			rt2.StatusText = "Hết thể lực"
		}
		m.mu.Unlock()
		m.emitState()
		m.tryRotateNextFarmAccount(acc.Server, wasHeadless)
	}
}

// updateNrbProgressFromTelemetry cập nhật số quái giết hôm nay & số Túi NR Băng kiếm được hôm nay theo delta an toàn.
// Khi đạt đủ chỉ tiêu (vd 2/2 túi), tự kích hoạt Auto Gom (nếu bật) hoặc dừng acc + xoay sang acc farm tiếp theo.
func (m *Manager) updateNrbProgressFromTelemetry(accountID string, acc model.Account, t socket.TelemetryPayload) {
	if m.daily == nil {
		return
	}
	cfg := m.store.GetSettings()
	now := time.Now()
	target := m.targetPouchesForAccount(acc, cfg)

	justHitGoal := false
	earnedNow := 0
	mobsToday := int64(0)
	bagQty := t.NrbPouchBag
	boxQty := t.NrbPouchBox
	if !cfg.ScanBox {
		boxQty = 0
	}
	totalPouchesForTrade := bagQty + boxQty
	wasHeadless := true

	m.mu.Lock()
	m.mergeDetectedNrbIDsLocked(t.DetectedNrbIDs)
	rt := m.getOrCreateRuntimeLocked(accountID)
	wasHeadless = rt.RunningMode == "headless"

	rec := m.daily.ensureRecordLocked(accountID, acc.Server, now, cfg.DailyResetTime)
	if acc.Role != model.RoleReceiver {
		// Cộng dồn quái giết trong ngày bền qua relog/restart:
		// Chỉ cộng khi t.Stats.MobsKilled > 0; nếu client báo 0 (vừa reset phiên / vào map farm), cập nhật mốc về 0.
		if t.Stats.MobsKilled > 0 {
			if t.Stats.MobsKilled >= rec.LastSessionMobs {
				deltaM := t.Stats.MobsKilled - rec.LastSessionMobs
				if deltaM > 0 {
					rec.NrbMobsKilled += deltaM
					m.daily.dirty = true
				}
			} else if t.Stats.MobsKilled < rec.LastSessionMobs {
				// Phiên mới reset stats.MobsKilled từ 0 sau khi relog/vào map farm
				rec.NrbMobsKilled += t.Stats.MobsKilled
				m.daily.dirty = true
			}
			rec.LastSessionMobs = t.Stats.MobsKilled
		} else if t.Stats.MobsKilled == 0 && rec.LastSessionMobs > 0 && t.Stats.TotalHits == 0 {
			// Chỉ reset mốc về 0 khi phiên thực sự khởi đầu sạch (TotalHits == 0), tránh gói trống nhất thời gây x2
			rec.LastSessionMobs = 0
		}

		// Chỉ chốt mốc & tính delta Túi NR Băng khi đã đồng bộ đủ cả Bag + Box và KHÔNG trong phiên giao dịch (tránh ảo tăng / double-decrement)
		if t.BoxSynced && !t.TradeActive {
			curTotal := t.NrbPouchBag + t.NrbPouchBox
			if !rec.HasObservedPouches {
				rec.LastObservedPouches = curTotal
				rec.HasObservedPouches = true
				m.daily.dirty = true
			} else {
				if curTotal > rec.LastObservedPouches {
					gain := curTotal - rec.LastObservedPouches
					if gain > 0 && gain <= 10 {
						rec.NrbPouchesEarned += gain
						m.daily.dirty = true
					}
				}
				if curTotal != rec.LastObservedPouches {
					rec.LastObservedPouches = curTotal
					m.daily.dirty = true
				}
			}
		}

		if target > 0 && rec.NrbPouchesEarned >= target && !rec.NrbDailyDone {
			rec.NrbDailyDone = true
			m.daily.dirty = true
			justHitGoal = true
			earnedNow = rec.NrbPouchesEarned
			mobsToday = rec.NrbMobsKilled
		}
	}

	m.applyNrbDailyToRuntimeLocked(rt, acc, cfg, now)
	if justHitGoal {
		m.daily.saveLocked(true)
	} else {
		m.daily.saveLocked(false)
	}
	m.mu.Unlock()

	if !justHitGoal {
		return
	}

	m.addLog("INFO", acc.Username, fmt.Sprintf("🎉 [NR BĂNG] Đủ %d/%d túi hôm nay (đã diệt %d quái)!", earnedNow, target, mobsToday))
	m.sendTelegramAlert(fmt.Sprintf("🎉 [MOD X Farm NRB] %s đã đủ %d/%d Túi NR Băng hôm nay (%d quái).", acc.Username, earnedNow, target, mobsToday))

	// Báo client dừng đánh quái ngay lập tức
	if m.hub != nil && m.hub.IsConnected(accountID) {
		_ = m.hub.SendTo(accountID, socket.ServerCmd{
			Cmd: "nrb_goal_reached",
			Data: map[string]interface{}{
				"pouches_today": earnedNow,
				"target":        target,
				"auto_gom":      cfg.AutoGomEnabled && totalPouchesForTrade > 0,
			},
		})
	}

	if cfg.AutoGomEnabled && totalPouchesForTrade > 0 {
		m.addLog("TRADE", acc.Username, fmt.Sprintf("📦 Đủ %d/%d túi — tự đưa vào hàng đợi gom %d túi về Acc Nhận", earnedNow, target, totalPouchesForTrade))
		if m.hub != nil && m.hub.IsConnected(accountID) {
			_ = m.hub.SendTo(accountID, socket.ServerCmd{Cmd: "sync_inventory", Data: map[string]interface{}{"reason": "nrb_goal_gom"}})
		}
		return
	}

	if cfg.AutoStopWhenDone {
		m.stopOneInternal(accountID, fmt.Sprintf("đủ %d/%d Túi NR Băng hôm nay", earnedNow, target), false)
		m.tryRotateNextFarmAccount(acc.Server, wasHeadless)
	}
}

// recordNrbGommedSuccess cộng số túi đã gom thành công vào thống kê ngày của Acc Chuyển.
func (m *Manager) recordNrbGommedSuccess(giverID string, qty int) {
	if m.daily == nil || giverID == "" || qty <= 0 {
		return
	}
	acc, ok := m.store.GetAccountByID(giverID)
	if !ok {
		return
	}
	cfg := m.store.GetSettings()
	now := time.Now()
	m.mu.Lock()
	rec := m.daily.ensureRecordLocked(giverID, acc.Server, now, cfg.DailyResetTime)
	rec.NrbPouchesGommed += qty
	// Re-anchor LastObservedPouches sạch ở nhịp telemetry đầu tiên sau khi TradeActive=false (cấm trừ kép làm nhảy ảo +1)
	rec.HasObservedPouches = false
	m.daily.dirty = true
	m.daily.saveLocked(true)
	if rt, ex := m.runtimes[giverID]; ex {
		m.applyNrbDailyToRuntimeLocked(rt, acc, cfg, now)
	}
	m.mu.Unlock()
}

// tryRotateNextFarmAccount tự khởi chạy 1 acc farm kế tiếp chưa hoàn thành chỉ tiêu 2/2 hôm nay nếu còn slot MaxTabs.
func (m *Manager) tryRotateNextFarmAccount(preferServer string, headless bool) {
	cfg := m.store.GetSettings()
	if !cfg.AutoRotateQueue {
		return
	}
	accs := m.store.GetAccounts()

	m.mu.RLock()
	runningFarm := 0
	for _, a := range accs {
		if a.Role == model.RoleReceiver {
			continue
		}
		if rt, ok := m.runtimes[a.ID]; ok && (rt.Status == "running" || rt.Status == "starting") {
			runningFarm++
		}
	}
	m.mu.RUnlock()

	if runningFarm >= cfg.MaxTabs {
		return
	}

	pickCandidate := func(sameSvOnly bool) *model.Account {
		for i := range accs {
			a := &accs[i]
			if !a.Enabled || a.Role == model.RoleReceiver {
				continue
			}
			if sameSvOnly && preferServer != "" && !strings.EqualFold(a.Server, preferServer) {
				continue
			}
			if m.HasReachedDailyLimit(a.ID) || m.HasReachedNrbDailyGoal(a.ID) || m.HasStaminaEmpty(a.ID) {
				continue
			}
			m.mu.RLock()
			rt := m.runtimes[a.ID]
			busy := rt != nil && (rt.Status == "running" || rt.Status == "starting")
			launching := m.launching[a.ID]
			m.mu.RUnlock()
			if busy || launching {
				continue
			}
			return a
		}
		return nil
	}

	next := pickCandidate(true)
	if next == nil {
		next = pickCandidate(false)
	}
	if next == nil {
		return
	}
	useHeadless := headless
	if next.RunMode == "headless" {
		useHeadless = true
	} else if next.RunMode == "visible" {
		useHeadless = false
	}
	m.addLog("INFO", next.Username, "🔄 Tự xoay vòng mở acc farm kế tiếp chưa đủ chỉ tiêu NR Băng")
	go func(accID string, hl bool) {
		time.Sleep(1200 * time.Millisecond)
		_ = m.startOneInternal(accID, hl, false)
	}(next.ID, useHeadless)
}

// ResetDailyNrb đặt lại bộ đếm quái / túi NR Băng hôm nay cho 1 acc hoặc "all".
func (m *Manager) ResetDailyNrb(accountID string) int {
	if m.daily == nil {
		return 0
	}
	cfg := m.store.GetSettings()
	accs := m.store.GetAccounts()
	now := time.Now()
	count := 0

	m.mu.Lock()
	for i := range accs {
		a := &accs[i]
		if accountID != "" && accountID != "all" && a.ID != accountID {
			continue
		}
		rec := m.daily.ensureRecordLocked(a.ID, a.Server, now, cfg.DailyResetTime)
		rec.NrbMobsKilled = 0
		rec.LastSessionMobs = 0
		rec.NrbPouchesEarned = 0
		rec.NrbPouchesGommed = 0
		rec.NrbDailyDone = false
		rec.NrbGomDone = false
		rec.StaminaEmpty = false
		rec.HasObservedPouches = false
		if rt, ok := m.runtimes[a.ID]; ok {
			m.applyNrbDailyToRuntimeLocked(rt, *a, cfg, now)
		}
		a.TransferDone = false
		count++
	}
	if count > 0 {
		m.daily.dirty = true
		m.daily.saveLocked(true)
	}
	m.mu.Unlock()

	if count > 0 {
		_ = m.store.SaveAccounts(accs)
		m.addLog("INFO", "HỆ THỐNG", fmt.Sprintf("↺ Đã reset tiến độ NR Băng ngày cho %d tài khoản", count))
		m.emitState()
	}
	return count
}
