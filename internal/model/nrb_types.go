package model

const (
	RoleFarm     = "farm"
	RoleSender   = RoleFarm
	RoleReceiver = "receiver"

	ItemIDNrbPouchDefault = 1958 // Túi ngọc rồng băng (type=27, upToUp=false)
	ItemIDNrbBallMin      = 925  // Ngọc rồng băng 1 sao
	ItemIDNrbBallMax      = 931  // Ngọc rồng băng 7 sao

	MapDaoKame            = 5
	MapSieuThi            = 84
	MaxTradeSlotsPerRound = 8
)

// ItemCount đếm số lượng vật phẩm theo Template ID.
type ItemCount struct {
	ItemID int    `json:"item_id"`
	Name   string `json:"name,omitempty"`
	Qty    int    `json:"qty"`
}

// TradeQueueItem 1 acc farm đang xếp hàng chờ gom Túi NR Băng về Acc Nhận.
type TradeQueueItem struct {
	ID              string `json:"id"`
	Server          string `json:"server"`
	AccountID       string `json:"account_id"`
	Username        string `json:"username"`
	CharID          int    `json:"char_id"`
	CharName        string `json:"char_name"`
	BagMatchedQty   int    `json:"bag_matched_qty"`
	BagMatchedSlots int    `json:"bag_matched_slots"`
	BoxMatchedQty   int    `json:"box_matched_qty"`
	BoxMatchedSlots int    `json:"box_matched_slots"`
	EnqueuedAt      int64  `json:"enqueued_at"`
}

// TradeSession 1 phiên giao dịch 1-1 đang chạy (khóa cứng CharID hai bên).
type TradeSession struct {
	SessionID      string `json:"session_id"`
	Server         string `json:"server"`
	GiverID        string `json:"giver_id"`
	GiverName      string `json:"giver_name"`
	GiverCharID    int    `json:"giver_char_id"`
	ReceiverID     string `json:"receiver_id"`
	ReceiverName   string `json:"receiver_name"`
	ReceiverCharID int    `json:"receiver_char_id"`
	TargetItemIDs  []int  `json:"target_item_ids"`
	PlannedSlots   int    `json:"planned_slots"`
	MeetMapID      int    `json:"meet_map_id"`
	MeetZoneID     int    `json:"meet_zone_id"`
	Stage          string `json:"stage"`
	RetryCount     int    `json:"retry_count"`
	StartedAt      int64  `json:"started_at"`
	DeadlineAt     int64  `json:"deadline_at"`
}

// TradeHistoryRecord bản ghi lịch sử mỗi lượt gom Túi NR Băng.
type TradeHistoryRecord struct {
	ID             string      `json:"id"`
	Timestamp      int64       `json:"timestamp"`
	Server         string      `json:"server"`
	GiverID        string      `json:"giver_id"`
	GiverName      string      `json:"giver_name"`
	GiverCharID    int         `json:"giver_char_id"`
	ReceiverID     string      `json:"receiver_id"`
	ReceiverName   string      `json:"receiver_name"`
	ReceiverCharID int         `json:"receiver_char_id"`
	Items          []ItemCount `json:"items,omitempty"`
	TotalQty       int         `json:"total_qty"`
	MeetMapID      int         `json:"meet_map_id"`
	MeetZoneID     int         `json:"meet_zone_id"`
	Status         string      `json:"status"` // "success" | "failed" | "timeout" | "cancelled"
	Note           string      `json:"note,omitempty"`
}

// TradeStatusSnapshot ảnh chụp hàng đợi & phiên giao dịch đang chạy cho Web UI.
type TradeStatusSnapshot struct {
	Sessions []TradeSession   `json:"sessions"`
	Queue    []TradeQueueItem `json:"queue"`
}

// IsNrbProtectedItemID trả về true nếu itemID là Túi NR Băng hoặc Ngọc Rồng Băng 1-7 sao.
func IsNrbProtectedItemID(itemID int, pouchIDs []int) bool {
	if itemID == ItemIDNrbPouchDefault || (itemID >= ItemIDNrbBallMin && itemID <= ItemIDNrbBallMax) {
		return true
	}
	for _, id := range pouchIDs {
		if id == itemID {
			return true
		}
	}
	return false
}
