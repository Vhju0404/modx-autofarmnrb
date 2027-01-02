using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSmPro
{
    public sealed partial class UpSmProEngine
    {
        private const int MaxSameMobMisses = 3;
        private const long MobMissBlacklistMs = 3_500L;

        private UpSmProCombatHelper.AirHoverState airHover;
        private long waitMobSinceAtMs;

        private void StepCombat(Char me, List<Mob> mobs, Skill refSkill, bool tdltActive, bool pickedLoot, long nowMs, long gameNowMs)
        {
            if (combatBackoffUntilAtMs > 0 && nowMs < combatBackoffUntilAtMs)
            {
                UpSmProCombatHelper.StepAirHoverKeep(me, ref airHover, nowMs);
                SetStatus("CombatBackoff", "Tạm nghỉ chống kẹt (0 dame)");
                return;
            }

            if (mobs.Count == 0)
            {
                AutoTuner.ClearPendingPreserveConfirmed(lastHitConfirmAtMs);
                sameMobMissCount = 0;
                UpSmProCombatHelper.StepAirHoverKeep(me, ref airHover, nowMs);
                if (waitMobSinceAtMs == 0) waitMobSinceAtMs = nowMs;
                string waitTxt = "Đợi quái hồi sinh";
                if (Config.SwitchZoneWhenEmpty)
                {
                    if (KilisZone.TryStepEmptyZoneSwitch(me, Config, BossRadar, Goback.ResolveTargetZone(Config), pickedLoot, lastMapLoadAtMs, nowMs, out string ezSt))
                    { SetStatus("EmptyZone", ezSt); return; }
                    if (!string.IsNullOrEmpty(ezSt)) waitTxt = ezSt;
                }
                if (!(TileMap.mapID is 21 or 22 or 23 or 39 or 40 or 41)
                    && Config.AvoidCrowded
                    && !Config.LockZone
                    && Goback.ResolveTargetZone(Config) < 0
                    && nowMs - waitMobSinceAtMs >= 14_000L
                    && (lastZoneSwitchAtMs == 0 || nowMs - lastZoneSwitchAtMs >= 10_500L))
                {
                    waitMobSinceAtMs = nowMs;
                    ForceSwitchZone(-1, nowMs);
                    return;
                }
                SetStatus("WaitMob", waitTxt);
                MaybeAntiAfk(me, nowMs);
                return;
            }
            waitMobSinceAtMs = 0;

            mobs = mobWatchdog.FilterReachable(mobs, nowMs);
            Skill skill = UpSmProCombatHelper.PickAttackSkill(me, Config, gameNowMs, AutoTuner);
            (int rx, int ry) = UpSmProCombatHelper.EffectiveSkillRange(skill ?? refSkill);
            bool useTdltMode = Config.TrainMode == "tdlt" && tdltActive;
            bool tdltBlink = useTdltMode && Config.TeleToMobTdlt;
            bool tdltStandStillCfg = useTdltMode && !Config.TeleToMobTdlt;
            int basePickRx = tdltBlink ? System.Math.Min(50, System.Math.Max(36, rx - 52)) : rx;
            int basePickRy = tdltBlink ? System.Math.Min(50, System.Math.Max(36, ry - 24)) : ry;

            bool ksActive = Config.KsSkipHpPct > 0 && nowMs <= rivalAttackUntilMs && UpSmProCombatHelper.HasOtherRivalUnitInMap(me);
            List<Mob> attackPool = mobs;
            Mob target;
            if (ksActive)
            {
                List<Mob> ksMobs = UpSmProCombatHelper.FilterKsMobs(mobs, Config.KsSkipHpPct);
                if (ksMobs.Count > 0) { attackPool = ksMobs; target = UpSmProCombatHelper.PickBestMobKs(me, ksMobs, basePickRx, basePickRy); }
                else { target = UpSmProCombatHelper.PickLowestHpMob(me, mobs); }
            }
            else
            {
                target = UpSmProCombatHelper.PickBestMob(me, mobs, basePickRx, basePickRy, tdltBlink);
            }
            if (target == null) return;

            int anchorX = target.xFirst > 0 ? target.xFirst : target.x;
            int anchorY = target.yFirst > 0 ? target.yFirst : target.y;
            int liveX = target.x > 0 ? target.x : anchorX;
            int liveY = target.y > 0 ? target.y : anchorY;

            bool sameMob = lastTargetMobId == target.mobId;
            if (!sameMob)
                moveMobStuckTicks = 0;
            if (!sameMob || (lastAttackAtMs > 0 && lastHitConfirmAtMs >= lastAttackAtMs))
            {
                if (lastAttackAtMs > 0 && lastHitConfirmAtMs >= lastAttackAtMs)
                    consecutiveZeroHitMobs = 0;
                sameMobMissCount = 0;
            }
            int adx = System.Math.Abs(me.cx - anchorX);
            int ady = System.Math.Abs(me.cy - anchorY);
            bool isFly = UpSmProCombatHelper.IsFlyMob(target);
            int effRy = UpSmProCombatHelper.ComputeEffectiveVerticalRange(ry, isFly);
            int pickRx = isFly ? System.Math.Min(rx, 32) : basePickRx;
            int pickRy = isFly ? effRy : basePickRy;

            bool needFlyResync = UpSmProCombatHelper.ShouldResyncFlyingOnMiss(isFly, sameMob, sameMobMissCount);
            bool forceSnapCenter = (tdltBlink || !tdltStandStillCfg || needFlyResync)
                && sameMob
                && sameMobMissCount >= 1
                && (isFly || System.Math.Abs(me.cx - liveX) > 24 || System.Math.Abs(me.cy - liveY) > 24);
            bool releaseStandStill = tdltStandStillCfg
                && ((isFly && (adx > rx || ady > effRy))
                    || needFlyResync
                    || (sameMob && sameMobMissCount >= 2 && (adx > rx || ady > effRy)));
            bool tdltStandStill = tdltStandStillCfg && !releaseStandStill;

            if (sameMob && sameMobMissCount >= MaxSameMobMisses)
            {
                mobWatchdog.Blacklist(target.mobId, nowMs, MobMissBlacklistMs);
                consecutiveZeroHitMobs++;
                sameMobMissCount = 0;
                moveMobStuckTicks = 0;
                lastTargetMobId = -1;
                if (consecutiveZeroHitMobs >= 3)
                {
                    combatBackoffUntilAtMs = nowMs + 3_500L;
                    consecutiveZeroHitMobs = 0;
                    mobWatchdog.Reset();
                    AutoTuner.OnZeroHitBreaker(nowMs);
                    if (!Config.LockZone
                        && !(TileMap.mapID is 21 or 22 or 23 or 39 or 40 or 41)
                        && (lastZoneSwitchAtMs == 0 || nowMs - lastZoneSwitchAtMs >= 12_000L))
                    {
                        ForceSwitchZone(-1, nowMs);
                    }
                    SetStatus("CombatBackoff", "Tạm nghỉ 3.5s (0 dame 3 quái liên tiếp)");
                    return;
                }
                AutoTuner.ClearPendingPreserveConfirmed(lastHitConfirmAtMs);
                AutoTuner.ResetMissStreak();
                return;
            }

            if (!tdltStandStill)
            {
                if (forceSnapCenter || adx > pickRx || ady > pickRy)
                {
                    if (pickedLoot) return;
                    if (!useTdltMode && lastCombatMoveAtMs > 0 && nowMs - lastCombatMoveAtMs < 160L)
                        return;
                    int targetX = forceSnapCenter ? liveX : anchorX;
                    int targetY = forceSnapCenter ? liveY : anchorY;
                    int standX = (isFly && forceSnapCenter)
                        ? UpSmProCombatHelper.ComputeFlyingStandX(me.cx, targetX, TileMap.pxw, flipSide: true)
                        : ((tdltBlink || releaseStandStill || isFly || UpSmProCombatHelper.HasOtherRivalUnitInMap(me))
                            ? targetX
                            : UpSmProCombatHelper.ComputeClusterStandX(me.cx, targetX, targetY, mobs, rx));
                    int floorY = GameOps.FindFloorY(standX, targetY);
                    int standY = UpSmProCombatHelper.ComputeCombatStandY(targetY, floorY, isFly);
                    bool useSnapFloor = !isFly && standY == floorY && moveMobStuckTicks < 2;

                    bool moved = (tdltBlink || releaseStandStill)
                        ? GameOps.InstantBlinkTo(standX, standY, snapFloor: useSnapFloor)
                        : GameOps.TeleportTo(standX, standY, snapFloor: useSnapFloor, maxHopPx: 96);
                    if (moved) lastCombatMoveAtMs = nowMs;

                    if (!moved || System.Math.Abs(me.cx - targetX) > rx || System.Math.Abs(me.cy - targetY) > effRy)
                    {
                        if (++moveMobStuckTicks >= UpSmProMobWatchdog.MaxMoveStuckTicks)
                        {
                            mobWatchdog.Blacklist(target.mobId, nowMs, MobMissBlacklistMs);
                            moveMobStuckTicks = 0;
                        }
                        AutoTuner.ClearPendingPreserveConfirmed(lastHitConfirmAtMs);
                        SetStatus("MoveMob", tdltBlink ? "Blink tàn sát" : "Lướt tới cụm quái");
                        return;
                    }
                    moveMobStuckTicks = 0;
                    if (!useTdltMode)
                    {
                        SetStatus("MoveMob", "Áp sát quái");
                        return;
                    }
                }
            }

            UpSmProCombatHelper.StepAirHoverKeep(me, ref airHover, nowMs);

            if (skill == null)
            {
                if (nowMs - lastAttackAtMs >= 1800L)
                    SetStatus("Cooldown", "Hồi chiêu");
                return;
            }

            bool willSwitch = me.myskill == null || me.myskill.template == null || me.myskill.template.id != skill.template.id;
            if (!useTdltMode && lastSkillSwitchAtMs > 0 && nowMs - lastSkillSwitchAtMs < 120L)
                return;

            bool isAuto = string.Equals(Config.AttackPaceMode, "auto", StringComparison.OrdinalIgnoreCase);
            long minGlobalGap = !useTdltMode
                ? (willSwitch && me.myskill?.template != null ? System.Math.Max(415L, AutoTuner.DynamicFloorMs) : 220L)
                : ((isAuto || Config.AttackPaceMode == "turbo") ? 180L : 240L);
            long monoNow = MonoNowMs();
            long effCd = AutoTuner.ComputeCooldownMs(skill.template.id, skill.coolDown, Config.AttackPaceMode);
            long prevSkillMono = lastSkillAttackMonoMs.TryGetValue(skill.skillId, out long prevMono) ? prevMono : -1L;
            if (!IsAttackPacedMono(monoNow, lastAttackMonoMs, prevSkillMono, minGlobalGap, effCd))
                return;

            if (willSwitch && !useTdltMode)
            {
                me.myskill = skill;
                lastSkillSwitchAtMs = nowMs;
                Service.gI().selectSkill(skill.template.id);
                return;
            }

            bool soloZone = BossRadar.CountOtherPlayersInMap() == 0;
            bool inWarmup = nowMs - ModHost.LastMapLoadedAt < 2000L;
            bool recentRp = GameOps.IsRecentResetPoint(nowMs, 1500L);
            bool stuckSameMob = sameMob && sameMobMissCount >= 2;
            long prevConfirmed = AutoTuner.ConfirmedHits;
            long prevMissed = AutoTuner.MissedHits;
            bool prevTargetsDead = UpSmProAutoTuner.AreAllTargetsDead(lastAttackMobIds);
            AutoTuner.OnAttackSent(nowMs, lastHitConfirmAtMs, effCd, isAuto, soloZone, inWarmup || recentRp || stuckSameMob, prevTargetsDead);
            if (sameMob && lastAttackAtMs > 0)
            {
                if (AutoTuner.ConfirmedHits > prevConfirmed)
                {
                    sameMobMissCount = 0;
                    consecutiveZeroHitMobs = 0;
                }
                else if (AutoTuner.MissedHits > prevMissed)
                {
                    sameMobMissCount++;
                    if (sameMobMissCount >= MaxSameMobMisses)
                    {
                        mobWatchdog.Blacklist(target.mobId, nowMs, MobMissBlacklistMs);
                        consecutiveZeroHitMobs++;
                        AutoTuner.ClearPending();
                        AutoTuner.ResetMissStreak();
                        sameMobMissCount = 0;
                        moveMobStuckTicks = 0;
                        lastTargetMobId = -1;
                        if (consecutiveZeroHitMobs >= 3)
                        {
                            combatBackoffUntilAtMs = nowMs + 3_500L;
                            consecutiveZeroHitMobs = 0;
                            mobWatchdog.Reset();
                            AutoTuner.OnZeroHitBreaker(nowMs);
                            if (!Config.LockZone && !(TileMap.mapID is 21 or 22 or 23 or 39 or 40 or 41)
                                && (lastZoneSwitchAtMs == 0 || nowMs - lastZoneSwitchAtMs >= 12_000L))
                                ForceSwitchZone(-1, nowMs);
                            SetStatus("CombatBackoff", "Tạm nghỉ 3.5s (0 dame 3 quái liên tiếp)");
                        }
                        return;
                    }
                }
            }
            else
            {
                sameMobMissCount = 0;
            }
            if (UpSmProCombatHelper.FireFastAttack(me, skill, target, attackPool, useTdltMode, tdltStandStill, Config.FastAttackNoAnim, gameNowMs, lastAttackMobIds))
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
                string modeTag = tdltBlink ? "TĐLT Tàn sát" : (useTdltMode ? "TĐLT Đứng im" : "Up Chay");
                string ksTag = ksActive ? $" · KS<{Config.KsSkipHpPct}%" : "";
                SetStatus("TrainCombat", $"{modeTag}{ksTag} · {skill.template?.name ?? "Đánh"} ({effCd}ms)");
            }
        }
    }
}
