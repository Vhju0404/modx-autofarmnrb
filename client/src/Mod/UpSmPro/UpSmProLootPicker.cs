using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSmPro
{
    public enum LootStepKind
    {
        None = 0,
        MovedToItem = 1,
        Picked = 2
    }

    /// <summary>
    /// Bộ nhặt đồ hợp nhất (SSOT) chống spam loot_rare và chống đứng xa gọi pickItem khi không có Bùa Thu Hút:
    /// - Tầm nhặt trực tiếp <= 36px (khớp chuẩn <= 40px của GameScr.cs:4328).
    /// - Tách riêng 2 tick: Tick 1 áp sát/blink tới đúng (it.x, it.y) không snapFloor -> Tick 2 gửi pickItem(id).
    /// - Đồ hiếm (NRB / Thỏi vàng): chỉ phát sự kiện loot_rare ĐÚNG 1 LẦN sau khi server xác nhận item đã biến mất khỏi mặt đất.
    /// - Blacklist 15s sau 4 lần thử hụt cùng itemMapID để không bao giờ kẹt nhặt.
    /// </summary>
    public sealed class UpSmProLootPicker
    {
        public const int MeleePickRangePx = 36;
        public const int MaxAttemptsPerItem = 4;
        public const long ItemBlacklistMs = 15_000L;
        public const long PickCooldownMs = 320L;

        private readonly Dictionary<int, int> pickAttempts = new Dictionary<int, int>();
        private readonly Dictionary<int, int> moveAttempts = new Dictionary<int, int>();
        private readonly Dictionary<int, long> blacklistUntilMs = new Dictionary<int, long>();
        private readonly HashSet<int> reportedRareIds = new HashSet<int>();
        private readonly HashSet<int> countedGemIds = new HashSet<int>();
        private long lastPickSentAtMs;
        private int pendingRareItemId = -1;
        private string pendingRareName = "";
        private long pendingRareSentAtMs;

        public void ResetForMapChange()
        {
            pickAttempts.Clear();
            moveAttempts.Clear();
            blacklistUntilMs.Clear();
            reportedRareIds.Clear();
            countedGemIds.Clear();
            lastPickSentAtMs = 0;
            pendingRareItemId = -1;
            pendingRareName = "";
            pendingRareSentAtMs = 0;
        }

        public bool IsBlacklisted(int itemMapId, long nowMs)
        {
            if (!blacklistUntilMs.TryGetValue(itemMapId, out long until)) return false;
            if (nowMs >= until)
            {
                blacklistUntilMs.Remove(itemMapId);
                pickAttempts.Remove(itemMapId);
                moveAttempts.Remove(itemMapId);
                return false;
            }
            return true;
        }

        public int GetAttempts(int itemMapId) => pickAttempts.TryGetValue(itemMapId, out int c) ? c : 0;

        /// <summary>Thuần logic: quyết định hành động cho 1 item mục tiêu (test độc lập được).</summary>
        public static LootStepKind DecideActionForItem(int dx, int dy, bool isRare, bool tdltActive, int prevAttempts)
        {
            if (dx <= MeleePickRangePx && dy <= MeleePickRangePx)
                return LootStepKind.Picked;
            if (isRare)
                return LootStepKind.MovedToItem;
            if (tdltActive && prevAttempts == 0)
                return LootStepKind.Picked;
            return LootStepKind.MovedToItem;
        }

        /// <summary>Xác nhận item hiếm vừa nhặt đã biến mất khỏi danh sách đất -> chỉ trả tên ĐÚNG 1 lần.</summary>
        public bool TryConfirmPendingRare(bool stillOnGround, long nowMs, out string confirmedRareName)
        {
            confirmedRareName = "";
            if (pendingRareItemId < 0) return false;
            if (!stillOnGround)
            {
                int id = pendingRareItemId;
                string nm = pendingRareName;
                pendingRareItemId = -1;
                pendingRareName = "";
                pendingRareSentAtMs = 0;
                if (reportedRareIds.Add(id))
                {
                    confirmedRareName = nm;
                    return true;
                }
                return false;
            }
            if (nowMs - pendingRareSentAtMs >= 5000L)
            {
                pendingRareItemId = -1;
                pendingRareName = "";
                pendingRareSentAtMs = 0;
            }
            return false;
        }

        public void RecordPickAttempt(int itemMapId, bool isRare, string itemName, long nowMs)
        {
            int next = GetAttempts(itemMapId) + 1;
            pickAttempts[itemMapId] = next;
            lastPickSentAtMs = nowMs;
            if (next >= MaxAttemptsPerItem)
                blacklistUntilMs[itemMapId] = nowMs + ItemBlacklistMs;
            if (isRare && !reportedRareIds.Contains(itemMapId))
            {
                pendingRareItemId = itemMapId;
                pendingRareName = string.IsNullOrEmpty(itemName) ? $"Item #{itemMapId}" : itemName;
                pendingRareSentAtMs = nowMs;
            }
        }

        public LootStepKind TryStep(
            Char me, UpSmProConfig cfg, UpSmProStats stats, bool tdltActive, bool hasMobInRange, long nowMs,
            out string confirmedRareMsg)
        {
            confirmedRareMsg = "";
            if (me == null || GameScr.vItemMap == null) return LootStepKind.None;

            if (pendingRareItemId >= 0)
            {
                bool foundPending = false;
                for (int i = 0; i < GameScr.vItemMap.size(); i++)
                {
                    if (GameScr.vItemMap.elementAt(i) is ItemMap chk && chk.itemMapID == pendingRareItemId)
                    { foundPending = true; break; }
                }
                if (TryConfirmPendingRare(foundPending, nowMs, out string okRare))
                {
                    confirmedRareMsg = okRare;
                    stats?.RecordLoot(true, false, false);
                }
            }

            int freeSlots = GameOps.FreeBagSlots();
            int reserveSlots = System.Math.Max(1, cfg?.NrbMinFreeBagSlots ?? 2);
            int normalMaxDist = tdltActive ? (hasMobInRange ? 180 : 10_000) : 160;
            const int rareMaxDist = 10_000;

            ItemMap best = null;
            int bestDist = int.MaxValue;
            bool bestRare = false;
            bool bestGem = false;

            for (int i = 0; i < GameScr.vItemMap.size(); i++)
            {
                if (GameScr.vItemMap.elementAt(i) is not ItemMap it || it.template == null) continue;
                if (it.playerId != -1 && it.playerId != me.charID) continue;
                if (IsBlacklisted(it.itemMapID, nowMs)) continue;
                if (!UpSmProCombatHelper.ShouldPickItemMap(it, cfg, out bool isRare, out bool isGem, out bool consumesSlot)) continue;
                if (consumesSlot && (freeSlots == 0 || (freeSlots <= reserveSlots && !isRare))) continue;

                int dist = System.Math.Abs(me.cx - it.x) + System.Math.Abs(me.cy - it.y);
                int limit = isRare ? rareMaxDist : (isGem && tdltActive ? 10_000 : normalMaxDist);
                if (dist > limit) continue;

                if (isRare && !bestRare) { best = it; bestDist = dist; bestRare = true; bestGem = isGem; continue; }
                if (isRare == bestRare && dist < bestDist) { best = it; bestDist = dist; bestRare = isRare; bestGem = isGem; }
            }

            if (best == null) return LootStepKind.None;

            int dx = System.Math.Abs(me.cx - best.x);
            int dy = System.Math.Abs(me.cy - best.y);
            LootStepKind decision = DecideActionForItem(dx, dy, bestRare, tdltActive, GetAttempts(best.itemMapID));

            if (decision == LootStepKind.MovedToItem)
            {
                // Nếu là đồ thường và đang có quái sát mặt ở ngoài 180px -> nhường đánh quái trước
                if (!bestRare && hasMobInRange && bestDist > 180)
                    return LootStepKind.None;
                bool moved = tdltActive
                    ? GameOps.InstantBlinkTo(best.x, best.y, snapFloor: false)
                    : GameOps.TeleportTo(best.x, best.y, snapFloor: false, maxHopPx: 108);
                if (moved)
                {
                    int mv = (moveAttempts.TryGetValue(best.itemMapID, out int curMv) ? curMv : 0) + 1;
                    moveAttempts[best.itemMapID] = mv;
                    if (mv >= 12) blacklistUntilMs[best.itemMapID] = nowMs + ItemBlacklistMs;
                }
                // Trả MovedToItem cho đồ hiếm (và khi vừa bước tới đồ thường) để tick kế tiếp gửi pickItem sạch 2 tick riêng!
                return (moved || bestRare) ? LootStepKind.MovedToItem : LootStepKind.None;
            }

            if (lastPickSentAtMs > 0 && nowMs - lastPickSentAtMs < PickCooldownMs)
                return LootStepKind.None;
            if (!ActionGate.TryPass(ActionChannel.Item, nowMs))
                return LootStepKind.None;

            Service.gI().pickItem(best.itemMapID);
            if (bestGem && countedGemIds.Add(best.itemMapID))
                stats?.RecordLoot(false, false, true);
            string nm = best.template?.name ?? $"Item #{best.template?.id}";
            RecordPickAttempt(best.itemMapID, bestRare, nm, nowMs);
            return LootStepKind.Picked;
        }
    }
}
