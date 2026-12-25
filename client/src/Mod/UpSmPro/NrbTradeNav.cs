using System;
using System.Collections.Generic;
using Mod.Core;

namespace Mod.UpSmPro
{
    public sealed partial class NrbTradeEngine
    {
        public static (int dstX, int dstY, bool waitLanding) ComputeApproachTarget(
            int partnerX, int partnerY, int partnerFloorY, bool partnerTeleporting, long elapsedSeenMs)
        {
            bool inSky = partnerTeleporting || partnerY <= 24;
            bool hovering = !inSky && System.Math.Abs(partnerFloorY - partnerY) > 40;
            bool waitLanding = (inSky || hovering) && elapsedSeenMs < 3000L;
            if (inSky || !hovering || waitLanding)
                return (partnerX, partnerFloorY, inSky && waitLanding);
            return (partnerX, partnerY, false);
        }

        public static bool IsZoneSwitchSettled(long nowMs, long mapEnteredAtMs, long groundedAtMs)
        {
            if (groundedAtMs <= 0) return false;
            long sinceMap = mapEnteredAtMs > 0 ? (nowMs - mapEnteredAtMs) : PostArrivalZoneDelayMs;
            if (sinceMap < PostArrivalZoneDelayMs) return false;
            if (mapEnteredAtMs > 0 && sinceMap < 6000L && nowMs - groundedAtMs < PostGroundedZoneDelayMs) return false;
            return true;
        }

        public void OnZoneListReceived()
        {
            if (!_waitingZoneList || _active == null) return;
            _waitingZoneList = false;
            try
            {
                if (GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == Panel.TYPE_ZONE)
                    GameCanvas.panel.hide();
            }
            catch { }
            var scr = GameScr.gI();
            if (scr?.zones == null || scr.numPlayer == null) return;
            int len = System.Math.Min(scr.zones.Length, scr.numPlayer.Length);
            int best = -1, minPl = int.MaxValue;
            int fallbackClean = -1, fbCleanMin = int.MaxValue;
            int fallbackAny = -1, fbAnyMin = int.MaxValue;
            for (int i = 0; i < len; i++)
            {
                int zid = scr.zones[i];
                int np = scr.numPlayer[i];
                int mp = (scr.maxPlayer != null && i < scr.maxPlayer.Length) ? scr.maxPlayer[i] : 15;
                if (mp > 0 && np >= mp - 1) continue;
                if (zid >= 0 && zid != TileMap.zoneID && np < fbAnyMin) { fbAnyMin = np; fallbackAny = zid; }
                if (_failedZones.Contains(zid)) continue;
                if (zid >= 0 && np < fbCleanMin) { fbCleanMin = np; fallbackClean = zid; }
                if (zid < 2) continue;
                if (np == 0) { best = zid; break; }
                if (np < minPl) { minPl = np; best = zid; }
            }
            if (best < 0) best = fallbackClean >= 0 ? fallbackClean : fallbackAny;
            if (best >= 0) _queuedPickZone = best;
        }

        public bool EnsureGroundedIdle(long now)
        {
            TrackMapZoneChange(now);
            return EnsureGrounded(now);
        }

        private void TrackMapZoneChange(long now)
        {
            if (Char.isLoadingMap || Char.ischangingMap) return;
            if (TileMap.mapID != _lastSeenMapId || TileMap.zoneID != _lastSeenZoneId)
            {
                _lastSeenMapId = TileMap.mapID;
                _lastSeenZoneId = TileMap.zoneID;
                _mapEnteredAt = now;
                _groundedAt = 0;
                _groundMoveFlushed = false;
            }
        }

        private bool EnsureGrounded(long now)
        {
            Char me = GameOps.Me;
            if (me == null || Char.isLoadingMap || Char.ischangingMap || me.isUsePlane) return false;
            if (me.isTeleport)
            {
                bool hasMyPod = false;
                if (Teleport.vTeleport != null)
                {
                    for (int i = 0; i < Teleport.vTeleport.size(); i++)
                    {
                        if (Teleport.vTeleport.elementAt(i) is Teleport tp && tp.isMe) { hasMyPod = true; break; }
                    }
                }
                if (_teleportStuckSinceAt == 0) _teleportStuckSinceAt = now;
                if (!hasMyPod || now - _teleportStuckSinceAt > 6000L)
                {
                    me.isTeleport = false;
                    me.statusMe = 4;
                    _teleportStuckSinceAt = 0;
                }
                return false;
            }
            _teleportStuckSinceAt = 0;
            if (TileMap.isInAirMap() || TileMap.pxh <= 48) return true;

            int floorY = GameOps.FindFloorY(me.cx, System.Math.Max(24, me.cy));
            bool inSky = me.cy <= 24 || (floorY > me.cy && floorY - me.cy > 24);
            if (!inSky) return true;

            if (now - _lastTeleAt >= 200L)
            {
                _lastTeleAt = now;
                int safeX = System.Math.Clamp(me.cx, 24, System.Math.Max(24, TileMap.pxw - 24));
                GameOps.TeleportTo(safeX, floorY, snapFloor: false, maxHopPx: 96);
            }
            return false;
        }

        private void TickPrepHome(long now, UpSmProConfig cfg)
        {
            int home = 21 + (GameOps.Me != null ? System.Math.Clamp(GameOps.Me.cgender, 0, 2) : 0);
            if (TileMap.mapID != home)
            {
                _arrivedHomeAt = 0;
                _chestMenuSent = false;
                _chestSkipSlots.Clear();
                _chestLastSlot = -1;
                _chestPendingSlot = -1;
                _chestPendingSinceAt = 0;
                _chestSlotTries = 0;
                if (!MapRouter.Instance.IsBusy) MapRouter.Instance.GoTo(home);
                _status = "Về nhà thao tác rương";
                return;
            }
            if (!EnsureGrounded(now)) { _status = "Chờ ổn định tại nhà..."; return; }

            Char me = GameOps.Me;
            if (!_chestMenuSent)
            {
                Npc chestNpc = GameOps.FindNpc(3);
                if (chestNpc != null && me != null)
                {
                    if (System.Math.Abs(me.cx - chestNpc.cx) > 55 || System.Math.Abs(me.cy - chestNpc.cy) > 55)
                    {
                        if (now - _lastTeleAt >= 200L)
                        {
                            _lastTeleAt = now;
                            GameOps.TeleportTo(chestNpc.cx, chestNpc.cy, snapFloor: true, maxHopPx: 96);
                        }
                        _status = "Đi tới Rương đồ tại nhà...";
                        return;
                    }
                    _chestMenuSent = true;
                    _chestAt = now;
                    try { Service.gI().charMove(); } catch { }
                    try { Service.gI().openMenu(3); } catch { }
                    _status = "Mở Rương đồ kiểm tra Túi NRB...";
                    return;
                }
                _chestMenuSent = true;
                _chestAt = now;
            }
            if (GameCanvas.menu != null && GameCanvas.menu.showMenu)
            {
                if (!GameOps.SelectMenuContains("ruong", "mo")) GameOps.SelectMenuIndex(0);
                _chestAt = now;
                return;
            }

            NrbInventory.CountMatched(me?.arrItemBag, _active.TargetItemIds, out int curBagQ, out _);
            NrbInventory.CountMatched(me?.arrItemBox, _active.TargetItemIds, out int curBoxQ, out _);
            var sig = (curBagQ, curBoxQ, NrbInventory.CountFreeSlots(me?.arrItemBag), NrbInventory.CountFreeSlots(me?.arrItemBox));
            if (_arrivedHomeAt == 0)
            {
                _arrivedHomeAt = now;
                _lastChestProgressAt = now;
                _lastChestSig = sig;
            }
            else if (sig != _lastChestSig)
            {
                _lastChestSig = sig;
                _lastChestProgressAt = now;
                _chestPendingSlot = -1;
                _chestPendingSinceAt = 0;
                _chestLastSlot = -1;
                _chestSlotTries = 0;
                _chestSkipSlots.Clear();
                _chestAt = now;
            }
            bool timedOut = now - _arrivedHomeAt > 45000L || now - _lastChestProgressAt > 12000L;
            if (!timedOut)
            {
                bool isWithdraw = _active.PreAction == "withdraw_items";
                sbyte actionType = (sbyte)(isWithdraw ? 0 : 1);
                if (_chestPendingSlot >= 0)
                {
                    if (now - _chestPendingSinceAt < ChestAckTimeoutMs) return;
                    _chestSlotTries++;
                    if (_chestSlotTries >= 2)
                    {
                        _chestSkipSlots.Add(_chestPendingSlot);
                        _chestPendingSlot = -1;
                        _chestPendingSinceAt = 0;
                        _chestLastSlot = -1;
                        _chestSlotTries = 0;
                    }
                    else
                    {
                        _chestPendingSinceAt = now;
                        _chestAt = now;
                        Service.gI().getItem(actionType, (sbyte)_chestPendingSlot);
                        _status = "Thử lại ô rương #" + _chestPendingSlot + "...";
                        return;
                    }
                }

                bool hasSpace = isWithdraw
                    ? NrbInventory.CountFreeSlots(me?.arrItemBag) > 0
                    : NrbInventory.CountFreeSlots(me?.arrItemBox) > 0;
                int slot = hasSpace
                    ? NrbInventory.FindFirstMatchedSlot(isWithdraw ? me?.arrItemBox : me?.arrItemBag, _active.TargetItemIds, _chestSkipSlots)
                    : -1;
                if (slot >= 0)
                {
                    long settleMs = (_lastChestProgressAt == _arrivedHomeAt) ? ChestMenuSettleMs : ChestPostAckDelayMs;
                    if (now - _chestAt < settleMs) return;
                    _chestAt = now;
                    _chestPendingSlot = slot;
                    _chestPendingSinceAt = now;
                    _chestLastSlot = slot;
                    _chestSlotTries = 0;
                    Service.gI().getItem(actionType, (sbyte)slot);
                    _status = (isWithdraw ? "Rút Túi NRB từ rương ô #" : "Cất Túi NRB vào rương ô #") + slot + "...";
                    return;
                }
            }
            try
            {
                if (GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == 2)
                    GameCanvas.panel.hide();
            }
            catch { }
            _bridge?.SendInventorySynced(false, false, timedOut ? "prep_timeout" : ("prep_" + _active.PreAction), cfg);
            if (_active.PreAction == "withdraw_items")
            {
                NrbInventory.CountMatched(me?.arrItemBag, _active.TargetItemIds, out int afterBagQ, out _);
                if (afterBagQ <= 0)
                {
                    Abort("Không rút được Túi NRB từ rương vào hành trang", true);
                    return;
                }
            }
            SetSub(NrbTradeSubState.NavMeetMap, "Ra điểm hẹn M" + _active.MeetMapId);
        }

        private void TickNavMeetMap(long now)
        {
            if (TileMap.mapID == _active.MeetMapId)
            {
                if (MapRouter.Instance.IsBusy) MapRouter.Instance.Cancel();
                if (Char.isLoadingMap || Char.ischangingMap)
                {
                    _status = "Đang tải điểm hẹn M" + _active.MeetMapId + "...";
                    return;
                }
                _arrivedMeetAt = now;
                _groundedAt = 0;
                _groundMoveFlushed = false;
                _zoneLockedSent = false;
                _zoneTries = 0;
                _pendingPickZone = -1;
                _queuedPickZone = -1;
                SetSub(NrbTradeSubState.FindOrJoinZone, "Vào khu hẹn M" + _active.MeetMapId);
                return;
            }
            if (!MapRouter.Instance.IsBusy) MapRouter.Instance.GoTo(_active.MeetMapId);
            _status = "Bay tới điểm hẹn M" + _active.MeetMapId;
        }

        private void TickFindOrJoinZone(long now)
        {
            if (TileMap.mapID != _active.MeetMapId) { _groundedAt = 0; SetSub(NrbTradeSubState.NavMeetMap, "Quay lại điểm hẹn"); return; }
            if (Char.isLoadingMap || Char.ischangingMap) { _groundedAt = 0; return; }
            if (_active.MeetZoneId >= 0 && TileMap.zoneID == _active.MeetZoneId)
            {
                _partnerSeenAt = 0;
                SetSub(NrbTradeSubState.ApproachPartner, "Đợi #" + _active.PartnerCharId + " K" + TileMap.zoneID);
                return;
            }
            if (!EnsureGrounded(now))
            {
                _groundedAt = 0;
                _groundMoveFlushed = false;
                _status = "Chờ hạ cánh ổn định M" + TileMap.mapID + "...";
                return;
            }
            if (_groundedAt == 0 || (_mapEnteredAt > 0 && _groundedAt < _mapEnteredAt)) _groundedAt = now;
            if (!_groundMoveFlushed)
            {
                _groundMoveFlushed = true;
                try { Service.gI().charMove(); } catch { }
            }
            if (!IsZoneSwitchSettled(now, _mapEnteredAt, _groundedAt))
            {
                _status = "Ổn định map M" + TileMap.mapID + " trước khi đổi khu...";
                return;
            }
            if (_active.MeetZoneId >= 0)
            {
                if (_zoneTries >= 5 && now - _zoneSwAt >= ZoneSwitchRetryMs)
                {
                    _failedZones.Add(_active.MeetZoneId);
                    _bridge?.SendMeetZoneFailed(_active.SessionId, _active.MeetMapId, _active.MeetZoneId, "Không vào được K" + _active.MeetZoneId);
                    _active.MeetZoneId = -1;
                    _zoneTries = 0;
                    _pendingPickZone = -1;
                    _queuedPickZone = -1;
                    return;
                }
                if (now - _zoneSwAt >= ZoneSwitchRetryMs) { _zoneSwAt = now; _zoneTries++; Service.gI().requestChangeZone(_active.MeetZoneId, -1); }
                _status = "Vào khu hẹn K" + _active.MeetZoneId + " (thử " + _zoneTries + "/5)";
                return;
            }
            if (!_active.IsZonePicker && now - _arrivedMeetAt < 4500L) { _status = "Chờ Acc Nhận chốt khu..."; return; }
            int others = GameScr.vCharInMap != null ? GameScr.vCharInMap.size() : 0;
            if (TileMap.zoneID >= 2 && !_failedZones.Contains(TileMap.zoneID) && (others <= 6 || (_pendingPickZone == TileMap.zoneID && others < 12)))
            {
                LockCurrentMeetZone();
                return;
            }
            if (_queuedPickZone >= 0)
            {
                int bz = _queuedPickZone;
                _queuedPickZone = -1;
                if (bz != TileMap.zoneID)
                {
                    if (now - _zoneSwAt >= ZoneSwitchRetryMs)
                    {
                        _pendingPickZone = bz;
                        _zoneSwAt = now;
                        Service.gI().requestChangeZone(bz, -1);
                    }
                    return;
                }
                LockCurrentMeetZone();
                return;
            }
            if (now - _zoneAskAt >= ZoneListAskMs)
            {
                _zoneAskAt = now;
                _waitingZoneList = true;
                Service.gI().openUIZone();
            }
            _status = "Tìm khu vắng điểm hẹn...";
        }

        private void LockCurrentMeetZone()
        {
            _active.MeetZoneId = TileMap.zoneID;
            if (!_zoneLockedSent)
            {
                _zoneLockedSent = true;
                int pl = GameScr.vCharInMap != null ? GameScr.vCharInMap.size() + 1 : 1;
                _bridge?.SendMeetZoneLocked(_active.SessionId, TileMap.mapID, TileMap.zoneID, pl, 15);
            }
            _partnerSeenAt = 0;
            SetSub(NrbTradeSubState.ApproachPartner, "Chốt khu K" + TileMap.zoneID);
        }

        private void TickApproachPartner(long now)
        {
            if (TileMap.mapID != _active.MeetMapId) { SetSub(NrbTradeSubState.NavMeetMap, "Quay lại điểm hẹn"); return; }
            if (_active.MeetZoneId >= 0 && TileMap.zoneID != _active.MeetZoneId) { SetSub(NrbTradeSubState.FindOrJoinZone, "Vào K" + _active.MeetZoneId); return; }
            if (Char.isLoadingMap || Char.ischangingMap) { _status = "Đang tải K" + TileMap.zoneID + "..."; return; }
            Char hoverCheck = _active.IsGiver ? GameScr.findCharInMap(_active.PartnerCharId) : null;
            bool giverClimbingToHover = hoverCheck != null && !hoverCheck.isTeleport && hoverCheck.cy > 24 && _partnerSeenAt > 0 && now - _partnerSeenAt >= 3000L;
            if (!giverClimbingToHover && !EnsureGrounded(now)) { _status = "Hạ cánh K" + TileMap.zoneID + "..."; return; }

            Char me = GameOps.Me;
            long ghostLimit = _active.IsZonePicker ? GhostZonePickerTimeoutMs : GhostZoneTimeoutMs;
            if (!_active.IsGiver)
            {
                if (me != null && TileMap.pxw > 240 && (me.cx < 84 || me.cx > TileMap.pxw - 84))
                {
                    if (now - _lastTeleAt >= 200L)
                    {
                        _lastTeleAt = now;
                        int safeX = System.Math.Clamp(me.cx, 120, TileMap.pxw - 120);
                        int safeY = GameOps.FindFloorY(safeX, System.Math.Max(24, me.cy));
                        GameOps.TeleportTo(safeX, safeY, snapFloor: false, maxHopPx: 96);
                    }
                    _status = "Chỉnh vị trí đứng kho K" + TileMap.zoneID;
                    return;
                }
                Char pRecv = GameScr.findCharInMap(_active.PartnerCharId);
                if (pRecv != null)
                {
                    if (_partnerSeenAt == 0) _partnerSeenAt = now;
                    if (!_sentArrived) { _sentArrived = true; _bridge?.SendTradeProgress(_active.SessionId, "arrived", 0, null, 0, 0, 0, 0, 0, 0, 0, ""); }
                    _status = "Chờ #" + _active.PartnerCharId + " mời GD (K" + TileMap.zoneID + ")";
                    return;
                }
                if (_active.MeetZoneId >= 0 && _partnerSeenAt == 0 && now >= _tradeBlockedUntilMs && now - _subEnteredAt >= ghostLimit)
                {
                    TriggerGhostZoneSwitch("Khu K" + TileMap.zoneID + " lag không thấy #" + _active.PartnerCharId + " — đổi khu khác");
                    return;
                }
                _status = "Đợi #" + _active.PartnerCharId + " K" + TileMap.zoneID;
                return;
            }

            Char partner = GameScr.findCharInMap(_active.PartnerCharId);
            if (partner == null)
            {
                if (_active.MeetZoneId >= 0 && _partnerSeenAt == 0 && now >= _tradeBlockedUntilMs && now - _subEnteredAt >= ghostLimit)
                {
                    TriggerGhostZoneSwitch("Khu K" + TileMap.zoneID + " lag không thấy #" + _active.PartnerCharId + " — đổi khu khác");
                    return;
                }
                _partnerSeenAt = 0;
                _inviteTries = 0;
                _status = "Đợi #" + _active.PartnerCharId + " K" + TileMap.zoneID;
                return;
            }
            if (_partnerSeenAt == 0) _partnerSeenAt = now;
            if (!_sentArrived) { _sentArrived = true; _bridge?.SendTradeProgress(_active.SessionId, "arrived", 0, null, 0, 0, 0, 0, 0, 0, 0, ""); }

            int partnerFloorY = TileMap.pxh > 48 ? GameOps.FindFloorY(partner.cx, System.Math.Max(24, partner.cy)) : partner.cy;
            var (dstX, dstY, waitLanding) = ComputeApproachTarget(partner.cx, partner.cy, partnerFloorY, partner.isTeleport, now - _partnerSeenAt);
            if (me != null && (System.Math.Abs(me.cx - dstX) > 35 || System.Math.Abs(me.cy - dstY) > 35))
            {
                if (now - _lastTeleAt >= 200L) { _lastTeleAt = now; GameOps.TeleportTo(dstX, dstY, snapFloor: false, maxHopPx: 96); }
                _status = "Áp sát #" + partner.charID;
                return;
            }
            if (waitLanding)
            {
                _status = "Chờ #" + partner.charID + " hạ cánh...";
                return;
            }
            if (me != null && (me.cx != me.cxSend || me.cy != me.cySend))
            {
                try { Service.gI().charMove(); } catch { }
            }
            if (now < _tradeBlockedUntilMs)
            {
                long rem = (_tradeBlockedUntilMs - now + 999L) / 1000L;
                _status = "Chờ server mở GD (còn " + rem + "s)...";
                return;
            }
            if (_lastTradeFinishedAt > 0 && now - _lastTradeFinishedAt < PostTradeInviteCooldownMs)
            {
                _status = "Nghỉ nhịp sau lượt GD trước...";
                return;
            }
            if (_inviteTries >= MaxUnacceptedInvites && now - _lastInviteAt >= InviteIntervalMs)
            {
                TriggerGhostZoneSwitch("Mời GD #" + _active.PartnerCharId + " " + _inviteTries + " lần không mở bảng (lỗi ẩn NV) — đổi khu khác");
                return;
            }
            if (now - _lastInviteAt >= InviteIntervalMs)
            {
                _lastInviteAt = now;
                _inviteTries++;
                Service.gI().giaodich(0, _active.PartnerCharId, -1, -1);
                if (!_sentInvited) { _sentInvited = true; _bridge?.SendTradeProgress(_active.SessionId, "invited", 0, null, 0, 0, 0, 0, 0, 0, 0, ""); }
            }
            _status = "Mời GD #" + _active.PartnerCharId + " [" + _inviteTries + "/" + MaxUnacceptedInvites + "]";
        }

        private void TriggerGhostZoneSwitch(string reason)
        {
            int failedZ = _active.MeetZoneId >= 0 ? _active.MeetZoneId : TileMap.zoneID;
            if (failedZ >= 0) _failedZones.Add(failedZ);
            if (TileMap.zoneID >= 0) _failedZones.Add(TileMap.zoneID);
            _bridge?.SendMeetZoneFailed(_active.SessionId, _active.MeetMapId, failedZ, reason);
            _active.MeetZoneId = -1;
            _zoneLockedSent = false;
            _zoneTries = 0;
            _pendingPickZone = -1;
            _queuedPickZone = -1;
            _partnerSeenAt = 0;
            _inviteTries = 0;
            SetSub(NrbTradeSubState.FindOrJoinZone, "Lag khu -> đổi khu khác");
        }
    }
}
