using System;
using System.Text.Json;
using Mod.Core;
using ModKit;

namespace Mod.UpSmPro
{
    public sealed partial class UpSmProEngine
    {
        private UpSmProBridge _bridgeRef;
        public NrbTradeEngine Trade { get; private set; }
        public bool NrbGoalReached { get; private set; }
        public long DoneStopAtMs { get; private set; }
        private bool _receiverSyncedOnce;
        private string _pendingSyncReason = "";

        public void AttachBridge(UpSmProBridge bridge)
        {
            _bridgeRef = bridge;
            Trade = new NrbTradeEngine(bridge);
        }

        private void PruneRecentAttackedMobs(long nowMs)
        {
            var expired = new System.Collections.Generic.List<int>();
            foreach (var kv in recentAttackedMobs)
                if (nowMs - kv.Value > MobKillCreditWindowMs) expired.Add(kv.Key);
            for (int i = 0; i < expired.Count; i++)
                recentAttackedMobs.Remove(expired[i]);
        }

        private void ResetNrbSession()
        {
            NrbGoalReached = false;
            DoneStopAtMs = 0;
            _receiverSyncedOnce = false;
            _pendingSyncReason = "";
            Trade?.ResetState();
        }

        public bool ShouldDoneStop(long nowMs) => DoneStopAtMs > 0 && nowMs >= DoneStopAtMs;

        public void HandleTradeAssign(NrbTradeAssignment a)
        {
            if (a == null) return;
            DoneStopAtMs = 0; // Khóa chống thoát cửa sổ nhầm trong cửa sổ 700ms sau sleep/done_stop
            MapRouter.Instance.Cancel();
            activeShopTask = BagShopTask.None;
            ShopBag.ResetShopState(hidePanels: false);
            Trade?.Assign(a, Config);
            if (Trade != null && Trade.IsActive)
                SetStatus(Trade.FsmTag, Trade.StatusText);
        }

        public void HandleTradeZoneUpdate(JsonElement data) => Trade?.OnZoneUpdate(data);

        public void HandleTradeCancel(string sid, string reason)
        {
            Trade?.OnCancelCommand(sid, reason);
            if (Trade == null || !Trade.IsActive)
                SetStatus(Config.IsReceiver ? "Standby" : "FarmResume", Trade?.StatusText ?? "Hủy GD");
        }

        public void HandlePostTradeAction(string action, string reason, long nowMs)
        {
            string act = (action ?? "").Trim().ToLowerInvariant();
            if (act == "done_stop" || act == "sleep")
            {
                DoneStopAtMs = nowMs + 700L;
                SetStatus(act == "sleep" ? "Sleep" : "Done", string.IsNullOrEmpty(reason) ? "Hoàn tất — chuẩn bị đóng" : reason);
            }
            else if (act == "resume_farm")
            {
                DoneStopAtMs = 0;
                NrbGoalReached = false;
                SetStatus("FarmResume", string.IsNullOrEmpty(reason) ? "Quay lại farm NR Băng" : reason);
            }
            else if (act == "stay_for_next" || act == "standby")
            {
                DoneStopAtMs = 0;
                SetStatus("Standby", string.IsNullOrEmpty(reason) ? "Chờ lượt GD kế tiếp" : reason);
            }
        }

        public void HandleSyncInventory(string reason)
        {
            Char me = GameOps.Me;
            if (!GameOps.InGame || me == null || me.charID <= 0 || me.arrItemBox == null)
            {
                _pendingSyncReason = string.IsNullOrEmpty(reason) ? "hub_sync" : reason;
                return;
            }
            _pendingSyncReason = "";
            _bridgeRef?.SendInventorySynced(false, false, reason ?? "hub_sync", Config);
        }

        public void HandleNrbGoalReached(bool autoGom)
        {
            NrbGoalReached = true;
            BossRally.Reset();
            MapRouter.Instance.Cancel();
            activeShopTask = BagShopTask.None;
            ShopBag.ResetShopState(hidePanels: true);
            SetStatus("NrbDone", autoGom ? "Đủ 2/2 Túi NRB — chờ gom về Acc Nhận" : "Đủ 2/2 Túi NRB hôm nay");
        }

        public void HandleBossRally(bool active, int mapId, int zoneId, string bossName, long nowMs)
        {
            if (Config.IsReceiver || NrbGoalReached) return;
            BossRally.ApplyCommand(active, mapId, zoneId, bossName, nowMs);
            bossSpotWaitUntilMs = 0;
            if (active)
            {
                MapRouter.Instance.Cancel();
                activeShopTask = BagShopTask.None;
                ShopBag.ResetShopState(hidePanels: false);
                AutoTuner.ClearPending();
            }
            else
            {
                lastZoneSwitchAtMs = 0;
            }
        }

        private void CheckManualZoneOnMapLoaded(int mapId, int zoneId, long nowMs)
        {
            if (manualZonePanelSeenAtMs <= 0 || nowMs - manualZonePanelSeenAtMs > 8000L) return;
            bool botSwitchedRecently = lastZoneSwitchAtMs > 0 && nowMs - lastZoneSwitchAtMs <= 2500L;
            if (!botSwitchedRecently && mapId >= 0 && mapId == lastAliveMap && lastAliveZone >= 0 && zoneId >= 0 && zoneId != lastAliveZone)
            {
                manualZonePanelSeenAtMs = 0;
                if (Config.FarmZoneId >= 0 || Config.GobackZoneId >= 0)
                {
                    Config.FarmZoneId = -1;
                    Config.GobackZoneId = -1;
                }
                Char me = GameOps.Me;
                Goback.RememberFarmPosition(mapId, zoneId, me != null ? me.cx : -1, me != null ? me.cy : -1);
                OnEmitEvent?.Invoke("manual_zone", $"{mapId}|{zoneId}");
            }
        }

        public bool OnTradeInviteFilter(int inviterCharId)
        {
            if (Trade == null || !Trade.IsActive) return false;
            return !Trade.ShouldAcceptIncomingTrade(inviterCharId);
        }

        public void OnTradeEvent(sbyte action, int playerId, int friendMoney)
        {
            Trade?.OnTradeEvent(action, playerId, friendMoney);
        }

        private bool TickTradeOrStandby(Char me, long nowMs)
        {
            if (!string.IsNullOrEmpty(_pendingSyncReason) && me != null && me.charID > 0 && me.arrItemBox != null)
            {
                string r = _pendingSyncReason;
                _pendingSyncReason = "";
                _bridgeRef?.SendInventorySynced(false, false, r, Config);
            }
            if (Config.IsReceiver && !_receiverSyncedOnce && me != null && me.charID > 0 && me.arrItemBox != null)
            {
                _receiverSyncedOnce = true;
                _bridgeRef?.SendInventorySynced(false, false, "receiver_initial", Config);
            }

            if (Trade != null && Trade.IsActive)
            {
                AutoTuner.ClearPending();
                Trade.Tick(nowMs, Config);
                if (Trade.IsActive)
                {
                    SetStatus(Trade.FsmTag, Trade.StatusText);
                    return true;
                }
                if (!string.IsNullOrEmpty(Trade.StatusText))
                    StatusText = Trade.StatusText;
            }

            if (Config.IsReceiver)
            {
                Trade?.EnsureGroundedIdle(nowMs);
                if (DoneStopAtMs == 0)
                {
                    string lbl = string.IsNullOrEmpty(StatusText) || StatusText == "Khởi động"
                        ? $"Acc Nhận sẵn sàng (M{TileMap.mapID} K{TileMap.zoneID})"
                        : StatusText;
                    SetStatus("Standby", lbl);
                }
                return true;
            }

            if (NrbGoalReached)
            {
                Trade?.EnsureGroundedIdle(nowMs);
                SetStatus("NrbDone", StatusText);
                return true;
            }

            return false;
        }

        private void ReportPreGameStatus(long nowMs)
        {
            var sg = SessionGuard.Instance;
            string screen = GameCanvas.currentScreen != null ? GameCanvas.currentScreen.GetType().Name : "null";
            string dlg = ModHost.LastDialogText ?? "";
            string reason = sg.LastReason ?? "";
            string fsm;
            string text;

            switch (sg.Phase)
            {
                case SessionPhase.Fatal:
                    fsm = "FatalAuth";
                    text = "Lỗi đăng nhập: " + (!string.IsNullOrEmpty(dlg) ? dlg : reason);
                    break;
                case SessionPhase.CreateChar:
                    fsm = "CreateChar";
                    text = $"Chưa có nhân vật / KYC ({screen})";
                    break;
                case SessionPhase.Cooldown:
                {
                    long remain = System.Math.Max(1, (sg.NextActionAtMs - nowMs + 999) / 1000);
                    fsm = "Cooldown";
                    text = $"Chờ server {remain}s" + (!string.IsNullOrEmpty(dlg) ? $" · {dlg}" : "");
                    break;
                }
                case SessionPhase.Maintenance:
                    fsm = "Maintenance";
                    text = "Server bảo trì" + (!string.IsNullOrEmpty(dlg) ? $": {dlg}" : "");
                    ReportMaintenanceIfDetected(text, nowMs);
                    break;
                case SessionPhase.Backoff:
                {
                    long remain = System.Math.Max(1, (sg.NextActionAtMs - nowMs + 999) / 1000);
                    fsm = "Reconnect";
                    text = $"Kết nối lại ({remain}s) · {reason}";
                    break;
                }
                default:
                {
                    fsm = "Connecting";
                    string net = Session_ME.gI().isConnected()
                        ? (Session_ME.HandshakeComplete ? "net+hs" : "net")
                        : "offline";
                    string extra = !string.IsNullOrEmpty(dlg) ? dlg : reason;
                    text = $"Vào game [{sg.Phase}/{screen}/{net}{(Char.isLoadingMap ? "/map" : "")}]"
                        + (!string.IsNullOrEmpty(extra) ? $" {extra}" : "");
                    break;
                }
            }

            if (text.Length > 140) text = text.Substring(0, 140);
            FsmState = fsm;
            StatusText = text;

            if ((sg.Phase == SessionPhase.Fatal || sg.Phase == SessionPhase.CreateChar) && lastReportedLoginEvent != text)
            {
                lastReportedLoginEvent = text;
                OnEmitEvent?.Invoke(sg.Phase == SessionPhase.Fatal ? "fatal_auth" : "create_char", text);
            }
        }

        private void MaybeAntiAfk(Char me, long nowMs)
        {
            if (Config.AntiAfkMode == "off" || nowMs - lastAntiAfkAtMs < 45_000L) return;
            lastAntiAfkAtMs = nowMs;
            int nudgeX = System.Math.Clamp(me.cx + (me.cx > 100 ? -18 : 18), 24, System.Math.Max(24, TileMap.pxw - 24));
            GameOps.TeleportTo(nudgeX, me.cy, snapFloor: true, maxHopPx: 48);
        }

        private bool CheckTargetsReached(Char me, long nowMs, out string reason)
        {
            reason = "";
            if (Config.TargetPower > 0 && me.cPower >= Config.TargetPower)
            {
                reason = $"Đạt SM {ModHudRenderer.FormatCompact(me.cPower)} >= {ModHudRenderer.FormatCompact(Config.TargetPower)}";
                return true;
            }
            if (Config.TargetGold > 0 && me.xu >= Config.TargetGold)
            {
                reason = $"Đạt Vàng {ModHudRenderer.FormatCompact(me.xu)} >= {ModHudRenderer.FormatCompact(Config.TargetGold)}";
                return true;
            }
            if (Config.MaxOnlineMinutes > 0 && (nowMs - sessionStartedAtMs) >= Config.MaxOnlineMinutes * 60_000L)
            {
                reason = $"Đạt thời gian treo {Config.MaxOnlineMinutes} phút";
                return true;
            }
            return false;
        }
    }
}
