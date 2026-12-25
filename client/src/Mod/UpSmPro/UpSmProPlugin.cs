using System;
using System.Text.Json;
using Mod.Core;
using ModKit;

namespace Mod.UpSmPro
{
    /// <summary>
    /// Plugin chính gắn UpSmProEngine + UpSmProBridge vào ModHost của NroClient250 (.NET 10 NativeAOT).
    /// </summary>
    public sealed class UpSmProPlugin : ModPluginBase
    {
        public static readonly UpSmProPlugin Instance = new UpSmProPlugin();

        private readonly UpSmProEngine engine = new UpSmProEngine();
        private readonly UpSmProBridge bridge = new UpSmProBridge();

        private Win32Host hostRef;
        private long lastTelemetryAtMs;
        private long lastCaptchaSentAtMs;
        private int captchaRetryCount;
        private byte[] lastCaptchaPng;
        private string lastCaptchaReqId = "";
        private bool aiCaptchaAnswered;

        public override string Name => "UpSmPro";

        public override void OnInit(Win32Host host)
        {
            hostRef = host;
            engine.AttachBridge(bridge);
            engine.OnEmitEvent = (kind, msg) => bridge.SendEvent(kind, msg);
            ModHost.OnMobDamagedHook = engine.OnMobDamaged;
            ModHost.OnMobKilledHook = engine.OnMobKilled;
            ModHost.OnOtherAttackMobHook = engine.OnOtherAttackMob;

            string profileFile = ModConfig.GetExtra("profileFile");
            if (!string.IsNullOrWhiteSpace(profileFile))
                engine.Config.LoadFromFile(profileFile);

            engine.ResetSession(Environment.TickCount64);

            if (ModConfig.IpcPort > 0 && ModConfig.GetExtraBool("customIpc", false))
                bridge.Start();
        }

        public override void OnShutdown()
        {
            ModHost.OnMobDamagedHook = null;
            ModHost.OnMobKilledHook = null;
            ModHost.OnOtherAttackMobHook = null;
            bridge.Stop();
        }

        public override void OnMapLoaded(int mapId, int zoneId)
        {
            engine.OnMapLoaded(mapId, zoneId);
        }

        public override void OnShopReceived(sbyte shopType)
        {
            engine.OnShopReceived();
        }

        public override bool OnItemRequest(sbyte itemAction, string info, sbyte where, sbyte index)
        {
            return engine.ShopBag.HandleItemRequest(itemAction, where, index, engine.Config, Environment.TickCount64);
        }

        public override void OnDialog(string text)
        {
            long nowMs = Environment.TickCount64;
            engine.ReportMaintenanceIfDetected(text, nowMs);
            engine.KilisZone.OnServerText(text, nowMs);
            engine.ShopBag.OnServerText(text, nowMs);
            engine.Trade?.OnServerNotice(text, nowMs, engine.Config);
        }

        public override void OnServerInfo(string text)
        {
            long nowMs = Environment.TickCount64;
            engine.ReportMaintenanceIfDetected(text, nowMs);
            engine.KilisZone.OnServerText(text, nowMs);
            engine.ShopBag.OnServerText(text, nowMs);
            engine.Trade?.OnServerNotice(text, nowMs, engine.Config);
        }

        public override void OnDisconnected(bool isMainSession)
        {
            if (isMainSession)
            {
                engine.Trade?.ResetOnReconnect();
                engine.ShopBag.RearmLoginBaseline();
            }
        }

        public override void OnZoneListReceived()
        {
            if (engine.Trade != null && engine.Trade.IsActive)
            {
                engine.Trade.OnZoneListReceived();
                return;
            }
            engine.OnZoneListReceived(Environment.TickCount64);
        }

        public override bool OnTradeInviteFilter(int inviterCharId)
        {
            return engine.OnTradeInviteFilter(inviterCharId);
        }

        public override void OnTradeEvent(sbyte action, int playerId, int friendMoney)
        {
            engine.OnTradeEvent(action, playerId, friendMoney);
        }

        public override void OnCaptchaImage(byte[] pngBytes, string challenge)
        {
            if (pngBytes == null || pngBytes.Length == 0) return;
            aiCaptchaAnswered = false;
            lastCaptchaPng = pngBytes;
            captchaRetryCount = 0;
            lastCaptchaReqId = "cap_" + Environment.TickCount64;
            lastCaptchaSentAtMs = Environment.TickCount64;
            bridge.SendCaptcha(lastCaptchaReqId, pngBytes);
        }

        public override void OnCaptchaExploded()
        {
            if (aiCaptchaAnswered)
            {
                aiCaptchaAnswered = false;
                bridge?.SendEvent("captcha_result", "ok");
            }
            lastCaptchaPng = null;
            captchaRetryCount = 0;
            lastCaptchaReqId = "";
        }

        public override void OnTick(int frameTick, long nowMs)
        {
            DrainInboundCommands(nowMs);
            MaybeRetryCaptcha(nowMs);
            engine.Tick(nowMs);
            if (engine.ShouldDoneStop(nowMs))
            {
                hostRef?.RequestQuit();
                return;
            }

            if (bridge.IsConnected && nowMs - lastTelemetryAtMs >= 900L)
            {
                lastTelemetryAtMs = nowMs;
                Char me = GameOps.Me;
                bool tdlt = UpSmProCombatHelper.IsTdltActive();
                bool tradeAct = engine.Trade != null && engine.Trade.IsActive;
                string tradeSt = engine.Trade != null ? engine.Trade.FsmTag : "IDLE";
                bridge.SendTelemetry(me, engine.Config, engine.Stats, engine.FsmState, engine.StatusText, tdlt, tradeAct, tradeSt, nowMs);
            }
        }

        public override bool OnChatCommand(string text)
        {
            string low = text.Trim().ToLowerInvariant();
            if (low == "/resetstats")
            {
                ResetStatsNow();
                ModHost.Notify("Đã reset đồng hồ đo Up SM/Vàng.");
                return true;
            }
            if (low == "/goback")
            {
                CaptureGobackNow();
                return true;
            }
            if (low == "/pace")
            {
                engine.Config.AttackPaceMode = engine.Config.AttackPaceMode == "auto"
                    ? "safe_pc"
                    : (engine.Config.AttackPaceMode == "safe_pc" ? "turbo" : "auto");
                ModHost.Notify("Nhịp đánh: " + engine.Config.AttackPaceMode);
                return true;
            }
            if (low == "/tdlt")
            {
                engine.Config.TrainMode = engine.Config.TrainMode == "tdlt" ? "chay" : "tdlt";
                ModHost.Notify("Chế độ train: " + engine.Config.TrainMode);
                return true;
            }
            return false;
        }

        private void MaybeRetryCaptcha(long nowMs)
        {
            if (lastCaptchaPng == null || GameScr.instance?.mobCapcha == null)
            {
                lastCaptchaPng = null;
                captchaRetryCount = 0;
                return;
            }
            if (captchaRetryCount >= 6 || nowMs - lastCaptchaSentAtMs < 8000L) return;
            captchaRetryCount++;
            lastCaptchaSentAtMs = nowMs;
            lastCaptchaReqId = $"cap_{nowMs}_r{captchaRetryCount}";
            bridge.SendCaptcha(lastCaptchaReqId, lastCaptchaPng);
        }

        private void DrainInboundCommands(long nowMs)
        {
            int budget = 16;
            while (budget-- > 0 && bridge.TryDequeueInbound(out string line))
            {
                try
                {
                    using var doc = JsonDocument.Parse(line);
                    var root = doc.RootElement;
                    if (!root.TryGetProperty("cmd", out var cmdEl)) continue;
                    string cmd = cmdEl.GetString() ?? "";
                    bool hasData = root.TryGetProperty("data", out var data) && data.ValueKind == JsonValueKind.Object;

                    switch (cmd)
                    {
                        case "config_sync":
                            if (hasData)
                            {
                                int oldMap = engine.Goback.ResolveTargetMap(engine.Config);
                                int oldZone = engine.Goback.ResolveTargetZone(engine.Config);
                                int oldKilis = engine.Config.KilisAmuletMinutes;
                                bool oldBuyTdlt = engine.Config.AutoBuyTdlt;
                                int oldTdltId = engine.Config.TdltItemId;
                                bool oldBuyCharm = engine.Config.AutoBuyCharm;
                                string oldCharmDur = engine.Config.CharmDuration ?? "";
                                int oldCharmCnt = engine.Config.CharmItemIds?.Count ?? 0;
                                bool oldAutoDrop = engine.Config.AutoDropItems;
                                string oldDropSig = engine.Config.DropItemIds != null ? string.Join(",", engine.Config.DropItemIds) : "";
                                bool oldAutoSell = engine.Config.AutoSellTrash;
                                int oldMinStars = engine.Config.MinKeepStars;
                                engine.Config.ApplyWrapper(data);
                                if (engine.Config.KilisAmuletMinutes != oldKilis)
                                    engine.KilisZone.ClearFailBackoff();
                                if (engine.Config.AutoBuyTdlt != oldBuyTdlt || engine.Config.TdltItemId != oldTdltId)
                                    engine.ShopBag.ClearTdltFailBackoff();
                                if (engine.Config.AutoBuyCharm != oldBuyCharm || (engine.Config.CharmDuration ?? "") != oldCharmDur || (engine.Config.CharmItemIds?.Count ?? 0) != oldCharmCnt)
                                    engine.ShopBag.ClearCharmBackoff();
                                string newDropSig = engine.Config.DropItemIds != null ? string.Join(",", engine.Config.DropItemIds) : "";
                                if (engine.Config.AutoDropItems != oldAutoDrop || newDropSig != oldDropSig)
                                    engine.ShopBag.ClearUndroppableBlacklist();
                                if (engine.Config.AutoSellTrash != oldAutoSell || engine.Config.MinKeepStars != oldMinStars)
                                    engine.ShopBag.ClearUnsellableBlacklist();
                                int newMap = engine.Goback.ResolveTargetMap(engine.Config);
                                int newZone = engine.Goback.ResolveTargetZone(engine.Config);
                                if (newMap != oldMap || newZone != oldZone)
                                    engine.OnTargetConfigChanged(newMap != oldMap);
                            }
                            break;

                        case "captcha_answer":
                            if (hasData && data.TryGetProperty("answer", out var ansEl))
                            {
                                string ans = ansEl.GetString() ?? "";
                                if (!string.IsNullOrWhiteSpace(ans))
                                {
                                    aiCaptchaAnswered = true;
                                    ModHost.SubmitCaptchaAnswer(ans);
                                }
                            }
                            break;

                        case "switch_zone":
                            if (hasData)
                            {
                                int zid = data.TryGetProperty("zone_id", out var zEl) && zEl.TryGetInt32(out int zv) ? zv : -1;
                                if (data.TryGetProperty("avoid_zones", out var av) && av.ValueKind == JsonValueKind.Array)
                                {
                                    engine.Config.AvoidFarmZones.Clear();
                                    foreach (var item in av.EnumerateArray())
                                        if (item.TryGetInt32(out int az) && az >= 0) engine.Config.AvoidFarmZones.Add(az);
                                }
                                engine.ForceSwitchZone(zid, nowMs);
                            }
                            break;

                        case "boss_alert":
                            if (hasData)
                            {
                                int mid = data.TryGetProperty("map_id", out var mEl) && mEl.TryGetInt32(out int mv) ? mv : -1;
                                int zid = data.TryGetProperty("zone_id", out var zEl) && zEl.TryGetInt32(out int zv) ? zv : -1;
                                int ttl = data.TryGetProperty("ttl_sec", out var tEl) && tEl.TryGetInt32(out int tv) ? tv : 600;
                                engine.BossRadar.RecordBossZone(mid, zid, nowMs, ttl * 1000L);
                                if (GameOps.InGame && TileMap.mapID == mid && TileMap.zoneID == zid && engine.Config.DodgeBossPk)
                                    engine.ForceSwitchZone(-1, nowMs);
                            }
                            break;

                        case "boss_rally":
                            if (hasData)
                            {
                                bool act = data.TryGetProperty("active", out var aEl) && aEl.ValueKind == JsonValueKind.True;
                                int mid = data.TryGetProperty("map_id", out var mEl) && mEl.TryGetInt32(out int mv) ? mv : -1;
                                int zid = data.TryGetProperty("zone_id", out var zEl) && zEl.TryGetInt32(out int zv) ? zv : -1;
                                string bname = data.TryGetProperty("boss_name", out var bEl) && bEl.ValueKind == JsonValueKind.String ? (bEl.GetString() ?? "") : "";
                                engine.HandleBossRally(act, mid, zid, bname, nowMs);
                            }
                            break;

                        case "hot_cmd":
                            if (hasData) HandleHotCmd(data, nowMs);
                            break;

                        case "trade_assign":
                            if (hasData)
                            {
                                var a = NrbTradeAssignment.FromJson(data);
                                if (a != null) engine.HandleTradeAssign(a);
                            }
                            break;

                        case "trade_zone_update":
                            if (hasData) engine.HandleTradeZoneUpdate(data);
                            break;

                        case "trade_cancel":
                            if (hasData)
                            {
                                string sid = data.TryGetProperty("session_id", out var sEl) && sEl.ValueKind == JsonValueKind.String ? (sEl.GetString() ?? "") : "";
                                string rsn = data.TryGetProperty("reason", out var rEl) && rEl.ValueKind == JsonValueKind.String ? (rEl.GetString() ?? "") : "";
                                engine.HandleTradeCancel(sid, rsn);
                            }
                            break;

                        case "post_trade_action":
                            if (hasData)
                            {
                                string act = data.TryGetProperty("action", out var aEl) && aEl.ValueKind == JsonValueKind.String ? (aEl.GetString() ?? "") : "";
                                string rsn = data.TryGetProperty("reason", out var rEl) && rEl.ValueKind == JsonValueKind.String ? (rEl.GetString() ?? "") : "";
                                engine.HandlePostTradeAction(act, rsn, nowMs);
                            }
                            break;

                        case "sync_inventory":
                        {
                            string rsn = hasData && data.TryGetProperty("reason", out var rEl) && rEl.ValueKind == JsonValueKind.String ? (rEl.GetString() ?? "hub_sync") : "hub_sync";
                            engine.HandleSyncInventory(rsn);
                            break;
                        }

                        case "nrb_goal_reached":
                        {
                            bool ag = hasData && data.TryGetProperty("auto_gom", out var agEl) && agEl.ValueKind == JsonValueKind.True;
                            engine.HandleNrbGoalReached(ag);
                            break;
                        }

                        case "exit":
                            hostRef?.RequestQuit();
                            break;
                    }
                }
                catch { }
            }
        }

        private void HandleHotCmd(JsonElement data, long nowMs)
        {
            string action = data.TryGetProperty("action", out var aEl) ? (aEl.GetString() ?? "") : "";
            switch (action)
            {
                case "pause":
                    ModHost.SetPaused(true);
                    break;
                case "resume":
                    ModHost.SetPaused(false);
                    break;
                case "reset_stats":
                    ResetStatsNow();
                    break;
                case "capture_goback":
                    CaptureGobackNow();
                    break;
                case "switch_zone":
                    int zid = data.TryGetProperty("zone_id", out var zEl) && zEl.TryGetInt32(out int zv) ? zv : -1;
                    engine.ForceSwitchZone(zid, nowMs);
                    break;
                case "eco_mode":
                    string mode = data.TryGetProperty("mode", out var mEl) ? (mEl.GetString() ?? "maponly") : "maponly";
                    EcoRender.Apply(EcoRender.Parse(mode, EcoRender.Mode));
                    if (data.TryGetProperty("fps", out var fEl) && fEl.TryGetInt32(out int fps) && fps >= 8 && fps <= 60)
                        ModConfig.TargetFps = fps;
                    break;
                case "toggle_black_screen":
                    EcoRender.Apply(EcoRender.IsBlackout ? EcoMode.MapOnly : EcoMode.Blackout);
                    break;
                case "resize":
                    int w = data.TryGetProperty("width", out var wEl) && wEl.TryGetInt32(out int wv) ? wv : 380;
                    int h = data.TryGetProperty("height", out var hEl) && hEl.TryGetInt32(out int hv) ? hv : 240;
                    hostRef?.ResizeWindow(System.Math.Clamp(w, 120, 1600), System.Math.Clamp(h, 90, 1000));
                    break;
                case "set_privacy":
                    if (data.TryGetProperty("enabled", out var pEl) && (pEl.ValueKind == JsonValueKind.True || pEl.ValueKind == JsonValueKind.False))
                        EcoRender.MaskCredentials = pEl.GetBoolean();
                    break;
                case "relog":
                    ModHost.RequestManualRelog();
                    break;
            }
        }

        private void ResetStatsNow()
        {
            Char me = GameOps.Me;
            if (me == null) return;
            engine.AutoTuner.ResetStats();
            engine.Stats.Reset(Environment.TickCount64, me.cPower, me.cTiemNang, me.xu, GameOps.CountItemByTemplate(UpSmProConfig.ItemGoldBar));
        }

        private void CaptureGobackNow()
        {
            Char me = GameOps.Me;
            if (!GameOps.InGame || me == null) return;
            engine.Goback.CaptureExplicit(engine.Config, TileMap.mapID, TileMap.zoneID, me.cx, me.cy);
            bridge.SendEvent("goback_captured", $"{TileMap.mapID}|{TileMap.zoneID}|{me.cx}|{me.cy}");
            ModHost.Notify($"Đã lưu Goback M{TileMap.mapID} K{TileMap.zoneID} ({me.cx},{me.cy})");
        }
    }
}
