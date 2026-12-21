using System;
using System.Collections.Generic;

namespace Mod.UpSmPro
{
    /// <summary>
    /// Radar né Boss / PK liên tài khoản + bộ nhớ khu chết lặp (>= 2 lần / 5 phút).
    /// </summary>
    public sealed class UpSmProBossRadar
    {
        private readonly Dictionary<long, long> blockedUntil = new Dictionary<long, long>();
        private readonly Dictionary<long, (int count, long firstAtMs)> deathMemory = new Dictionary<long, (int, long)>();

        private static long Key(int mapId, int zoneId) => ((long)mapId << 16) | (uint)(zoneId & 0xFFFF);

        public void RecordBossZone(int mapId, int zoneId, long nowMs, long ttlMs = 600_000L)
        {
            if (mapId < 0 || zoneId < 0) return;
            blockedUntil[Key(mapId, zoneId)] = nowMs + System.Math.Max(30_000L, ttlMs);
        }

        public bool RecordDeathInZone(int mapId, int zoneId, long nowMs)
        {
            if (mapId < 0 || zoneId < 0) return false;
            long k = Key(mapId, zoneId);
            if (deathMemory.TryGetValue(k, out var cur) && nowMs - cur.firstAtMs <= 300_000L)
            {
                int next = cur.count + 1;
                deathMemory[k] = (next, cur.firstAtMs);
                if (next >= 2)
                {
                    RecordBossZone(mapId, zoneId, nowMs, 600_000L);
                    return true;
                }
                return false;
            }
            deathMemory[k] = (1, nowMs);
            return false;
        }

        public bool IsZoneBlacklisted(int mapId, int zoneId, long nowMs)
        {
            if (mapId < 0 || zoneId < 0) return false;
            long k = Key(mapId, zoneId);
            if (!blockedUntil.TryGetValue(k, out long exp)) return false;
            if (nowMs >= exp) { blockedUntil.Remove(k); return false; }
            return true;
        }

        /// <summary>Các NPC sự kiện có cTypePk == 5 nhưng không gây sát thương (Ăn trộm, Xinbato, Ở dơ, Trọng tài, event NPC HP nhỏ).</summary>
        public static bool IsBenignTypePk5(string rawName, long maxHp = 0)
        {
            if (maxHp > 0 && maxHp <= 5_000L) return true;
            if (string.IsNullOrWhiteSpace(rawName)) return false;
            string compact = ModKit.ModConfig.Fold(rawName).Replace(" ", "");
            if (compact.Contains("antrom", StringComparison.Ordinal)
                || compact.Contains("xinbato", StringComparison.Ordinal)
                || compact.Contains("trongtai", StringComparison.Ordinal)
                || compact.Contains("onggianoel", StringComparison.Ordinal)
                || compact.Contains("lancon", StringComparison.Ordinal)
                || compact.Contains("thongoc", StringComparison.Ordinal)
                || compact.Contains("nguoituyet", StringComparison.Ordinal))
                return true;
            if (MatchesExactOrNumbered(compact, "odo") || MatchesExactOrNumbered(compact, "bima"))
                return true;
            return false;
        }

        private static bool MatchesExactOrNumbered(string compact, string prefix)
            => compact.StartsWith(prefix, StringComparison.Ordinal)
                && (compact.Length == prefix.Length || char.IsDigit(compact[prefix.Length]));

        /// <summary>1 hàm gốc duy nhất (SSOT) xác định Char có phải Boss thật (cTypePk == 5, còn sống, trừ NPC sự kiện lành tính) hay không.</summary>
        public static bool IsHostileBossChar(Char other, Char me)
        {
            if (other == null || other.cHP <= 0 || other.isDie || other.cTypePk != 5) return false;
            if (me != null && (other.charID == me.charID || other.charID == -me.charID)) return false;
            string nm = other.cName ?? "";
            if (nm.StartsWith("$", StringComparison.Ordinal) || nm.StartsWith("#", StringComparison.Ordinal)) return false;
            return !IsBenignTypePk5(nm, other.cHPFull);
        }

        public bool DetectHostileInCurrentMap(out string hostileName, out bool isBoss)
        {
            hostileName = "";
            isBoss = false;
            if (GameScr.vCharInMap == null) return false;
            Char me = Char.myCharz();
            for (int i = 0; i < GameScr.vCharInMap.size(); i++)
            {
                if (GameScr.vCharInMap.elementAt(i) is not Char other) continue;
                if (IsHostileBossChar(other, me))
                {
                    hostileName = string.IsNullOrWhiteSpace(other.cName) ? "Boss" : other.cName;
                    isBoss = true;
                    return true;
                }
                if (me != null && (other.charID == me.charID || other.charID == -me.charID)) continue;
                string nm = other.cName ?? "";
                if (nm.StartsWith("$", StringComparison.Ordinal) || nm.StartsWith("#", StringComparison.Ordinal)) continue;
                if (other.cTypePk == 3 && other.cHP > 0 && !other.isDie)
                {
                    hostileName = string.IsNullOrWhiteSpace(nm) ? "PK" : $"PK:{nm}";
                    isBoss = false;
                    return true;
                }
            }
            return false;
        }

        public bool DetectHostileInCurrentMap(out string hostileName)
            => DetectHostileInCurrentMap(out hostileName, out _);

        public int CountOtherPlayersInMap()
        {
            if (GameScr.vCharInMap == null) return 0;
            Char me = Char.myCharz();
            int count = 0;
            for (int i = 0; i < GameScr.vCharInMap.size(); i++)
            {
                if (GameScr.vCharInMap.elementAt(i) is not Char other) continue;
                if (me != null && other.charID == me.charID) continue;
                string nm = other.cName ?? "";
                if (other.charID < 0 || nm.StartsWith("$", StringComparison.Ordinal) || nm.StartsWith("#", StringComparison.Ordinal)) continue;
                count++;
            }
            return count;
        }

        public int PickSafeZone(int mapId, int currentZone, int maxPlayers, HashSet<int> avoidZones, long nowMs)
        {
            GameScr gs = GameScr.gI();
            if (gs?.zones == null || gs.numPlayer == null) return -1;
            int len = System.Math.Min(gs.zones.Length, gs.numPlayer.Length);
            int bestZone = -1;
            int bestCount = int.MaxValue;

            for (int i = 0; i < len; i++)
            {
                int z = gs.zones[i];
                if (z == currentZone) continue;
                if (IsZoneBlacklisted(mapId, z, nowMs)) continue;
                if (avoidZones != null && avoidZones.Contains(z)) continue;
                int players = gs.numPlayer[i];
                int cap = (gs.maxPlayer != null && i < gs.maxPlayer.Length) ? gs.maxPlayer[i] : 15;
                if (players >= cap) continue;
                if (maxPlayers > 0 && players >= maxPlayers) continue;
                if (players < bestCount) { bestCount = players; bestZone = z; }
            }
            return bestZone;
        }
    }
}
