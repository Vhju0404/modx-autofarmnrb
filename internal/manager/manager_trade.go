package manager

import (
	"fmt"
	"strings"
	"time"

	"auto-farm-nrb/internal/model"
	"auto-farm-nrb/internal/socket"
	"auto-farm-nrb/internal/tradehub"
)

func (m *Manager) handleInventorySynced(accountID string, inv socket.InventorySyncedPayload) {
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok || m.tradeHub == nil {
		return
	}
	// Acc Farm đang chưa đủ chỉ tiêu ngày và không thuộc lệnh Gom Ngay -> chỉ đồng bộ số lượng kho, không tự xếp hàng cắt ngang farm!
	if acc.Role != model.RoleReceiver {
		m.mu.RLock()
		manualWant := m.manualGomPending[accountID]
		m.mu.RUnlock()
		reason := strings.ToLower(strings.TrimSpace(inv.Reason))
		allowQueue := manualWant || m.HasReachedNrbDailyGoal(accountID) || reason == "nrb_goal_gom" || reason == "manual_gom" || reason == "trade_completed" || reason == "trade_preempt_sync" || strings.HasPrefix(reason, "prep_") || reason == "trade_bag_full_notice"
		if !allowQueue {
			m.patchAccountInventory(accountID, inv)
			m.emitState()
			return
		}
	}
	effects := m.tradeHub.OnInventorySynced(acc, inv, m.store.GetAccounts(), m.effectiveTradeSettings())
	m.applyTradeEffects(effects)
	m.emitState()
}

func (m *Manager) handleTradeRequest(accountID string, req socket.TradeRequestPayload) {
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok || m.tradeHub == nil {
		return
	}
	effects := m.tradeHub.EnqueueRequest(acc, req, m.store.GetAccounts(), m.effectiveTradeSettings())
	m.applyTradeEffects(effects)
	m.emitState()
}

func (m *Manager) handleMeetZoneLocked(accountID string, z socket.MeetZoneLockedPayload) {
	if m.tradeHub == nil {
		return
	}
	effects := m.tradeHub.OnMeetZoneLocked(accountID, z, m.store.GetAccounts(), m.effectiveTradeSettings())
	m.applyTradeEffects(effects)
	m.emitState()
}

func (m *Manager) handleMeetZoneFailed(accountID string, f socket.MeetZoneFailedPayload) {
	if m.tradeHub == nil {
		return
	}
	effects := m.tradeHub.OnMeetZoneFailed(accountID, f, m.store.GetAccounts(), m.effectiveTradeSettings())
	m.applyTradeEffects(effects)
	m.emitState()
}

func (m *Manager) handleTradeProgress(accountID string, p socket.TradeProgressPayload) {
	if m.tradeHub == nil {
		return
	}
	effects := m.tradeHub.OnTradeProgress(accountID, p, m.store.GetAccounts(), m.effectiveTradeSettings())
	m.applyTradeEffects(effects)
	m.emitState()
}

func (m *Manager) tickTradeHub() {
	if m.tradeHub == nil {
		return
	}
	effects := m.tradeHub.Tick(m.store.GetAccounts(), m.effectiveTradeSettings())
	if len(effects) > 0 {
		m.applyTradeEffects(effects)
		m.emitState()
	}
}

func (m *Manager) patchAccountInventory(accountID string, inv socket.InventorySyncedPayload) {
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return
	}
	if inv.CharID > 0 {
		acc.CharID = inv.CharID
	}
	if strings.TrimSpace(inv.CharName) != "" {
		acc.CharName = strings.TrimSpace(inv.CharName)
	}
	acc.BagMatchedQty = inv.BagMatchedQty
	acc.BagMatchedSlots = inv.BagMatchedSlots
	acc.BoxMatchedQty = inv.BoxMatchedQty
	acc.BoxMatchedSlots = inv.BoxMatchedSlots
	acc.BagFree = inv.BagFree
	acc.BoxFree = inv.BoxFree
	_, _ = m.store.UpsertAccount(acc)
}

func (m *Manager) applyTradeEffects(effects []tradehub.Effect) {
	for _, eff := range effects {
		switch eff.Kind {
		case tradehub.EffectWakeReceiver:
			m.addLog("TRADE", eff.AccountID, eff.Reason)
			go m.wakeReceiverAccount(eff.AccountID)

		case tradehub.EffectSleepReceiver:
			m.addLog("TRADE", eff.AccountID, eff.Reason)
			go m.stopOneInternal(eff.AccountID, "ngủ đông Acc Nhận (hết hàng đợi)", false)

		case tradehub.EffectSendTradeAssign:
			if m.hub != nil && eff.Assign != nil {
				_ = m.hub.SendTo(eff.AccountID, socket.ServerCmd{Cmd: "trade_assign", Data: eff.Assign})
			}

		case tradehub.EffectSendZoneUpdate:
			if m.hub != nil && eff.ZoneUpdate != nil {
				_ = m.hub.SendTo(eff.AccountID, socket.ServerCmd{Cmd: "trade_zone_update", Data: eff.ZoneUpdate})
			}

		case tradehub.EffectSendTradeCancel:
			if m.hub != nil {
				_ = m.hub.SendTo(eff.AccountID, socket.ServerCmd{
					Cmd:  "trade_cancel",
					Data: map[string]interface{}{"session_id": eff.SessionID, "reason": eff.Reason},
				})
			}

		case tradehub.EffectSendSyncInventory:
			if m.hub != nil {
				_ = m.hub.SendTo(eff.AccountID, socket.ServerCmd{
					Cmd:  "sync_inventory",
					Data: map[string]interface{}{"reason": eff.Reason},
				})
			}

		case tradehub.EffectSendPostTradeAction:
			if eff.PostTradeAction == nil {
				continue
			}
			m.handlePostTradeEffect(eff)

		case tradehub.EffectRecordHistory:
			if eff.History != nil {
				_ = m.store.AppendTradeHistory(*eff.History)
				if eff.History.Status == "success" && eff.History.TotalQty > 0 {
					m.recordNrbGommedSuccess(eff.History.GiverID, eff.History.TotalQty)
				}
			}

		case tradehub.EffectUpdateAccountState:
			if eff.AccountPatch != nil {
				p := eff.AccountPatch
				if acc, ok := m.store.GetAccountByID(p.AccountID); ok {
					if p.CharID > 0 {
						acc.CharID = p.CharID
					}
					if p.CharName != "" {
						acc.CharName = p.CharName
					}
					acc.BagMatchedQty = p.BagMatchedQty
					acc.BagMatchedSlots = p.BagMatchedSlots
					acc.BoxMatchedQty = p.BoxMatchedQty
					acc.BoxMatchedSlots = p.BoxMatchedSlots
					acc.BagFree = p.BagFree
					acc.BoxFree = p.BoxFree
					_, _ = m.store.UpsertAccount(acc)
				}
			}

		case tradehub.EffectAutoLockCharID:
			if acc, ok := m.store.GetAccountByID(eff.AccountID); ok && eff.LockedCharID > 0 {
				acc.LockedCharID = eff.LockedCharID
				acc.CharIDMismatch = false
				saved, _ := m.store.UpsertAccount(acc)
				m.tradeHub.SyncAccountFlags(saved)
			}

		case tradehub.EffectMarkCharIDMismatch:
			if acc, ok := m.store.GetAccountByID(eff.AccountID); ok {
				acc.CharIDMismatch = eff.Flag
				saved, _ := m.store.UpsertAccount(acc)
				m.tradeHub.SyncAccountFlags(saved)
			}

		case tradehub.EffectMarkStorageFull:
			if acc, ok := m.store.GetAccountByID(eff.AccountID); ok {
				acc.StorageFull = eff.Flag
				saved, _ := m.store.UpsertAccount(acc)
				m.tradeHub.SyncAccountFlags(saved)
			}

		case tradehub.EffectMarkTransferDone:
			if acc, ok := m.store.GetAccountByID(eff.AccountID); ok {
				acc.TransferDone = eff.Flag
				_, _ = m.store.UpsertAccount(acc)
			}

		case tradehub.EffectMarkBagBlockedFull:
			if acc, ok := m.store.GetAccountByID(eff.AccountID); ok {
				acc.BagBlockedFull = eff.Flag
				_, _ = m.store.UpsertAccount(acc)
			}

		case tradehub.EffectAlertTelegram:
			m.sendTelegramAlert(fmt.Sprintf("⚠️ [MOD X Farm NRB] %s: %s", eff.AlertTitle, eff.Reason))

		case tradehub.EffectLog:
			uname := eff.AccountID
			if acc, ok := m.store.GetAccountByID(eff.AccountID); ok {
				uname = acc.Username
			}
			lvl := eff.LogLevel
			if lvl == "" {
				lvl = "INFO"
			}
			m.addLog(lvl, uname, eff.Reason)
		}
	}
}

func (m *Manager) handlePostTradeEffect(eff tradehub.Effect) {
	act := *eff.PostTradeAction
	acc, hasAcc := m.store.GetAccountByID(eff.AccountID)
	m.mu.Lock()
	delete(m.manualGomPending, eff.AccountID)
	wasHeadless := true
	if rt, ok := m.runtimes[eff.AccountID]; ok {
		wasHeadless = rt.RunningMode == "headless"
	}
	m.mu.Unlock()

	if hasAcc && acc.Role != model.RoleReceiver && act.Action == "done_stop" {
		if !m.HasReachedNrbDailyGoal(eff.AccountID) {
			// Gom tay giữa chừng (chưa đủ 2/2 túi ngày) -> cho quay lại map farm tiếp thay vì tắt acc!
			act.Action = "resume_farm"
			act.Reason = "Đã gom sạch túi hiện có — quay lại farm tiếp cho đủ chỉ tiêu ngày"
			if m.hub != nil {
				_ = m.hub.SendTo(eff.AccountID, socket.ServerCmd{Cmd: "post_trade_action", Data: act})
			}
			return
		}
		// Đã đủ 2/2 túi và gom sạch -> chốt xong ngày, dừng acc & tự xoay sang acc farm tiếp theo
		cfg := m.store.GetSettings()
		m.mu.Lock()
		if m.daily != nil {
			rec := m.daily.ensureRecordLocked(eff.AccountID, acc.Server, time.Now(), cfg.DailyResetTime)
			rec.NrbGomDone = true
			m.daily.dirty = true
			m.daily.saveLocked(true)
			if rt, ex := m.runtimes[eff.AccountID]; ex {
				rt.NrbGomDone = true
			}
		}
		m.mu.Unlock()

		if m.hub != nil {
			_ = m.hub.SendTo(eff.AccountID, socket.ServerCmd{Cmd: "post_trade_action", Data: act})
		}
		go func(id, sv string, hl bool) {
			time.Sleep(1100 * time.Millisecond)
			m.stopOneInternal(id, "đủ 2/2 Túi NR Băng + đã gom xong", false)
			m.tryRotateNextFarmAccount(sv, hl)
		}(eff.AccountID, acc.Server, wasHeadless)
		return
	}

	if m.hub != nil {
		_ = m.hub.SendTo(eff.AccountID, socket.ServerCmd{Cmd: "post_trade_action", Data: act})
	}
	if act.Action == "sleep" {
		go func(id, reason string) {
			time.Sleep(900 * time.Millisecond)
			m.stopOneInternal(id, reason, false)
		}(eff.AccountID, act.Reason)
	}
}

func (m *Manager) wakeReceiverAccount(accountID string) {
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return
	}
	m.mu.RLock()
	rt := m.runtimes[accountID]
	already := rt != nil && (rt.Status == "running" || rt.Status == "starting")
	m.mu.RUnlock()
	if already {
		if m.hub != nil && m.hub.IsConnected(accountID) {
			_ = m.hub.SendTo(accountID, socket.ServerCmd{Cmd: "sync_inventory", Data: map[string]interface{}{"reason": "wake_sync"}})
		}
		return
	}
	cfg := m.store.GetSettings()
	hl := cfg.Headless
	if acc.RunMode == "headless" {
		hl = true
	} else if acc.RunMode == "visible" {
		hl = false
	}
	_ = m.startOneInternal(accountID, hl, false)
}

// TriggerGomNow ép gom Túi NR Băng ngay cho danh sách acc (hoặc toàn bộ acc farm đang có túi).
func (m *Manager) TriggerGomNow(ids []string, headlessOverride *bool) (int, error) {
	accs := m.store.GetAccounts()
	cfg := m.store.GetSettings()
	idSet := make(map[string]bool, len(ids))
	for _, id := range ids {
		idSet[id] = true
	}

	triggered := 0
	for _, a := range accs {
		if a.Role == model.RoleReceiver {
			continue
		}
		if len(idSet) > 0 && !idSet[a.ID] {
			continue
		}
		m.mu.RLock()
		rt := m.runtimes[a.ID]
		online := rt != nil && rt.Connected && (rt.Status == "running" || rt.Status == "starting")
		pouchCount := a.BagMatchedQty + a.BoxMatchedQty
		if rt != nil && (rt.NrbPouchBag+rt.NrbPouchBox) > pouchCount {
			pouchCount = rt.NrbPouchBag + rt.NrbPouchBox
		}
		m.mu.RUnlock()

		if len(idSet) == 0 && !online && pouchCount <= 0 {
			continue
		}

		m.mu.Lock()
		m.manualGomPending[a.ID] = true
		m.mu.Unlock()

		if online && m.hub != nil && m.hub.IsConnected(a.ID) {
			_ = m.hub.SendTo(a.ID, socket.ServerCmd{Cmd: "sync_inventory", Data: map[string]interface{}{"reason": "manual_gom"}})
			triggered++
		} else if len(idSet) > 0 || pouchCount > 0 {
			hl := cfg.Headless
			if headlessOverride != nil {
				hl = *headlessOverride
			} else if a.RunMode == "headless" {
				hl = true
			} else if a.RunMode == "visible" {
				hl = false
			}
			go func(accID string, useHL bool) {
				_ = m.startOneInternal(accID, useHL, false)
			}(a.ID, hl)
			triggered++
		}
	}
	if triggered == 0 {
		return 0, fmt.Errorf("không có acc farm nào đang có Túi NR Băng hoặc được chọn để gom")
	}
	m.addLog("TRADE", "HỆ THỐNG", fmt.Sprintf("📦 Đã gửi lệnh Gom Ngay Túi NR Băng cho %d acc farm", triggered))
	m.emitState()
	return triggered, nil
}

// CancelTrade hủy 1 phiên GD, hủy theo acc hoặc hủy toàn bộ hàng đợi gom.
func (m *Manager) CancelTrade(sessionID, accountID string, cancelAll bool, reason string) {
	if m.tradeHub == nil {
		return
	}
	effects := m.tradeHub.Cancel(sessionID, accountID, cancelAll, reason, m.store.GetAccounts(), m.effectiveTradeSettings())
	m.applyTradeEffects(effects)
	m.emitState()
}

// UnlockReceiverCharID gỡ khóa cứng CharID cho Acc Nhận (để tự khóa lại ở lần đăng nhập kế).
func (m *Manager) UnlockReceiverCharID(accountID string) error {
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return fmt.Errorf("không tìm thấy tài khoản %s", accountID)
	}
	acc.LockedCharID = 0
	acc.CharIDMismatch = false
	saved, err := m.store.UpsertAccount(acc)
	if err != nil {
		return err
	}
	if m.tradeHub != nil {
		m.tradeHub.SyncAccountFlags(saved)
	}
	m.addLog("INFO", acc.Username, "🔓 Đã gỡ khóa cứng CharID Acc Nhận")
	m.emitState()
	return nil
}

// ResetAccountTradeFlags đặt lại các cờ đầy kho / lệch ID / xong chuyển cho 1 acc hoặc "all".
func (m *Manager) ResetAccountTradeFlags(accountID string) int {
	accs := m.store.GetAccounts()
	count := 0
	for i := range accs {
		if accountID != "" && accountID != "all" && accs[i].ID != accountID {
			continue
		}
		accs[i].StorageFull = false
		accs[i].CharIDMismatch = false
		accs[i].TransferDone = false
		accs[i].BagBlockedFull = false
		if m.tradeHub != nil {
			m.tradeHub.SyncAccountFlags(accs[i])
		}
		count++
	}
	if count > 0 {
		_ = m.store.SaveAccounts(accs)
		m.addLog("INFO", "HỆ THỐNG", fmt.Sprintf("↺ Đã reset cờ gom/kho cho %d tài khoản", count))
		m.emitState()
	}
	return count
}
