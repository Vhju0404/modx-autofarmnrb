package tradehub

import (
	"fmt"
	"sort"
	"strings"
	"time"

	"auto-farm-nrb/internal/model"
)

func (h *Hub) findSessionLocked(sessionID, accountID string) *activeSession {
	if sessionID != "" {
		if s, ok := h.sessions[sessionID]; ok {
			return s
		}
	}
	if accountID != "" {
		if sid := h.senderBusy[accountID]; sid != "" {
			if s, ok := h.sessions[sid]; ok {
				return s
			}
		}
		if sid := h.receiverBusy[accountID]; sid != "" {
			if s, ok := h.sessions[sid]; ok {
				return s
			}
		}
	}
	return nil
}

func shouldSenderWithdraw(scanBox bool, bagMatchedSlots, boxMatchedQty, bagFree, maxSlots int) bool {
	if !scanBox || boxMatchedQty <= 0 || bagFree <= 0 {
		return false
	}
	if bagMatchedSlots <= 0 {
		return true
	}
	if bagMatchedSlots >= maxSlots {
		return false
	}
	return bagFree >= 2 || bagMatchedSlots == 1
}

func decideReceiverPreAction(bagFree, boxFree, bagMatchedSlots, senderNeedSlots int, autoStoreBox bool) string {
	if !autoStoreBox || boxFree <= 0 || bagMatchedSlots <= 0 {
		return "none"
	}
	if bagFree <= 1 {
		return "store_items"
	}
	if bagFree <= 3 && bagMatchedSlots >= 3 {
		want := senderNeedSlots
		if want > model.MaxTradeSlotsPerRound {
			want = model.MaxTradeSlotsPerRound
		}
		if want == 0 || bagFree < want {
			return "store_items"
		}
	}
	return "none"
}

func intersectStackableIDs(senderStackIDs, recvStackIDs []int) []int {
	if len(senderStackIDs) == 0 || len(recvStackIDs) == 0 {
		return nil
	}
	recvSet := make(map[int]struct{}, len(recvStackIDs))
	for _, id := range recvStackIDs {
		recvSet[id] = struct{}{}
	}
	seen := make(map[int]struct{}, len(senderStackIDs))
	var out []int
	for _, id := range senderStackIDs {
		if _, dup := seen[id]; dup {
			continue
		}
		if _, ok := recvSet[id]; ok {
			seen[id] = struct{}{}
			out = append(out, id)
		}
	}
	sort.Ints(out)
	return out
}

func computeRoundMaxSlots(bagFree, boxFree, bagMatchedSlots int, preAction string, stackOverlap int) int {
	effectiveFree := bagFree
	if preAction == "store_items" {
		canStore := bagMatchedSlots
		if canStore > boxFree {
			canStore = boxFree
		}
		effectiveFree += canStore
	} else if stackOverlap > 0 {
		effectiveFree += stackOverlap
	}
	if effectiveFree < 1 {
		effectiveFree = 1
	}
	if effectiveFree > model.MaxTradeSlotsPerRound {
		effectiveFree = model.MaxTradeSlotsPerRound
	}
	return effectiveFree
}

func sortedFailedZones(m map[int]bool) []int {
	if len(m) == 0 {
		return nil
	}
	out := make([]int, 0, len(m))
	for z := range m {
		if z >= 0 {
			out = append(out, z)
		}
	}
	sort.Ints(out)
	return out
}

func (h *Hub) tryScheduleLocked(accounts []model.Account, settings model.Settings) []Effect {
	var effects []Effect
	if len(settings.TargetItemIDs) == 0 {
		return nil
	}
	timeoutSec := positiveOr(settings.TradeTimeoutSec, 100)
	meetMap := settings.MeetMapID
	if meetMap != model.MapDaoKame && meetMap != model.MapSieuThi {
		meetMap = model.MapDaoKame
	}

	accByID := make(map[string]model.Account, len(accounts))
	for _, a := range accounts {
		accByID[a.ID] = a
	}

	servers := make([]string, 0, len(h.queues))
	for sv := range h.queues {
		servers = append(servers, sv)
	}
	sort.Strings(servers)

	for _, sv := range servers {
		q := h.queues[sv]
		i := 0
		for i < len(q) {
			entry := q[i]
			senderID := entry.Item.AccountID
			if h.senderBusy[senderID] != "" {
				i++
				continue
			}
			sender, ok := accByID[senderID]
			if !ok {
				q = append(q[:i], q[i+1:]...)
				continue
			}

			recv, hasAnyValid, pickEffects := h.pickReceiverLocked(sv, accounts, settings)
			effects = append(effects, pickEffects...)
			if recv == nil {
				if !hasAnyValid {
					if last := h.lastNoReceiver[sv]; last.IsZero() || h.now().Sub(last) >= 5*time.Minute {
						h.lastNoReceiver[sv] = h.now()
						detail := fmt.Sprintf("Server %s không có Acc Nhận khả dụng (chưa thêm, đã đầy kho hoặc bị khóa lệch CharID).", sv)
						effects = append(effects,
							Effect{Kind: EffectLog, LogLevel: "WARN", AccountID: senderID, Server: sv, Reason: detail},
							Effect{Kind: EffectAlertTelegram, Server: sv, AlertTitle: "Thiếu Acc Nhận Gom Đồ", Reason: detail},
						)
					}
				}
				i++
				continue
			}

			q = append(q[:i], q[i+1:]...)
			delete(h.pendingSleep, recv.ID)

			sid := h.nextID("gom")
			now := h.now()
			rs := h.awakeReceivers[recv.ID]
			recvReady := rs != nil && rs.Connected && rs.Synced && rs.CharID > 0 && !rs.CharIDMismatch
			recvCharID := 0
			recvName := bestName(recv.CharName, recv.Username)
			recvBagFree, recvBoxFree, recvBagMatchedSlots := recv.BagFree, recv.BoxFree, recv.BagMatchedSlots
			var recvStackIDs []int
			disableStackCredit := false
			if recvReady {
				recvCharID = rs.CharID
				recvName = bestName(rs.CharName, recv.Username)
				recvBagFree = rs.BagFree
				recvBoxFree = rs.BoxFree
				recvBagMatchedSlots = rs.BagMatchedSlots
				recvStackIDs = rs.BagStackIDs
				disableStackCredit = rs.DisableStackCredit
			}

			senderNeedSlots := entry.Item.BagMatchedSlots
			if settings.ScanBox && entry.Item.BoxMatchedSlots > 0 && entry.BagFree > 0 {
				add := entry.Item.BoxMatchedSlots
				if add > entry.BagFree {
					add = entry.BagFree
				}
				senderNeedSlots += add
			}
			recvPre := decideReceiverPreAction(recvBagFree, recvBoxFree, recvBagMatchedSlots, senderNeedSlots, settings.AutoStoreBox)
			var stackPrio []int
			if recvPre != "store_items" && !disableStackCredit {
				stackPrio = intersectStackableIDs(entry.BagStackIDs, recvStackIDs)
			}
			maxSlots := computeRoundMaxSlots(recvBagFree, recvBoxFree, recvBagMatchedSlots, recvPre, len(stackPrio))
			senderPre := "none"
			if shouldSenderWithdraw(settings.ScanBox, entry.Item.BagMatchedSlots, entry.Item.BoxMatchedQty, entry.BagFree, maxSlots) {
				senderPre = "withdraw_items"
			}

			stage := "waking_receiver"
			if recvReady && entry.Item.CharID > 0 {
				stage = "navigating"
			}

			sess := &activeSession{
				Session: model.TradeSession{
					SessionID:      sid,
					Server:         sv,
					GiverID:        sender.ID,
					GiverName:      bestName(entry.Item.CharName, sender.Username),
					GiverCharID:    entry.Item.CharID,
					ReceiverID:     recv.ID,
					ReceiverName:   recvName,
					ReceiverCharID: recvCharID,
					TargetItemIDs:  append([]int(nil), settings.TargetItemIDs...),
					PlannedSlots:   maxSlots,
					MeetMapID:      meetMap,
					MeetZoneID:     settings.MeetZoneID,
					Stage:          stage,
					StartedAt:      now.UnixMilli(),
					DeadlineAt:     now.Add(time.Duration(timeoutSec) * time.Second).UnixMilli(),
				},
				SenderID:         sender.ID,
				ReceiverID:       recv.ID,
				SenderUsername:   sender.Username,
				ReceiverUsername: recv.Username,
				SenderPreAction:  senderPre,
				RecvPreAction:    recvPre,
				SenderBagQty:     entry.Item.BagMatchedQty,
				SenderBagSlots:   entry.Item.BagMatchedSlots,
				SenderBoxQty:     entry.Item.BoxMatchedQty,
				SenderBoxSlots:   entry.Item.BoxMatchedSlots,
				SenderBagFree:     entry.BagFree,
				SenderBagStackIDs: append([]int(nil), entry.BagStackIDs...),
				RecvBagFree:       recvBagFree,
				RecvBoxFree:       recvBoxFree,
				StackPriorityIDs:  stackPrio,
				MaxSlots:          maxSlots,
				ZonePickerID:     recv.ID, // Acc Nhận ưu tiên giữ khu cố định
				AssignedSent:     false,
				DeadlineTime:     now.Add(time.Duration(timeoutSec) * time.Second),
				FailedZones:      make(map[int]bool),
			}

			h.sessions[sid] = sess
			h.senderBusy[sender.ID] = sid
			h.receiverBusy[recv.ID] = sid

			if !recvReady {
				effects = append(effects, Effect{
					Kind:      EffectWakeReceiver,
					AccountID: recv.ID,
					Server:    sv,
					SessionID: sid,
					Reason:    fmt.Sprintf("Đánh thức Acc Nhận %s để khóa CharID & gom đồ từ %s", recv.Username, sess.Session.GiverName),
				})
			} else if sess.Session.GiverCharID > 0 && sess.Session.ReceiverCharID > 0 {
				sess.AssignedSent = true
				effects = append(effects, h.buildAssignEffectsLocked(sess, settings)...)
			}
		}
		if len(q) == 0 {
			delete(h.queues, sv)
		} else {
			h.queues[sv] = q
		}
	}
	return effects
}

func (h *Hub) pickReceiverLocked(sv string, accounts []model.Account, settings model.Settings) (*model.Account, bool, []Effect) {
	var awakeReady []*model.Account
	var offlineCand []*model.Account
	hasAnyValid := false
	hasAwaitingSync := false

	for i := range accounts {
		a := &accounts[i]
		if !a.Enabled || a.Role != model.RoleReceiver || !strings.EqualFold(a.Server, sv) {
			continue
		}
		if a.StorageFull || a.CharIDMismatch {
			continue
		}
		rs := h.awakeReceivers[a.ID]
		if rs != nil && (rs.StorageFull || rs.CharIDMismatch) {
			continue
		}
		hasAnyValid = true
		if h.receiverBusy[a.ID] != "" {
			continue
		}
		// Đang chờ Acc Nhận hoàn tất VerifyingResult và gửi InventorySynced thật sau lượt GD vừa rồi -> không đè trade_assign sớm!
		if rs != nil && rs.Connected && !rs.Synced && !rs.AwaitSyncUntil.IsZero() {
			hasAwaitingSync = true
			continue
		}
		if rs != nil && rs.Connected && rs.Synced && rs.CharID > 0 {
			awakeReady = append(awakeReady, a)
		} else {
			offlineCand = append(offlineCand, a)
		}
	}

	if len(awakeReady) > 0 {
		sort.SliceStable(awakeReady, func(i, j int) bool {
			ri := h.awakeReceivers[awakeReady[i].ID]
			rj := h.awakeReceivers[awakeReady[j].ID]
			return (ri.BagFree + ri.BoxFree) > (rj.BagFree + rj.BoxFree)
		})
		return awakeReady[0], true, nil
	}
	// Nếu đang có Acc Nhận online chỉ chờ ~650ms đồng bộ tồn kho sau GD -> chưa đánh thức Acc Nhận dự phòng đang ngủ!
	if hasAwaitingSync {
		return nil, true, nil
	}
	if len(offlineCand) > 0 {
		return offlineCand[0], true, nil
	}
	return nil, hasAnyValid, nil
}

func (h *Hub) buildAssignEffectsLocked(sess *activeSession, settings model.Settings) []Effect {
	// Bảo vệ tuyệt đối: không bao giờ gửi trade_assign nếu 1 trong 2 CharID chưa xác thực > 0
	if sess.Session.GiverCharID <= 0 || sess.Session.ReceiverCharID <= 0 {
		return nil
	}
	timeoutSec := positiveOr(settings.TradeTimeoutSec, 100)
	ids := append([]int(nil), sess.Session.TargetItemIDs...)
	avoid := sortedFailedZones(sess.FailedZones)
	strict := settings.StrictCharIDLock

	giverAssign := &TradeAssignData{
		SessionID:        sess.Session.SessionID,
		Role:             "giver",
		PartnerCharID:    sess.Session.ReceiverCharID,
		PartnerCharName:  sess.Session.ReceiverName,
		TargetItemIDs:    ids,
		StackPriorityIDs: append([]int(nil), sess.StackPriorityIDs...),
		MaxSlots:         sess.MaxSlots,
		MeetMapID:        sess.Session.MeetMapID,
		MeetZoneID:       sess.Session.MeetZoneID,
		AvoidZones:       append([]int(nil), avoid...),
		IsZonePicker:     sess.ZonePickerID == sess.SenderID,
		PreAction:        sess.SenderPreAction,
		TimeoutSec:       timeoutSec,
		StrictCharLock:   strict,
	}
	recvAssign := &TradeAssignData{
		SessionID:       sess.Session.SessionID,
		Role:            "receiver",
		PartnerCharID:   sess.Session.GiverCharID,
		PartnerCharName: sess.Session.GiverName,
		TargetItemIDs:   ids,
		MaxSlots:        sess.MaxSlots,
		MeetMapID:       sess.Session.MeetMapID,
		MeetZoneID:      sess.Session.MeetZoneID,
		AvoidZones:      append([]int(nil), avoid...),
		IsZonePicker:    sess.ZonePickerID == sess.ReceiverID,
		PreAction:       sess.RecvPreAction,
		TimeoutSec:      timeoutSec,
		StrictCharLock:  strict,
	}
	return []Effect{
		{Kind: EffectSendTradeAssign, AccountID: sess.SenderID, Server: sess.Session.Server, SessionID: sess.Session.SessionID, Assign: giverAssign},
		{Kind: EffectSendTradeAssign, AccountID: sess.ReceiverID, Server: sess.Session.Server, SessionID: sess.Session.SessionID, Assign: recvAssign},
		{
			Kind:      EffectLog,
			LogLevel:  "TRADE",
			AccountID: sess.SenderID,
			Server:    sess.Session.Server,
			Reason:    fmt.Sprintf("Ghép cặp khóa CharID: %s (#%d) → %s (#%d) · M%d · max %d ô", sess.Session.GiverName, sess.Session.GiverCharID, sess.Session.ReceiverName, sess.Session.ReceiverCharID, sess.Session.MeetMapID, sess.MaxSlots),
		},
	}
}
