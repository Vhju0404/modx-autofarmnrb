using System;
using System.Collections.Generic;
using System.Text.Json;
using ModKit;

namespace Mod.UpSmPro
{
    /// <summary>
    /// Bộ tự kiểm tra logic thuần (T1/DST) cho Auto Up SM & Vàng Pro chạy qua NroClient250.exe --selftest.
    /// </summary>
    public static class UpSmProSelfTest
    {
        public static void Run(Action<string, bool> check)
        {
            // 1. Pacing safe_pc vs turbo vs auto khớp chuẩn Mod PC v2.0.6 & UpSM Pro v2.6.4 (sàn >= 415ms)
            long safePunch = UpSmProCombatHelper.ComputeSkillCooldownMs(0, 300, "safe_pc");
            long safeLong = UpSmProCombatHelper.ComputeSkillCooldownMs(1, 1000, "safe_pc");
            long safeHeal = UpSmProCombatHelper.ComputeSkillCooldownMs(7, 5000, "safe_pc");
            long turboPunch = UpSmProCombatHelper.ComputeSkillCooldownMs(0, 300, "turbo");
            check("UpSmPro pacing safe_pc & turbo giu san server >= 415ms (+500ms slow skill)",
                safePunch == 415 && safeLong == 1200 && safeHeal == 5500 && turboPunch == 415);

            // 1b. Balanced AIMD Auto-Tuner v2.6.4 (san dong 415..560ms, corpse shot, zero-hit breaker, clamp qua doi khu)
            var tuner = new UpSmProAutoTuner();
            long tNow = 5000;
            for (int i = 0; i < 9; i++)
            {
                long eff = tuner.ComputeCooldownMs(0, 600, "auto");
                tuner.OnAttackSent(tNow, tNow - 10, eff, true, true, false);
                tNow += eff;
            }
            long expectedTight = UpSmProAutoTuner.InitialExtraMarginMs - 4L;
            bool tightened = tuner.ConfirmedHits == 8 && tuner.ExtraMarginMs == expectedTight
                && tuner.ComputeCooldownMs(0, 600, "auto") == 600L + expectedTight
                && tuner.ComputeCooldownMs(17, 330, "auto") == UpSmProAutoTuner.InitialServerFloorMs
                && System.Math.Abs(tuner.AccuracyPct - 100.0) < 0.1;
            tuner.OnAttackSent(tNow, 0, 600L + expectedTight, true, true, false, prevTargetsDead: true); // xac quai khong phat!
            bool corpseSafe = tuner.CorpseShots == 1 && tuner.MissedHits == 0 && tuner.ExtraMarginMs == expectedTight;
            tNow += 600L + expectedTight;
            tuner.OnAttackSent(tNow, 0, 600L + expectedTight, true, false, false); // 1 phat miss don le chua phat
            bool crowdedSafe = tuner.ExtraMarginMs == expectedTight;
            tNow += 600L + expectedTight;
            tuner.OnAttackSent(tNow, 0, 600L + expectedTight, true, false, false); // truot phat thu 2 lien tiep -> noi +8ms
            bool backedOff = tuner.MissedHits == 2 && tuner.ExtraMarginMs == expectedTight + 8L;
            long learned = tuner.ExtraMarginMs;
            tuner.OnZoneChange();
            bool zoneKept = tuner.ExtraMarginMs == learned;
            tuner.ExtraMarginMs = 120;
            tuner.OnZoneChange();
            bool zoneClamped = tuner.ExtraMarginMs == 56;
            tuner.ExtraMarginMs = UpSmProAutoTuner.MinExtraMarginMs;
            bool clamped = tuner.ComputeCooldownMs(0, 300, "auto") == UpSmProAutoTuner.InitialServerFloorMs && tuner.ComputeCooldownMs(7, 5000, "auto") == 5500;
            tuner.OnZeroHitBreaker(tNow + 500);
            bool breakerOk = tuner.DynamicFloorMs == UpSmProAutoTuner.InitialServerFloorMs + 20L;
            check("UpSmProAutoTuner v2.6.4 AIMD (san dong >=415ms, corpse shot, zero-hit breaker, clamp qua doi khu)",
                tightened && corpseSafe && crowdedSafe && backedOff && zoneKept && zoneClamped && clamped && breakerOk);

            // 2. Stats & ETA calculator
            var stats = new UpSmProStats();
            stats.Reset(1000, 100_000_000L, 10_000_000L, 50_000_000L, 1);
            stats.EnsureBaseline(3_601_000, 200_000_000L, 110_000_000L, 150_000_000L, 2); // +1h: +100M SM, +100M xu + 1 TV (+500M) = +600M vàng
            for (int i = 0; i < 120; i++) stats.RecordHit();
            var snap = stats.Compute(3_601_000, 400_000_000L, 750_000_000L);
            check("UpSmPro Stats +SM/h +Vang/h (gom Thoi Vang) va ETA chinh xac",
                snap.GainedPower == 100_000_000L
                && System.Math.Abs(snap.PowerPerHour - 100_000_000.0) < 1000.0
                && snap.GainedGold == 600_000_000L
                && snap.EtaPowerSec == 7200
                && System.Math.Abs(snap.HitsPerMin - 2.0) < 0.05);

            // 3. Goback low-MP trigger & explicit coordinate override
            var cfg = new UpSmProConfig { FarmMapId = 29, GobackEnabled = true, GobackOnLowMp = true, GobackMpAbs = 10, GobackMpPct = 5 };
            var gb = new UpSmProGoback();
            gb.CaptureExplicit(cfg, 92, 6, 540, 336);
            bool hasCoords = gb.TryGetReturnCoords(cfg, out int gx, out int gy);
            bool lowMpAbs = UpSmProGoback.ShouldRecoverHomeForLowMp(true, true, 8, 10000, 10, 5);
            bool lowMpPct = UpSmProGoback.ShouldRecoverHomeForLowMp(true, true, 400, 10000, 10, 5);
            bool okMp = !UpSmProGoback.ShouldRecoverHomeForLowMp(true, true, 5000, 10000, 10, 5);
            check("UpSmPro Goback luu toa do va nguong het KI chuan Mod PC",
                gb.ResolveTargetMap(cfg) == 92 && gb.ResolveTargetZone(cfg) == 6
                && hasCoords && gx == 540 && gy == 336 && lowMpAbs && lowMpPct && okMp);

            // 4. BossRadar blacklist + death memory (>=2 lan trong 5p)
            var radar = new UpSmProBossRadar();
            bool d1 = radar.RecordDeathInZone(29, 4, 10_000);
            bool d2 = radar.RecordDeathInZone(29, 4, 60_000);
            bool blocked = radar.IsZoneBlacklisted(29, 4, 120_000);
            bool expired = !radar.IsZoneBlacklisted(29, 4, 700_000);
            check("UpSmPro BossRadar nho khu chet lap >=2/5p va tu mo khoa sau 10p",
                !d1 && d2 && blocked && expired);

            // 5. AutoUpPotential batching (balanced / sd_first / custom)
            var pBal = UpSmProShopAndBag.DecideNextPotentialUpgrade("balanced", 80_000_000L, 1000, 50000, 2000, 0, 0, 0);
            var pSd = UpSmProShopAndBag.DecideNextPotentialUpgrade("sd_first", 5_000_000L, 50000, 50000, 2000, 0, 0, 0);
            var pCustDone = UpSmProShopAndBag.DecideNextPotentialUpgrade("custom", 5_000_000L, 200000, 200000, 10000, 100000, 100000, 5000);
            check("UpSmPro AutoUpPotential chia lo 100/10/1 dung chien luoc",
                pBal.HasValue && pBal.Value.statType == 0 && pBal.Value.batch == 100
                && pSd.HasValue && pSd.Value.statType == 2 && pSd.Value.batch == 10
                && !pCustDone.HasValue);

            // 6. Session signature khớp SHA256("modx_upsmpro_v250:" + accId)[:8] hex
            string sig = UpSmProBridge.ComputeSessionSig("acc_demo");
            check("UpSmProBridge ComputeSessionSig 16-hex on dinh",
                sig.Length == 16 && sig == UpSmProBridge.ComputeSessionSig("acc_demo") && sig != UpSmProBridge.ComputeSessionSig("acc_other"));

            // 7. Config JSON parse NativeAOT-safe + account override + mob_kind_filter
            var parsedCfg = new UpSmProConfig();
            using (var doc = JsonDocument.Parse("{\"farm_map_id\":105,\"goback_enabled\":true,\"goback_map_id\":105,\"goback_zone_id\":3,\"goback_use_coords\":true,\"goback_x\":420,\"goback_y\":312,\"settings\":{\"train_mode\":\"chay\",\"attack_pace_mode\":\"turbo\",\"mob_kind_filter\":\"fly\",\"tele_to_mob_tdlt\":true,\"attack_skill_ids\":[0,1,24],\"skip_super_mob\":true}}"))
            {
                parsedCfg.ApplyWrapper(doc.RootElement);
            }
            check("UpSmProConfig doc JSON profile + ghi de tung acc + mob_kind_filter",
                parsedCfg.FarmMapId == 105 && parsedCfg.TrainMode == "chay" && parsedCfg.AttackPaceMode == "turbo"
                && parsedCfg.MobKindFilter == "fly" && parsedCfg.TeleToMobTdlt
                && parsedCfg.AttackSkillIds.Contains(24) && parsedCfg.GobackX == 420 && parsedCfg.GobackZoneId == 3);

            // 7b. Lọc quái bay (TYPE_BAY=4, TYPE_BAY_DAU=5) vs quái đất (0..3) & tầm skill chuẩn
            bool flyMatch = UpSmProCombatHelper.IsFlyMobType(Mob.TYPE_BAY)
                && UpSmProCombatHelper.IsFlyMobType(Mob.TYPE_BAY_DAU)
                && !UpSmProCombatHelper.IsFlyMobType(Mob.TYPE_DI)
                && UpSmProCombatHelper.MatchesMobKind(Mob.TYPE_BAY, "fly")
                && !UpSmProCombatHelper.MatchesMobKind(Mob.TYPE_DI, "fly")
                && UpSmProCombatHelper.MatchesMobKind(Mob.TYPE_DI, "ground")
                && !UpSmProCombatHelper.MatchesMobKind(Mob.TYPE_BAY, "ground")
                && UpSmProCombatHelper.MatchesMobKind(Mob.TYPE_BAY, "all")
                && UpSmProCombatHelper.MatchesMobKind(Mob.TYPE_DI, "all");
            check("UpSmPro loc quai bay (4/5) vs quai dat (0..3) va tan sat ca 2", flyMatch);

            // 7c. Cơ chế ẩn Namek (gender == 1) tự buff Trị thương hồi HP/KI <= 80% + khẩn cấp <= 45% + bảo toàn goback_use_coords
            bool nmHealOk = !UpSmProComboRunner.ShouldNamekSelfHeal(0, 50, 100, 50, 100)
                && !UpSmProComboRunner.ShouldNamekSelfHeal(2, 50, 100, 50, 100)
                && !UpSmProComboRunner.ShouldNamekSelfHeal(1, 0, 100, 50, 100)
                && !UpSmProComboRunner.ShouldNamekSelfHeal(1, 90, 100, 90, 100)
                && UpSmProComboRunner.ShouldNamekSelfHeal(1, 80, 100, 95, 100)
                && UpSmProComboRunner.ShouldNamekSelfHeal(1, 95, 100, 75, 100)
                && UpSmProComboRunner.ShouldNamekEmergencyHeal(1, 45, 100)
                && !UpSmProComboRunner.ShouldNamekEmergencyHeal(1, 46, 100);
            var gbPreserveCfg = new UpSmProConfig();
            using (var doc2 = JsonDocument.Parse("{\"farm_map_id\":-1,\"goback_map_id\":-1,\"goback_use_coords\":false,\"goback_x\":-1,\"settings\":{\"goback_use_coords\":true}}"))
            {
                gbPreserveCfg.ApplyWrapper(doc2.RootElement);
            }
            check("UpSmPro co che an Namek <=80%/khan<=45% va bao toan goback_use_coords", nmHealOk && gbPreserveCfg.GobackUseCoords);

            // 7d. Xoay đa skill C# không nghẽn CD chiêu dài, clear pending không tạo miss ảo, xác nhận sớm Trị thương
            bool multiSkillOk = UpSmProEngine.IsAttackPacedMono(200, 0, -1, 180, 1064) // chiêu dài (Kamejoko/Antomic) xả ngay sau 200ms khi chưa dùng
                && !UpSmProEngine.IsAttackPacedMono(150, 0, -1, 180, 1064)            // vẫn giữ gap toàn cục 180ms
                && !UpSmProEngine.IsAttackPacedMono(900, 400, 200, 180, 1064)         // chặn chiêu dài khi chưa đủ effCd của chính nó
                && UpSmProEngine.IsAttackPacedMono(1264, 900, 200, 180, 1064);        // đủ effCd của chính nó -> xả
            var t2 = new UpSmProAutoTuner();
            t2.OnAttackSent(1000, 0, 400, true, true, false);
            t2.ClearPendingPreserveConfirmed(1050);
            long beforeMiss = t2.MissedHits;
            t2.OnAttackSent(1500, 1050, 400, true, true, false);
            bool noFalseMiss = t2.ConfirmedHits == 1 && t2.MissedHits == beforeMiss;
            bool healVerifyOk = UpSmProComboRunner.EvaluateHealVerify(1_000_000, 1_000_000, 950_000, 1_000_000, 980_000, 750_000, 10_080, 11_800) == 1
                && UpSmProComboRunner.EvaluateHealVerify(980_000, 1_000_000, 750_000, 1_000_000, 980_000, 750_000, 10_500, 11_800) == 0
                && UpSmProComboRunner.EvaluateHealVerify(980_000, 1_000_000, 750_000, 1_000_000, 980_000, 750_000, 11_800, 11_800) == -1;
            check("UpSmPro da-skill mono, khong miss ao sau clear pending, va xac nhan som NM #7",
                multiSkillOk && noFalseMiss && healVerifyOk);

            // 8. EcoRender MapOnly -> Blackout -> Full restore & 120x90 clamp check
            EcoRender.Apply(EcoMode.MapOnly);
            bool isMapOnly = EcoRender.IsMapOnly && !EcoRender.DrawMapArt;
            EcoRender.Apply(EcoMode.Blackout);
            EcoRender.Apply(EcoMode.Full);
            bool restoredFull = EcoRender.Mode == EcoMode.Full && EcoRender.DrawMapArt && EcoRender.AllowAudio;
            check("EcoRender chuyen vong MapOnly -> Blackout -> Full khoi phuc sach", isMapOnly && restoredFull);

            // 9. Porata (454/921/1884), khoa an toan vut item, auto use item config & HandleItemRequest gate
            var v252Cfg = new UpSmProConfig();
            using (var doc3 = JsonDocument.Parse("{\"settings\":{\"auto_fusion_porata\":true,\"auto_drop_items\":true,\"drop_item_ids\":[225,190],\"auto_use_items\":true,\"use_item_ids\":[381,382],\"use_item_interval_sec\":300}}"))
            {
                v252Cfg.ApplyWrapper(doc3.RootElement);
            }
            bool porataOk = UpSmProShopAndBag.IsPorataId(454) && UpSmProShopAndBag.IsPorataId(921)
                && UpSmProShopAndBag.IsPorataId(1884) && !UpSmProShopAndBag.IsPorataId(381);
            bool dropGuardOk = UpSmProShopAndBag.IsProtectedDropItem(454, 27)
                && UpSmProShopAndBag.IsProtectedDropItem(457, 27)
                && UpSmProShopAndBag.IsProtectedDropItem(521, 27)
                && UpSmProShopAndBag.IsProtectedDropItem(194, 27)
                && UpSmProShopAndBag.IsProtectedDropItem(13, 6)
                && !UpSmProShopAndBag.IsProtectedDropItem(225, 27);
            var sbGate = new UpSmProShopAndBag();
            bool manualSafe = !sbGate.HandleItemRequest(1, 1, 2, v252Cfg, 1000L);
            bool maintStrict = UpSmProEngine.IsSystemMaintenanceNotice("Server sẽ bảo trì sau 5 phút")
                && UpSmProEngine.IsSystemMaintenanceNotice("Hệ thống đang bảo trì định kỳ")
                && !UpSmProEngine.IsSystemMaintenanceNotice("mấy giờ bảo trì vậy ae");
            check("UpSmPro v2.5.2 Porata, khoa vut do hiem, auto use item, gate cmd=-43 va loc bao tri chat",
                v252Cfg.AutoFusionPorata && v252Cfg.AutoDropItems && v252Cfg.DropItemIds.Contains(225)
                && v252Cfg.AutoUseItems && v252Cfg.UseItemIds.Count == 2 && v252Cfg.UseItemIntervalSec == 300
                && porataOk && dropGuardOk && manualSafe && maintStrict);

            // 10. KS vàng theo % HP: strict <, ưu tiên 100% trước 55%, bỏ qua mình/đệ mình/Boss, nhận đối thủ + đệ đối thủ, anti-idle fallback
            var ksCfg = new UpSmProConfig();
            using (var doc4 = JsonDocument.Parse("{\"settings\":{\"ks_skip_hp_pct\":50}}"))
                ksCfg.ApplyWrapper(doc4.RootElement);
            bool ksThreshOk = UpSmProCombatHelper.IsMobAboveKsThreshold(1000, 1000, 50)
                && UpSmProCombatHelper.IsMobAboveKsThreshold(500, 1000, 50)    // == 50% vẫn đánh tiếp!
                && !UpSmProCombatHelper.IsMobAboveKsThreshold(499, 1000, 50)   // < 50% bỏ qua
                && UpSmProCombatHelper.IsMobAboveKsThreshold(1, 1000, 0);      // 0 = tắt
            bool rivalOk = !UpSmProCombatHelper.IsRivalAttacker(123, 123, 0)
                && !UpSmProCombatHelper.IsRivalAttacker(-123, 123, 0)          // đệ mình
                && !UpSmProCombatHelper.IsRivalAttacker(999, 123, 5)           // Boss
                && UpSmProCombatHelper.IsRivalAttacker(456, 123, 0)            // đối thủ
                && UpSmProCombatHelper.IsRivalAttacker(-456, 123, 0);          // đệ đối thủ
            var fakeMe = new Char { cx = 100, cy = 360, charID = 123 };
            var mLow = new Mob { mobId = 1, hp = 400, maxHp = 1000, x = 110, y = 360, xFirst = 110, yFirst = 360 };
            var mHalf = new Mob { mobId = 2, hp = 520, maxHp = 1000, x = 115, y = 360, xFirst = 115, yFirst = 360 };
            var mFresh = new Mob { mobId = 3, hp = 1000, maxHp = 1000, x = 130, y = 360, xFirst = 130, yFirst = 360 };
            var allM = new List<Mob> { mLow, mHalf, mFresh };
            var ksPool = UpSmProCombatHelper.FilterKsMobs(allM, 50);
            Mob ksPick = UpSmProCombatHelper.PickBestMobKs(fakeMe, ksPool, 100, 100);
            Mob fallbackPick = UpSmProCombatHelper.PickLowestHpMob(fakeMe, new List<Mob> { mLow, new Mob { mobId = 4, hp = 200, maxHp = 1000, x = 200, y = 360, xFirst = 200, yFirst = 360 } });
            bool benignBossOk = UpSmProBossRadar.IsBenignTypePk5("Ăn trộm 13", 500_000)
                && UpSmProBossRadar.IsBenignTypePk5("Xinbato", 500_000)
                && UpSmProBossRadar.IsBenignTypePk5("Xin ba tô", 500_000)
                && UpSmProBossRadar.IsBenignTypePk5("Ở dơ 2", 500_000)
                && UpSmProBossRadar.IsBenignTypePk5("Event NPC", 500)
                && !UpSmProBossRadar.IsBenignTypePk5("Fide đại ca", 5_000_000)
                && !UpSmProBossRadar.IsBenignTypePk5("Kuku", 1_000_000);
            check("UpSmPro KS vang %HP (strict <, uu tien 100% truoc 52%, loc doi thu/de, fallback het quai) + bo qua An Trom",
                ksCfg.KsSkipHpPct == 50 && ksThreshOk && rivalOk && benignBossOk
                && ksPool.Count == 2 && ksPick?.mobId == 3 && fallbackPick?.mobId == 4);

            // 11. Kilis (Map 181 Osin 10/60/530p) + Doi khu khi het quai (uu tien 0 nguoi -> it nhat, cooldown 10s) + TDLT 521/1523/1524
            var kCfg = new UpSmProConfig();
            using (var doc5 = JsonDocument.Parse("{\"settings\":{\"switch_zone_when_empty\":true,\"kilis_amulet_minutes\":60}}"))
                kCfg.ApplyWrapper(doc5.RootElement);
            var kBad = new UpSmProConfig();
            using (var doc6 = JsonDocument.Parse("{\"settings\":{\"kilis_amulet_minutes\":99}}"))
                kBad.ApplyWrapper(doc6.RootElement);
            var (mOpenIdx, mOpenTier) = UpSmProKilisZone.MatchKilisMenuIndex(new[] { "Về nhà", "Bùa hỗ trợ", "Từ chối" }, 10);
            var (mTier10, isT10) = UpSmProKilisZone.MatchKilisMenuIndex(new[] { "Đồng ý 5 ngọc 10 phút", "Đồng ý 28 ngọc 60 phút", "Đồng ý 250 ngọc 530 phút", "Từ chối" }, 10);
            var (mTier60, isT60) = UpSmProKilisZone.MatchKilisMenuIndex(new[] { "Đồng ý 5 ngọc 10 phút", "Đồng ý 28 ngọc 60 phút", "Đồng ý 250 ngọc 530 phút", "Từ chối" }, 60);
            var (mTier530, isT530) = UpSmProKilisZone.MatchKilisMenuIndex(new[] { "Đồng ý 5 ngọc 10 phút", "Đồng ý 28 ngọc 60 phút", "Đồng ý 250 ngọc 530 phút", "Từ chối" }, 530);
            int[] zIds = { 0, 1, 2, 3, 4 };
            int[] zPl0 = { 2, 0, 1, 0, 3 };
            int[] zMax = { 15, 15, 15, 15, 15 };
            int pick0 = UpSmProKilisZone.PickEmptyHopZone(zIds, zPl0, zMax, 0, z => z == 1, new HashSet<int>(), 3, 7);
            int[] zPlBusy = { 2, 4, 1, 3, 15 };
            int pickLeast = UpSmProKilisZone.PickEmptyHopZone(zIds, zPlBusy, zMax, 0, null, new HashSet<int>(), 3, 0);
            bool cdParseOk = UpSmProKilisZone.ParseZoneCooldownSec("Bạn chỉ có thể đổi khu vực sau 8 giây nữa") == 8
                && UpSmProKilisZone.ParseZoneCooldownSec("Chào mừng tới sa mạc") == 0
                && UpSmProKilisZone.IsNotEnoughGemsMessage("Bạn không đủ ngọc để thực hiện");
            bool tdltIdOk = UpSmProShopAndBag.IsTdltItemId(521) && UpSmProShopAndBag.IsTdltItemId(1523) && UpSmProShopAndBag.IsTdltItemId(1524)
                && UpSmProShopAndBag.IsProtectedDropItem(1523, 27) && UpSmProShopAndBag.IsProtectedDropItem(1524, 27)
                && UpSmProKilisZone.RequiredGemsForKilis(10) == 5 && UpSmProKilisZone.RequiredGemsForKilis(60) == 28 && UpSmProKilisZone.RequiredGemsForKilis(530) == 250;
            var shopMe = new Char
            {
                arrItemShop = new[]
                {
                    new[]
                    {
                        new Item { template = new ItemTemplate(521, 27, 3, "TDLT", "", 0, 0, 0, 0, false), buyGold = 1 },
                        new Item { template = new ItemTemplate(457, 27, 3, "TV", "", 0, 0, 0, 0, false), buyCoin = 500_000_000 },
                        new Item { template = new ItemTemplate(999, 27, 3, "Spec", "", 0, 0, 0, 0, false), isBuySpec = true, buySpec = 10 },
                    }
                }
            };
            bool buyTypeOk = UpSmProShopAndBag.ResolveShopBuyType(shopMe, 521, 1) == 1
                && UpSmProShopAndBag.ResolveShopBuyType(shopMe, 457, 0) == 0
                && UpSmProShopAndBag.ResolveShopBuyType(shopMe, 999, 1) == 3
                && UpSmProShopAndBag.ResolveShopBuyType(null, 521, 1) == 1
                && UpSmProShopAndBag.ResolveShopBuyType(null, 457, 0) == 0;
            string[] bhmRoot = { "Thưởng Bùa 1h ngẫu nhiên", "Kiểm tra Giao dịch 1 ngọc", "Sách Tuyệt Kỹ", "Cửa hàng Bùa", "Nâng cấp Vật phẩm" };
            string[] bhmDur = { "Bùa Dùng 1 giờ", "Bùa Dùng 8 giờ", "Bùa Dùng 1 tháng", "Đóng" };
            bool bhmMenuOk = UpSmProShopAndBag.FindCharmMenuIndex(bhmRoot, "1h") == 3
                && UpSmProShopAndBag.FindCharmMenuIndex(bhmDur, "1h") == 0
                && UpSmProShopAndBag.FindCharmMenuIndex(bhmDur, "8h") == 1
                && UpSmProShopAndBag.FindCharmMenuIndex(bhmDur, "1m") == 2
                && UpSmProKilisZone.IsShopBlockedMessage("Chức năng bảo vệ đã được bật")
                && UpSmProKilisZone.ParseZoneCooldownSec("Vui lòng chờ 7 giây nữa", true) == 7;
            check("UpSmPro Kilis (Osin 10/60/530p) + Doi khu het quai (Mod PC) + TDLT 521/1523/1524 + BHM menu/bao ve + buyType(0/1/3)",
                kCfg.SwitchZoneWhenEmpty && kCfg.KilisAmuletMinutes == 60 && kBad.KilisAmuletMinutes == 0
                && mOpenIdx == 1 && !mOpenTier && mTier10 == 0 && isT10 && mTier60 == 1 && isT60 && mTier530 == 2 && isT530
                && pick0 == 3 && pickLeast == 2 && cdParseOk && tdltIdOk && buyTypeOk && bhmMenuOk);

            // 12. NR Bang & Auto Gom Tui: nhan dien ten template, khoa bao ve, opt 30, CharID lock, reset DoneStopAtMs
            bool nrbNameOk = NrbInventory.IsNrbPouchTemplateName("Túi ngọc rồng băng")
                && NrbInventory.IsNrbPouchTemplateName("Túi Ngọc Rồng Sao Băng")
                && !NrbInventory.IsNrbPouchTemplateName("Túi mù Halloween")
                && NrbInventory.IsNrbProtectedId(1958, new[] { 1958 })
                && NrbInventory.IsNrbProtectedId(925, new[] { 1958 })
                && NrbInventory.IsNrbProtectedId(931, new[] { 1958 })
                && !NrbInventory.IsNrbProtectedId(220, new[] { 1958 });
            var nrbCfg = new UpSmProConfig();
            using (var doc7 = JsonDocument.Parse("{\"role\":\"receiver\",\"settings\":{\"nrb_pouch_item_ids\":[1958,2205],\"auto_detect_nrb_pouch\":true,\"nrb_min_free_bag_slots\":3,\"meet_map_id\":84}}"))
                nrbCfg.ApplyWrapper(doc7.RootElement);
            var nrbTrade = new NrbTradeEngine(null);
            nrbTrade.Assign(new NrbTradeAssignment { SessionId = "s_bad", PartnerCharId = 0, TargetItemIds = new List<int> { 1958 } }, nrbCfg);
            bool rejectZeroChar = !nrbTrade.IsActive;
            nrbTrade.Assign(new NrbTradeAssignment { SessionId = "s_ok", Role = "receiver", PartnerCharId = 777001, TargetItemIds = new List<int> { 1958 } }, nrbCfg);
            bool charLockOk = nrbTrade.IsActive && nrbTrade.ShouldAcceptIncomingTrade(777001) && !nrbTrade.ShouldAcceptIncomingTrade(777002) && !nrbTrade.ShouldAcceptIncomingTrade(0);
            bool offerOk = NrbTradeEngine.VerifyOfferMultiPure(new[] { 1958 }, new[] { (1958, 1) }, out int oQty, out _) && oQty == 1
                && !NrbTradeEngine.VerifyOfferMultiPure(new[] { 1958 }, new[] { (999, 1) }, out _, out _);
            var nrbEng = new UpSmProEngine();
            nrbEng.AttachBridge(null);
            nrbEng.HandlePostTradeAction("done_stop", "xong", 1000L);
            bool doneArmed = nrbEng.ShouldDoneStop(1800L);
            nrbEng.HandleTradeAssign(new NrbTradeAssignment { SessionId = "s_next", Role = "giver", PartnerCharId = 888001, TargetItemIds = new List<int> { 1958 } });
            bool doneCleared = !nrbEng.ShouldDoneStop(2500L) && nrbEng.Trade.IsActive;
            bool proxyDecodeOk = ModProxy.TryParse("http://u1-session-99:p%40ss%2B1%21@lite.flashproxy.io:9696", out bool pS5, out string pH, out int pPt, out string pU, out string pPw)
                && !pS5 && pH == "lite.flashproxy.io" && pPt == 9696 && pU == "u1-session-99" && pPw == "p@ss+1!";
            check("AutoFarmNRB nhan dien Tui NRB, khoa bao ve, khoa cung CharID, xac thuc GD, FlashProxy decode va xoa DoneStopAtMs",
                nrbNameOk && nrbCfg.IsReceiver && nrbCfg.NrbPouchItemIds.Count == 2 && nrbCfg.NrbMinFreeBagSlots == 3 && nrbCfg.MeetMapId == 84
                && rejectZeroChar && charLockOk && offerOk && doneArmed && doneCleared && proxyDecodeOk);

            // 13. Rare Loot 2-tick + dedupe loot_rare + Hoi dong diet Boss (coop_boss_kill, loc Boss vs An trom, xac nhan boss_cleared 3.5s)
            var coopCfg = new UpSmProConfig();
            using (var doc8 = JsonDocument.Parse("{\"settings\":{\"coop_boss_kill\":true}}"))
                coopCfg.ApplyWrapper(doc8.RootElement);
            var loot = new UpSmProLootPicker();
            bool lootRareMoves = UpSmProLootPicker.DecideActionForItem(200, 0, true, true, 0) == LootStepKind.MovedToItem
                && UpSmProLootPicker.DecideActionForItem(30, 12, true, true, 0) == LootStepKind.Picked
                && UpSmProLootPicker.DecideActionForItem(200, 0, false, true, 0) == LootStepKind.Picked
                && UpSmProLootPicker.DecideActionForItem(200, 0, false, true, 1) == LootStepKind.Picked;
            loot.RecordPickAttempt(77, true, "Ngọc rồng băng 7 sao", 1000L);
            bool notYetConfirmed = !loot.TryConfirmPendingRare(true, 1200L, out _);
            bool confirmedOnce = loot.TryConfirmPendingRare(false, 1300L, out string rareOkName) && rareOkName == "Ngọc rồng băng 7 sao";
            loot.RecordPickAttempt(77, true, "Ngọc rồng băng 7 sao", 1400L);
            bool noDupRare = !loot.TryConfirmPendingRare(false, 1500L, out _);
            for (int k = 0; k < 4; k++) loot.RecordPickAttempt(88, false, "Vàng", 2000L + k * 400L);
            bool blacklistedItem = loot.IsBlacklisted(88, 3500L) && !loot.IsBlacklisted(88, 20_000L);

            var meBossTest = new Char { charID = 10 };
            var realBoss = new Char { charID = 501, cName = "Kuku", cTypePk = 5, cHP = 500_000, cHPFull = 1_000_000 };
            var benignNpc = new Char { charID = 502, cName = "Ăn trộm 2", cTypePk = 5, cHP = 5000, cHPFull = 5000 };
            var pkPlayer = new Char { charID = 503, cName = "PKer", cTypePk = 3, cHP = 500_000, cHPFull = 500_000 };
            bool bossFilterOk = UpSmProBossRadar.IsHostileBossChar(realBoss, meBossTest)
                && !UpSmProBossRadar.IsHostileBossChar(benignNpc, meBossTest)
                && !UpSmProBossRadar.IsHostileBossChar(pkPlayer, meBossTest);
            long noBossSince = 0, lastClr = 0;
            bool clrEarly = !UpSmProBossRally.EvaluateBossCleared(true, false, 1000L, ref noBossSince, ref lastClr, 3000L); // < 2.5s grace
            bool clrStart = !UpSmProBossRally.EvaluateBossCleared(true, false, 1000L, ref noBossSince, ref lastClr, 3600L); // arms timer
            bool clrWait = !UpSmProBossRally.EvaluateBossCleared(true, false, 1000L, ref noBossSince, ref lastClr, 6500L);  // < 3.5s
            bool clrFire = UpSmProBossRally.EvaluateBossCleared(true, false, 1000L, ref noBossSince, ref lastClr, 7200L);   // >= 3.5s -> fires!
            bool clrCd = !UpSmProBossRally.EvaluateBossCleared(true, false, 1000L, ref noBossSince, ref lastClr, 9000L);    // 4s cooldown
            var bagItemsArr = new[]
            {
                new Item { template = new ItemTemplate(225, 15, 3, "Mảnh đá vụn", "", 0, 0, 0, 0, true), quantity = 5 },
                null,
                new Item { template = new ItemTemplate(225, 15, 3, "Mảnh đá vụn", "", 0, 0, 0, 0, true), quantity = 7 },
                new Item { template = new ItemTemplate(1958, 27, 3, "Túi ngọc rồng băng", "", 0, 0, 0, 0, false), quantity = 1 },
            };
            var bagSum = NrbInventory.SummarizeBagItems(bagItemsArr, 40);
            bool bagSumOk = bagSum.Count == 2 && bagSum[0].ItemId == 225 && bagSum[0].Qty == 12 && bagSum[1].ItemId == 1958 && bagSum[1].Qty == 1;
            check("RareLoot 2-tick/dedupe/blacklist + CoopBossKill loc Boss va xac nhan boss_cleared 3.5s + SummarizeBagItems",
                coopCfg.CoopBossKill && lootRareMoves && notYetConfirmed && confirmedOnce && noDupRare && blacklistedItem
                && bossFilterOk && clrEarly && clrStart && clrWait && clrFire && clrCd && bagSumOk);

            // 14. Regression: TDLT 0 phut (OPT 1 = 0) khong chan BuyTdlt + Vut do blacklist slot khong vut duoc + chong nhat lai drop_item_ids
            var optMin0 = new ItemOption { optionTemplate = new ItemOptionTemplate { id = 1 }, param = 0 };
            var optMin30 = new ItemOption { optionTemplate = new ItemOptionTemplate { id = 1 }, param = 30 };
            var tdltExpired = new Item { template = new ItemTemplate(521, 27, 3, "Tự động luyện tập", "", 0, 0, 0, 0, false), quantity = 1, itemOption = new[] { optMin0 } };
            var tdltValid = new Item { template = new ItemTemplate(521, 27, 3, "Tự động luyện tập", "", 0, 0, 0, 0, false), quantity = 1, itemOption = new[] { optMin30 } };
            bool tdltExpCheck = UpSmProShopAndBag.GetTdltRemainingMinutes(tdltExpired) == 0
                && !UpSmProShopAndBag.IsTdltItemUsable(tdltExpired)
                && UpSmProShopAndBag.GetTdltRemainingMinutes(tdltValid) == 30
                && UpSmProShopAndBag.IsTdltItemUsable(tdltValid);
            var sbTest = new UpSmProShopAndBag();
            var dropCfg = new UpSmProConfig { AutoDropItems = true, DropItemIds = new HashSet<int> { 19, 225 }, PickAll = true };
            var meDrop = new Char
            {
                arrItemBag = new[]
                {
                    new Item { template = new ItemTemplate(19, 12, 3, "Ngọc Rồng 6 sao", "", 0, 0, 0, 0, false), quantity = 1 },
                    new Item { template = new ItemTemplate(225, 15, 3, "Mảnh đá vụn", "", 0, 0, 0, 0, true), quantity = 4 },
                }
            };
            bool firstPickSlot0 = sbTest.FindNextDroppableBagIndex(meDrop, dropCfg, 1000L) == 0;
            sbTest.BlacklistUndroppable(0, 19, 1000L);
            bool skipToSlot1 = sbTest.FindNextDroppableBagIndex(meDrop, dropCfg, 2000L) == 1;
            bool dropRejectDetect = UpSmProShopAndBag.IsDropRejectedMessage("Không thể vứt bỏ vật phẩm này");
            var groundDrop = new ItemMap((short)50, (short)225, 100, 100, 0, 0) { template = new ItemTemplate(225, 15, 3, "Mảnh đá vụn", "", 0, 0, 0, 0, true) };
            bool noRepickDropped = !UpSmProCombatHelper.ShouldPickItemMap(groundDrop, dropCfg, out _, out _, out _);
            check("TDLT 0 phut phan biet ro + Vut do blacklist chong nghen + chong nhat lai item da vut",
                tdltExpCheck && firstPickSlot0 && skipToSlot1 && dropRejectDetect && noRepickDropped);

            // 15. IgnorePickItemIds & DropItemIds mo khoa NRB theo y nguoi dung + Non-TDLT melee pick <=36px + MobWatchdog
            var ignCfg = new UpSmProConfig { PickAll = true, KeepAllSkh = true, AutoPickGold = true };
            using (var doc9 = JsonDocument.Parse("{\"settings\":{\"pick_all\":true,\"ignore_pick_item_ids\":[225,190,10,925,1958]}}"))
                ignCfg.ApplyWrapper(doc9.RootElement);
            var gJunk = new ItemMap((short)60, (short)225, 100, 100, 0, 0) { template = new ItemTemplate(225, 15, 3, "Mảnh đá vụn", "", 0, 0, 0, 0, true) };
            var gEquip = new ItemMap((short)61, (short)10, 100, 100, 0, 0) { template = new ItemTemplate(10, 0, 3, "Áo vải", "", 0, 0, 0, 0, false) };
            var gNrb = new ItemMap((short)62, (short)1958, 100, 100, 0, 0) { template = new ItemTemplate(1958, 27, 3, "Túi NRB", "", 0, 0, 0, 0, false) };
            var gNrbBall = new ItemMap((short)63, (short)925, 100, 100, 0, 0) { template = new ItemTemplate(925, 27, 3, "NR Băng 1★", "", 0, 0, 0, 0, false) };
            var defPickCfg = new UpSmProConfig();
            bool ignBlocksJunk = !UpSmProCombatHelper.ShouldPickItemMap(gJunk, ignCfg, out _, out _, out _)
                && !UpSmProCombatHelper.ShouldPickItemMap(gEquip, ignCfg, out _, out _, out _)
                && !UpSmProCombatHelper.ShouldPickItemMap(gNrb, ignCfg, out _, out _, out _)
                && !UpSmProCombatHelper.ShouldPickItemMap(gNrbBall, ignCfg, out _, out _, out _)
                && UpSmProCombatHelper.ShouldPickItemMap(gNrb, defPickCfg, out bool nrbRare, out _, out _) && nrbRare;
            bool nonTdltPickStrict = UpSmProLootPicker.DecideActionForItem(80, 0, false, false, 0) == LootStepKind.None
                && UpSmProLootPicker.DecideActionForItem(30, 10, false, false, 0) == LootStepKind.Picked;
            var wd = new UpSmProMobWatchdog();
            wd.Blacklist(1, 1000L);
            var wdMobs = new List<Mob> { new Mob { mobId = 1 }, new Mob { mobId = 2 } };
            var wdFiltered = wd.FilterReachable(wdMobs, 5000L);
            bool wdOk = wdFiltered.Count == 1 && wdFiltered[0].mobId == 2 && wd.FilterReachable(wdMobs, 15_000L).Count == 2;
            check("IgnorePickItemIds chuan Mod DP + Non-TDLT chi nhat <=36px + MobWatchdog blacklist quai ket",
                ignBlocksJunk && nonTdltPickStrict && wdOk);

            // 16. P0 SellTrash SSOT: mac dinh tat, khoa cung Gang Huy Diet [+4], Than Linh, Thien Su, do +cap, da ep sao, SKH moi & unsellable blacklist
            var sellCfg = new UpSmProConfig();
            bool defaultSellOff = !sellCfg.AutoSellTrash;
            sellCfg.AutoSellTrash = true;
            sellCfg.MinKeepStars = 3;
            ItemOption Opt(int id, int param) => new ItemOption { optionTemplate = new ItemOptionTemplate { id = id }, param = param };
            var itemHdPlus4 = new Item { template = new ItemTemplate(657, 2, 0, "Găng Hủy Diệt", "", 14, 0, 0, 0, false), quantity = 1, itemOption = new[] { Opt(0, 13093), Opt(72, 4), Opt(21, 80), Opt(30, 0) } };
            var itemTl = new Item { template = new ItemTemplate(555, 0, 0, "Áo Thần Linh", "", 13, 0, 0, 0, false), quantity = 1, itemOption = new[] { Opt(47, 500), Opt(21, 15) } };
            var itemTs = new Item { template = new ItemTemplate(1054, 2, 0, "Găng Thiên Sứ", "", 15, 0, 0, 0, false), quantity = 1, itemOption = new[] { Opt(0, 15000) } };
            var itemGokuPlus2 = new Item { template = new ItemTemplate(231, 0, 0, "Áo vàng Goku", "", 10, 0, 0, 0, false), quantity = 1, itemOption = new[] { Opt(47, 255), Opt(72, 2) } };
            var itemSocketed = new Item { template = new ItemTemplate(0, 0, 0, "Áo vải 3 lỗ", "", 1, 0, 0, 0, false), quantity = 1, itemOption = new[] { Opt(47, 5), Opt(102, 1), Opt(107, 2) } };
            var itemNewSkh = new Item { template = new ItemTemplate(0, 0, 0, "Áo vải 3 lỗ", "", 1, 0, 0, 0, false), quantity = 1, itemOption = new[] { Opt(47, 5), Opt(233, 0) } };
            var itemEmptyOpt = new Item { template = new ItemTemplate(0, 0, 0, "Áo vải 3 lỗ", "", 1, 0, 0, 0, false), quantity = 1, itemOption = Array.Empty<ItemOption>() };
            var itemWhiteTrash = new Item { template = new ItemTemplate(0, 0, 0, "Áo vải 3 lỗ", "", 1, 0, 0, 0, false), quantity = 1, itemOption = new[] { Opt(47, 5), Opt(107, 1) } };
            var itemWhite3Star = new Item { template = new ItemTemplate(0, 0, 0, "Áo vải 3 lỗ", "", 1, 0, 0, 0, false), quantity = 1, itemOption = new[] { Opt(47, 5), Opt(107, 3) } };
            bool sellFilterOk = !UpSmProShopAndBag.IsItemSafeTrashToSell(itemHdPlus4, sellCfg)
                && !UpSmProShopAndBag.IsItemSafeTrashToSell(itemTl, sellCfg)
                && !UpSmProShopAndBag.IsItemSafeTrashToSell(itemTs, sellCfg)
                && !UpSmProShopAndBag.IsItemSafeTrashToSell(itemGokuPlus2, sellCfg)
                && !UpSmProShopAndBag.IsItemSafeTrashToSell(itemSocketed, sellCfg)
                && !UpSmProShopAndBag.IsItemSafeTrashToSell(itemNewSkh, sellCfg)
                && !UpSmProShopAndBag.IsItemSafeTrashToSell(itemEmptyOpt, sellCfg)
                && !UpSmProShopAndBag.IsItemSafeTrashToSell(itemWhite3Star, sellCfg)
                && UpSmProShopAndBag.IsItemSafeTrashToSell(itemWhiteTrash, sellCfg);
            var sbSell = new UpSmProShopAndBag();
            var itemGokuLogin = new Item { template = new ItemTemplate(231, 0, 0, "Áo vàng Goku", "", 10, 0, 0, 0, false), quantity = 1, itemOption = new[] { Opt(47, 255) } };
            var meLoginBag = new Char { arrItemBag = new[] { itemGokuLogin, itemHdPlus4, null } };
            // Chưa chụp baseline -> fail-closed (-1); chụp xong -> bảo vệ 100% Áo vàng Goku (0 sao) lúc login!
            bool preBaseBlocked = sbSell.FindNextTrashBagIndex(meLoginBag, sellCfg, 900L) == -1;
            sbSell.EnsureLoginBagBaseline(meLoginBag);
            bool loginGokuProtected = sbSell.FindNextTrashBagIndex(meLoginBag, sellCfg, 1000L) == -1;
            // Nhặt thêm rác trắng mới ở slot 2 -> chỉ cho bán slot 2, tuyệt đối không động slot 0 Áo vàng Goku!
            var meSell = new Char { arrItemBag = new[] { itemGokuLogin, itemHdPlus4, itemWhiteTrash } };
            bool sellBlOk = sbSell.FindNextTrashBagIndex(meSell, sellCfg, 1100L) == 2;
            sbSell.BlacklistUnsellable(2, 0, 1100L);
            bool sellBlSkipped = sbSell.FindNextTrashBagIndex(meSell, sellCfg, 2000L) == -1
                && UpSmProShopAndBag.IsSellRejectedMessage("Không thể bán vật phẩm này");
            check("P0 SellTrash SSOT + Login Baseline Bag Guard (bao ve Ao vang Goku 0 sao & HD[+4]) + unsellable blacklist",
                defaultSellOff && sellFilterOk && preBaseBlocked && loginGokuProtected && sellBlOk && sellBlSkipped);

            // 17. Smart flying combat + Trade v1.0.4 (avoid_zones, sky y<=24, wait_cooldown) + Drop-by-ID id=0 & existing login equip
            bool flyCombatOk = UpSmProCombatHelper.ComputeFlyingStandX(100, 300, 2000, false) == 280
                && UpSmProCombatHelper.ComputeFlyingStandX(400, 300, 2000, false) == 320
                && UpSmProCombatHelper.ComputeEffectiveVerticalRange(100, true) == 20
                && UpSmProCombatHelper.ComputeEffectiveVerticalRange(100, false) == 100
                && UpSmProCombatHelper.ComputeCombatStandY(160, 336, true) == 160
                && UpSmProCombatHelper.ComputeCombatStandY(310, 336, false) == 336
                && UpSmProCombatHelper.ShouldHoverKeepNudge(true, 300, 160, 300, 160, 1000L, 4000L);
            var (apX, apY, apWait1) = NrbTradeEngine.ComputeApproachTarget(300, 5, 336, false, 1000L);
            var (_, apY2, apWait2) = NrbTradeEngine.ComputeApproachTarget(300, 5, 336, false, 3500L);
            bool tradeSkyOk = apX == 300 && apY == 336 && apWait1 && apY2 == 336 && !apWait2;
            var tEng = new NrbTradeEngine(null);
            tEng.Assign(new NrbTradeAssignment { SessionId = "s_az", Role = "receiver", PartnerCharId = 888001, TargetItemIds = new List<int> { 1958 }, MeetZoneId = 7, IsZonePicker = true }, nrbCfg);
            using (var docZ = JsonDocument.Parse("{\"session_id\":\"s_az\",\"meet_map_id\":5,\"meet_zone_id\":-1,\"avoid_zones\":[7]}"))
                tEng.OnZoneUpdate(docZ.RootElement);
            tEng.OnServerNotice("Bạn cần online đủ 2 phút mới có thể giao dịch", 1000L, nrbCfg);
            bool tradeHardeningOk = tEng.IsZoneFailed(7) && tEng.IsTradeBlocked(50_000L) && !tEng.IsTradeBlocked(130_000L);
            var dropId0Cfg = new UpSmProConfig { AutoDropItems = true, DropItemIds = new HashSet<int> { 0, 657 }, MinKeepStars = 3 };
            var meDrop0 = new Char { arrItemBag = new[] { itemHdPlus4, itemWhiteTrash } };
            sbSell.EnsureLoginBagBaseline(meDrop0);
            bool dropId0Ok = sbSell.FindNextDroppableBagIndex(meDrop0, dropId0Cfg, 1000L) == 1
                && NrbInventory.SummarizeBagItems(new[] { itemWhiteTrash }, 40).Count == 1;
            check("Smart flying combat + Trade v1.0.4 (avoid_zones/sky/2min) + Drop-by-ID id=0 (ke ca luc login)",
                flyCombatOk && tradeSkyOk && tradeHardeningOk && dropId0Ok);

            // 18. NPC Cui (M19 -> M68 Nappa) NV Kuku ("Đồng ý"/"Từ chối"/"Đến chỗ Kuku 5 ngọc") & post-Cold ("Đến Cold"/"Đến Nappa")
            var gCui = new Mod.Core.MapGraph(loadDefaultNroMaps: true);
            var routeKuku = gCui.FindPath(19, 68, 1000L, allowCapsule: false, planet: 2, taskId: 23);
            var routeLow = gCui.FindPath(19, 68, 1000L, allowCapsule: false, planet: 2, taskId: 19);
            Mod.Core.RouteEdge? cuiEdge = (routeKuku != null && routeKuku.Count == 1) ? routeKuku[0] : (Mod.Core.RouteEdge?)null;
            var prevMenu = GameCanvas.menu;
            int idxKuku = -1, idxCold = -1;
            try
            {
                if (cuiEdge.HasValue)
                {
                    var m1 = new Menu { showMenu = true, menuItems = new MyVector() };
                    m1.menuItems.addElement(new Command("Đồng ý", null, 0, null));
                    m1.menuItems.addElement(new Command("Từ chối", null, 0, null));
                    m1.menuItems.addElement(new Command("Đến chỗ\nKuku\n5 ngọc", null, 0, null));
                    GameCanvas.menu = m1;
                    idxKuku = Mod.Core.GameOps.FindMenuIndexContains(cuiEdge.Value.MenuHints);

                    var m2 = new Menu { showMenu = true, menuItems = new MyVector() };
                    m2.menuItems.addElement(new Command("Đến\nHành tinh\nCold", null, 0, null));
                    m2.menuItems.addElement(new Command("Đến\nNappa", null, 0, null));
                    m2.menuItems.addElement(new Command("Từ chối", null, 0, null));
                    GameCanvas.menu = m2;
                    idxCold = Mod.Core.GameOps.FindMenuIndexContains(cuiEdge.Value.MenuHints);
                }
            }
            finally { GameCanvas.menu = prevMenu; }
            check("NPC Cui M19->M68 NV Kuku chon index 0 ('Dong y', ko bam Tu choi/5 ngoc) & post-Cold chon index 1 ('Nappa') + flying resync 1-miss",
                cuiEdge.HasValue && routeLow == null && cuiEdge.Value.FallbackMenuIndex == -1 && idxKuku == 0 && idxCold == 1
                && UpSmProCombatHelper.ShouldResyncFlyingOnMiss(true, true, 1)
                && !UpSmProCombatHelper.ShouldResyncFlyingOnMiss(false, true, 1)
                && !UpSmProCombatHelper.ShouldResyncFlyingOnMiss(true, true, 0));

            // 19. Santa TDLT 3 goi (521=20p/1n, 1523=200p/9n, 1524=500p/22n): normalize whitelist, gem cost guard & alt spec buyType
            var tdltCfg2 = new UpSmProConfig();
            using (var dTdlt2 = JsonDocument.Parse("{\"settings\":{\"auto_buy_tdlt\":true,\"tdlt_item_id\":1523}}"))
                tdltCfg2.ApplyWrapper(dTdlt2.RootElement);
            var tdltCfg3 = new UpSmProConfig();
            using (var dTdlt3 = JsonDocument.Parse("{\"settings\":{\"auto_buy_tdlt\":true,\"tdlt_item_id\":1524}}"))
                tdltCfg3.ApplyWrapper(dTdlt3.RootElement);
            var tdltCfgBad = new UpSmProConfig();
            using (var dTdltBad = JsonDocument.Parse("{\"settings\":{\"auto_buy_tdlt\":true,\"tdlt_item_id\":999}}"))
                tdltCfgBad.ApplyWrapper(dTdltBad.RootElement);
            var meSanta3 = new Char
            {
                luong = 4,
                luongKhoa = 30,
                arrItemShop = new[]
                {
                    new[]
                    {
                        new Item { template = new ItemTemplate(521, 27, 3, "Tự động luyện tập", "", 0, 0, 0, 0, false), buyGold = 1 },
                        new Item { template = new ItemTemplate(1523, 27, 3, "Tự động luyện tập 2", "", 0, 0, 0, 0, false), buyGold = 9 },
                        new Item { template = new ItemTemplate(1524, 27, 3, "Tự động luyện tập 3", "", 0, 0, 0, 0, false), buyGold = 22 },
                    },
                    new[]
                    {
                        new Item { template = new ItemTemplate(1524, 27, 3, "Tự động luyện tập 3", "", 0, 0, 0, 0, false), isBuySpec = true, buySpec = 22 },
                    }
                }
            };
            bool tdlt3Ok = tdltCfg2.TdltItemId == 1523 && tdltCfg3.TdltItemId == 1524 && tdltCfgBad.TdltItemId == 521
                && UpSmProShopAndBag.TdltMinGems(521) == 1
                && UpSmProShopAndBag.TdltMinGems(1523) == 9
                && UpSmProShopAndBag.TdltMinGems(1524) == 22
                && UpSmProShopAndBag.TdltRequiredGems(null, 1523) == 9
                && UpSmProShopAndBag.TdltRequiredGems(meSanta3, 1524) == 22
                && UpSmProShopAndBag.TdltBuyLabel(1523).Contains("200p")
                && UpSmProShopAndBag.TdltBuyLabel(1524).Contains("500p")
                && UpSmProShopAndBag.ResolveShopBuyType(meSanta3, 1524, 1) == 3
                && UpSmProShopAndBag.HasAlternateSpecBuy(meSanta3, 1524)
                && !UpSmProShopAndBag.HasAlternateSpecBuy(meSanta3, 1523);
            check("Santa TDLT 3 goi (521/1523/1524): whitelist, nguong ngoc 1/9/22, nhan trang thai & fallback buyType=3", tdlt3Ok);
        }
    }
}
