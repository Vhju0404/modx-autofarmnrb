using System;
using System.Collections.Generic;
using System.Text.Json;
using Mod.Core;
using ModKit;

namespace Mod.UpSmPro
{
    public enum NrbTradeSubState
    {
        Idle,
        PrepHome,
        NavMeetMap,
        FindOrJoinZone,
        ApproachPartner,
        PutItems,
        WaitLockAndVerify,
        WaitComplete,
        VerifyingResult
    }

    /// <summary>
    /// Máy trạng thái giao dịch gom Túi NR Băng 1-1 trên Client C# (đồng bộ 1-1 với Rust trade.rs & auto-gom-vp v1.0.4).
    /// </summary>
    public sealed partial class NrbTradeEngine
    {
        private const long PostArrivalZoneDelayMs = 2400L;
        private const long PostGroundedZoneDelayMs = 1200L;
        private const long ZoneSwitchRetryMs = 4500L;
        private const long ZoneListAskMs = 4500L;
        private const long GhostZoneTimeoutMs = 18000L;
        private const long GhostZonePickerTimeoutMs = 24000L;
        private const long InviteIntervalMs = 4500L;
        private const long PostTradeInviteCooldownMs = 2800L;
        private const int MaxUnacceptedInvites = 3;
        private const long ChestMenuSettleMs = 600L;
        private const long ChestAckTimeoutMs = 2500L;
        private const long ChestPostAckDelayMs = 350L;

        private readonly UpSmProBridge _bridge;
        private NrbTradeAssignment _active;
        private NrbTradeSubState _sub = NrbTradeSubState.Idle;
        private string _status = "";
        private long _subEnteredAt, _panelOpenedAt, _tradeClosedAt, _lastInviteAt, _lastTeleAt, _lastPutAt, _lockSentAt, _arrivedMeetAt, _arrivedHomeAt, _lastChestProgressAt, _chestAt, _chestPendingSinceAt, _zoneAskAt, _zoneSwAt, _partnerSeenAt, _teleportStuckSinceAt, _mapEnteredAt, _groundedAt, _lastTradeFinishedAt, _tradeBlockedUntilMs;
        private (int bagQ, int boxQ, int bagF, int boxF) _lastChestSig;
        private bool _sentArrived, _sentInvited, _sentLock, _sentConfirm, _friendLocked, _zoneLockedSent, _waitingZoneList, _chestMenuSent, _groundMoveFlushed;
        private int _putCursor, _putQtyTotal, _zoneTries, _inviteTries, _chestLastSlot = -1, _chestPendingSlot = -1, _chestSlotTries, _pendingPickZone = -1, _queuedPickZone = -1, _lastSeenMapId = -1, _lastSeenZoneId = -1;
        private SortedDictionary<int, int> _bagBeforeMap = new SortedDictionary<int, int>();
        private readonly List<(int arrIdx, sbyte uiIdx)> _putSlots = new List<(int, sbyte)>(8);
        private readonly List<sbyte> _putSentUi = new List<sbyte>(8);
        private readonly HashSet<int> _rejectedSlots = new HashSet<int>();
        private readonly HashSet<int> _chestSkipSlots = new HashSet<int>();
        private readonly HashSet<int> _failedZones = new HashSet<int>();

        public NrbTradeEngine(UpSmProBridge bridge) { _bridge = bridge; }
        public void ResetState() => Clear(true);
        public bool IsActive => _active != null && _sub != NrbTradeSubState.Idle;
        public NrbTradeSubState SubState => _sub;
        public string StatusText => _status;
        public bool IsTradeBlocked(long nowMs) => nowMs < _tradeBlockedUntilMs;
        public bool IsZoneFailed(int zoneId) => _failedZones.Contains(zoneId);

        public string FsmTag => _sub switch
        {
            NrbTradeSubState.Idle => "IDLE",
            NrbTradeSubState.PrepHome => "PREP_HOME",
            NrbTradeSubState.NavMeetMap or NrbTradeSubState.FindOrJoinZone => "MEET_NAV",
            _ => "TRADE_EXEC"
        };

        public bool ShouldAcceptIncomingTrade(int inviterCharId)
        {
            var a = _active;
            if (a == null || inviterCharId <= 0 || a.PartnerCharId <= 0) return false;
            return inviterCharId == a.PartnerCharId;
        }

        public static bool VerifyOfferMultiPure(IList<int> targetIds, (int tplId, int qty)[] friendItems, out int totalQty, out string err)
        {
            totalQty = 0;
            err = "";
            if (friendItems == null || friendItems.Length == 0)
            {
                err = "Đối tác khóa rỗng";
                return false;
            }
            for (int i = 0; i < friendItems.Length; i++)
            {
                if (!NrbInventory.IsTarget(friendItems[i].tplId, targetIds))
                {
                    err = "Vật phẩm ID " + friendItems[i].tplId + " không nằm trong danh sách Túi NR Băng";
                    return false;
                }
                totalQty += System.Math.Max(1, friendItems[i].qty);
            }
            if (totalQty <= 0) { err = "Số lượng = 0"; return false; }
            return true;
        }

        public void Assign(NrbTradeAssignment a, UpSmProConfig cfg = null)
        {
            if (a == null || a.PartnerCharId <= 0)
            {
                _status = "Từ chối phiên GD: thiếu PartnerCharID khóa cứng";
                return;
            }
            if (_active != null && _active.SessionId == a.SessionId && _sub != NrbTradeSubState.Idle)
            {
                _active.MeetMapId = a.MeetMapId;
                _active.MeetZoneId = a.MeetZoneId;
                _active.IsZonePicker = a.IsZonePicker;
                _active.MaxSlots = a.MaxSlots;
                _active.StackPriorityIds = a.StackPriorityIds;
                MergeFailedZones(a.AvoidZones);
                if (a.MeetZoneId < 0)
                {
                    _zoneLockedSent = false;
                    _pendingPickZone = -1;
                    _queuedPickZone = -1;
                    _partnerSeenAt = 0;
                    _inviteTries = 0;
                    _zoneTries = 0;
                    _waitingZoneList = false;
                    if (_sub == NrbTradeSubState.ApproachPartner)
                        SetSub(NrbTradeSubState.FindOrJoinZone, "Khu hẹn lỗi -> đổi khu mới");
                }
                return;
            }
            if (_sub == NrbTradeSubState.VerifyingResult && cfg != null)
            {
                _bridge?.SendInventorySynced(false, false, "trade_preempt_sync", cfg);
            }
            Clear(true);
            _active = a;
            MergeFailedZones(a.AvoidZones);
            bool needPrep = a.PreAction == "withdraw_items" || a.PreAction == "store_items";
            string prepLabel = a.PreAction == "withdraw_items" ? "Về nhà rút Túi NRB từ rương" : "Về nhà cất Túi NRB vào rương";
            SetSub(needPrep ? NrbTradeSubState.PrepHome : NrbTradeSubState.NavMeetMap, needPrep ? prepLabel : ("Ra điểm hẹn M" + a.MeetMapId));
        }

        public void OnZoneUpdate(JsonElement data)
        {
            if (_active == null || data.ValueKind != JsonValueKind.Object) return;
            string sid = data.TryGetProperty("session_id", out var sEl) && sEl.ValueKind == JsonValueKind.String ? (sEl.GetString() ?? "") : "";
            if (!string.IsNullOrEmpty(sid) && sid != _active.SessionId) return;
            int nm = data.TryGetProperty("meet_map_id", out var mEl) && mEl.TryGetInt32(out int mv) ? mv : _active.MeetMapId;
            if (nm == NrbInventory.MapDaoKame || nm == NrbInventory.MapSieuThi) _active.MeetMapId = nm;
            _active.MeetZoneId = data.TryGetProperty("meet_zone_id", out var zEl) && zEl.TryGetInt32(out int zv) ? zv : -1;
            bool hasAvoidList = false;
            if (data.TryGetProperty("avoid_zones", out var az) && az.ValueKind == JsonValueKind.Array)
            {
                foreach (var it in az.EnumerateArray())
                    if (it.TryGetInt32(out int zid) && zid >= 0) { _failedZones.Add(zid); hasAvoidList = true; }
            }
            _zoneTries = 0;
            _waitingZoneList = false;
            if (_active.MeetZoneId < 0)
            {
                if (!hasAvoidList && TileMap.zoneID >= 0) _failedZones.Add(TileMap.zoneID);
                _zoneLockedSent = false;
                _pendingPickZone = -1;
                _queuedPickZone = -1;
                _partnerSeenAt = 0;
                _inviteTries = 0;
                if (_sub == NrbTradeSubState.ApproachPartner)
                    SetSub(NrbTradeSubState.FindOrJoinZone, "Khu hẹn lỗi -> đổi khu mới");
            }
            else if (_sub == NrbTradeSubState.ApproachPartner && TileMap.zoneID != _active.MeetZoneId)
            {
                _partnerSeenAt = 0;
                _inviteTries = 0;
                SetSub(NrbTradeSubState.FindOrJoinZone, "Sang khu hẹn K" + _active.MeetZoneId);
            }
        }

        public void OnServerNotice(string text, long nowMs, UpSmProConfig cfg)
        {
            if (string.IsNullOrWhiteSpace(text)) return;
            string f = ModConfig.Fold(text).Replace(" ", "");
            if (string.IsNullOrEmpty(f)) return;
            bool isTradeWait = (f.Contains("chuadu", StringComparison.Ordinal) && (f.Contains("phut", StringComparison.Ordinal) || f.Contains("giay", StringComparison.Ordinal)))
                || (f.Contains("online", StringComparison.Ordinal) && f.Contains("phut", StringComparison.Ordinal))
                || (f.Contains("giaodich", StringComparison.Ordinal) && (f.Contains("giay", StringComparison.Ordinal) || f.Contains("phut", StringComparison.Ordinal) || f.Contains("sau", StringComparison.Ordinal)))
                || (IsActive && (f.Contains("vuilongdoi", StringComparison.Ordinal) || f.Contains("vuilongcho", StringComparison.Ordinal) || f.Contains("haydoi", StringComparison.Ordinal))
                    && (f.Contains("giay", StringComparison.Ordinal) || f.Contains("phut", StringComparison.Ordinal)));
            if (isTradeWait)
            {
                int rawN = ExtractFirstNumber(f, 15);
                int waitSec = f.Contains("phut", StringComparison.Ordinal)
                    ? System.Math.Clamp(rawN * 60, 15, 125)
                    : (f.Contains("giay", StringComparison.Ordinal) ? System.Math.Clamp(rawN, 5, 125) : 15);
                long until = nowMs + waitSec * 1000L;
                if (until > _tradeBlockedUntilMs) _tradeBlockedUntilMs = until;
                _inviteTries = 0;
                if (_active != null && _active.AssignedAtMs > 0) _active.AssignedAtMs = until;
                if (_active != null) _bridge?.SendTradeProgress(_active.SessionId, "wait_cooldown", waitSec, null, 0, 0, 0, 0, 0, 0, 0, text);
                _status = "Chờ server mở GD (" + waitSec + "s)...";
                return;
            }
            bool isBagFull = f.Contains("khongduchochua", StringComparison.Ordinal)
                || f.Contains("hanhtrangday", StringComparison.Ordinal)
                || (f.Contains("doiphuong", StringComparison.Ordinal) && f.Contains("day", StringComparison.Ordinal));
            if (isBagFull && IsActive && _sub >= NrbTradeSubState.ApproachPartner && _sub <= NrbTradeSubState.WaitComplete)
            {
                if (cfg != null) _bridge?.SendInventorySynced(false, false, "trade_bag_full_notice", cfg);
                Abort("Hành trang đối phương không đủ chỗ chứa", true);
            }
        }

        public void ResetOnReconnect()
        {
            _lastTradeFinishedAt = 0;
            _tradeBlockedUntilMs = 0;
            OnCancelCommand("", "Mất kết nối máy chủ");
        }

        private void MergeFailedZones(IList<int> zones)
        {
            if (zones == null) return;
            for (int i = 0; i < zones.Count; i++)
                if (zones[i] >= 0) _failedZones.Add(zones[i]);
        }

        private static int ExtractFirstNumber(string s, int fallback)
        {
            if (string.IsNullOrEmpty(s)) return fallback;
            int val = 0;
            bool found = false;
            for (int i = 0; i < s.Length; i++)
            {
                char c = s[i];
                if (c >= '0' && c <= '9')
                {
                    found = true;
                    val = val * 10 + (c - '0');
                    if (val > 100000) break;
                }
                else if (found) break;
            }
            return found ? val : fallback;
        }

        public void OnCancelCommand(string sid, string reason)
        {
            if (_active == null) return;
            if (!string.IsNullOrEmpty(sid) && sid != _active.SessionId) return;
            Abort(string.IsNullOrEmpty(reason) ? "Hủy theo lệnh QLTK" : reason, false);
        }

        public void OnTradeEvent(sbyte action, int playerId, int friendMoney)
        {
            if (action == 0)
            {
                if (ShouldAcceptIncomingTrade(playerId))
                {
                    try { GameCanvas.endDlg(); } catch { }
                    try { Service.gI().giaodich(1, playerId, -1, -1); } catch { }
                }
                return;
            }
            if (action == 1)
            {
                if (_active == null || !ShouldAcceptIncomingTrade(playerId))
                {
                    ForceClosePanel(true);
                    return;
                }
                _panelOpenedAt = Environment.TickCount64;
                _inviteTries = 0;
                _sentLock = _sentConfirm = _friendLocked = false;
                _putCursor = _putQtyTotal = 0;
                _putSlots.Clear();
                _putSentUi.Clear();
                _rejectedSlots.Clear();
                _bagBeforeMap = NrbInventory.SnapshotBagCounts(GameOps.Me?.arrItemBag, _active.TargetItemIds);
                _bridge?.SendTradeProgress(_active.SessionId, "accepted", 0, null, 0, 0, 0, 0, 0, 0, 0, "");
                if (_active.IsGiver)
                {
                    int cap = System.Math.Clamp(_active.MaxSlots, 1, NrbInventory.MaxTradeSlots);
                    NrbInventory.FindMatchedBagSlots(GameOps.Me?.arrItemBag, _active.TargetItemIds, _rejectedSlots, cap, _putSlots, _active.StackPriorityIds);
                    if (_putSlots.Count == 0) { Abort("Không còn Túi NR Băng hợp lệ trong hành trang", true); return; }
                    SetSub(NrbTradeSubState.PutItems, "Bỏ " + _putSlots.Count + " ô Túi NRB vào GD");
                }
                else SetSub(NrbTradeSubState.WaitLockAndVerify, "Chờ #" + _active.PartnerCharId + " khóa GD");
            }
            else if (action == 2)
            {
                _rejectedSlots.Add(playerId);
            }
            else if (action == 6)
            {
                if (_active != null) _friendLocked = true;
            }
            else if (action == 7)
            {
                if (_active != null && _panelOpenedAt > 0 && _sub != NrbTradeSubState.VerifyingResult)
                {
                    _tradeClosedAt = Environment.TickCount64;
                    SetSub(NrbTradeSubState.VerifyingResult, "Đối soát tồn kho sau GD");
                }
            }
        }

        public void Abort(string reason, bool notifyGo)
        {
            string sid = _active?.SessionId ?? "";
            ForceClosePanel(true);
            if (notifyGo && !string.IsNullOrEmpty(sid))
                _bridge?.SendTradeProgress(sid, "cancelled", 0, null, 0, 0, 0, 0, 0, 0, 0, reason);
            Clear(false);
            _status = reason ?? "Đã hủy GD";
        }

        public void Tick(long now, UpSmProConfig cfg)
        {
            TrackMapZoneChange(now);
            if (_active == null || _sub == NrbTradeSubState.Idle) return;
            if (_active.AssignedAtMs > 0 && now >= _tradeBlockedUntilMs && now - _active.AssignedAtMs > (long)_active.TimeoutSec * 1000L)
            {
                Abort("Quá hạn phiên GD (" + _active.TimeoutSec + "s)", true);
                return;
            }
            if (_panelOpenedAt > 0 && _sub >= NrbTradeSubState.PutItems && _sub <= NrbTradeSubState.WaitComplete && now - _panelOpenedAt > 35000L)
            {
                Abort("Treo bảng GD quá 35s", true);
                return;
            }
            switch (_sub)
            {
                case NrbTradeSubState.PrepHome: TickPrepHome(now, cfg); break;
                case NrbTradeSubState.NavMeetMap: TickNavMeetMap(now); break;
                case NrbTradeSubState.FindOrJoinZone: TickFindOrJoinZone(now); break;
                case NrbTradeSubState.ApproachPartner: TickApproachPartner(now); break;
                case NrbTradeSubState.PutItems: TickPutItems(now); break;
                case NrbTradeSubState.WaitLockAndVerify: TickWaitLockAndVerify(now); break;
                case NrbTradeSubState.WaitComplete:
                    if (now - _subEnteredAt > 12000L) Abort("Quá 12s chưa đóng GD", true);
                    break;
                case NrbTradeSubState.VerifyingResult: TickVerifyResult(now, cfg); break;
            }
        }

        private void TickPutItems(long now)
        {
            if (!IsTradePanelOpen()) { if (now - _panelOpenedAt > 3000L) Abort("Bảng GD đóng bất ngờ", true); return; }
            if (_putCursor >= _putSlots.Count)
            {
                if (_lastPutAt > 0 && now - _lastPutAt < 350L) return;
                int validPut = 0;
                for (int i = 0; i < _putSentUi.Count; i++)
                    if (!_rejectedSlots.Contains(_putSentUi[i])) validPut++;
                if (validPut == 0)
                {
                    Abort("Toàn bộ Túi bị server từ chối GD", true);
                    return;
                }
                _bridge?.SendTradeProgress(_active.SessionId, "items_put", _putQtyTotal, null, 0, 0, 0, 0, 0, 0, 0, "");
                SetSub(NrbTradeSubState.WaitLockAndVerify, "Đã bỏ " + validPut + " ô -> Khóa GD");
                return;
            }
            if (now - _lastPutAt < 350L) return;
            Item[] bag = GameOps.Me?.arrItemBag;
            if (bag == null) return;
            var (arrIdx, uiIdx) = _putSlots[_putCursor++];
            if (_rejectedSlots.Contains(uiIdx)) return;
            if (arrIdx < 0 || arrIdx >= bag.Length || bag[arrIdx]?.template == null) return;
            if (!NrbInventory.IsTarget(bag[arrIdx].template.id, _active.TargetItemIds)) return;
            int displayQty = System.Math.Max(1, bag[arrIdx].quantity);
            int wireQty = bag[arrIdx].quantity > 1 ? bag[arrIdx].quantity : 0;
            _lastPutAt = now;
            _putSentUi.Add(uiIdx);
            _putQtyTotal += displayQty;
            Service.gI().giaodich(2, -1, uiIdx, wireQty);
            _status = "Bỏ ô " + _putSentUi.Count + "/" + _putSlots.Count + " (ID " + bag[arrIdx].template.id + " x" + displayQty + ")";
        }

        private void TickWaitLockAndVerify(long now)
        {
            if (!IsTradePanelOpen()) { if (now - _panelOpenedAt > 3000L) Abort("Bảng GD đóng trước khi khóa", true); return; }
            bool partnerLocked = _friendLocked || (GameCanvas.panel?.isFriendLock == true) || (GameCanvas.panel2?.isFriendLock == true);
            if (!_sentLock)
            {
                if (!_active.IsGiver)
                {
                    if (!partnerLocked) { _status = "Chờ #" + _active.PartnerCharId + " bỏ Túi & khóa GD"; return; }
                    if (!VerifyCurrentFriendOffer(out string preErr)) { Abort(preErr, true); return; }
                }
                else if (now - _subEnteredAt < 350L) return;
                _sentLock = true;
                _lockSentAt = now;
                if (GameCanvas.panel != null) GameCanvas.panel.isLock = true;
                Service.gI().giaodich(5, -1, -1, -1);
                _bridge?.SendTradeProgress(_active.SessionId, "locked", _putQtyTotal, null, 0, 0, 0, 0, 0, 0, 0, "");
                _status = "Đã khóa GD — chờ đối tác";
                return;
            }
            if (!partnerLocked) return;
            if (!_sentConfirm && now - _lockSentAt >= 300L)
            {
                if (!_active.IsGiver && !VerifyCurrentFriendOffer(out string err))
                {
                    Abort(err, true);
                    return;
                }
                _sentConfirm = true;
                if (GameCanvas.panel != null) GameCanvas.panel.isAccept = true;
                Service.gI().giaodich(7, -1, -1, -1);
                _bridge?.SendTradeProgress(_active.SessionId, "confirmed", _putQtyTotal, null, 0, 0, 0, 0, 0, 0, 0, "");
                SetSub(NrbTradeSubState.WaitComplete, "Đã xác nhận GD");
            }
        }

        private bool VerifyCurrentFriendOffer(out string err)
        {
            MyVector v = (GameCanvas.panel2?.vFriendGD != null && GameCanvas.panel2.vFriendGD.size() > 0) ? GameCanvas.panel2.vFriendGD : GameCanvas.panel?.vFriendGD;
            var list = new List<(int, int)>();
            if (v != null)
                for (int i = 0; i < v.size(); i++)
                    if (v.elementAt(i) is Item it && it.template != null) list.Add((it.template.id, it.quantity));
            return VerifyOfferMultiPure(_active.TargetItemIds, list.ToArray(), out _, out err);
        }

        private void TickVerifyResult(long now, UpSmProConfig cfg)
        {
            var bagAfterMap = NrbInventory.SnapshotBagCounts(GameOps.Me?.arrItemBag, _active.TargetItemIds);
            var items = NrbInventory.DiffTransferred(_bagBeforeMap, bagAfterMap, _active.IsGiver, out int delta);
            NrbInventory.CountMatched(GameOps.Me?.arrItemBag, _active.TargetItemIds, out int bagQty, out int bagSlots);
            NrbInventory.CountMatched(GameOps.Me?.arrItemBox, _active.TargetItemIds, out int boxQty, out int boxSlots);
            int bagFree = NrbInventory.CountFreeSlots(GameOps.Me?.arrItemBag);
            int boxFree = NrbInventory.CountFreeSlots(GameOps.Me?.arrItemBox);

            long minWait = _active.IsGiver ? 450L : 1100L;
            long maxWait = _active.IsGiver ? 1500L : 1900L;
            if (now - _tradeClosedAt < minWait) return;
            if (delta == 0 && now - _tradeClosedAt < maxWait) return;

            if (delta > 0)
            {
                _bridge?.SendTradeProgress(
                    _active.SessionId, "completed", delta, items,
                    _active.IsGiver ? bagQty : 0, _active.IsGiver ? boxQty : 0, _active.IsGiver ? bagFree : 0,
                    _active.IsGiver ? 0 : bagQty, _active.IsGiver ? 0 : boxQty, _active.IsGiver ? 0 : bagFree, _active.IsGiver ? 0 : boxFree,
                    "Hoàn tất GD gom Túi NR Băng",
                    _active.IsGiver ? bagSlots : 0, _active.IsGiver ? boxSlots : 0, _active.IsGiver ? 0 : bagSlots);
                _bridge?.SendInventorySynced(false, false, "trade_completed", cfg);
                _status = "GD xong (" + delta + " túi)";
            }
            else _bridge?.SendTradeProgress(_active.SessionId, "cancelled", 0, null, 0, 0, 0, 0, 0, 0, 0, "Không đổi tồn kho sau GD");
            _lastTradeFinishedAt = now;
            Clear(false);
        }

        private static bool IsTradePanelOpen() => GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == Panel.TYPE_GIAODICH;

        private static void ForceClosePanel(bool sendCancel)
        {
            if (IsTradePanelOpen())
            {
                if (sendCancel) try { Service.gI().giaodich(3, -1, -1, -1); } catch { }
                try { GameCanvas.panel.hide(); } catch { }
            }
            try { GameCanvas.endDlg(); } catch { }
        }

        private void SetSub(NrbTradeSubState next, string status) { _sub = next; _subEnteredAt = Environment.TickCount64; _status = status; }

        private void Clear(bool closePanel)
        {
            if (closePanel) ForceClosePanel(true);
            _active = null;
            _sub = NrbTradeSubState.Idle;
            _panelOpenedAt = _tradeClosedAt = _arrivedHomeAt = _lastChestProgressAt = _chestPendingSinceAt = _zoneSwAt = _partnerSeenAt = _teleportStuckSinceAt = _groundedAt = 0;
            _lastChestSig = default;
            _sentArrived = _sentInvited = _sentLock = _sentConfirm = _friendLocked = _zoneLockedSent = _waitingZoneList = _chestMenuSent = _groundMoveFlushed = false;
            _chestLastSlot = -1;
            _chestPendingSlot = -1;
            _chestSlotTries = 0;
            _inviteTries = 0;
            _pendingPickZone = -1;
            _queuedPickZone = -1;
            _putSlots.Clear();
            _putSentUi.Clear();
            _rejectedSlots.Clear();
            _chestSkipSlots.Clear();
            _failedZones.Clear();
        }
    }
}
