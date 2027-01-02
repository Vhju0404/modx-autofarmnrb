using System.Collections.Generic;

namespace Mod.UpSmPro
{
    /// <summary>
    /// Chống kẹt quái khi farm chay không TĐLT: blacklist tạm 12s những quái không thể tiếp cận
    /// sau 14 nhịp di chuyển hoặc đánh hụt 6 lần liên tiếp để lập tức đổi sang quái khác.
    /// </summary>
    public sealed class UpSmProMobWatchdog
    {
        public const int MaxMoveStuckTicks = 14;
        public const int MaxMissesBeforeBlacklist = 6;
        public const long BlacklistDurationMs = 12_000L;

        private readonly Dictionary<int, long> blockedUntilMs = new Dictionary<int, long>();

        public void Reset() => blockedUntilMs.Clear();

        public void Blacklist(int mobId, long nowMs)
            => blockedUntilMs[mobId] = nowMs + BlacklistDurationMs;

        public void Blacklist(int mobId, long nowMs, long ttlMs)
            => blockedUntilMs[mobId] = nowMs + ttlMs;

        public void Unblacklist(int mobId)
            => blockedUntilMs.Remove(mobId);

        public bool IsBlocked(int mobId, long nowMs)
        {
            if (!blockedUntilMs.TryGetValue(mobId, out long until)) return false;
            if (nowMs >= until)
            {
                blockedUntilMs.Remove(mobId);
                return false;
            }
            return true;
        }

        public List<Mob> FilterReachable(List<Mob> mobs, long nowMs)
        {
            if (mobs == null || mobs.Count == 0 || blockedUntilMs.Count == 0) return mobs;
            var filtered = new List<Mob>(mobs.Count);
            for (int i = 0; i < mobs.Count; i++)
            {
                if (!IsBlocked(mobs[i].mobId, nowMs))
                    filtered.Add(mobs[i]);
            }
            return filtered.Count > 0 ? filtered : mobs;
        }
    }
}
