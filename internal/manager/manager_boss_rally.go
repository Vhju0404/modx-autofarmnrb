package manager

import (
	"fmt"
	"sort"
	"strings"
	"time"

	"auto-farm-nrb/internal/model"
	"auto-farm-nrb/internal/socket"
)

const bossRallyWatchdogTTL = 180 * time.Second

type bossRallyEntry struct {
	ZoneID         int
	BossName       string
	OwnerAccountID string
	OwnerUsername  string
	OwnerIndex     int
	LastSpottedAt  time.Time
}

type bossRallyGroup struct {
	Server       string
	MapID        int
	Active       *bossRallyEntry
	ActiveSince  time.Time
	Participants map[string]bool
	Queue        []bossRallyEntry
}

func bossRallyKey(server string, mapID int) string {
	return fmt.Sprintf("%s|%d", strings.ToLower(strings.TrimSpace(server)), mapID)
}

func isRallyEligibleBossName(bossName string) bool {
	s := strings.TrimSpace(bossName)
	low := strings.ToLower(s)
	if low == "chết lặp" || strings.HasPrefix(low, "pk:") || low == "pk" {
		return false
	}
	return true
}

func (m *Manager) effectiveFarmMapForAcc(acc model.Account, cfg model.Settings) int {
	if acc.FarmMapID >= 0 {
		return acc.FarmMapID
	}
	return cfg.FarmMapID
}

// collectEligibleRallyPeersLocked trả về các acc Farm đang chạy + kết nối cùng (server, targetMap), theo đúng thứ tự acc đầu -> acc cuối.
func (m *Manager) collectEligibleRallyPeersLocked(all []model.Account, cfg model.Settings, server string, mapID int) []model.Account {
	out := make([]model.Account, 0, len(all))
	for _, a := range all {
		if a.Role == model.RoleReceiver || !strings.EqualFold(a.Server, server) {
			continue
		}
		if m.effectiveFarmMapForAcc(a, cfg) != mapID {
			continue
		}
		rt, ok := m.runtimes[a.ID]
		if !ok || (rt.Status != "running" && rt.Status != "starting") || !rt.Connected {
			continue
		}
		if rt.TradeActive || rt.NrbDailyDone {
			continue
		}
		if m.hub != nil && !m.hub.IsConnected(a.ID) {
			continue
		}
		out = append(out, a)
	}
	return out
}

func sortBossRallyQueue(q []bossRallyEntry) {
	sort.Slice(q, func(i, j int) bool {
		if q[i].OwnerIndex != q[j].OwnerIndex {
			return q[i].OwnerIndex < q[j].OwnerIndex
		}
		return q[i].ZoneID < q[j].ZoneID
	})
}

func (m *Manager) IsMapInBossRally(server string, mapID int) bool {
	if mapID < 0 {
		return false
	}
	key := bossRallyKey(server, mapID)
	m.mu.RLock()
	grp := m.bossRallies[key]
	active := grp != nil && grp.Active != nil
	m.mu.RUnlock()
	return active
}

func (m *Manager) IsAccountInBossRally(accountID string) bool {
	m.mu.RLock()
	defer m.mu.RUnlock()
	for _, grp := range m.bossRallies {
		if grp != nil && grp.Active != nil && grp.Participants[accountID] {
			return true
		}
	}
	return false
}

// TryHandleCoopBossSpotted xử lý chế độ Hội đồng diệt Boss cùng map:
// Nếu có >= 2 acc Farm cùng SV & cùng Map đích, xếp hàng theo thứ tự acc đầu -> acc cuối và dồn toàn nhóm về đấm hẹo từng Boss.
// Trả false nếu tính năng tắt, không phải Boss thật, hoặc chỉ có 1 acc đơn lẻ (để rơi về Radar né Boss/PK như cũ).
func (m *Manager) TryHandleCoopBossSpotted(accountID string, mapID, zoneID int, bossName string) bool {
	cfg := m.store.GetSettings()
	if !cfg.CoopBossKill || mapID < 0 || zoneID < 0 || isOfflineFarmMap(mapID) {
		return false
	}
	if !isRallyEligibleBossName(bossName) {
		return false
	}
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok || acc.Role == model.RoleReceiver {
		return false
	}
	if m.effectiveFarmMapForAcc(acc, cfg) != mapID {
		return false
	}
	bossName = strings.TrimSpace(bossName)
	if bossName == "" {
		bossName = "Boss"
	}

	all := m.store.GetAccounts()
	ownerIdx := len(all)
	for i, a := range all {
		if a.ID == accountID {
			ownerIdx = i
			break
		}
	}

	key := bossRallyKey(acc.Server, mapID)
	now := time.Now()
	var dispatchIDs []string
	var activeCopy bossRallyEntry
	var startedNew bool
	var queuedPos int

	m.mu.Lock()
	eligible := m.collectEligibleRallyPeersLocked(all, cfg, acc.Server, mapID)
	if len(eligible) < 2 {
		m.mu.Unlock()
		return false
	}

	// Không khóa khu này vào bossZones khi đang hội đồng
	bzKey := bossZoneKey(acc.Server, mapID, zoneID)
	delete(m.bossZones, bzKey)
	delete(m.bossAlertSentAt, bzKey)

	grp, exists := m.bossRallies[key]
	if !exists {
		grp = &bossRallyGroup{
			Server:       strings.ToLower(strings.TrimSpace(acc.Server)),
			MapID:        mapID,
			Participants: make(map[string]bool),
		}
		m.bossRallies[key] = grp
	}

	if grp.Active != nil && grp.Active.ZoneID == zoneID {
		grp.Active.LastSpottedAt = now
		if grp.Active.BossName == "" || grp.Active.BossName == "Boss" {
			grp.Active.BossName = bossName
		}
		for _, p := range eligible {
			if !grp.Participants[p.ID] {
				grp.Participants[p.ID] = true
				dispatchIDs = append(dispatchIDs, p.ID)
			}
			if rt, ok2 := m.runtimes[p.ID]; ok2 {
				rt.BossRallyActive = true
				rt.BossRallyZone = grp.Active.ZoneID
				rt.BossRallyName = grp.Active.BossName
			}
		}
		activeCopy = *grp.Active
		m.mu.Unlock()
		m.sendBossRallyStart(dispatchIDs, mapID, activeCopy)
		return true
	}

	// Đưa vào hàng đợi (dedupe theo zoneID, ưu tiên acc đầu -> acc cuối)
	foundIdx := -1
	for i := range grp.Queue {
		if grp.Queue[i].ZoneID == zoneID {
			foundIdx = i
			break
		}
	}
	if foundIdx >= 0 {
		grp.Queue[foundIdx].LastSpottedAt = now
		if ownerIdx < grp.Queue[foundIdx].OwnerIndex {
			grp.Queue[foundIdx].OwnerIndex = ownerIdx
			grp.Queue[foundIdx].OwnerAccountID = acc.ID
			grp.Queue[foundIdx].OwnerUsername = acc.Username
		}
		if grp.Queue[foundIdx].BossName == "" || grp.Queue[foundIdx].BossName == "Boss" {
			grp.Queue[foundIdx].BossName = bossName
		}
	} else {
		grp.Queue = append(grp.Queue, bossRallyEntry{
			ZoneID:         zoneID,
			BossName:       bossName,
			OwnerAccountID: acc.ID,
			OwnerUsername:  acc.Username,
			OwnerIndex:     ownerIdx,
			LastSpottedAt:  now,
		})
	}
	sortBossRallyQueue(grp.Queue)

	if grp.Active == nil && len(grp.Queue) > 0 {
		next := grp.Queue[0]
		grp.Queue = grp.Queue[1:]
		grp.Active = &next
		grp.ActiveSince = now
		grp.Participants = make(map[string]bool, len(eligible))
		for _, p := range eligible {
			grp.Participants[p.ID] = true
			dispatchIDs = append(dispatchIDs, p.ID)
			if rt, ok2 := m.runtimes[p.ID]; ok2 {
				rt.BossRallyActive = true
				rt.BossRallyZone = next.ZoneID
				rt.BossRallyName = next.BossName
			}
		}
		activeCopy = next
		startedNew = true
	} else {
		for i, q := range grp.Queue {
			if q.ZoneID == zoneID {
				queuedPos = i + 1
				break
			}
		}
	}
	m.mu.Unlock()

	if startedNew {
		m.sendBossRallyStart(dispatchIDs, mapID, activeCopy)
		m.addLog("WARN", acc.Username, fmt.Sprintf("⚔️ [HỘI ĐỒNG BOSS] Dồn %d acc %s về M%d K%d diệt %s (ưu tiên acc #%d %s)",
			len(dispatchIDs), strings.ToUpper(acc.Server), mapID, activeCopy.ZoneID, activeCopy.BossName, activeCopy.OwnerIndex+1, activeCopy.OwnerUsername))
		m.emitState()
	} else if queuedPos > 0 {
		m.addLog("INFO", acc.Username, fmt.Sprintf("⚔️ [HỘI ĐỒNG BOSS] Xếp hàng #%d diệt %s tại M%d K%d (đợi xong khu đang đánh)",
			queuedPos, bossName, mapID, zoneID))
	}
	return true
}

// HandleBossCleared gọi khi 1 acc tham gia xác nhận Boss ở khu rally đã chết sạch.
func (m *Manager) HandleBossCleared(accountID string, mapID, zoneID int) {
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok || mapID < 0 || zoneID < 0 {
		return
	}
	key := bossRallyKey(acc.Server, mapID)
	m.advanceOrFinishBossRally(key, zoneID, fmt.Sprintf("%s xác nhận Boss đã hẹo", acc.Username))
}

func (m *Manager) advanceOrFinishBossRally(key string, expectedZone int, reason string) {
	cfg := m.store.GetSettings()
	all := m.store.GetAccounts()
	accByID := make(map[string]model.Account, len(all))
	for _, a := range all {
		accByID[a.ID] = a
	}

	var (
		finishedEntry bossRallyEntry
		mapID         int
		server        string
		nextEntry     *bossRallyEntry
		nextIDs       []string
		releaseIDs    []string
		stayZoneIDs   map[string]int // accID -> pinned FarmZoneID
		keeperID      string
	)

	m.mu.Lock()
	grp := m.bossRallies[key]
	if grp == nil || grp.Active == nil {
		m.mu.Unlock()
		return
	}
	if expectedZone >= 0 && grp.Active.ZoneID != expectedZone {
		m.mu.Unlock()
		return
	}
	finishedEntry = *grp.Active
	mapID = grp.MapID
	server = grp.Server
	oldParticipants := grp.Participants
	grp.Active = nil

	if cfg.CoopBossKill && len(grp.Queue) > 0 {
		sortBossRallyQueue(grp.Queue)
		eligible := m.collectEligibleRallyPeersLocked(all, cfg, server, mapID)
		if len(eligible) >= 1 {
			nx := grp.Queue[0]
			grp.Queue = grp.Queue[1:]
			grp.Active = &nx
			grp.ActiveSince = time.Now()
			grp.Participants = make(map[string]bool, len(eligible))
			nextCopy := nx
			nextEntry = &nextCopy
			for _, p := range eligible {
				grp.Participants[p.ID] = true
				nextIDs = append(nextIDs, p.ID)
				if rt, ok := m.runtimes[p.ID]; ok {
					rt.BossRallyActive = true
					rt.BossRallyZone = nx.ZoneID
					rt.BossRallyName = nx.BossName
				}
			}
			// Acc nào từng tham gia đợt trước nhưng giờ không còn eligible -> trả về bình thường
			for oldID := range oldParticipants {
				if !grp.Participants[oldID] {
					if rt, ok := m.runtimes[oldID]; ok {
						rt.BossRallyActive = false
						rt.BossRallyZone = -1
						rt.BossRallyName = ""
					}
					releaseIDs = append(releaseIDs, oldID)
				}
			}
			m.mu.Unlock()
			m.addLog("INFO", "HỘI ĐỒNG", fmt.Sprintf("✅ Xong %s tại M%d K%d (%s) → Chuyển cả nhóm sang M%d K%d diệt %s (acc #%d %s)",
				finishedEntry.BossName, mapID, finishedEntry.ZoneID, reason, mapID, nextEntry.ZoneID, nextEntry.BossName, nextEntry.OwnerIndex+1, nextEntry.OwnerUsername))
			m.sendBossRallyStop(releaseIDs)
			m.sendBossRallyStart(nextIDs, mapID, *nextEntry)
			m.emitState()
			return
		}
	}

	// Hết sạch hàng đợi Boss trên map này -> kết thúc hội đồng & tách khu trả về up!
	delete(m.bossRallies, key)
	stayZoneIDs = make(map[string]int)
	for pid := range oldParticipants {
		if rt, ok := m.runtimes[pid]; ok {
			rt.BossRallyActive = false
			rt.BossRallyZone = -1
			rt.BossRallyName = ""
		}
		releaseIDs = append(releaseIDs, pid)
		if a, ok := accByID[pid]; ok && a.FarmZoneID >= 0 {
			stayZoneIDs[pid] = a.FarmZoneID
		}
	}
	// Chỉ chọn 1 acc KAuto giữ lại khu vừa dọn nếu chưa có acc ghim cứng nào sở hữu chính khu đó
	pinnedOwnsClearedZone := false
	for _, z := range stayZoneIDs {
		if z == finishedEntry.ZoneID {
			pinnedOwnsClearedZone = true
			break
		}
	}
	if !pinnedOwnsClearedZone {
		if _, pinned := stayZoneIDs[finishedEntry.OwnerAccountID]; !pinned && oldParticipants[finishedEntry.OwnerAccountID] {
			keeperID = finishedEntry.OwnerAccountID
		} else {
			for _, a := range all {
				if oldParticipants[a.ID] {
					if _, pinned := stayZoneIDs[a.ID]; !pinned {
						keeperID = a.ID
						break
					}
				}
			}
		}
	}
	// Reset cooldown tách khu để các acc KAuto tách tức thì
	for _, pid := range releaseIDs {
		delete(m.lastZoneSplitAt, pid)
	}
	m.mu.Unlock()

	m.sendBossRallyStop(releaseIDs)
	// Tách khu ngay sau khi kết thúc hội đồng
	occupied := map[int]bool{finishedEntry.ZoneID: true}
	for _, z := range stayZoneIDs {
		occupied[z] = true
	}
	avoidList := make([]int, 0, len(occupied))
	for z := range occupied {
		avoidList = append(avoidList, z)
	}
	sort.Ints(avoidList)

	for _, pid := range releaseIDs {
		if m.hub == nil || !m.hub.IsConnected(pid) {
			continue
		}
		if pinnedZ, hasPin := stayZoneIDs[pid]; hasPin {
			if pinnedZ != finishedEntry.ZoneID {
				_ = m.hub.SendTo(pid, socket.ServerCmd{
					Cmd:  "switch_zone",
					Data: map[string]interface{}{"zone_id": pinnedZ},
				})
			}
			continue
		}
		if pid == keeperID {
			continue
		}
		if cfg.AutoSplitZones && !cfg.LockZone && cfg.FarmZoneID < 0 {
			_ = m.hub.SendTo(pid, socket.ServerCmd{
				Cmd:  "switch_zone",
				Data: map[string]interface{}{"zone_id": -1, "avoid_zones": avoidList},
			})
		}
	}
	m.addLog("INFO", "HỘI ĐỒNG", fmt.Sprintf("✅ Diệt xong %s tại M%d K%d (%s) → Tách %d acc về khu up lại!",
		finishedEntry.BossName, mapID, finishedEntry.ZoneID, reason, len(releaseIDs)))
	m.emitState()
}

// SyncBossRallyForAccount kéo acc mới kết nối vào đợt hội đồng đang diễn ra trên cùng SV + Map đích.
func (m *Manager) SyncBossRallyForAccount(accountID string) {
	cfg := m.store.GetSettings()
	if !cfg.CoopBossKill {
		return
	}
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok || acc.Role == model.RoleReceiver {
		return
	}
	mapID := m.effectiveFarmMapForAcc(acc, cfg)
	key := bossRallyKey(acc.Server, mapID)

	m.mu.Lock()
	grp := m.bossRallies[key]
	if grp == nil || grp.Active == nil {
		m.mu.Unlock()
		return
	}
	rt := m.runtimes[accountID]
	if rt != nil && (rt.TradeActive || rt.NrbDailyDone) {
		m.mu.Unlock()
		return
	}
	grp.Participants[accountID] = true
	if rt != nil {
		rt.BossRallyActive = true
		rt.BossRallyZone = grp.Active.ZoneID
		rt.BossRallyName = grp.Active.BossName
	}
	activeCopy := *grp.Active
	m.mu.Unlock()

	m.sendBossRallyStart([]string{accountID}, mapID, activeCopy)
}

// TickBossRallies giám sát watchdog 180s & kéo acc mới vào hội đồng trong supervisorLoop.
func (m *Manager) TickBossRallies() {
	cfg := m.store.GetSettings()
	if !cfg.CoopBossKill {
		return
	}
	all := m.store.GetAccounts()
	now := time.Now()
	type expiredItem struct {
		key    string
		zoneID int
		reason string
	}
	type joinItem struct {
		accID string
		mapID int
		entry bossRallyEntry
	}
	var expired []expiredItem
	var joins []joinItem

	m.mu.Lock()
	for key, grp := range m.bossRallies {
		if grp == nil || grp.Active == nil {
			continue
		}
		eligible := m.collectEligibleRallyPeersLocked(all, cfg, grp.Server, grp.MapID)
		if len(eligible) == 0 {
			expired = append(expired, expiredItem{key: key, zoneID: grp.Active.ZoneID, reason: "hết acc tham gia"})
			continue
		}
		if now.Sub(grp.ActiveSince) >= bossRallyWatchdogTTL {
			expired = append(expired, expiredItem{key: key, zoneID: grp.Active.ZoneID, reason: "quá hạn 180s"})
			continue
		}
		for _, p := range eligible {
			if !grp.Participants[p.ID] {
				grp.Participants[p.ID] = true
				if rt, ok := m.runtimes[p.ID]; ok {
					rt.BossRallyActive = true
					rt.BossRallyZone = grp.Active.ZoneID
					rt.BossRallyName = grp.Active.BossName
				}
				joins = append(joins, joinItem{accID: p.ID, mapID: grp.MapID, entry: *grp.Active})
			}
		}
	}
	m.mu.Unlock()

	for _, j := range joins {
		m.sendBossRallyStart([]string{j.accID}, j.mapID, j.entry)
	}
	for _, ex := range expired {
		m.advanceOrFinishBossRally(ex.key, ex.zoneID, ex.reason)
	}
}

func (m *Manager) CancelAllBossRallies(reason string) {
	var releaseIDs []string
	m.mu.Lock()
	for k, grp := range m.bossRallies {
		if grp != nil {
			for pid := range grp.Participants {
				releaseIDs = append(releaseIDs, pid)
				if rt, ok := m.runtimes[pid]; ok {
					rt.BossRallyActive = false
					rt.BossRallyZone = -1
					rt.BossRallyName = ""
				}
			}
		}
		delete(m.bossRallies, k)
	}
	m.mu.Unlock()
	if len(releaseIDs) > 0 {
		m.sendBossRallyStop(releaseIDs)
		m.addLog("INFO", "HỘI ĐỒNG", fmt.Sprintf("⏹ Đã hủy hội đồng diệt Boss (%s)", reason))
		m.emitState()
	}
}

// HandleManualZoneSelected mở khóa khu riêng khi người dùng bấm chọn khu trực tiếp trên cửa sổ game hiện (.NET).
func (m *Manager) HandleManualZoneSelected(accountID string, mapID, zoneID int) {
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok || zoneID < 0 {
		return
	}
	unlocked := false
	if acc.FarmZoneID >= 0 || acc.GobackZoneID >= 0 {
		acc.FarmZoneID = -1
		acc.GobackZoneID = -1
		_, _ = m.store.UpsertAccount(acc)
		unlocked = true
	}
	m.mu.Lock()
	m.lastZoneSplitAt[accountID] = time.Now().Add(20 * time.Second)
	m.mu.Unlock()
	if unlocked {
		m.SendConfigSyncTo(accountID)
		m.addLog("INFO", acc.Username, fmt.Sprintf("🔓 Đã mở khóa khu về KAuto theo chọn tay trong game (M%d K%d)", mapID, zoneID))
	}
}

func (m *Manager) sendBossRallyStart(accountIDs []string, mapID int, entry bossRallyEntry) {
	if m.hub == nil || len(accountIDs) == 0 {
		return
	}
	cmd := socket.ServerCmd{
		Cmd: "boss_rally",
		Data: map[string]interface{}{
			"active":    true,
			"map_id":    mapID,
			"zone_id":   entry.ZoneID,
			"boss_name": entry.BossName,
			"owner":     entry.OwnerUsername,
		},
	}
	for _, id := range accountIDs {
		if m.hub.IsConnected(id) {
			_ = m.hub.SendTo(id, cmd)
		}
	}
}

func (m *Manager) sendBossRallyStop(accountIDs []string) {
	if m.hub == nil || len(accountIDs) == 0 {
		return
	}
	cmd := socket.ServerCmd{
		Cmd:  "boss_rally",
		Data: map[string]interface{}{"active": false},
	}
	for _, id := range accountIDs {
		if m.hub.IsConnected(id) {
			_ = m.hub.SendTo(id, cmd)
		}
	}
}
