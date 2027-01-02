package socket

import (
	"bufio"
	"encoding/json"
	"fmt"
	"net"
	"strings"
	"sync"
	"time"

	"auto-farm-nrb/internal/model"
)

type ClientEnvelope struct {
	Type      string          `json:"type"`
	AccountID string          `json:"account_id"`
	Username  string          `json:"username,omitempty"`
	PID       int             `json:"pid,omitempty"`
	Sig       string          `json:"sig,omitempty"`
	Payload   json.RawMessage `json:"payload,omitempty"`
}

type ServerCmd struct {
	Cmd  string      `json:"cmd"`
	Data interface{} `json:"data,omitempty"`
}

type TelemetryPayload struct {
	CharID        int               `json:"char_id"`
	CharName      string            `json:"char_name"`
	Gender        int               `json:"gender"`
	MapID         int               `json:"map_id"`
	MapName       string            `json:"map_name"`
	ZoneID        int               `json:"zone_id"`
	CX            int               `json:"cx"`
	CY            int               `json:"cy"`
	HP            int64             `json:"hp"`
	HPFull        int64             `json:"hp_full"`
	MP            int64             `json:"mp"`
	MPFull        int64             `json:"mp_full"`
	Stamina       int               `json:"stamina"`
	MaxStamina    int               `json:"max_stamina"`
	TaskID        int               `json:"task_id"`
	HasGrape      bool              `json:"has_grape"`
	Power         int64             `json:"power"`
	Potential     int64             `json:"potential"`
	Gold          int64             `json:"gold"`
	GoldBars      int               `json:"gold_bars"`
	Gems          int               `json:"gems"`
	BagFree       int               `json:"bag_free"`
	BagMax        int               `json:"bag_max"`
	TdltActive    bool              `json:"tdlt_active"`
	FSMState      string            `json:"fsm_state"`
	StatusText    string            `json:"status_text"`
	Paused        bool              `json:"paused"`
	BlackScreen   bool              `json:"black_screen"`
	EcoMode       string            `json:"eco_mode"`
	ActiveProxy      string            `json:"active_proxy"`
	Stats            model.TrainStats  `json:"stats"`
	LearnedSkills    []model.SkillInfo `json:"learned_skills,omitempty"`
	BagItems         []model.ItemCount `json:"bag_items,omitempty"`
	Role             string            `json:"role,omitempty"`
	NrbPouchBag      int               `json:"nrb_pouch_bag"`
	NrbPouchBox      int               `json:"nrb_pouch_box"`
	NrbPouchBagSlots int               `json:"nrb_pouch_bag_slots"`
	NrbPouchBoxSlots int               `json:"nrb_pouch_box_slots"`
	NrbBallsCount    int               `json:"nrb_balls_count"`
	NrbBallsMask     int               `json:"nrb_balls_mask"`
	DetectedNrbIDs   []int             `json:"detected_nrb_ids,omitempty"`
	BoxFree          int               `json:"box_free"`
	BoxMax           int               `json:"box_max"`
	BoxSynced        bool              `json:"box_synced"`
	TradeActive      bool              `json:"trade_active"`
	TradeState       string            `json:"trade_state,omitempty"`
}

type TradeRequestPayload struct {
	CharID          int               `json:"char_id"`
	CharName        string            `json:"char_name"`
	BagMatchedQty   int               `json:"bag_matched_qty"`
	BagMatchedSlots int               `json:"bag_matched_slots"`
	BoxMatchedQty   int               `json:"box_matched_qty"`
	BoxMatchedSlots int               `json:"box_matched_slots"`
	BagFree         int               `json:"bag_free"`
	BoxFree         int               `json:"box_free"`
	MatchedItems    []model.ItemCount `json:"matched_items,omitempty"`
}

type MeetZoneLockedPayload struct {
	SessionID   string `json:"session_id"`
	MeetMapID   int    `json:"meet_map_id"`
	MeetZoneID  int    `json:"meet_zone_id"`
	ZonePlayers int    `json:"zone_players"`
	ZoneMax     int    `json:"zone_max"`
}

type MeetZoneFailedPayload struct {
	SessionID  string `json:"session_id"`
	MeetMapID  int    `json:"meet_map_id"`
	MeetZoneID int    `json:"meet_zone_id"`
	Reason     string `json:"reason"`
}

type TradeProgressPayload struct {
	SessionID               string            `json:"session_id"`
	Stage                   string            `json:"stage"`
	ActualQty               int               `json:"actual_qty,omitempty"`
	TransferredItems        []model.ItemCount `json:"transferred_items,omitempty"`
	GiverAfterBagQty        int               `json:"giver_after_bag_qty,omitempty"`
	GiverAfterBagSlots      int               `json:"giver_after_bag_slots,omitempty"`
	GiverAfterBoxQty        int               `json:"giver_after_box_qty,omitempty"`
	GiverAfterBoxSlots      int               `json:"giver_after_box_slots,omitempty"`
	GiverBagFree            int               `json:"giver_bag_free,omitempty"`
	ReceiverAfterBag        int               `json:"receiver_after_bag,omitempty"`
	ReceiverAfterBox        int               `json:"receiver_after_box,omitempty"`
	ReceiverBagMatchedSlots int               `json:"receiver_bag_matched_slots,omitempty"`
	ReceiverBagFree         int               `json:"receiver_bag_free,omitempty"`
	ReceiverBoxFree         int               `json:"receiver_box_free,omitempty"`
	Reason                  string            `json:"reason,omitempty"`
}

type InventorySyncedPayload struct {
	CharID          int               `json:"char_id"`
	CharName        string            `json:"char_name"`
	BagMatchedQty   int               `json:"bag_matched_qty"`
	BagMatchedSlots int               `json:"bag_matched_slots"`
	BoxMatchedQty   int               `json:"box_matched_qty"`
	BoxMatchedSlots int               `json:"box_matched_slots"`
	BagFree         int               `json:"bag_free"`
	BoxFree         int               `json:"box_free"`
	MatchedItems    []model.ItemCount `json:"matched_items,omitempty"`
	BagStackableIDs []int             `json:"bag_stackable_ids,omitempty"`
	StorageFull     bool              `json:"storage_full"`
	BagBlockedFull  bool              `json:"bag_blocked_full"`
	ReadyToSleep    bool              `json:"ready_to_sleep"`
	Reason          string            `json:"reason,omitempty"`
}

type EventPayload struct {
	Kind    string `json:"kind"`
	Message string `json:"message"`
}

type CaptchaPayload struct {
	RequestID string `json:"request_id"`
	ImageB64  string `json:"image_b64"`
	Hint      string `json:"hint"`
}

type Handlers struct {
	VerifySig         func(accountID, sig string) bool
	OnHello           func(accountID, username string, pid int, sig string)
	OnTelemetry       func(accountID string, t TelemetryPayload)
	OnEvent           func(accountID string, e EventPayload)
	OnCaptcha         func(accountID string, c CaptchaPayload)
	OnInventorySynced func(accountID string, inv InventorySyncedPayload)
	OnTradeRequest    func(accountID string, req TradeRequestPayload)
	OnMeetZoneLocked  func(accountID string, z MeetZoneLockedPayload)
	OnMeetZoneFailed  func(accountID string, f MeetZoneFailedPayload)
	OnTradeProgress   func(accountID string, p TradeProgressPayload)
	OnDisconnect      func(accountID string)
}

type clientConn struct {
	accountID string
	pid       int
	conn      net.Conn
	writeMu   sync.Mutex
}

type Hub struct {
	mu       sync.RWMutex
	port     int
	ln       net.Listener
	clients  map[string]*clientConn
	handlers Handlers
	closed   bool
}

func NewHub(port int, h Handlers) *Hub {
	if port <= 0 {
		port = model.DefaultSocketPort
	}
	return &Hub{
		port:     port,
		clients:  make(map[string]*clientConn),
		handlers: h,
	}
}

func (h *Hub) Port() int { return h.port }

func (h *Hub) Start() error {
	ln, err := net.Listen("tcp", fmt.Sprintf("127.0.0.1:%d", h.port))
	if err != nil {
		return err
	}
	h.mu.Lock()
	h.ln = ln
	h.closed = false
	h.mu.Unlock()
	go h.acceptLoop(ln)
	return nil
}

func (h *Hub) Stop() {
	h.mu.Lock()
	h.closed = true
	ln := h.ln
	h.ln = nil
	conns := make([]*clientConn, 0, len(h.clients))
	for _, c := range h.clients {
		conns = append(conns, c)
	}
	h.clients = make(map[string]*clientConn)
	h.mu.Unlock()
	if ln != nil {
		_ = ln.Close()
	}
	for _, c := range conns {
		_ = c.conn.Close()
	}
}

func (h *Hub) IsConnected(accountID string) bool {
	h.mu.RLock()
	_, ok := h.clients[accountID]
	h.mu.RUnlock()
	return ok
}

func (h *Hub) ClientPID(accountID string) int {
	h.mu.RLock()
	cc := h.clients[accountID]
	h.mu.RUnlock()
	if cc == nil {
		return 0
	}
	return cc.pid
}

func (h *Hub) DisconnectClient(accountID string) {
	h.mu.Lock()
	cc, ok := h.clients[accountID]
	if ok {
		delete(h.clients, accountID)
	}
	h.mu.Unlock()
	if ok && cc != nil {
		_ = cc.conn.Close()
	}
}

func (h *Hub) isCurrentConn(accountID string, cc *clientConn) bool {
	if accountID == "" || cc == nil {
		return false
	}
	h.mu.RLock()
	cur := h.clients[accountID]
	h.mu.RUnlock()
	return cur == cc
}

func (h *Hub) SendTo(accountID string, cmd ServerCmd) error {
	h.mu.RLock()
	cc, ok := h.clients[accountID]
	h.mu.RUnlock()
	if !ok || cc == nil {
		return fmt.Errorf("client %s chưa kết nối", accountID)
	}
	b, err := json.Marshal(cmd)
	if err != nil {
		return err
	}
	b = append(b, '\n')
	cc.writeMu.Lock()
	defer cc.writeMu.Unlock()
	_ = cc.conn.SetWriteDeadline(time.Now().Add(3 * time.Second))
	_, err = cc.conn.Write(b)
	return err
}

func (h *Hub) Broadcast(cmd ServerCmd) {
	h.mu.RLock()
	ids := make([]string, 0, len(h.clients))
	for id := range h.clients {
		ids = append(ids, id)
	}
	h.mu.RUnlock()
	for _, id := range ids {
		_ = h.SendTo(id, cmd)
	}
}

func (h *Hub) acceptLoop(ln net.Listener) {
	for {
		conn, err := ln.Accept()
		if err != nil {
			h.mu.RLock()
			closed := h.closed
			h.mu.RUnlock()
			if closed {
				return
			}
			continue
		}
		go h.serveConn(conn)
	}
}

func (h *Hub) serveConn(conn net.Conn) {
	defer conn.Close()
	if tc, ok := conn.(*net.TCPConn); ok {
		_ = tc.SetNoDelay(true)
	}
	sc := bufio.NewScanner(conn)
	sc.Buffer(make([]byte, 0, 32*1024), 2*1024*1024)
	var accID string
	var cc *clientConn

	for sc.Scan() {
		line := strings.TrimSpace(sc.Text())
		if line == "" {
			continue
		}
		var env ClientEnvelope
		if err := json.Unmarshal([]byte(line), &env); err != nil {
			continue
		}
		switch env.Type {
		case "hello":
			id := strings.TrimSpace(env.AccountID)
			if id == "" {
				return
			}
			if h.handlers.VerifySig != nil && !h.handlers.VerifySig(id, env.Sig) {
				return
			}
			accID = id
			cc = &clientConn{accountID: id, pid: env.PID, conn: conn}
			h.mu.Lock()
			if prev, exists := h.clients[id]; exists && prev != cc {
				_ = prev.conn.Close()
			}
			h.clients[id] = cc
			h.mu.Unlock()
			if h.handlers.OnHello != nil {
				h.handlers.OnHello(id, env.Username, env.PID, env.Sig)
			}
		case "telemetry":
			if !h.isCurrentConn(accID, cc) {
				continue
			}
			var t TelemetryPayload
			if json.Unmarshal(env.Payload, &t) == nil && h.handlers.OnTelemetry != nil {
				h.handlers.OnTelemetry(accID, t)
			}
		case "event":
			if !h.isCurrentConn(accID, cc) {
				continue
			}
			var e EventPayload
			if json.Unmarshal(env.Payload, &e) == nil && h.handlers.OnEvent != nil {
				h.handlers.OnEvent(accID, e)
			}
		case "captcha":
			if !h.isCurrentConn(accID, cc) {
				continue
			}
			var c CaptchaPayload
			if json.Unmarshal(env.Payload, &c) == nil && h.handlers.OnCaptcha != nil {
				h.handlers.OnCaptcha(accID, c)
			}
		case "inventory_synced":
			if !h.isCurrentConn(accID, cc) {
				continue
			}
			var inv InventorySyncedPayload
			if json.Unmarshal(env.Payload, &inv) == nil && h.handlers.OnInventorySynced != nil {
				h.handlers.OnInventorySynced(accID, inv)
			}
		case "trade_request":
			if !h.isCurrentConn(accID, cc) {
				continue
			}
			var req TradeRequestPayload
			if json.Unmarshal(env.Payload, &req) == nil && h.handlers.OnTradeRequest != nil {
				h.handlers.OnTradeRequest(accID, req)
			}
		case "meet_zone_locked":
			if !h.isCurrentConn(accID, cc) {
				continue
			}
			var z MeetZoneLockedPayload
			if json.Unmarshal(env.Payload, &z) == nil && h.handlers.OnMeetZoneLocked != nil {
				h.handlers.OnMeetZoneLocked(accID, z)
			}
		case "meet_zone_failed":
			if !h.isCurrentConn(accID, cc) {
				continue
			}
			var f MeetZoneFailedPayload
			if json.Unmarshal(env.Payload, &f) == nil && h.handlers.OnMeetZoneFailed != nil {
				h.handlers.OnMeetZoneFailed(accID, f)
			}
		case "trade_progress":
			if !h.isCurrentConn(accID, cc) {
				continue
			}
			var p TradeProgressPayload
			if json.Unmarshal(env.Payload, &p) == nil && h.handlers.OnTradeProgress != nil {
				h.handlers.OnTradeProgress(accID, p)
			}
		}
	}

	if accID != "" {
		removed := false
		h.mu.Lock()
		if cur, ok := h.clients[accID]; ok && cur == cc {
			delete(h.clients, accID)
			removed = true
		}
		h.mu.Unlock()
		if removed && h.handlers.OnDisconnect != nil {
			h.handlers.OnDisconnect(accID)
		}
	}
}
