using System;
using Mod.Core;
using ModKit;

namespace Mod.UpSmPro
{
    /// <summary>
    /// Bộ đánh Boss hội đồng cùng map (P1.5):
    /// - Nhận lệnh `boss_rally` từ QLTK Go -> điều hướng về đúng (MapId, ZoneId) -> đánh dứt điểm Boss (cTypePk == 5, trừ NPC lành tính)
    ///   bằng giao thức thật `Service.gI().sendPlayerAttack(emptyMob, vCharBoss, 2)` (cmd -60, Service.cs:1579-1589).
    /// - Sau khi ở đúng khu >= 2.5s và không còn Boss sống liên tục >= 3.5s -> gửi sự kiện `boss_cleared` để QLTK chuyển khu Boss tiếp theo hoặc tách khu.
    /// </summary>
    public sealed class UpSmProBossRally
    {
        public const long ZonePopulateGraceMs = 2500L;
        public const long NoBossConfirmMs = 3500L;
        public const long ClearedEmitCooldownMs = 4000L;
        public const long ZoneFullYieldMs = 12_000L;

        public bool Active { get; private set; }
        public int MapId { get; private set; } = -1;
        public int ZoneId { get; private set; } = -1;
        public string BossName { get; private set; } = "";

        private long enteredZoneAtMs;
        private long noBossSinceMs;
        private long lastClearedEmitMs;
        private long wrongZoneSinceMs;
        private long lastZoneReqMs;
        private long lastAttackAtMs;

        public void Reset()
        {
            Active = false;
            MapId = -1;
            ZoneId = -1;
            BossName = "";
            enteredZoneAtMs = 0;
            noBossSinceMs = 0;
            lastClearedEmitMs = 0;
            wrongZoneSinceMs = 0;
            lastZoneReqMs = 0;
            lastAttackAtMs = 0;
        }

        public void ApplyCommand(bool active, int mapId, int zoneId, string bossName, long nowMs)
        {
            if (!active || mapId < 0 || zoneId < 0)
            {
                Reset();
                return;
            }
            bool sameTarget = Active && MapId == mapId && ZoneId == zoneId;
            Active = true;
            MapId = mapId;
            ZoneId = zoneId;
            BossName = string.IsNullOrWhiteSpace(bossName) ? "Boss" : bossName.Trim();
            if (!sameTarget)
            {
                enteredZoneAtMs = (GameOps.InGame && TileMap.mapID == mapId && TileMap.zoneID == zoneId) ? nowMs : 0;
                noBossSinceMs = 0;
                lastClearedEmitMs = 0;
                wrongZoneSinceMs = 0;
                lastZoneReqMs = 0;
            }
        }

        public void OnMapLoaded(int mapId, int zoneId, long nowMs)
        {
            if (!Active) return;
            if (mapId == MapId && zoneId == ZoneId)
            {
                enteredZoneAtMs = nowMs;
                noBossSinceMs = 0;
                wrongZoneSinceMs = 0;
            }
            else
            {
                enteredZoneAtMs = 0;
                noBossSinceMs = 0;
            }
        }

        /// <summary>Thuần logic: xác định đã đủ điều kiện phát `boss_cleared` hay chưa (test độc lập được).</summary>
        public static bool EvaluateBossCleared(
            bool inTargetMapAndZone, bool hasLivingBoss, long enteredZoneAtMs,
            ref long noBossSinceMs, ref long lastClearedEmitMs, long nowMs)
        {
            if (!inTargetMapAndZone || hasLivingBoss)
            {
                noBossSinceMs = 0;
                return false;
            }
            if (enteredZoneAtMs <= 0 || nowMs - enteredZoneAtMs < ZonePopulateGraceMs)
                return false;
            if (noBossSinceMs == 0)
            {
                noBossSinceMs = nowMs;
                return false;
            }
            if (nowMs - noBossSinceMs < NoBossConfirmMs)
                return false;
            if (lastClearedEmitMs > 0 && nowMs - lastClearedEmitMs < ClearedEmitCooldownMs)
                return false;
            lastClearedEmitMs = nowMs;
            return true;
        }

        /// <summary>Chọn Boss sống tốt nhất trong khu (ưu tiên HP thấp nhất để hội đồng dứt điểm nhanh, sau đó gần nhất).</summary>
        public static Char FindBestBossInMap(Char me)
        {
            if (GameScr.vCharInMap == null) return null;
            Char best = null;
            long bestHp = long.MaxValue;
            int bestDist = int.MaxValue;
            for (int i = 0; i < GameScr.vCharInMap.size(); i++)
            {
                if (GameScr.vCharInMap.elementAt(i) is not Char other) continue;
                if (!UpSmProBossRadar.IsHostileBossChar(other, me)) continue;
                int dist = me != null ? (System.Math.Abs(me.cx - other.cx) + System.Math.Abs(me.cy - other.cy)) : 0;
                if (other.cHP < bestHp || (other.cHP == bestHp && dist < bestDist))
                {
                    bestHp = other.cHP;
                    bestDist = dist;
                    best = other;
                }
            }
            return best;
        }

        private static Skill PickBossAttackSkill(Char me, UpSmProConfig cfg, long gameNowMs, UpSmProAutoTuner tuner)
        {
            Skill s = UpSmProCombatHelper.PickAttackSkill(me, cfg, gameNowMs, tuner);
            if (s != null && s.template != null && s.template.id != 10 && s.template.id != 11)
                return s;
            if (me?.vSkill == null) return null;
            // Fallback sang bất kỳ chiêu tấn công trực tiếp nào sẵn sàng (đấm / liên hoàn / chưởng) để luôn góp sát thương lên Boss
            Skill fallback = null;
            int bestScore = int.MinValue;
            for (int i = 0; i < me.vSkill.size(); i++)
            {
                if (me.vSkill.elementAt(i) is not Skill cand || cand.template == null) continue;
                int id = cand.template.id;
                int st = cand.template.type;
                if (UpSmProCombatHelper.SupportSkillIds.Contains(id) || id == 10 || id == 11) continue;
                if (st != 1 && st != 4) continue;
                if (!UpSmProCombatHelper.IsSkillReadyForPace(me, cand, cfg.AttackPaceMode, gameNowMs, tuner)) continue;
                int score = (st == 4 ? 200 : 100) - cand.coolDown / 50;
                if (score > bestScore) { bestScore = score; fallback = cand; }
            }
            return fallback;
        }

        /// <summary>
        /// Thực thi 1 tick Hội đồng diệt Boss. Trả true nếu đã giành quyền điều khiển tick này;
        /// trả false nếu chưa kích hoạt hoặc khu đang đầy > 12s (nhường farm tạm giữa các lần retry).
        /// </summary>
        public bool TryTick(
            Char me, UpSmProConfig cfg, UpSmProComboRunner combo, UpSmProAutoTuner tuner,
            bool tdltActive, long nowMs, long gameNowMs,
            Action<string, string> emitEvent, Action<string, string> setStatus)
        {
            if (!Active || me == null || !cfg.CoopBossKill)
                return false;

            if (TileMap.mapID != MapId)
            {
                enteredZoneAtMs = 0;
                noBossSinceMs = 0;
                wrongZoneSinceMs = 0;
                setStatus("BossRallyNav", $"⚔️ Hội đồng → M{MapId} K{ZoneId}");
                MapRouter.Instance.GoTo(MapId);
                return true;
            }
            if (MapRouter.Instance.IsBusy)
                MapRouter.Instance.Cancel();

            if (!TileMap.isOfflineMap() && TileMap.zoneID != ZoneId)
            {
                enteredZoneAtMs = 0;
                noBossSinceMs = 0;
                if (wrongZoneSinceMs == 0) wrongZoneSinceMs = nowMs;
                long retryGap = (nowMs - wrongZoneSinceMs < ZoneFullYieldMs) ? 2200L : 6000L;
                if (lastZoneReqMs == 0 || nowMs - lastZoneReqMs >= retryGap)
                {
                    if (GameOps.ChangeZone(ZoneId))
                    {
                        lastZoneReqMs = nowMs;
                        setStatus("BossRallyZone", $"⚔️ Vào K{ZoneId} diệt {BossName}");
                        return true;
                    }
                }
                if (nowMs - wrongZoneSinceMs < ZoneFullYieldMs)
                {
                    setStatus("BossRallyZone", $"⚔️ Đợi vào K{ZoneId} diệt {BossName}");
                    return true;
                }
                // Khu đang đầy 15/15 quá 12s -> nhường farm tạm thay vì đứng im
                return false;
            }

            wrongZoneSinceMs = 0;
            if (enteredZoneAtMs == 0) enteredZoneAtMs = nowMs;

            if (!ControlLease.TryAcquire("upsmpro.bossrally", LeaseTier.Task, 1500, nowMs))
                return true;

            // Giữ buff sinh tồn (Khiên #19, Đẻ trứng #12, Trị thương #7, Biến khỉ #13...) khi đánh Boss
            if (combo != null && combo.TryRunSupportSkill(me, cfg, nowMs, gameNowMs))
            {
                setStatus("BossRallyBuff", $"⚔️ Buff đánh {BossName}");
                return true;
            }

            Char boss = FindBestBossInMap(me);
            if (boss == null)
            {
                if (EvaluateBossCleared(true, false, enteredZoneAtMs, ref noBossSinceMs, ref lastClearedEmitMs, nowMs))
                {
                    emitEvent?.Invoke("boss_cleared", $"{MapId}|{ZoneId}");
                    setStatus("BossCleared", $"✅ Boss K{ZoneId} đã hẹo — chờ tách khu");
                }
                else
                {
                    setStatus("BossRallyScan", $"⚔️ Kiểm tra Boss {BossName} K{ZoneId}...");
                }
                return true;
            }

            noBossSinceMs = 0;
            Skill skill = PickBossAttackSkill(me, cfg, gameNowMs, tuner);
            Skill refSk = skill ?? UpSmProCombatHelper.PickRangeReferenceSkill(me, cfg);
            (int rx, int ry) = UpSmProCombatHelper.EffectiveSkillRange(refSk);

            if (System.Math.Abs(me.cx - boss.cx) > rx || System.Math.Abs(me.cy - boss.cy) > ry)
            {
                bool moved = tdltActive
                    ? GameOps.InstantBlinkTo(boss.cx, boss.cy, snapFloor: false)
                    : GameOps.TeleportTo(boss.cx, boss.cy, snapFloor: false, maxHopPx: 108);
                if (!moved || System.Math.Abs(me.cx - boss.cx) > rx || System.Math.Abs(me.cy - boss.cy) > ry)
                {
                    setStatus("BossRallyMove", $"⚔️ Áp sát {boss.cName ?? BossName}");
                    return true;
                }
            }

            if (skill == null || (lastAttackAtMs > 0 && nowMs - lastAttackAtMs < 220L))
            {
                setStatus("BossRallyFight", $"⚔️ Đấm {boss.cName ?? BossName} ({ModHudRenderer.FormatCompact(boss.cHP)} HP)");
                return true;
            }

            if (me.myskill == null || me.myskill.template == null || me.myskill.template.id != skill.template.id)
            {
                me.myskill = skill;
                Service.gI().selectSkill(skill.template.id);
            }
            me.charFocus = boss;
            me.cdir = boss.cx >= me.cx ? 1 : -1;
            if (cfg.FastAttackNoAnim)
            {
                me.skillPaint = null;
                me.currentMovePoint = null;
            }

            if (skill.template.type == 4)
            {
                Service.gI().new_skill_not_focus((sbyte)skill.template.id, (sbyte)me.cdir, (short)boss.cx, (short)boss.cy);
            }
            else
            {
                var vChar = new MyVector();
                vChar.addElement(boss);
                Service.gI().sendPlayerAttack(new MyVector(), vChar, 2);
            }
            skill.lastTimeUseThisSkill = gameNowMs;
            lastAttackAtMs = nowMs;
            setStatus("BossRallyFight", $"⚔️ Đấm {boss.cName ?? BossName} ({ModHudRenderer.FormatCompact(boss.cHP)} HP)");
            return true;
        }
    }
}
