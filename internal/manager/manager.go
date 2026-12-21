package manager

import (
	"context"
	"fmt"
	"strings"
	"sync"
	"time"

	"auto-farm-nrb/internal/desktop"
	"auto-farm-nrb/internal/model"
	"auto-farm-nrb/internal/notify"
	"auto-farm-nrb/internal/proxy"
	"auto-farm-nrb/internal/socket"
	"auto-farm-nrb/internal/store"
	"auto-farm-nrb/internal/tradehub"
)

const maxLogEntries = 260

type EventEmitter func(eventName string, payload interface{})

type Manager struct {
	mu              sync.RWMutex
	store           *store.Store
	hub             *socket.Hub
	swarm           *desktop.SwarmDaemon
	flashPool       *proxy.FlashPool
	capGate          *captchaGateState
	daily            *dailyTracker
	tradeHub         *tradehub.Hub
	detectedNrbIDs   map[int]bool
	manualGomPending map[string]bool
	runtimes         map[string]*model.AccountRuntime
	desiredRun      map[string]bool
	desiredHeadless map[string]bool
	stoppedByUser   map[string]bool
	sessionGen      map[string]uint64
	visiblePID      map[string]int
	lastSwarmExitAt map[string]time.Time
	launching       map[string]bool
	bossZones       map[string]time.Time
	bossAlertSentAt map[string]time.Time
	bossRallies     map[string]*bossRallyGroup
	lastZoneSplitAt map[string]time.Time
	arrangeMu       sync.Mutex
	arrangePending  bool
	logs            []model.LogEntry
	emitEvent       EventEmitter
	ctx                context.Context
	cancel             context.CancelFunc
	started            bool
	socketPortOverride int
}

func (m *Manager) SetSocketPortOverride(port int) {
	m.mu.Lock()
	m.socketPortOverride = port
	m.mu.Unlock()
}

func (m *Manager) effectiveSocketPort() int {
	if m.socketPortOverride > 1024 && m.socketPortOverride <= 65535 {
		return m.socketPortOverride
	}
	return m.store.GetSettings().SocketPort
}

func New(st *store.Store, emit EventEmitter) *Manager {
	ctx, cancel := context.WithCancel(context.Background())
	m := &Manager{
		store:           st,
		flashPool:       proxy.NewFlashPool(),
		capGate:          newCaptchaGate(),
		daily:            newDailyTracker(st.DataDir()),
		tradeHub:         tradehub.NewHub(nil),
		detectedNrbIDs:   make(map[int]bool),
		manualGomPending: make(map[string]bool),
		runtimes:         make(map[string]*model.AccountRuntime),
		desiredRun:      make(map[string]bool),
		desiredHeadless: make(map[string]bool),
		stoppedByUser:   make(map[string]bool),
		sessionGen:      make(map[string]uint64),
		visiblePID:      make(map[string]int),
		lastSwarmExitAt: make(map[string]time.Time),
		launching:       make(map[string]bool),
		bossZones:       make(map[string]time.Time),
		bossAlertSentAt: make(map[string]time.Time),
		bossRallies:     make(map[string]*bossRallyGroup),
		lastZoneSplitAt: make(map[string]time.Time),
		logs:            make([]model.LogEntry, 0, maxLogEntries),
		emitEvent:       emit,
		ctx:             ctx,
		cancel:          cancel,
	}
	m.swarm = desktop.NewSwarmDaemon(m.handleSwarmExit)
	return m
}

func (m *Manager) Start() error {
	m.mu.Lock()
	if m.started {
		m.mu.Unlock()
		return nil
	}
	port := m.effectiveSocketPort()
	m.hub = socket.NewHub(port, socket.Handlers{
		VerifySig: func(accountID, sig string) bool {
			return strings.EqualFold(strings.TrimSpace(sig), store.ComputeSessionSig(accountID))
		},
		OnHello:           m.handleHello,
		OnTelemetry:       m.handleTelemetry,
		OnEvent:           m.handleEvent,
		OnCaptcha:         m.handleCaptcha,
		OnInventorySynced: m.handleInventorySynced,
		OnTradeRequest:    m.handleTradeRequest,
		OnMeetZoneLocked:  m.handleMeetZoneLocked,
		OnMeetZoneFailed:  m.handleMeetZoneFailed,
		OnTradeProgress:   m.handleTradeProgress,
		OnDisconnect:      m.handleDisconnect,
	})
	m.started = true
	m.mu.Unlock()

	if err := m.hub.Start(); err != nil {
		m.mu.Lock()
		m.started = false
		m.mu.Unlock()
		return err
	}
	go m.supervisorLoop()
	m.addLog("INFO", "HỆ THỐNG", fmt.Sprintf("Socket Hub sẵn sàng tại 127.0.0.1:%d", port))
	return nil
}

func (m *Manager) Stop() {
	m.cancel()
	m.StopAll("đóng ứng dụng")
	if m.swarm != nil {
		m.swarm.Shutdown()
	}
	if m.hub != nil {
		m.hub.Stop()
	}
}

func (m *Manager) StartAccountWithMode(accountID string, headless bool) error {
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return fmt.Errorf("không tìm thấy tài khoản %s", accountID)
	}
	return m.startOneInternal(acc.ID, headless, false)
}

func (m *Manager) StartAccount(accountID string) error {
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return fmt.Errorf("không tìm thấy tài khoản %s", accountID)
	}
	cfg := m.store.GetSettings()
	headless := cfg.Headless
	if acc.RunMode == "headless" {
		headless = true
	} else if acc.RunMode == "visible" {
		headless = false
	}
	return m.startOneInternal(acc.ID, headless, false)
}

func (m *Manager) StartAllWithMode(headless bool) (int, error) {
	accs := m.store.GetAccounts()
	cfg := m.store.GetSettings()
	stagger := time.Duration(cfg.StaggerMs) * time.Millisecond
	if stagger < 200*time.Millisecond {
		stagger = 200 * time.Millisecond
	}
	alreadySameMode := 0
	m.mu.RLock()
	for _, a := range accs {
		if a.Role == model.RoleReceiver {
			continue
		}
		if rt, ok := m.runtimes[a.ID]; ok && (rt.Status == "running" || rt.Status == "starting") {
			if (rt.RunningMode == "headless") == headless {
				alreadySameMode++
			}
		}
	}
	m.mu.RUnlock()

	started := 0
	for _, a := range accs {
		if !a.Enabled {
			continue
		}
		if a.Role == model.RoleReceiver {
			continue
		}
		if m.HasReachedNrbDailyGoal(a.ID) {
			m.addLog("INFO", a.Username, "🎉 Bỏ qua Chạy Hết: đã đủ chỉ tiêu Túi NR Băng hôm nay (bấm ↺ Reset NRB ngày nếu muốn farm thêm)")
			continue
		}
		if m.HasReachedDailyLimit(a.ID) {
			m.addLog("INFO", a.Username, "⏰ Bỏ qua Chạy Hết: đã đủ giới hạn giờ online hôm nay (bấm ↺ Reset giờ ngày nếu muốn chạy thêm)")
			continue
		}
		m.mu.RLock()
		rt := m.runtimes[a.ID]
		sameModeRunning := rt != nil && (rt.Status == "running" || rt.Status == "starting") && (rt.RunningMode == "headless") == headless
		m.mu.RUnlock()
		if sameModeRunning {
			continue
		}
		if cfg.MaxTabs > 0 && alreadySameMode+started >= cfg.MaxTabs {
			break
		}
		go func(id string, delay time.Duration) {
			if delay > 0 {
				select {
				case <-time.After(delay):
				case <-m.ctx.Done():
					return
				}
			}
			_ = m.startOneInternal(id, headless, false)
		}(a.ID, time.Duration(started)*stagger)
		started++
	}
	return started, nil
}

func (m *Manager) SwitchAccountMode(accountID string, toHeadless bool) error {
	m.stopOneInternal(accountID, "chuyển chế độ", false)
	return m.StartAccountWithMode(accountID, toHeadless)
}

func (m *Manager) StopAccount(accountID string) {
	m.stopOneInternal(accountID, "người dùng dừng", false)
}

func (m *Manager) StopAll(reason string) {
	accs := m.store.GetAccounts()
	for _, a := range accs {
		m.stopOneInternal(a.ID, reason, false)
	}
	m.emitState()
}

func (m *Manager) startOneInternal(accountID string, headless bool, isRelog bool) error {
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return fmt.Errorf("không tìm thấy tài khoản %s", accountID)
	}
	if acc.Role != model.RoleReceiver && m.HasReachedDailyLimit(accountID) {
		return fmt.Errorf("%s đã đủ giới hạn giờ online hôm nay — bấm ↺ Reset giờ ngày nếu muốn chạy thêm", acc.Username)
	}
	m.mu.Lock()
	if m.launching[accountID] {
		m.mu.Unlock()
		return nil
	}
	needCleanupOld := false
	if rt0, ok0 := m.runtimes[accountID]; ok0 {
		if rt0.Status == "running" || rt0.Status == "starting" || rt0.PID > 0 || rt0.Connected {
			needCleanupOld = true
		}
	}
	if m.visiblePID[accountID] > 0 {
		needCleanupOld = true
	}
	m.mu.Unlock()

	// Bắt buộc dọn sạch phiên/tiến trình cũ (cả Visible lẫn Headless) trước khi mở mới — cấm 2 engine chạy song song 1 acc!
	if needCleanupOld {
		m.stopOneInternal(accountID, "dọn phiên cũ trước khi mở", true)
	}

	m.mu.Lock()
	if m.launching[accountID] {
		m.mu.Unlock()
		return nil
	}
	m.launching[accountID] = true
	m.sessionGen[accountID]++
	myGen := m.sessionGen[accountID]
	m.desiredRun[accountID] = true
	m.desiredHeadless[accountID] = headless
	delete(m.stoppedByUser, accountID)
	rt := m.getOrCreateRuntimeLocked(accountID)
	rt.Status = "starting"
	rt.Connected = false
	rt.LastError = ""
	if headless {
		rt.RunningMode = "headless"
	} else {
		rt.RunningMode = "visible"
	}
	if isRelog {
		rt.RestartCount++
		rt.Stats.Relogs++
	}
	m.mu.Unlock()
	m.emitState()

	defer func() {
		m.mu.Lock()
		delete(m.launching, accountID)
		m.mu.Unlock()
		m.emitState()
	}()

	cfg := m.store.GetSettings()
	sv, _ := m.store.GetServerByID(acc.Server)
	forceRotate := isRelog && cfg.FlashProxy.RotateOnRelog
	prx, err := m.resolveProxyForAccount(acc, cfg, forceRotate)
	if err != nil {
		m.mu.Lock()
		if m.sessionGen[accountID] == myGen {
			r := m.getOrCreateRuntimeLocked(accountID)
			r.Status = "error"
			r.LastError = err.Error()
			delete(m.desiredRun, accountID)
		}
		m.mu.Unlock()
		m.addLog("ERROR", acc.Username, err.Error())
		return err
	}

	m.mu.Lock()
	if !m.desiredRun[accountID] || m.sessionGen[accountID] != myGen {
		m.mu.Unlock()
		return nil
	}
	r0 := m.getOrCreateRuntimeLocked(accountID)
	r0.ActiveProxy = prx.DisplayLabel
	r0.FlashSession = prx.FlashSession
	r0.FlashExpires = prx.FlashExpires
	m.mu.Unlock()

	avoidZones := m.AvoidFarmZonesFor(accountID)
	launchCfg := m.effectiveTradeSettings()
	launchCfg.MaxOnlineMinutes = 0 // Go Manager quản lý đồng hồ ngày bền qua relog & bảo trì
	if headless {
		req := desktop.SwarmStartReq{
			AccountID:       acc.ID,
			Username:        acc.Username,
			Password:        acc.Password,
			Host:            sv.Host,
			Port:            sv.Port,
			Proxy:           prx.URI,
			HubPort:         m.hub.Port(),
			Role:            acc.Role,
			FarmMapID:       acc.FarmMapID,
			FarmZoneID:      acc.FarmZoneID,
			AvoidFarmZones:  avoidZones,
			GobackEnabled:   acc.GobackEnabled,
			GobackMapID:     acc.GobackMapID,
			GobackZoneID:    acc.GobackZoneID,
			GobackUseCoords: acc.GobackUseCoords,
			GobackX:         acc.GobackX,
			GobackY:         acc.GobackY,
			TargetPower:     acc.TargetPower,
			TargetGold:      acc.TargetGold,
			Settings:        launchCfg,
		}
		pid, err := m.swarm.StartSession(cfg.GameExePath, req)
		if err != nil {
			m.mu.Lock()
			if m.sessionGen[accountID] == myGen {
				r := m.getOrCreateRuntimeLocked(accountID)
				r.Status = "error"
				r.LastError = err.Error()
			}
			m.mu.Unlock()
			m.addLog("ERROR", acc.Username, "Lỗi mở phiên ẩn Rust: "+err.Error())
			return err
		}
		m.mu.Lock()
		if !m.desiredRun[accountID] || m.sessionGen[accountID] != myGen {
			m.mu.Unlock()
			if m.swarm != nil {
				m.swarm.StopSession(accountID)
			}
			return nil
		}
		r := m.getOrCreateRuntimeLocked(accountID)
		r.PID = pid
		r.HWND = 0
		r.Status = "running"
		r.RunningMode = "headless"
		r.LastHeartbeat = model.NowUnixMs()
		m.mu.Unlock()
		m.addLog("INFO", acc.Username, fmt.Sprintf("👻 Chạy ẩn Rust PID=%d (%s · %s)", pid, sv.Name, prx.DisplayLabel))
		return nil
	}

	res, err := desktop.StartGame(desktop.LaunchSpec{
		GameExePath:  cfg.GameExePath,
		RuntimeDir:   m.store.RuntimeDir(),
		Account:      acc,
		Server:       sv,
		Settings:     launchCfg,
		ProxyStr:     prx.URI,
		ProxyType:    prx.Type,
		SocketPort:   m.hub.Port(),
		WindowWidth:  cfg.WindowWidth,
		WindowHeight: cfg.WindowHeight,
		Headless:     false,
		PrivacyMode:  cfg.PrivacyMode,
		DisplayAlias: m.aliasForAccount(acc),
		TitlePrefix:  cfg.WindowTitlePrefix,
		OnProcessStarted: func(pid int) {
			m.mu.Lock()
			if !m.desiredRun[accountID] || m.sessionGen[accountID] != myGen {
				m.mu.Unlock()
				_ = desktop.KillProcess(pid)
				return
			}
			m.visiblePID[accountID] = pid
			r := m.getOrCreateRuntimeLocked(accountID)
			r.PID = pid
			r.Status = "running"
			r.RunningMode = "visible"
			r.LastHeartbeat = model.NowUnixMs()
			m.mu.Unlock()
		},
	})
	if err != nil {
		m.mu.Lock()
		if m.sessionGen[accountID] == myGen {
			r := m.getOrCreateRuntimeLocked(accountID)
			r.Status = "error"
			r.LastError = err.Error()
		}
		m.mu.Unlock()
		m.addLog("ERROR", acc.Username, "Lỗi mở tab game: "+err.Error())
		return err
	}
	m.mu.Lock()
	if !m.desiredRun[accountID] || m.sessionGen[accountID] != myGen {
		delete(m.visiblePID, accountID)
		m.mu.Unlock()
		if res.PID > 0 {
			_ = desktop.KillProcess(res.PID)
		}
		return nil
	}
	m.visiblePID[accountID] = res.PID
	if res.HWND != 0 {
		r := m.getOrCreateRuntimeLocked(accountID)
		r.HWND = res.HWND
	}
	m.mu.Unlock()
	if res.HWND != 0 {
		m.ScheduleAutoArrange()
	}
	m.addLog("INFO", acc.Username, fmt.Sprintf("👁 Mở tab game PID=%d (%s · %s)", res.PID, sv.Name, prx.DisplayLabel))
	return nil
}

func (m *Manager) stopOneInternal(accountID, reason string, keepDesired bool) {
	acc, hasAcc := m.store.GetAccountByID(accountID)
	m.ClearPendingCaptcha(accountID)

	swarmPID := 0
	if m.swarm != nil {
		swarmPID = m.swarm.PID()
	}
	hubPID := 0
	if m.hub != nil {
		hubPID = m.hub.ClientPID(accountID)
	}

	m.mu.Lock()
	m.sessionGen[accountID]++
	if !keepDesired {
		delete(m.desiredRun, accountID)
		delete(m.desiredHeadless, accountID)
		m.stoppedByUser[accountID] = true
	}
	rt, ok := m.runtimes[accountID]
	var rtPID int
	var mode string
	vpid := m.visiblePID[accountID]
	delete(m.visiblePID, accountID)
	if ok {
		rtPID = rt.PID
		mode = rt.RunningMode
		rt.Status = "stopped"
		rt.Connected = false
		rt.PID = 0
		rt.HWND = 0
		rt.RamMB = 0
		rt.BossRallyActive = false
		rt.BossRallyZone = -1
		rt.BossRallyName = ""
	}
	m.mu.Unlock()

	// Luôn dừng CẢ phiên ẩn Rust lẫn tiến trình hiện .NET (diệt sạch tiến trình mồ côi khi từng chuyển chế độ)
	if m.swarm != nil {
		m.swarm.StopSession(accountID)
	}
	if m.hub != nil {
		if m.hub.IsConnected(accountID) {
			_ = m.hub.SendTo(accountID, socket.ServerCmd{Cmd: "exit"})
		}
		m.hub.DisconnectClient(accountID)
	}

	pidsToKill := make([]int, 0, 3)
	addKill := func(p int) {
		if p <= 0 || (swarmPID > 0 && p == swarmPID) {
			return
		}
		for _, ex := range pidsToKill {
			if ex == p {
				return
			}
		}
		pidsToKill = append(pidsToKill, p)
	}
	addKill(vpid)
	if mode != "headless" {
		addKill(rtPID)
	}
	addKill(hubPID)

	if len(pidsToKill) > 0 {
		deadline := time.Now().Add(450 * time.Millisecond)
		for time.Now().Before(deadline) {
			anyAlive := false
			for _, p := range pidsToKill {
				if desktop.IsProcessAlive(p) {
					anyAlive = true
					break
				}
			}
			if !anyAlive {
				break
			}
			time.Sleep(40 * time.Millisecond)
		}
		for _, p := range pidsToKill {
			if desktop.IsProcessAlive(p) {
				_ = desktop.KillProcess(p)
			}
		}
	}

	if hasAcc && (rtPID > 0 || vpid > 0 || hubPID > 0) && !keepDesired {
		m.addLog("INFO", acc.Username, fmt.Sprintf("Đã dừng phiên (%s)", reason))
		if mode != "headless" || len(pidsToKill) > 0 {
			m.ScheduleAutoArrange()
		}
	}
	m.emitState()
}

func (m *Manager) handleSwarmExit(accountID, reason string) {
	m.mu.Lock()
	rt, ok := m.runtimes[accountID]
	wantRelog := m.desiredRun[accountID] && m.desiredHeadless[accountID] && !m.stoppedByUser[accountID]
	exitGen := m.sessionGen[accountID]
	now := time.Now()
	backoff := 3 * time.Second
	if prev, has := m.lastSwarmExitAt[accountID]; has && now.Sub(prev) < 15*time.Second {
		backoff = 8 * time.Second
	}
	m.lastSwarmExitAt[accountID] = now
	if ok && rt.RunningMode == "headless" {
		rt.Status = "stopped"
		rt.Connected = false
		rt.PID = 0
	}
	m.mu.Unlock()
	if wantRelog && m.store.GetSettings().AutoRelog {
		go func(gen uint64, wait time.Duration) {
			select {
			case <-time.After(wait):
			case <-m.ctx.Done():
				return
			}
			m.mu.RLock()
			stillWant := m.desiredRun[accountID] && m.desiredHeadless[accountID] && !m.stoppedByUser[accountID] && m.sessionGen[accountID] == gen
			m.mu.RUnlock()
			if stillWant {
				_ = m.startOneInternal(accountID, true, true)
			}
		}(exitGen, backoff)
	}
	m.emitState()
}

func (m *Manager) supervisorLoop() {
	tk := time.NewTicker(4 * time.Second)
	defer tk.Stop()
	for {
		select {
		case <-m.ctx.Done():
			return
		case <-tk.C:
			m.sampleRamAndCheckLag()
			m.TickDailyLimits()
			m.tickTradeHub()
			m.TickBossRallies()
			m.SweepZoneCollisions()
		}
	}
}

func (m *Manager) sampleRamAndCheckLag() {
	cfg := m.store.GetSettings()
	nowMs := model.NowUnixMs()
	lagMs := int64(cfg.CheckLagSec) * 1000
	if lagMs < 15000 {
		lagMs = 45000
	}
	var toRelog []struct {
		id       string
		headless bool
		reason   string
	}
	swarmRam := 0
	if m.swarm != nil && m.swarm.PID() > 0 {
		swarmRam = desktop.GetProcessMemoryMB(m.swarm.PID())
	}

	m.mu.Lock()
	headlessRunning := 0
	for _, rt := range m.runtimes {
		if rt.Status == "running" && rt.RunningMode == "headless" {
			headlessRunning++
		}
	}
	for id, rt := range m.runtimes {
		if rt.Status != "running" {
			continue
		}
		if rt.RunningMode == "headless" {
			if headlessRunning > 0 {
				rt.RamMB = maxInt(1, swarmRam/headlessRunning)
			}
			if cfg.AutoRelog && m.desiredRun[id] && rt.Connected && rt.LastHeartbeat > 0 && nowMs-rt.LastHeartbeat > lagMs {
				toRelog = append(toRelog, struct {
					id       string
					headless bool
					reason   string
				}{id: id, headless: true, reason: fmt.Sprintf("phiên ẩn treo quá %ds", cfg.CheckLagSec)})
			}
			continue
		}
		if rt.PID > 0 && !desktop.IsProcessAlive(rt.PID) {
			rt.Status = "stopped"
			rt.Connected = false
			rt.PID = 0
			rt.HWND = 0
			rt.RamMB = 0
			if m.desiredRun[id] && cfg.AutoRelog {
				toRelog = append(toRelog, struct {
					id       string
					headless bool
					reason   string
				}{id: id, headless: false, reason: "tiến trình tự tắt"})
			}
			continue
		}
		if rt.PID > 0 {
			rt.RamMB = desktop.GetProcessMemoryMB(rt.PID)
		}
		if cfg.AutoRelog && rt.Connected && rt.LastHeartbeat > 0 && nowMs-rt.LastHeartbeat > lagMs {
			toRelog = append(toRelog, struct {
				id       string
				headless bool
				reason   string
			}{id: id, headless: false, reason: fmt.Sprintf("treo quá %ds", cfg.CheckLagSec)})
		}
	}
	m.mu.Unlock()

	for _, r := range toRelog {
		m.stopOneInternal(r.id, r.reason, true)
		go func(accID string, hl bool) {
			time.Sleep(2 * time.Second)
			_ = m.startOneInternal(accID, hl, true)
		}(r.id, r.headless)
	}
	m.emitState()
}

func (m *Manager) sendTelegramAlert(text string) {
	cfg := m.store.GetSettings()
	if !cfg.TelegramEnabled || cfg.TelegramToken == "" || cfg.TelegramChatID == "" {
		return
	}
	go func() {
		_ = notify.SendTelegram(cfg.TelegramToken, cfg.TelegramChatID, text)
	}()
}

func (m *Manager) getOrCreateRuntimeLocked(accountID string) *model.AccountRuntime {
	rt, ok := m.runtimes[accountID]
	if !ok {
		rt = &model.AccountRuntime{AccountID: accountID, Status: "stopped", MapID: -1, ZoneID: -1}
		m.runtimes[accountID] = rt
	}
	return rt
}

func (m *Manager) addLog(level, account, msg string) {
	entry := model.LogEntry{
		Time:    time.Now().Format("15:04:05"),
		Level:   level,
		Account: account,
		Message: msg,
	}
	m.mu.Lock()
	m.logs = append(m.logs, entry)
	if len(m.logs) > maxLogEntries {
		m.logs = m.logs[len(m.logs)-maxLogEntries:]
	}
	m.mu.Unlock()
	if m.emitEvent != nil {
		m.emitEvent("log", entry)
	}
}

func (m *Manager) emitState() {
	if m.emitEvent != nil {
		m.emitEvent("state", nil)
	}
}

func (m *Manager) aliasForAccount(acc model.Account) string {
	accs := m.store.GetAccounts()
	for i, a := range accs {
		if a.ID == acc.ID {
			return fmt.Sprintf("Acc #%02d", i+1)
		}
	}
	return "Acc ***"
}

func appendAccHistoryLocked(rt *model.AccountRuntime, entry string) {
	line := time.Now().Format("15:04:05") + " " + entry
	rt.RecentEvents = append(rt.RecentEvents, line)
	if len(rt.RecentEvents) > 30 {
		rt.RecentEvents = rt.RecentEvents[len(rt.RecentEvents)-30:]
	}
}

func maxInt(a, b int) int {
	if a > b {
		return a
	}
	return b
}
