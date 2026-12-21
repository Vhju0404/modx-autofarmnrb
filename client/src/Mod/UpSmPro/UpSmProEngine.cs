using System;
using System.Collections.Generic;
using System.Diagnostics;
using Mod.Core;
using ModKit;

namespace Mod.UpSmPro
{
    /// <summary>
    /// Máy trạng thái phân cấp (Hierarchical FSM) cho Auto Up SM & Vàng Pro:
    /// P0: Captcha / Chết -> Hồi sinh về nhà
    /// P1: Goback hồi HP/KI ở nhà (Đùi gà) + Thu hoạch đậu
    /// P2: Boss / PK Radar né khu & phát sóng liên acc
    /// P3: Tiện ích túi / Shop (Mua TĐLT, Mua Thỏi Vàng, Mua Bùa, Cất Rương Nhà, Bán Rác)
    /// P4: Điều hướng Map + Chọn khu tối ưu (AutoSplit + AvoidCrowded + LockZone)
    /// P5: Trở về tọa độ Goback + Xả Combo 27 Skill siêu mượt (TĐLT toàn map / Up Chay cụm quái) + Hút đồ.
    /// </summary>
    public sealed partial class UpSmProEngine
    {
        private const string LeaseName = "upsmpro.main";

        public readonly UpSmProConfig Config = new UpSmProConfig();
        public readonly UpSmProStats Stats = new UpSmProStats();
        public readonly UpSmProAutoTuner AutoTuner = new UpSmProAutoTuner();
        public readonly UpSmProGoback Goback = new UpSmProGoback();
        public readonly UpSmProBossRadar BossRadar = new UpSmProBossRadar();
        public readonly UpSmProComboRunner Combo = new UpSmProComboRunner();
        public readonly UpSmProShopAndBag ShopBag = new UpSmProShopAndBag();
        public readonly UpSmProKilisZone KilisZone = new UpSmProKilisZone();
        public readonly UpSmProLootPicker Loot = new UpSmProLootPicker();
        public readonly UpSmProBossRally BossRally = new UpSmProBossRally();

        public string FsmState { get; private set; } = "Init";
        public string StatusText { get; private set; } = "Khởi động";
        public bool TargetReached { get; private set; }

        private bool wasDead;
        private int lastAliveMap = -1;
        private int lastAliveZone = -1;
        private long lastBeanAtMs;
        private long lastZoneReqAtMs;
        private long lastZoneSwitchAtMs;
        private bool pendingZoneSwitch;
        private long pendingZoneSwitchAtMs;
        private long lastMapLoadAtMs;
        private int lastZoneListMapId = -1;
        private long lastZoneListAtMs;
        private long lastBossReportAtMs;
        private long lastMaintReportAtMs;
        private long lastAntiAfkAtMs;
        private long lastAttackAtMs;
        private long rivalAttackUntilMs;
        private long lastAttackMonoMs = -1L;
        private readonly Dictionary<int, long> lastSkillAttackMonoMs = new Dictionary<int, long>();
        private long lastHitConfirmAtMs;
        private long lastObservedPower;
        private int lastTargetMobId = -1;
        private int sameMobMissCount;
        private int moveMobStuckTicks;
        private readonly HashSet<int> lastAttackMobIds = new HashSet<int>();
        private readonly Dictionary<int, long> recentAttackedMobs = new Dictionary<int, long>();
        private const long MobKillCreditWindowMs = 2200L;
        private long lastLootAtMs;
        private long wrongZoneSinceAtMs;
        private long manualZonePanelSeenAtMs;
        private long bossSpotWaitUntilMs;
        private bool enteredTargetFarm;
        private long sessionStartedAtMs;
        private BagShopTask activeShopTask = BagShopTask.None;
        private string lastReportedLoginEvent = "";

        private static long MonoNowMs() => Stopwatch.GetTimestamp() * 1000L / Stopwatch.Frequency;

        /// <summary>Kiểm tra nhịp đánh monotonic: giữ khoảng cách tối thiểu giữa 2 chiêu khác nhau và đúng effCd cho cùng 1 chiêu.</summary>
        public static bool IsAttackPacedMono(long monoNow, long lastGlobalMono, long lastSkillMono, long minGlobalGap, long effCd)
        {
            if (lastGlobalMono >= 0L && monoNow - lastGlobalMono < minGlobalGap)
                return false;
            if (lastSkillMono >= 0L && monoNow - lastSkillMono < effCd - 2L)
                return false;
            return true;
        }

        public Action<string, string> OnEmitEvent { get; set; }

        public void OnTargetConfigChanged(bool mapChanged)
        {
            lastZoneSwitchAtMs = 0;
            wrongZoneSinceAtMs = 0;
            AutoTuner.ClearPending();
            if (mapChanged)
            {
                MapRouter.Instance.Cancel();
                Goback.MarkCoordsReached();
            }
        }

        public void ResetSession(long nowMs)
        {
            sessionStartedAtMs = nowMs;
            TargetReached = false;
            wasDead = false;
            ResetNrbSession();
            activeShopTask = BagShopTask.None;
            lastAttackMobIds.Clear();
            recentAttackedMobs.Clear();
            moveMobStuckTicks = 0;
            lastObservedPower = 0;
            lastAttackMonoMs = -1L;
            lastSkillAttackMonoMs.Clear();
            wrongZoneSinceAtMs = 0;
            pendingZoneSwitch = false;
            enteredTargetFarm = false;
            rivalAttackUntilMs = 0;
            AutoTuner.ResetStats();
            Combo.Reset();
            ShopBag.ResetShopState();
            KilisZone.ResetSession();
            Loot.ResetForMapChange();
            BossRally.Reset();
            manualZonePanelSeenAtMs = 0;
            bossSpotWaitUntilMs = 0;
        }

        public void OnMobDamaged(int mobId)
        {
            long now = Environment.TickCount64;
            bool tracked = recentAttackedMobs.TryGetValue(mobId, out long atkMs) && now - atkMs <= MobKillCreditWindowMs;
            if (tracked || (lastAttackAtMs > 0 && now - lastAttackAtMs <= 900L
                && (lastAttackMobIds.Contains(mobId) || (lastAttackMobIds.Count == 0 && BossRadar.CountOtherPlayersInMap() == 0))))
            {
                lastHitConfirmAtMs = now;
            }
        }

        public void OnMobKilled(int mobId)
        {
            long now = Environment.TickCount64;
            bool tracked = recentAttackedMobs.TryGetValue(mobId, out long atkMs) && now - atkMs <= MobKillCreditWindowMs;
            bool soloAoe = !tracked && lastAttackAtMs > 0 && now - lastAttackAtMs <= MobKillCreditWindowMs
                && lastAttackMobIds.Count == 0 && BossRadar.CountOtherPlayersInMap() == 0;
            if (tracked || soloAoe)
            {
                recentAttackedMobs.Remove(mobId);
                lastHitConfirmAtMs = now;
                Stats.RecordMobKill();
            }
        }

        public void OnOtherAttackMob(int attackerCharId)
        {
            Char me = GameOps.Me;
            if (me == null) return;
            Char other = GameScr.findCharInMap(attackerCharId);
            if (UpSmProCombatHelper.IsRivalAttacker(attackerCharId, me.charID, other != null ? other.cTypePk : 0))
                rivalAttackUntilMs = Environment.TickCount64 + UpSmProCombatHelper.RivalAttackWindowMs;
        }

        public void OnShopReceived() => ShopBag.OnShopReceived();
        public void OnZoneListReceived(long nowMs)
        {
            lastZoneListMapId = TileMap.mapID;
            lastZoneListAtMs = nowMs;
            bool silentScan = KilisZone.HasPendingEmptyScan || pendingZoneSwitch;
            if (silentScan) GameCanvas.panel?.hideNow();
            if (KilisZone.HasPendingEmptyScan && GameOps.InGame && !GameOps.IsDead)
            {
                bool hasAlive = UpSmProCombatHelper.CollectValidMobs(Config).Count > 0;
                if (KilisZone.OnZoneListReceivedImmediate(GameOps.Me, Config, BossRadar, Goback.ResolveTargetZone(Config), Combo.IsChargingTtnl, hasAlive, nowMs, out int ezZone))
                {
                    lastZoneSwitchAtMs = nowMs;
                    AutoTuner.ClearPending();
                    SetStatus("EmptyZone", ezZone >= 0 ? $"Hết quái → đổi K{ezZone}" : "Hết quái → đổi khu");
                }
            }
        }

        public void OnMapLoaded(int mapId, int zoneId)
        {
            long now = Environment.TickCount64;
            CheckManualZoneOnMapLoaded(mapId, zoneId, now);
            ShopBag.ResetShopState();
            KilisZone.OnMapLoaded(mapId, zoneId, now);
            Loot.ResetForMapChange();
            BossRally.OnMapLoaded(mapId, zoneId, now);
            Combo.Reset();
            AutoTuner.OnZoneChange();
            lastMapLoadAtMs = now;
            wrongZoneSinceAtMs = 0;
            bossSpotWaitUntilMs = 0;
            pendingZoneSwitch = false;
            lastAttackMobIds.Clear();
            recentAttackedMobs.Clear();
            moveMobStuckTicks = 0;
            rivalAttackUntilMs = 0;
            lastZoneListMapId = -1;
            lastZoneListAtMs = 0;
            if (mapId >= 0 && mapId != 21 && mapId != 22 && mapId != 23)
            {
                lastAliveMap = mapId;
                lastAliveZone = zoneId;
            }
        }

        public static bool IsSystemMaintenanceNotice(string text)
        {
            if (string.IsNullOrWhiteSpace(text)) return false;
            string compact = ModConfig.Fold(text).Replace(" ", "");
            return compact.Contains("sebaotri")
                || compact.Contains("dangbaotri")
                || compact.Contains("sapbaotri")
                || compact.Contains("hethongbaotri")
                || compact.Contains("hethongsebaotri")
                || compact.Contains("baotridinhky")
                || compact.Contains("baotrisau")
                || compact.Contains("baotritrong")
                || compact.Contains("serverbaotri")
                || compact.Contains("maychubaotri")
                || compact.Contains("maychudangbaotri")
                || compact.Contains("undermaintenance")
                || compact.Contains("servermaintenance");
        }

        public void ReportMaintenanceIfDetected(string text, long nowMs)
        {
            if (!IsSystemMaintenanceNotice(text)) return;
            if (lastMaintReportAtMs != 0L && nowMs - lastMaintReportAtMs < 60_000L)
                return;
            lastMaintReportAtMs = nowMs;
            string clean = text.Replace('\n', ' ').Trim();
            if (clean.Length > 120) clean = clean.Substring(0, 120);
            OnEmitEvent?.Invoke("server_maintenance", clean);
        }

        public void ForceSwitchZone(int targetZoneId, long nowMs)
        {
            if (!GameOps.InGame || GameOps.IsDead) return;
            if ((Trade != null && Trade.IsActive) || Config.IsReceiver || NrbGoalReached || BossRally.Active) return;
            if (targetZoneId < 0 && (MapRouter.Instance.IsBusy || activeShopTask != BagShopTask.None)) return;
            if (targetZoneId >= 0 && targetZoneId != TileMap.zoneID)
            {
                if (GameOps.ChangeZone(targetZoneId))
                {
                    pendingZoneSwitch = false;
                    lastZoneSwitchAtMs = nowMs;
                    SetStatus("ZoneSwitch", $"Đổi khu K{targetZoneId}");
                }
                return;
            }
            bool freshList = lastZoneListMapId == TileMap.mapID && lastZoneListAtMs > 0 && nowMs - lastZoneListAtMs < 15_000L;
            if (!freshList)
            {
                pendingZoneSwitch = true;
                pendingZoneSwitchAtMs = nowMs;
                if (nowMs - lastZoneReqAtMs >= 1800L)
                {
                    lastZoneReqAtMs = nowMs;
                    GameOps.RequestZoneList();
                    SetStatus("ZoneScan", "Quét danh sách khu vắng...");
                }
                return;
            }
            pendingZoneSwitch = false;
            int safe = BossRadar.PickSafeZone(TileMap.mapID, TileMap.zoneID, Config.MaxPlayersZone, Config.AvoidFarmZones, nowMs);
            if (safe < 0)
            {
                // Nếu toàn bộ khu đều có người -> chọn khu ít người nhất (ít hơn khu hiện tại)
                int curPlayers = BossRadar.CountOtherPlayersInMap();
                safe = BossRadar.PickSafeZone(TileMap.mapID, TileMap.zoneID, curPlayers, Config.AvoidFarmZones, nowMs);
            }
            if (safe >= 0)
            {
                if (GameOps.ChangeZone(safe))
                {
                    lastZoneSwitchAtMs = nowMs;
                    lastZoneListMapId = -1;
                    SetStatus("ZoneSwitch", $"Đổi khu vắng K{safe}");
                }
            }
            else if (nowMs - lastZoneReqAtMs >= 8000L)
            {
                lastZoneReqAtMs = nowMs;
                GameOps.RequestZoneList();
            }
        }

        public void Tick(long nowMs)
        {
            if (sessionStartedAtMs == 0) sessionStartedAtMs = nowMs;
            if (ModConfig.Paused || TargetReached)
            {
                if (TargetReached) SetStatus("TargetDone", "Đã đạt mục tiêu");
                return;
            }

            if (!GameOps.InGame)
            {
                ReportPreGameStatus(nowMs);
                return;
            }
            lastReportedLoginEvent = "";

            Char me = GameOps.Me;
            if (me == null) return;

            // Tắt auto gốc của client để không đá với bộ đánh mượt Mod PC
            GameScr.isAutoPlay = false;
            UpSmProShopAndBag.DismissBlockingPopups();
            if (GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == Panel.TYPE_ZONE && !KilisZone.HasPendingEmptyScan && !pendingZoneSwitch)
                manualZonePanelSeenAtMs = nowMs;

            if (Config.CharSpeed > 0 && me.cspeed != Config.CharSpeed)
                me.cspeed = Config.CharSpeed;

            int goldBars = GameOps.CountItemByTemplate(UpSmProConfig.ItemGoldBar);
            if (lastObservedPower > 0 && me.cPower > lastObservedPower && lastAttackMobIds.Count == 0 && lastAttackAtMs > 0 && nowMs - lastAttackAtMs <= 650L)
                lastHitConfirmAtMs = nowMs;
            lastObservedPower = me.cPower;
            Stats.EnsureBaseline(nowMs, me.cPower, me.cTiemNang, me.xu, goldBars);
            Stats.SyncConfirmedHits(AutoTuner.ConfirmedHits);
            Stats.UpdatePacerTelemetry(AutoTuner.AccuracyPct, AutoTuner.LastEffectiveCdMs);

            bool tdltActive = UpSmProCombatHelper.IsTdltActive();
            ModHost.HudPillText = Stats.BuildHudPill(nowMs, tdltActive);

            // Kiểm tra mục tiêu dừng (SM / Vàng / Thời gian treo)
            if (CheckTargetsReached(me, nowMs, out string targetReason))
            {
                TargetReached = true;
                SetStatus("TargetDone", targetReason);
                OnEmitEvent?.Invoke("target_reached", targetReason);
                return;
            }

            // P0: Nhường hoàn toàn nếu đang có Captcha
            if (GameScr.instance != null && GameScr.instance.mobCapcha != null)
            {
                SetStatus("Captcha", "Đang chờ giải Captcha");
                return;
            }

            // P0b: Chết -> ghi nhớ tử vong + hồi sinh về nhà + kích hoạt Goback
            if (GameOps.IsDead)
            {
                AutoTuner.ClearPending();
                if (!wasDead)
                {
                    wasDead = true;
                    Stats.RecordDeath();
                    if (lastAliveMap >= 0 && lastAliveZone >= 0)
                    {
                        bool blacklisted = BossRadar.RecordDeathInZone(lastAliveMap, lastAliveZone, nowMs);
                        if (blacklisted)
                            OnEmitEvent?.Invoke("boss_spotted", $"{lastAliveMap}|{lastAliveZone}|Chết lặp");
                    }
                    if (Config.GobackEnabled)
                        Goback.TriggerHomeRecover("dead");
                }
                SetStatus("Dead", "Hồi sinh về nhà");
                GameOps.ReviveToHome();
                return;
            }
            wasDead = false;

            // P1 Trọng tài cứng: Giao dịch gom Túi NRB / Acc Nhận chờ / Acc Farm xong 2/2
            if (TickTradeOrStandby(me, nowMs))
                return;

            // Ăn đậu sinh tồn tức thì (không cướp lease)
            if (nowMs - lastBeanAtMs >= GameOps.BeanCooldownMs)
            {
                bool needHp = Config.EatBeanHpPct > 0 && GameOps.HpPercent <= Config.EatBeanHpPct;
                bool needMp = Config.EatBeanMpPct > 0 && GameOps.MpPercent <= Config.EatBeanMpPct;
                if ((needHp || needMp) && GameOps.UseBean())
                    lastBeanAtMs = nowMs;
            }

            // P0.5: Namek khẩn cấp (HP <= 45%) — tự buff Trị thương ngay cả khi đang chạy map / né Boss / chờ ổn định khu
            long gameNowMsEarly = mSystem.currentTimeMillis();
            if (Combo.TryEmergencyNamekHeal(me, Config, nowMs, gameNowMsEarly))
            {
                AutoTuner.ClearPendingPreserveConfirmed(lastHitConfirmAtMs);
                if (Combo.LastWasNamekSelfHeal)
                    OnEmitEvent?.Invoke("namek_heal", $"Tự hồi sinh NM (HP {GameOps.HpPercent}% / KI {GameOps.MpPercent}%)");
                SetStatus("SupportSkill", "Tự hồi sinh NM");
                return;
            }

            // Tiện ích thụ động (Nho, Xin đậu bang, Cây đậu, Tiềm năng, Bông tai Porata, Vứt/Dùng item theo ID)
            ShopBag.TickPassiveUtilities(me, Config, lastMapLoadAtMs, nowMs);

            // Nếu đang ở trạng thái Goback về nhà ăn đùi gà (do chết hoặc hết KI)
            int homeMap = UpSmProGoback.HomeMapForGender(me.cgender);
            if (Goback.NeedHomeRecover)
            {
                if (TileMap.mapID != homeMap)
                {
                    SetStatus("GobackHome", $"Về nhà ({Goback.RecoverReason})");
                    MapRouter.Instance.GoTo(homeMap);
                    return;
                }
                if (GameOps.HpPercent < 85 || GameOps.MpPercent < 85)
                {
                    SetStatus("GobackHome", "Ăn Đùi Gà hồi đầy");
                    if (Goback.CanEatHomeChicken(nowMs) && ActionGate.TryPass(ActionChannel.Item))
                    {
                        Goback.MarkChickenEaten(nowMs);
                        Service.gI().pickItem(-1);
                    }
                    return;
                }
                Goback.MarkHomeRecovered();
            }

            // Nếu hết KI và bật Goback khi cạn KI (và hết đậu trong túi) — Namek có #7 tự hồi KI nên không cần về nhà ăn gà nếu HP > 40%
            bool namekSelfMp = UpSmProComboRunner.HasNamekSelfHealLearned(me) && GameOps.HpPercent > 40;
            if (!namekSelfMp
                && UpSmProGoback.ShouldRecoverHomeForLowMp(Config.GobackEnabled, Config.GobackOnLowMp,
                    me.cMP, me.cMPFull, Config.GobackMpAbs, Config.GobackMpPct)
                && !GameOps.HasBeanInBag())
            {
                Goback.RememberFarmPosition(TileMap.mapID, TileMap.zoneID, me.cx, me.cy);
                Goback.TriggerHomeRecover("low_mp");
                SetStatus("GobackHome", "Hết KI -> Về nhà ăn Đùi Gà");
                return;
            }

            // P1.5: Hội đồng diệt Boss cùng map (dồn khu từng acc -> đấm hẹo Boss -> tách khu)
            if (BossRally.Active && BossRally.TryTick(me, Config, Combo, AutoTuner, tdltActive, nowMs, gameNowMsEarly, OnEmitEvent, SetStatus))
                return;

            // P3: Tác vụ Shop / Rương (Mua TĐLT, Mua Thỏi Vàng, Mua Bùa, Cất Rương, Bán Rác)
            if (activeShopTask == BagShopTask.None)
                activeShopTask = ShopBag.DetectPendingTask(me, Config, tdltActive, nowMs);

            if (activeShopTask != BagShopTask.None)
            {
                if (MapRouter.Instance.IsBusy)
                {
                    SetStatus("ShopNav", $"Đang đi: {activeShopTask}");
                    return;
                }
                bool done = ShopBag.StepTask(activeShopTask, me, Config, nowMs, out string st);
                SetStatus("ShopBag", st);
                if (done)
                {
                    activeShopTask = BagShopTask.None;
                    if (Config.GobackEnabled) Goback.TriggerHomeRecover("post_shop");
                    Goback.MarkHomeRecovered(); // Không cần ăn gà, chỉ bật NeedReturnCoords
                }
                return;
            }

            // P4: Điều hướng về Map Farm / Goback
            int targetMap = Goback.ResolveTargetMap(Config);
            if (TileMap.mapID != targetMap)
            {
                SetStatus("NavigateFarm", $"Đi tới Map {targetMap}");
                MapRouter.Instance.GoTo(targetMap);
                return;
            }
            if (MapRouter.Instance.IsBusy) MapRouter.Instance.Cancel();

            lastAliveMap = TileMap.mapID;
            lastAliveZone = TileMap.zoneID;

            // P2: Radar Boss / PK tại map farm (nếu bật Hội đồng diệt Boss thì gọi đồng đội thay vì né khu Boss)
            if ((Config.DodgeBossPk || Config.CoopBossKill) && !TileMap.isOfflineMap())
            {
                if (BossRadar.DetectHostileInCurrentMap(out string hostile, out bool isBoss))
                {
                    if (isBoss && Config.CoopBossKill)
                    {
                        if (nowMs - lastBossReportAtMs >= 8_000L)
                        {
                            lastBossReportAtMs = nowMs;
                            if (Config.DodgeBossPk && bossSpotWaitUntilMs == 0)
                                bossSpotWaitUntilMs = nowMs + 350L;
                            OnEmitEvent?.Invoke("boss_spotted", $"{TileMap.mapID}|{TileMap.zoneID}|{hostile}");
                        }
                        if (Config.DodgeBossPk && nowMs < bossSpotWaitUntilMs) { SetStatus("BossRallyWait", $"⚔️ Gọi hội đồng diệt {hostile}..."); return; }
                    }
                    if (Config.DodgeBossPk)
                    {
                        BossRadar.RecordBossZone(TileMap.mapID, TileMap.zoneID, nowMs);
                        if (nowMs - lastBossReportAtMs >= 10_000L) { lastBossReportAtMs = nowMs; OnEmitEvent?.Invoke("boss_spotted", $"{TileMap.mapID}|{TileMap.zoneID}|{hostile}"); }
                        if (nowMs - lastZoneSwitchAtMs >= 3000L) ForceSwitchZone(-1, nowMs);
                        SetStatus("DodgeBoss", $"Né {hostile} K{TileMap.zoneID}");
                        return;
                    }
                }
                else bossSpotWaitUntilMs = 0;
            }

            // P4b: Chọn khu mục tiêu / né khu đông / né khu Boss (tạm nhường 5s nếu người dùng đang mở bảng Chọn khu)
            int desiredZone = Goback.ResolveTargetZone(Config);
            bool userPickingZone = manualZonePanelSeenAtMs > 0 && nowMs - manualZonePanelSeenAtMs < 5000L;
            if (!TileMap.isOfflineMap() && !userPickingZone)
            {
                if (desiredZone >= 0 && TileMap.zoneID != desiredZone && !BossRadar.IsZoneBlacklisted(TileMap.mapID, desiredZone, nowMs))
                {
                    if (wrongZoneSinceAtMs == 0) wrongZoneSinceAtMs = nowMs;
                    long retryGap = (nowMs - wrongZoneSinceAtMs < 15_000L) ? 2200L : 8000L;
                    if (lastZoneSwitchAtMs == 0 || nowMs - lastZoneSwitchAtMs >= retryGap)
                    {
                        if (GameOps.ChangeZone(desiredZone))
                        {
                            lastZoneSwitchAtMs = nowMs;
                            AutoTuner.ClearPending();
                            SetStatus("ZoneSelect", $"Vào khu K{desiredZone}");
                            return;
                        }
                    }
                    if (nowMs - wrongZoneSinceAtMs < 15_000L)
                    {
                        AutoTuner.ClearPending();
                        SetStatus("ZoneSelect", $"Đợi vào khu K{desiredZone}");
                        return;
                    }
                }
                else
                {
                    wrongZoneSinceAtMs = 0;
                    if (pendingZoneSwitch && desiredZone < 0 && !Config.LockZone)
                    {
                        if (nowMs - pendingZoneSwitchAtMs > 12_000L)
                        {
                            pendingZoneSwitch = false;
                        }
                        else if (lastZoneListMapId == TileMap.mapID && lastZoneListAtMs > 0 && nowMs - lastZoneListAtMs < 15_000L)
                        {
                            AutoTuner.ClearPending();
                            ForceSwitchZone(-1, nowMs);
                            return;
                        }
                    }
                    if (desiredZone < 0 && !Config.LockZone && (lastZoneSwitchAtMs == 0 || nowMs - lastZoneSwitchAtMs >= 5000L))
                    {
                        bool inAvoid = Config.AutoSplitZones && Config.AvoidFarmZones.Contains(TileMap.zoneID);
                        bool inBadZone = BossRadar.IsZoneBlacklisted(TileMap.mapID, TileMap.zoneID, nowMs)
                            || inAvoid
                            || (Config.AvoidCrowded && BossRadar.CountOtherPlayersInMap() >= Config.MaxPlayersZone);
                        if (inBadZone)
                        {
                            AutoTuner.ClearPending();
                            ForceSwitchZone(-1, nowMs);
                            return;
                        }
                    }
                }
            }

            // Lần đầu đặt chân đúng Map + Khu mục tiêu -> chốt mốc đo sạch từ 0 (không lẫn thời gian chạy đường/K0)
            if (!enteredTargetFarm && (desiredZone < 0 || TileMap.zoneID == desiredZone))
            {
                enteredTargetFarm = true;
                AutoTuner.ResetStats();
                Stats.Reset(nowMs, me.cPower, me.cTiemNang, me.xu, goldBars);
            }

            if (!ControlLease.TryAcquire(LeaseName, LeaseTier.Task, 1500, nowMs))
                return;

            // Trở về đúng tọa độ Goback nếu vừa hồi sinh/đi shop xong
            if (Goback.NeedReturnCoords && Goback.TryGetReturnCoords(Config, out int gx, out int gy))
            {
                if (System.Math.Abs(me.cx - gx) > 36 || System.Math.Abs(me.cy - gy) > 48)
                {
                    SetStatus("GobackCoord", $"Về điểm ({gx},{gy})");
                    GameOps.TeleportTo(gx, gy, snapFloor: true, maxHopPx: 108);
                    return;
                }
                Goback.MarkCoordsReached();
            }

            Goback.RememberFarmPosition(TileMap.mapID, TileMap.zoneID, me.cx, me.cy);
            if (Config.KilisAmuletMinutes > 0 && KilisZone.TryStepKilisAmulet(me, Config, lastMapLoadAtMs, nowMs, out string kilisSt))
            { SetStatus("KilisAmulet", kilisSt); return; }

            // P5: Hút đồ rơi thông minh (khi đang dọn cụm quái chỉ nhặt quanh 180px + đồ hiếm; dọn xong hút toàn map TĐLT)
            List<Mob> validMobs = UpSmProCombatHelper.CollectValidMobs(Config);
            Skill refSkill = UpSmProCombatHelper.PickRangeReferenceSkill(me, Config);
            (int refRx, int refRy) = UpSmProCombatHelper.EffectiveSkillRange(refSkill);
            bool hasMobInRange = UpSmProCombatHelper.HasAnyMobInRange(me, validMobs, refRx, refRy);

            bool pickedLoot = false;
            LootStepKind lootRes = Loot.TryStep(me, Config, Stats, tdltActive, hasMobInRange, nowMs, out string rareMsg);
            if (!string.IsNullOrEmpty(rareMsg))
                OnEmitEvent?.Invoke("loot_rare", $"{rareMsg} tại M{TileMap.mapID} K{TileMap.zoneID}");
            if (lootRes == LootStepKind.MovedToItem) { SetStatus("PickLoot", "Áp sát nhặt đồ"); return; }
            if (lootRes == LootStepKind.Picked) { pickedLoot = true; lastLootAtMs = nowMs; }

            // P5b: Chiêu hỗ trợ / buff (gồm cơ chế ẩn Namek tự hồi sinh hồi HP/KI — đợi vào đúng khu & ổn định 1.2s)
            long gameNowMs = mSystem.currentTimeMillis();
            int desiredZoneNow = Goback.ResolveTargetZone(Config);
            bool settlingZone = (lastMapLoadAtMs > 0 && nowMs - lastMapLoadAtMs < 1200L)
                || (desiredZoneNow >= 0 && TileMap.zoneID != desiredZoneNow && lastZoneSwitchAtMs > 0 && nowMs - lastZoneSwitchAtMs < 7500L);
            if (!settlingZone && Combo.TryRunSupportSkill(me, Config, nowMs, gameNowMs))
            {
                AutoTuner.ClearPendingPreserveConfirmed(lastHitConfirmAtMs);
                if (Combo.LastWasNamekSelfHeal)
                    OnEmitEvent?.Invoke("namek_heal", $"Tự hồi sinh NM (HP {GameOps.HpPercent}% / KI {GameOps.MpPercent}%)");
                string supText = Combo.IsChargingTtnl
                    ? "Gồng TTNL"
                    : (Combo.LastWasNamekSelfHeal ? "Tự hồi sinh NM" : "Buff hỗ trợ");
                SetStatus("SupportSkill", supText);
                return;
            }

            // P5c: Tàn sát cả khu mượt chuẩn TeaMobi v250 (Blink 0 hoạt ảnh + đánh ngay cùng tick)
            StepCombat(me, validMobs, refSkill, tdltActive, pickedLoot, nowMs, gameNowMs);
        }

        private void StepCombat(Char me, List<Mob> mobs, Skill refSkill, bool tdltActive, bool pickedLoot, long nowMs, long gameNowMs)
        {
            if (mobs.Count == 0)
            {
                AutoTuner.ClearPendingPreserveConfirmed(lastHitConfirmAtMs);
                sameMobMissCount = 0;
                string waitTxt = "Đợi quái hồi sinh";
                if (Config.SwitchZoneWhenEmpty)
                {
                    if (KilisZone.TryStepEmptyZoneSwitch(me, Config, BossRadar, Goback.ResolveTargetZone(Config), pickedLoot, lastMapLoadAtMs, nowMs, out string ezSt))
                    { SetStatus("EmptyZone", ezSt); return; }
                    if (!string.IsNullOrEmpty(ezSt)) waitTxt = ezSt;
                }
                SetStatus("WaitMob", waitTxt);
                MaybeAntiAfk(me, nowMs);
                return;
            }

            Skill skill = UpSmProCombatHelper.PickAttackSkill(me, Config, gameNowMs, AutoTuner);
            (int rx, int ry) = UpSmProCombatHelper.EffectiveSkillRange(skill ?? refSkill);
            bool tdltBlink = tdltActive && Config.TeleToMobTdlt;
            bool tdltStandStill = Config.TrainMode == "tdlt" && tdltActive && !Config.TeleToMobTdlt;
            int pickRx = tdltBlink ? System.Math.Min(50, System.Math.Max(36, rx - 52)) : rx;
            int pickRy = tdltBlink ? System.Math.Min(50, System.Math.Max(36, ry - 24)) : ry;

            bool ksActive = Config.KsSkipHpPct > 0 && nowMs <= rivalAttackUntilMs && UpSmProCombatHelper.HasOtherRivalUnitInMap(me);
            List<Mob> attackPool = mobs;
            Mob target;
            if (ksActive)
            {
                List<Mob> ksMobs = UpSmProCombatHelper.FilterKsMobs(mobs, Config.KsSkipHpPct);
                if (ksMobs.Count > 0) { attackPool = ksMobs; target = UpSmProCombatHelper.PickBestMobKs(me, ksMobs, pickRx, pickRy); }
                else { target = UpSmProCombatHelper.PickLowestHpMob(me, mobs); }
            }
            else
            {
                target = UpSmProCombatHelper.PickBestMob(me, mobs, pickRx, pickRy, tdltBlink);
            }
            if (target == null) return;

            // Dùng tọa độ gốc server (xFirst, yFirst) thay vì target.x trôi ngẫu nhiên theo RNG client (Mob.cs:1244-1387)
            int anchorX = target.xFirst > 0 ? target.xFirst : target.x;
            int anchorY = target.yFirst > 0 ? target.yFirst : target.y;
            int liveX = target.x > 0 ? target.x : anchorX;
            int liveY = target.y > 0 ? target.y : anchorY;

            bool sameMob = lastTargetMobId == target.mobId;
            if (!sameMob)
                moveMobStuckTicks = 0;
            if (!sameMob || (lastAttackAtMs > 0 && lastHitConfirmAtMs >= lastAttackAtMs))
                sameMobMissCount = 0;
            int adx = System.Math.Abs(me.cx - anchorX);
            int ady = System.Math.Abs(me.cy - anchorY);
            bool forceSnapCenter = tdltBlink && sameMob && sameMobMissCount >= 1
                && (System.Math.Abs(me.cx - liveX) > 24 || System.Math.Abs(me.cy - liveY) > 24);
            if (sameMob && sameMobMissCount >= 4)
            {
                AutoTuner.ClearPendingPreserveConfirmed(lastHitConfirmAtMs);
                sameMobMissCount = 0;
            }

            if (!tdltStandStill)
            {
                if (forceSnapCenter || adx > pickRx || ady > pickRy)
                {
                    bool isFly = UpSmProCombatHelper.IsFlyMob(target);
                    int targetX = forceSnapCenter ? liveX : anchorX;
                    int targetY = forceSnapCenter ? liveY : anchorY;
                    int standX = (tdltBlink || isFly)
                        ? targetX
                        : UpSmProCombatHelper.ComputeClusterStandX(me.cx, anchorX, anchorY, mobs, rx);
                    int dstY = targetY;
                    // Chống kẹt bậc đá/dốc (vd Map 77/81): nếu snapFloor trước đó vẫn cách Y quá tầm -> bỏ snapFloor đứng thẳng ngang quái!
                    bool useSnapFloor = !isFly && moveMobStuckTicks < 2;

                    bool moved = tdltBlink
                        ? GameOps.InstantBlinkTo(standX, dstY, snapFloor: useSnapFloor)
                        : GameOps.TeleportTo(standX, dstY, snapFloor: useSnapFloor, maxHopPx: 108);

                    int checkX = forceSnapCenter ? liveX : anchorX;
                    int checkY = forceSnapCenter ? liveY : anchorY;
                    if (!moved || System.Math.Abs(me.cx - checkX) > rx || System.Math.Abs(me.cy - checkY) > ry)
                    {
                        moveMobStuckTicks++;
                        AutoTuner.ClearPendingPreserveConfirmed(lastHitConfirmAtMs);
                        SetStatus("MoveMob", tdltBlink ? "Blink tàn sát" : "Lướt tới cụm quái");
                        return;
                    }
                    moveMobStuckTicks = 0;
                }
            }

            if (skill == null)
            {
                if (nowMs - lastAttackAtMs >= 1800L)
                    SetStatus("Cooldown", "Hồi chiêu");
                return;
            }

            bool isAuto = string.Equals(Config.AttackPaceMode, "auto", StringComparison.OrdinalIgnoreCase);
            long minGlobalGap = (isAuto || Config.AttackPaceMode == "turbo") ? 180L : 240L;
            long monoNow = MonoNowMs();
            long effCd = AutoTuner.ComputeCooldownMs(skill.template.id, skill.coolDown, Config.AttackPaceMode);
            long prevSkillMono = lastSkillAttackMonoMs.TryGetValue(skill.skillId, out long prevMono) ? prevMono : -1L;
            if (!IsAttackPacedMono(monoNow, lastAttackMonoMs, prevSkillMono, minGlobalGap, effCd))
                return;

            bool soloZone = BossRadar.CountOtherPlayersInMap() == 0;
            bool inWarmup = nowMs - ModHost.LastMapLoadedAt < 2000L;
            long prevConfirmed = AutoTuner.ConfirmedHits;
            long prevMissed = AutoTuner.MissedHits;
            AutoTuner.OnAttackSent(nowMs, lastHitConfirmAtMs, effCd, isAuto, soloZone, inWarmup);
            if (sameMob && lastAttackAtMs > 0)
            {
                if (AutoTuner.ConfirmedHits > prevConfirmed)
                    sameMobMissCount = 0;
                else if (AutoTuner.MissedHits > prevMissed)
                    sameMobMissCount++;
            }
            else
            {
                sameMobMissCount = 0;
            }
            if (UpSmProCombatHelper.FireFastAttack(me, skill, target, attackPool, tdltStandStill, Config.FastAttackNoAnim, gameNowMs, lastAttackMobIds))
            {
                moveMobStuckTicks = 0;
                foreach (int mid in lastAttackMobIds)
                    recentAttackedMobs[mid] = nowMs;
                if (recentAttackedMobs.Count > 32)
                    PruneRecentAttackedMobs(nowMs);
                lastTargetMobId = target.mobId;
                lastAttackAtMs = nowMs;
                lastAttackMonoMs = monoNow;
                lastSkillAttackMonoMs[skill.skillId] = monoNow;
                Stats.SyncConfirmedHits(AutoTuner.ConfirmedHits);
                string modeTag = tdltBlink ? "TĐLT Tàn sát" : (tdltActive ? "TĐLT Đứng im" : "Up Chay");
                string ksTag = ksActive ? $" · KS<{Config.KsSkipHpPct}%" : "";
                SetStatus("TrainCombat", $"{modeTag}{ksTag} · {skill.template?.name ?? "Đánh"} ({effCd}ms)");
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

        private void SetStatus(string fsm, string text)
        {
            FsmState = fsm;
            StatusText = text;
            ModHost.HudStatus = text;
        }
    }
}
