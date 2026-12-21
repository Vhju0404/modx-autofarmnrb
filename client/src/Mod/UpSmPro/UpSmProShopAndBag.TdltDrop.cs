using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSmPro
{
    /// <summary>
    /// Phần mở rộng SSOT cho UpSmProShopAndBag:
    /// - Kiểm tra thời gian còn lại thật (OPT 1 / OPT 9) trên TĐLT (#521/#1523/#1524) + fallback sau 2 lần dùng thất bại.
    /// - Blacklist (slot, templateId) không thể vứt (chống nghẽn đầu hàng đợi trên item sự kiện / NR 6-7 sao).
    /// </summary>
    public sealed partial class UpSmProShopAndBag
    {
        public const int OptUseMinutes = 1;
        public const int OptEffectMinutes = 9;
        public const long UndroppableBlacklistMs = 300_000L; // 5 phút
        public const long DropConfirmTimeoutMs = 1_800L;
        public const long DropPostConfirmVerifyMs = 1_800L;

        private int tdltUseFailSlot = -1;
        private int tdltUseFailCount;
        private int tdltMinsBeforeBuy = -1;
        private int tdltSlotsBeforeBuy = -1;
        private bool tdltTriedAltBuyType;

        private int pendingDropTemplateId = -1;
        private int pendingDropQty;
        private bool pendingDropConfirmed;
        private readonly Dictionary<long, long> undroppableUntilMs = new Dictionary<long, long>();

        private static long DropBlacklistKey(int slotIdx, int templateId)
            => ((long)slotIdx << 32) | (uint)templateId;

        /// <summary>
        /// Trả về số phút còn lại của vật phẩm TĐLT theo option thật (OPT 1 / OPT 9).
        /// Nếu item không có option thời gian nào -> trả -1 (không rõ phút, dựa vào trạng thái kích hoạt).
        /// </summary>
        public static int GetTdltRemainingMinutes(Item item)
        {
            if (item?.template == null || item.quantity <= 0 || !IsTdltItemId(item.template.id))
                return 0;
            if (item.itemOption == null || item.itemOption.Length == 0)
                return -1;
            int found = -1;
            for (int i = 0; i < item.itemOption.Length; i++)
            {
                ItemOption opt = item.itemOption[i];
                int oid = opt?.optionTemplate != null ? opt.optionTemplate.id : -1;
                if (oid == OptUseMinutes || oid == OptEffectMinutes)
                {
                    if (opt.param > found) found = opt.param;
                }
            }
            return found;
        }

        /// <summary>Tổng số phút TĐLT đang có trong hành trang (item có OPT 1/9 >= 0).</summary>
        public static int GetTotalTdltMinutes(Char me)
        {
            Item[] bag = me?.arrItemBag;
            if (bag == null) return 0;
            int total = 0;
            for (int i = 0; i < bag.Length; i++)
            {
                Item it = bag[i];
                if (it?.template == null || !IsTdltItemId(it.template.id)) continue;
                int mins = GetTdltRemainingMinutes(it);
                if (mins > 0) total += mins;
            }
            return total;
        }

        public static int CountAnyTdltSlots(Char me)
        {
            Item[] bag = me?.arrItemBag;
            if (bag == null) return 0;
            int cnt = 0;
            for (int i = 0; i < bag.Length; i++)
                if (bag[i]?.template != null && bag[i].quantity > 0 && IsTdltItemId(bag[i].template.id)) cnt++;
            return cnt;
        }

        /// <summary>SSOT: item TĐLT dùng được chỉ khi không hết phút (mins != 0) và chưa quá 2 lần kích hoạt trượt.</summary>
        public static bool IsTdltItemUsable(Item item, bool exhaustedByFailedUse = false)
        {
            if (item?.template == null || item.quantity <= 0 || !IsTdltItemId(item.template.id))
                return false;
            int mins = GetTdltRemainingMinutes(item);
            if (mins == 0) return false;
            if (mins > 0) return true;
            return !exhaustedByFailedUse;
        }

        public int FindUsableTdltBagIndex(Char me, int preferredId)
        {
            Item[] bag = me?.arrItemBag;
            if (bag == null) return -1;
            int[] order = preferredId > 0
                ? new[] { preferredId, UpSmProConfig.ItemTdlt, UpSmProConfig.ItemTdlt2, UpSmProConfig.ItemTdlt3 }
                : new[] { UpSmProConfig.ItemTdlt, UpSmProConfig.ItemTdlt2, UpSmProConfig.ItemTdlt3 };
            for (int k = 0; k < order.Length; k++)
            {
                int targetId = order[k];
                if (targetId <= 0) continue;
                for (int i = 0; i < bag.Length; i++)
                {
                    Item it = bag[i];
                    if (it?.template == null || it.template.id != targetId) continue;
                    bool exhausted = (i == tdltUseFailSlot && tdltUseFailCount >= 2);
                    if (IsTdltItemUsable(it, exhausted)) return i;
                }
            }
            return -1;
        }

        public void ResetTdltUseFailure()
        {
            tdltUseFailSlot = -1;
            tdltUseFailCount = 0;
        }

        public void ClearUndroppableBlacklist()
        {
            undroppableUntilMs.Clear();
            ResetPendingDrop();
        }

        private void ResetPendingDrop()
        {
            pendingDropSlot = -1;
            pendingDropTemplateId = -1;
            pendingDropQty = 0;
            pendingDropSentAtMs = 0;
            pendingDropConfirmed = false;
        }

        public bool IsUndroppableBlacklisted(int slotIdx, int templateId, long nowMs)
        {
            long key = DropBlacklistKey(slotIdx, templateId);
            if (!undroppableUntilMs.TryGetValue(key, out long until)) return false;
            if (nowMs >= until)
            {
                undroppableUntilMs.Remove(key);
                return false;
            }
            return true;
        }

        public void BlacklistUndroppable(int slotIdx, int templateId, long nowMs)
        {
            if (slotIdx < 0 || templateId <= 0) return;
            undroppableUntilMs[DropBlacklistKey(slotIdx, templateId)] = nowMs + UndroppableBlacklistMs;
        }

        public static bool IsDropRejectedMessage(string text)
        {
            if (string.IsNullOrWhiteSpace(text)) return false;
            string c = ModConfig.Fold(text).Replace(" ", "");
            return c.Contains("khongthevut", StringComparison.Ordinal)
                || c.Contains("khongvutduoc", StringComparison.Ordinal)
                || c.Contains("khongthebo", StringComparison.Ordinal)
                || c.Contains("khongthehuy", StringComparison.Ordinal)
                || c.Contains("vatphamsukien", StringComparison.Ordinal)
                || c.Contains("cannotdrop", StringComparison.Ordinal);
        }

        public int FindNextDroppableBagIndex(Char me, UpSmProConfig cfg, long nowMs)
        {
            Item[] bag = me?.arrItemBag;
            if (bag == null || cfg?.DropItemIds == null || cfg.DropItemIds.Count == 0) return -1;
            for (int i = 0; i < bag.Length; i++)
            {
                if (!IsBagSlotAllowedToDrop(me, i, cfg)) continue;
                int tplId = bag[i].template.id;
                if (IsUndroppableBlacklisted(i, tplId, nowMs)) continue;
                return i;
            }
            return -1;
        }

        private void TickAutoDropItems(Char me, UpSmProConfig cfg, long nowMs)
        {
            Item[] bag = me?.arrItemBag;
            if (pendingDropSlot >= 0)
            {
                Item cur = (bag != null && pendingDropSlot < bag.Length) ? bag[pendingDropSlot] : null;
                bool removedOrShrunk = cur?.template == null
                    || cur.template.id != pendingDropTemplateId
                    || cur.quantity < pendingDropQty;
                if (removedOrShrunk)
                {
                    // Vứt thành công -> mở ngay cho slot tiếp theo!
                    ResetPendingDrop();
                }
                else
                {
                    long limit = pendingDropConfirmed ? DropPostConfirmVerifyMs : DropConfirmTimeoutMs;
                    if (nowMs - pendingDropSentAtMs >= limit)
                    {
                        BlacklistUndroppable(pendingDropSlot, pendingDropTemplateId, nowMs);
                        ResetPendingDrop();
                    }
                }
            }

            if (cfg.AutoDropItems && cfg.DropItemIds != null && cfg.DropItemIds.Count > 0
                && pendingDropSlot < 0 && nowMs - lastDropAtMs >= 550L)
            {
                int dIdx = FindNextDroppableBagIndex(me, cfg, nowMs);
                if (dIdx >= 0 && bag != null && dIdx < bag.Length && bag[dIdx]?.template != null
                    && ActionGate.TryPass(ActionChannel.Item, nowMs))
                {
                    pendingDropSlot = dIdx;
                    pendingDropTemplateId = bag[dIdx].template.id;
                    pendingDropQty = bag[dIdx].quantity;
                    pendingDropSentAtMs = nowMs;
                    pendingDropConfirmed = false;
                    lastDropAtMs = nowMs;
                    Service.gI().useItem(1, 1, (sbyte)dIdx, -1);
                }
            }
        }

        public static int FindStorableBagIndex(Char me, UpSmProConfig cfg)
        {
            Item[] bag = me?.arrItemBag;
            if (bag == null) return -1;
            for (int i = 0; i < bag.Length; i++)
            {
                Item it = bag[i];
                if (it?.template == null) continue;
                bool isSkh = cfg.KeepAllSkh && GameOps.IsSkhItem(it);
                bool isStar = cfg.MinKeepStars > 0 && UpSmProCombatHelper.GetItemStarCount(it) >= cfg.MinKeepStars;
                if (isSkh || isStar) return i;
            }
            return -1;
        }

        public static bool IsPorataId(int tplId)
            => tplId == UpSmProConfig.ItemPorata1 || tplId == UpSmProConfig.ItemPorata2 || tplId == UpSmProConfig.ItemPorata3;

        public static bool IsProtectedDropItem(int tplId, int itemType)
        {
            if (itemType == 6) return true; // Đậu thần
            return tplId == UpSmProConfig.ItemPorata1
                || tplId == UpSmProConfig.ItemPorata2
                || tplId == UpSmProConfig.ItemPorata3
                || tplId == UpSmProConfig.ItemGoldBar
                || IsTdltItemId(tplId)
                || tplId == UpSmProConfig.ItemNhoTim
                || tplId == UpSmProConfig.ItemNhoXanh
                || tplId == 193
                || tplId == 194;
        }

        public static int PickPorataBagIndex()
        {
            int p3 = GameOps.FindBagIndexByTemplate(UpSmProConfig.ItemPorata3);
            if (p3 >= 0) return p3;
            int p2 = GameOps.FindBagIndexByTemplate(UpSmProConfig.ItemPorata2);
            if (p2 >= 0) return p2;
            return GameOps.FindBagIndexByTemplate(UpSmProConfig.ItemPorata1);
        }

        public static bool HasActiveItemTimeIcon(int iconId)
        {
            if (iconId <= 0 || Char.vItemTime == null) return false;
            for (int i = 0; i < Char.vItemTime.size(); i++)
            {
                if (Char.vItemTime.elementAt(i) is ItemTime it && it.idIcon == iconId)
                    return true;
            }
            return false;
        }

        public static bool IsBagSlotAllowedToDrop(Char me, int slotIdx, UpSmProConfig cfg)
        {
            Item[] bag = me?.arrItemBag;
            if (bag == null || slotIdx < 0 || slotIdx >= bag.Length || cfg?.DropItemIds == null || cfg.DropItemIds.Count == 0)
                return false;
            Item it = bag[slotIdx];
            if (it?.template == null || it.quantity <= 0) return false;
            int tplId = it.template.id;
            if (!cfg.DropItemIds.Contains(tplId)) return false;
            int type = it.template.type;
            if (IsProtectedDropItem(tplId, type) || NrbInventory.IsNrbProtectedId(tplId, cfg.NrbPouchItemIds)) return false;
            if (GameOps.IsSkhItem(it)) return false;
            if (type >= 0 && type <= 4 && UpSmProCombatHelper.GetItemStarCount(it) >= cfg.MinKeepStars) return false;
            return true;
        }

        public static int FindDroppableBagIndex(Char me, UpSmProConfig cfg)
        {
            Item[] bag = me?.arrItemBag;
            if (bag == null || cfg?.DropItemIds == null || cfg.DropItemIds.Count == 0) return -1;
            for (int i = 0; i < bag.Length; i++)
            {
                if (IsBagSlotAllowedToDrop(me, i, cfg)) return i;
            }
            return -1;
        }

        public static int FindTrashBagIndex(Char me, UpSmProConfig cfg)
        {
            Item[] bag = me?.arrItemBag;
            if (bag == null) return -1;
            for (int i = 0; i < bag.Length; i++)
            {
                Item it = bag[i];
                if (it?.template == null) continue;
                if (NrbInventory.IsNrbProtectedId(it.template.id, cfg.NrbPouchItemIds)) continue;
                int type = it.template.type;
                if (type < 0 || type > 4) continue;
                if (GameOps.IsSkhItem(it)) continue;
                if (UpSmProCombatHelper.GetItemStarCount(it) >= cfg.MinKeepStars) continue;
                return i;
            }
            return -1;
        }

        private static int PickGrapeBagIndex(string pref)
        {
            if (pref == "purple")
            {
                int p = GameOps.FindBagIndexByTemplate(UpSmProConfig.ItemNhoTim);
                return p >= 0 ? p : GameOps.FindBagIndexByTemplate(UpSmProConfig.ItemNhoXanh);
            }
            if (pref == "green")
            {
                int g = GameOps.FindBagIndexByTemplate(UpSmProConfig.ItemNhoXanh);
                return g >= 0 ? g : GameOps.FindBagIndexByTemplate(UpSmProConfig.ItemNhoTim);
            }
            int gAuto = GameOps.FindBagIndexByTemplate(UpSmProConfig.ItemNhoXanh);
            return gAuto >= 0 ? gAuto : GameOps.FindBagIndexByTemplate(UpSmProConfig.ItemNhoTim);
        }
    }
}
