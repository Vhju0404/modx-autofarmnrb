package manager

import (
	"fmt"
	"strconv"
	"strings"

	"auto-farm-nrb/internal/desktop"
	"auto-farm-nrb/internal/model"
	"auto-farm-nrb/internal/socket"
)

// rejectUnauthorizedClientLocked kiểm tra client gửi hello/telemetry có khớp phiên hợp lệ đang bật hay không.
// Nếu acc đã bị người dùng dừng hoặc sai chế độ (vd tab .NET mồ côi khi đang chạy ẩn Rust), trả về false + PID cần diệt.
func (m *Manager) checkClientAuthorizedLocked(accountID string, pid int, swarmPID int) (ok bool, killPID int, stopSwarm bool) {
	if m.stoppedByUser[accountID] || (m.sessionGen[accountID] > 0 && !m.desiredRun[accountID]) {
		if pid > 0 && (swarmPID == 0 || pid != swarmPID) {
			return false, pid, true
		}
		return false, 0, true
	}
	if m.desiredRun[accountID] && pid > 0 && swarmPID > 0 {
		if m.desiredHeadless[accountID] && pid != swarmPID {
			return false, pid, false
		}
		if !m.desiredHeadless[accountID] && pid == swarmPID {
			return false, 0, true
		}
	}
	return true, 0, false
}

func (m *Manager) terminateRogueClient(accountID string, killPID int, stopSwarm bool) {
	if m.hub != nil {
		if m.hub.IsConnected(accountID) {
			_ = m.hub.SendTo(accountID, socket.ServerCmd{Cmd: "exit"})
		}
		m.hub.DisconnectClient(accountID)
	}
	if stopSwarm && m.swarm != nil {
		m.swarm.StopSession(accountID)
	}
	if killPID > 0 && desktop.IsProcessAlive(killPID) {
		_ = desktop.KillProcess(killPID)
	}
}

func (m *Manager) handleHello(accountID, username string, pid int, sig string) {
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return
	}
	swarmPID := 0
	if m.swarm != nil {
		swarmPID = m.swarm.PID()
	}
	m.mu.Lock()
	auth, killPID, stopSwarm := m.checkClientAuthorizedLocked(accountID, pid, swarmPID)
	if !auth {
		m.mu.Unlock()
		m.terminateRogueClient(accountID, killPID, stopSwarm)
		return
	}
	rt := m.getOrCreateRuntimeLocked(accountID)
	rt.Connected = true
	rt.Status = "running"
	if pid > 0 && rt.RunningMode != "headless" {
		rt.PID = pid
		m.visiblePID[accountID] = pid
	}
	rt.LastHeartbeat = model.NowUnixMs()
	hwnd := rt.HWND
	if hwnd == 0 && rt.RunningMode != "headless" && rt.PID > 0 {
		hwnd = desktop.FindMainWindowByPID(rt.PID)
		rt.HWND = hwnd
	}
	m.mu.Unlock()

	m.SendConfigSyncTo(accountID)
	m.SendActiveBossAlertsTo(accountID)
	m.SyncBossRallyForAccount(accountID)

	if acc.Role == model.RoleReceiver && m.tradeHub != nil {
		m.tradeHub.OnReceiverConnected(acc)
		if m.hub != nil {
			_ = m.hub.SendTo(accountID, socket.ServerCmd{Cmd: "sync_inventory", Data: map[string]interface{}{"reason": "receiver_hello"}})
		}
	} else {
		m.mu.RLock()
		wantGom := m.manualGomPending[accountID]
		m.mu.RUnlock()
		if wantGom && m.hub != nil {
			_ = m.hub.SendTo(accountID, socket.ServerCmd{Cmd: "sync_inventory", Data: map[string]interface{}{"reason": "manual_gom"}})
		}
	}

	cfg := m.store.GetSettings()
	if hwnd != 0 {
		sv, _ := m.store.GetServerByID(acc.Server)
		desktop.SetWindowTitle(hwnd, m.windowTitleForAccount(acc, sv, cfg.PrivacyMode))
		m.ScheduleAutoArrange()
	}
	m.emitState()
}

func (m *Manager) handleTelemetry(accountID string, t socket.TelemetryPayload) {
	acc, hasAcc := m.store.GetAccountByID(accountID)
	cfg := m.store.GetSettings()
	swarmPID, clientPID := 0, 0
	if m.swarm != nil {
		swarmPID = m.swarm.PID()
	}
	if m.hub != nil {
		clientPID = m.hub.ClientPID(accountID)
	}

	m.mu.Lock()
	auth, killPID, stopSwarm := m.checkClientAuthorizedLocked(accountID, clientPID, swarmPID)
	if !auth {
		m.mu.Unlock()
		m.terminateRogueClient(accountID, killPID, stopSwarm)
		return
	}
	rt := m.getOrCreateRuntimeLocked(accountID)
	prevMap, prevZone := rt.MapID, rt.ZoneID
	rt.Connected = true
	rt.Status = "running"
	rt.CharID = t.CharID
	if t.CharName != "" {
		rt.CharName = t.CharName
	}
	rt.Gender = t.Gender
	rt.MapID = t.MapID
	rt.MapName = t.MapName
	rt.ZoneID = t.ZoneID
	rt.CX = t.CX
	rt.CY = t.CY
	rt.HP = t.HP
	rt.HPFull = t.HPFull
	rt.MP = t.MP
	rt.MPFull = t.MPFull
	rt.Stamina = t.Stamina
	rt.MaxStamina = t.MaxStamina
	if t.TaskID > 0 {
		rt.TaskID = t.TaskID
	}
	rt.HasGrape = t.HasGrape
	recoveredStamina := rt.StaminaEmpty && t.MaxStamina > 0 && t.Stamina > 0
	rt.Power = t.Power
	rt.Potential = t.Potential
	rt.Gold = t.Gold
	rt.GoldBars = t.GoldBars
	rt.Gems = t.Gems
	rt.BagFree = t.BagFree
	rt.BagMax = t.BagMax
	rt.BoxFree = t.BoxFree
	rt.BoxMax = t.BoxMax
	rt.BoxSynced = t.BoxSynced
	rt.NrbPouchBag = t.NrbPouchBag
	rt.NrbPouchBox = t.NrbPouchBox
	rt.NrbPouchBagSlots = t.NrbPouchBagSlots
	rt.NrbPouchBoxSlots = t.NrbPouchBoxSlots
	rt.NrbBallsCount = t.NrbBallsCount
	rt.NrbBallsMask = t.NrbBallsMask
	if len(t.DetectedNrbIDs) > 0 {
		rt.DetectedNrbIDs = append([]int(nil), t.DetectedNrbIDs...)
	}
	rt.TradeActive = t.TradeActive
	rt.TradeState = t.TradeState
	if hasAcc {
		rt.Role = acc.Role
	}
	rt.TdltActive = t.TdltActive
	rt.FSMState = t.FSMState
	rt.StatusText = t.StatusText
	rt.Paused = t.Paused
	rt.BlackScreen = t.BlackScreen
	if t.EcoMode != "" {
		rt.EcoMode = t.EcoMode
	}
	if len(t.LearnedSkills) > 0 {
		rt.LearnedSkills = append([]model.SkillInfo(nil), t.LearnedSkills...)
	}
	if t.CharID > 0 {
		maxBag := len(t.BagItems)
		if maxBag > 40 {
			maxBag = 40
		}
		if maxBag > 0 {
			rt.BagItems = append([]model.ItemCount(nil), t.BagItems[:maxBag]...)
		} else {
			rt.BagItems = nil
		}
	}
	relogs := rt.Stats.Relogs
	rt.Stats = t.Stats
	rt.Stats.Relogs = relogs

	// Tính ETA mục tiêu SM / Vàng ngay tại trung tâm để luôn đồng bộ với cấu hình mới nhất
	targetPow := cfg.TargetPower
	targetGold := cfg.TargetGold
	if hasAcc {
		if acc.TargetPower > 0 {
			targetPow = acc.TargetPower
		}
		if acc.TargetGold > 0 {
			targetGold = acc.TargetGold
		}
	}
	if targetPow > 0 && rt.Power < targetPow && rt.Stats.PowerPerHour > 1 {
		rem := float64(targetPow - rt.Power)
		rt.Stats.EtaPowerSec = int64((rem / rt.Stats.PowerPerHour) * 3600.0)
	} else {
		rt.Stats.EtaPowerSec = 0
	}
	if targetGold > 0 && rt.Gold < targetGold && rt.Stats.GoldPerHour > 1 {
		rem := float64(targetGold - rt.Gold)
		rt.Stats.EtaGoldSec = int64((rem / rt.Stats.GoldPerHour) * 3600.0)
	} else {
		rt.Stats.EtaGoldSec = 0
	}

	rt.LastHeartbeat = model.NowUnixMs()
	m.mu.Unlock()

	if hasAcc {
		if recoveredStamina {
			m.clearStaminaEmptyIfRecovered(accountID, acc)
		}
		if t.TaskID > 0 {
			m.MaybeAssignSmartMapOnLogin(accountID, t.TaskID)
		}
		m.updateNrbProgressFromTelemetry(accountID, acc, t)
	}

	if (!hasAcc || acc.Role != model.RoleReceiver) && !t.TradeActive && (prevMap != t.MapID || prevZone != t.ZoneID) {
		m.checkZoneCollision(accountID)
	}
	m.emitState()
}

func (m *Manager) handleEvent(accountID string, e socket.EventPayload) {
	acc, ok := m.store.GetAccountByID(accountID)
	uname := accountID
	if ok {
		uname = acc.Username
	}
	switch strings.ToLower(strings.TrimSpace(e.Kind)) {
	case "boss_spotted":
		mapID, zoneID := -1, -1
		bossName := strings.TrimSpace(e.Message)
		parts := strings.SplitN(bossName, "|", 3)
		if len(parts) >= 2 {
			if mid, err := strconv.Atoi(strings.TrimSpace(parts[0])); err == nil {
				mapID = mid
			}
			if zid, err := strconv.Atoi(strings.TrimSpace(parts[1])); err == nil {
				zoneID = zid
			}
			if len(parts) >= 3 {
				bossName = strings.TrimSpace(parts[2])
			} else {
				bossName = "Boss/PK"
			}
		}
		if mapID < 0 || zoneID < 0 {
			m.mu.RLock()
			if rt, ex := m.runtimes[accountID]; ex {
				if mapID < 0 {
					mapID = rt.MapID
				}
				if zoneID < 0 {
					zoneID = rt.ZoneID
				}
			}
			m.mu.RUnlock()
		}
		if mapID >= 0 && zoneID >= 0 {
			m.RecordBossSpotted(accountID, mapID, zoneID, bossName)
		}

	case "boss_cleared":
		parts := strings.Split(strings.TrimSpace(e.Message), "|")
		if len(parts) >= 2 {
			mid, e1 := strconv.Atoi(strings.TrimSpace(parts[0]))
			zid, e2 := strconv.Atoi(strings.TrimSpace(parts[1]))
			if e1 == nil && e2 == nil {
				m.HandleBossCleared(accountID, mid, zid)
			}
		}

	case "manual_zone":
		parts := strings.Split(strings.TrimSpace(e.Message), "|")
		if len(parts) >= 2 {
			mid, e1 := strconv.Atoi(strings.TrimSpace(parts[0]))
			zid, e2 := strconv.Atoi(strings.TrimSpace(parts[1]))
			if e1 == nil && e2 == nil {
				m.HandleManualZoneSelected(accountID, mid, zid)
			}
		}

	case "goback_captured":
		// Format: "mapId|zoneId|x|y"
		parts := strings.Split(strings.TrimSpace(e.Message), "|")
		if ok && len(parts) >= 4 {
			mid, e1 := strconv.Atoi(parts[0])
			zid, e2 := strconv.Atoi(parts[1])
			gx, e3 := strconv.Atoi(parts[2])
			gy, e4 := strconv.Atoi(parts[3])
			if e1 == nil && e2 == nil && e3 == nil && e4 == nil {
				on := true
				acc.GobackEnabled = &on
				acc.GobackMapID = mid
				acc.GobackZoneID = zid
				acc.GobackUseCoords = true
				acc.GobackX = gx
				acc.GobackY = gy
				_, _ = m.store.UpsertAccount(acc)
				m.SendConfigSyncTo(accountID)
				m.addLog("INFO", uname, fmt.Sprintf("📍 Đã lưu Goback: M%d K%d (%d,%d)", mid, zid, gx, gy))
			}
		}

	case "target_reached":
		m.mu.Lock()
		appendAccHistoryLocked(m.getOrCreateRuntimeLocked(accountID), "[MỤC TIÊU] "+e.Message)
		m.mu.Unlock()
		m.addLog("INFO", uname, "🏁 Đạt mục tiêu: "+e.Message)
		m.sendTelegramAlert(fmt.Sprintf("🏁 [MOD X Farm NRB] %s đạt mục tiêu: %s", uname, e.Message))
		if m.store.GetSettings().StopOnTarget {
			go m.StopAccount(accountID)
		}

	case "loot_rare":
		m.mu.Lock()
		appendAccHistoryLocked(m.getOrCreateRuntimeLocked(accountID), "[LOOT] "+e.Message)
		m.mu.Unlock()
		m.addLog("INFO", uname, "✨ Nhặt đồ hiếm: "+e.Message)
		m.sendTelegramAlert(fmt.Sprintf("✨ [MOD X Farm NRB] %s nhặt: %s", uname, e.Message))

	case "server_maintenance":
		m.RecordServerMaintenance(accountID, e.Message)
	case "stamina_empty":
		m.HandleStaminaEmpty(accountID, e.Message)
		return
	case "captcha_result":
		msg := strings.ToLower(strings.TrimSpace(e.Message))
		if msg == "ok" || msg == "wrong" {
			m.reportCaptchaOutcome(accountID, msg == "ok")
		}
		return

	case "stuck", "error":
		m.mu.Lock()
		appendAccHistoryLocked(m.getOrCreateRuntimeLocked(accountID), "["+strings.ToUpper(e.Kind)+"] "+e.Message)
		m.mu.Unlock()
		m.addLog("WARN", uname, e.Message)
	default:
		m.addLog("INFO", uname, e.Message)
	}
	m.emitState()
}

func (m *Manager) handleDisconnect(accountID string) {
	m.ClearPendingCaptcha(accountID)
	m.clearCaptchaFeedback(accountID)
	m.noteAccountDisconnectedForMaint(accountID)
	m.mu.Lock()
	if rt, ok := m.runtimes[accountID]; ok {
		rt.Connected = false
		rt.TradeActive = false
		rt.BossRallyActive = false
		rt.BossRallyZone = -1
		rt.BossRallyName = ""
	}
	m.mu.Unlock()
	if m.tradeHub != nil {
		effects := m.tradeHub.OnDisconnect(accountID, m.store.GetAccounts(), m.effectiveTradeSettings())
		if len(effects) > 0 {
			m.applyTradeEffects(effects)
		}
	}
	m.emitState()
}

func (m *Manager) SendConfigSyncTo(accountID string) {
	if m.hub == nil || !m.hub.IsConnected(accountID) {
		return
	}
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return
	}
	cfg := m.effectiveTradeSettings()
	// Khi QLTK kết nối hub: Go làm chủ hẹn giờ theo ngày (bền qua relog + reset bảo trì), tránh client tự dừng lệch pha
	cfg.MaxOnlineMinutes = 0
	_ = m.hub.SendTo(accountID, socket.ServerCmd{
		Cmd: "config_sync",
		Data: map[string]interface{}{
			"role":              acc.Role,
			"farm_map_id":       acc.FarmMapID,
			"farm_zone_id":      acc.FarmZoneID,
			"avoid_farm_zones":  m.AvoidFarmZonesFor(accountID),
			"goback_enabled":    acc.GobackEnabled,
			"goback_map_id":     acc.GobackMapID,
			"goback_zone_id":    acc.GobackZoneID,
			"goback_use_coords": acc.GobackUseCoords,
			"goback_x":          acc.GobackX,
			"goback_y":          acc.GobackY,
			"target_power":      acc.TargetPower,
			"target_gold":       acc.TargetGold,
			"settings":          cfg,
		},
	})
}

func (m *Manager) BroadcastConfigSync() {
	for _, acc := range m.store.GetAccounts() {
		m.SendConfigSyncTo(acc.ID)
	}
}
