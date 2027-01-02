package manager

import (
	"fmt"
	"strings"

	"auto-farm-nrb/internal/model"
)

// MinTaskForMap trả về mốc nhiệm vụ chính tuyến tối thiểu để nhân vật đi tới mapID
// (Ground-Truth khớp 1-1 `swarm-rs/src/world/graph.rs` & luật TeaMobi v250).
func MinTaskForMap(mapID int) int {
	switch {
	case (mapID >= 105 && mapID <= 110) || mapID == 154 || mapID == 155 || mapID == 166:
		return 31 // Hành tinh Cold / Bill / Ngục tù
	case mapID >= 92 && mapID <= 103:
		return 25 // Tương Lai (Calick)
	case (mapID >= 63 && mapID <= 83) || (mapID >= 131 && mapID <= 133):
		return 20 // Nappa / Fide / Yardart (Cui)
	case mapID == 45 || mapID == 46 || mapID == 48 || mapID == 50 || (mapID >= 141 && mapID <= 143):
		return 17 // Tháp Karin / Thần Điện / Kaio / Rắn độc
	default:
		return 0
	}
}

// MapPriorityTier xếp hạng mức vắng / cao của map để tránh dồn acc vào 4 map đầu cực đông.
// Tier 0 = 4 map đầu (TĐ 0..3, NM 7..10, XD 14..17); Tier 4 = Cold / Bill / Ngục tù.
func MapPriorityTier(mapID int) int {
	switch {
	case (mapID >= 105 && mapID <= 110) || mapID == 154 || mapID == 155 || mapID == 166:
		return 4
	case (mapID >= 92 && mapID <= 103) || (mapID >= 131 && mapID <= 133):
		return 3
	case (mapID >= 63 && mapID <= 83) || mapID == 45 || mapID == 46 || mapID == 48 || mapID == 50 || (mapID >= 141 && mapID <= 143) || mapID == 139 || mapID == 140 || (mapID >= 122 && mapID <= 124):
		return 2
	case (mapID >= 0 && mapID <= 3) || (mapID >= 7 && mapID <= 10) || (mapID >= 14 && mapID <= 17):
		return 0
	default:
		return 1
	}
}

// PickSmartMapForTask chọn map tối ưu trong danh sách pool đã tích sẵn cho 1 acc có nhiệm vụ taskID:
// - Chỉ chọn map thỏa MinTaskForMap <= taskID (fallback map yêu cầu thấp nhất nếu acc mới hơn cả pool).
// - Ưu tiên map cao & ít acc đang dùng nhất; phạt mạnh 4 map đầu (Tier 0) nếu acc đi được map cao hơn.
func PickSmartMapForTask(taskID int, pool []int, mapLoad map[int]int) (int, bool) {
	if len(pool) == 0 {
		return -1, false
	}
	eligible := make([]int, 0, len(pool))
	for _, mid := range pool {
		if mid < 0 || mid > 250 {
			continue
		}
		if MinTaskForMap(mid) <= taskID {
			eligible = append(eligible, mid)
		}
	}
	if len(eligible) == 0 {
		minReq := 9999
		for _, mid := range pool {
			if mid < 0 || mid > 250 {
				continue
			}
			req := MinTaskForMap(mid)
			if req < minReq {
				minReq = req
				eligible = eligible[:0]
				eligible = append(eligible, mid)
			} else if req == minReq {
				eligible = append(eligible, mid)
			}
		}
	}
	if len(eligible) == 0 {
		return -1, false
	}

	maxTier := -1
	for _, mid := range eligible {
		if t := MapPriorityTier(mid); t > maxTier {
			maxTier = t
		}
	}

	bestMap := eligible[0]
	bestScore := 1<<30 - 1
	bestTier := -1
	for _, mid := range eligible {
		load := mapLoad[mid]
		tier := MapPriorityTier(mid)
		penalty := (maxTier - tier) * 35
		if tier == 0 && maxTier >= 1 {
			penalty += 120
		}
		score := load*100 + penalty
		if score < bestScore || (score == bestScore && tier > bestTier) {
			bestScore = score
			bestTier = tier
			bestMap = mid
		}
	}
	return bestMap, true
}

func containsInt(list []int, target int) bool {
	for _, v := range list {
		if v == target {
			return true
		}
	}
	return false
}

// ApplySmartMapPool lưu bộ map tích sẵn, bật/tắt tự chia map theo nhiệm vụ và phân bổ ngay cho mọi acc đã biết TaskID.
func (m *Manager) ApplySmartMapPool(ids []string, pool []int, enabled bool, resetGoback bool) (assigned int, waiting int, err error) {
	validPool := make([]int, 0, len(pool))
	seen := make(map[int]bool, len(pool))
	for _, mid := range pool {
		if mid >= 0 && mid <= 250 && !seen[mid] {
			seen[mid] = true
			validPool = append(validPool, mid)
		}
	}
	if enabled && len(validPool) == 0 {
		return 0, 0, fmt.Errorf("hãy tích chọn ít nhất 1 map để rải theo nhiệm vụ")
	}

	cfg := m.store.GetSettings()
	cfg.SmartMapSplitEnabled = enabled
	if len(validPool) > 0 || !enabled {
		cfg.SmartMapPool = validPool
	}
	if enabled {
		cfg.AutoSplitZones = true
	}
	if _, err := m.store.SaveSettings(cfg); err != nil {
		return 0, 0, err
	}

	if !enabled {
		m.BroadcastConfigSync()
		m.emitState()
		m.addLog("INFO", "HỆ THỐNG", "⏹ Đã tắt chế độ tự rải map theo nhiệm vụ")
		return 0, 0, nil
	}

	accs := m.store.GetAccounts()
	idSet := make(map[string]bool, len(ids))
	for _, id := range ids {
		idSet[id] = true
	}

	// Đếm tải ban đầu cho các acc ngoài tập đang chọn (để rải né map đang đông acc)
	loadBySv := make(map[string]map[int]int)
	getLoad := func(sv string) map[int]int {
		k := strings.ToLower(strings.TrimSpace(sv))
		lm := loadBySv[k]
		if lm == nil {
			lm = make(map[int]int)
			loadBySv[k] = lm
		}
		return lm
	}
	for _, a := range accs {
		if a.Role == model.RoleReceiver {
			continue
		}
		if len(idSet) > 0 && !idSet[a.ID] && a.FarmMapID >= 0 {
			getLoad(a.Server)[a.FarmMapID]++
		}
	}

	for i := range accs {
		a := &accs[i]
		if a.Role == model.RoleReceiver {
			continue
		}
		if len(idSet) > 0 && !idSet[a.ID] {
			continue
		}
		taskID := a.TaskID
		m.mu.RLock()
		if rt, ok := m.runtimes[a.ID]; ok && rt.TaskID > taskID {
			taskID = rt.TaskID
		}
		m.mu.RUnlock()
		if taskID <= 0 {
			waiting++
			continue
		}
		a.TaskID = taskID
		lm := getLoad(a.Server)
		chosen, ok := PickSmartMapForTask(taskID, validPool, lm)
		if !ok {
			continue
		}
		lm[chosen]++
		changed := a.FarmMapID != chosen
		a.FarmMapID = chosen
		a.FarmZoneID = -1
		if resetGoback && changed {
			a.GobackMapID = -1
			a.GobackZoneID = -1
			a.GobackUseCoords = false
		}
		assigned++
	}

	if err := m.store.SaveAccounts(accs); err != nil {
		return 0, 0, err
	}
	m.BroadcastConfigSync()
	m.emitState()
	m.addLog("INFO", "HỆ THỐNG", fmt.Sprintf("🧠 Đã bật rải map theo nhiệm vụ (%d map): phân ngay %d acc, %d acc chờ vào game đọc NV sẽ tự chia & tách khu",
		len(validPool), assigned, waiting))
	return assigned, waiting, nil
}

// MaybeAssignSmartMapOnLogin lưu bền TaskID mới nhất và tự gán map phù hợp nhất trong SmartMapPool
// ngay khi acc vừa vào game gửi telemetry có TaskID > 0 (không cần vòng quét login thừa).
func (m *Manager) MaybeAssignSmartMapOnLogin(accountID string, taskID int) {
	if taskID <= 0 {
		return
	}
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok || acc.Role == model.RoleReceiver {
		return
	}
	cfg := m.store.GetSettings()
	taskChanged := acc.TaskID != taskID
	needSmartAssign := false
	if cfg.SmartMapSplitEnabled && len(cfg.SmartMapPool) > 0 {
		curInPool := acc.FarmMapID >= 0 && containsInt(cfg.SmartMapPool, acc.FarmMapID)
		curAllowed := curInPool && MinTaskForMap(acc.FarmMapID) <= taskID
		// Nếu chưa thuộc pool, không đủ NV vào map cũ, hoặc đang ở 4 map đầu (Tier 0) trong khi acc đi được map cao hơn trong pool -> tự chia lại!
		betterAvailable := false
		if curAllowed && MapPriorityTier(acc.FarmMapID) == 0 {
			for _, mid := range cfg.SmartMapPool {
				if MinTaskForMap(mid) <= taskID && MapPriorityTier(mid) >= 1 {
					betterAvailable = true
					break
				}
			}
		}
		if !curAllowed || betterAvailable {
			needSmartAssign = true
		}
	}
	if !taskChanged && !needSmartAssign {
		return
	}

	acc.TaskID = taskID
	assignedMap := -1
	if needSmartAssign {
		accs := m.store.GetAccounts()
		load := make(map[int]int)
		for _, other := range accs {
			if other.ID == acc.ID || other.Role == model.RoleReceiver || !strings.EqualFold(other.Server, acc.Server) {
				continue
			}
			if other.FarmMapID >= 0 && containsInt(cfg.SmartMapPool, other.FarmMapID) {
				load[other.FarmMapID]++
			}
		}
		if chosen, okPick := PickSmartMapForTask(taskID, cfg.SmartMapPool, load); okPick {
			if acc.FarmMapID != chosen {
				acc.FarmMapID = chosen
				acc.FarmZoneID = -1
				acc.GobackMapID = -1
				acc.GobackZoneID = -1
				acc.GobackUseCoords = false
				assignedMap = chosen
			}
		}
	}

	if _, err := m.store.UpsertAccount(acc); err != nil {
		return
	}
	if assignedMap >= 0 {
		m.SendConfigSyncTo(accountID)
		m.addLog("INFO", acc.Username, fmt.Sprintf("🧠 [CHIA MAP NV #%d] Tự phân sang Map %d (trong %d map đã tích · tự tách khu)",
			taskID, assignedMap, len(cfg.SmartMapPool)))
		m.emitState()
	}
}
