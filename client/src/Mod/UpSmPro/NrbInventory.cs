using System;
using System.Collections.Generic;
using System.Text.Json;
using ModKit;

namespace Mod.UpSmPro
{
    public readonly struct MatchedItemStat
    {
        public readonly int ItemId;
        public readonly string Name;
        public readonly int Qty;
        public readonly int Slots;

        public MatchedItemStat(int itemId, string name, int qty, int slots)
        {
            ItemId = itemId;
            Name = name ?? "";
            Qty = qty;
            Slots = slots;
        }
    }

    public sealed class NrbTradeAssignment
    {
        public string SessionId = "";
        public string Role = "giver";
        public int PartnerCharId;
        public string PartnerCharName = "";
        public List<int> TargetItemIds = new List<int> { NrbInventory.ItemNrbPouchDefault };
        public List<int> StackPriorityIds = new List<int>();
        public int MaxSlots = NrbInventory.MaxTradeSlots;
        public int MeetMapId = NrbInventory.MapDaoKame;
        public int MeetZoneId = -1;
        public List<int> AvoidZones = new List<int>();
        public bool IsZonePicker;
        public string PreAction = "none";
        public int TimeoutSec = 120;
        public long AssignedAtMs;

        public bool IsGiver => string.Equals(Role, "giver", StringComparison.OrdinalIgnoreCase);

        public static NrbTradeAssignment FromJson(JsonElement o)
        {
            if (o.ValueKind != JsonValueKind.Object) return null;
            string sid = o.TryGetProperty("session_id", out var sEl) && sEl.ValueKind == JsonValueKind.String ? (sEl.GetString() ?? "").Trim() : "";
            if (string.IsNullOrEmpty(sid)) return null;
            var a = new NrbTradeAssignment
            {
                SessionId = sid,
                Role = o.TryGetProperty("role", out var rEl) && rEl.ValueKind == JsonValueKind.String ? (rEl.GetString() ?? "giver").Trim().ToLowerInvariant() : "giver",
                PartnerCharId = o.TryGetProperty("partner_char_id", out var pEl) && pEl.TryGetInt32(out int pid) ? pid : 0,
                PartnerCharName = o.TryGetProperty("partner_char_name", out var nEl) && nEl.ValueKind == JsonValueKind.String ? (nEl.GetString() ?? "").Trim() : "",
                MaxSlots = System.Math.Clamp(o.TryGetProperty("max_slots", out var mEl) && mEl.TryGetInt32(out int ms) ? ms : NrbInventory.MaxTradeSlots, 1, NrbInventory.MaxTradeSlots),
                MeetMapId = o.TryGetProperty("meet_map_id", out var mmEl) && mmEl.TryGetInt32(out int mm) ? mm : NrbInventory.MapDaoKame,
                MeetZoneId = System.Math.Clamp(o.TryGetProperty("meet_zone_id", out var mzEl) && mzEl.TryGetInt32(out int mz) ? mz : -1, -1, 99),
                IsZonePicker = o.TryGetProperty("is_zone_picker", out var zpEl) && zpEl.ValueKind == JsonValueKind.True,
                PreAction = o.TryGetProperty("pre_action", out var paEl) && paEl.ValueKind == JsonValueKind.String ? (paEl.GetString() ?? "none").Trim().ToLowerInvariant() : "none",
                TimeoutSec = System.Math.Clamp(o.TryGetProperty("timeout_sec", out var toEl) && toEl.TryGetInt32(out int to) ? to : 120, 30, 600),
                AssignedAtMs = Environment.TickCount64
            };
            if (a.MeetMapId != NrbInventory.MapDaoKame && a.MeetMapId != NrbInventory.MapSieuThi)
                a.MeetMapId = NrbInventory.MapDaoKame;

            a.TargetItemIds.Clear();
            if (o.TryGetProperty("target_item_ids", out var tEl) && tEl.ValueKind == JsonValueKind.Array)
            {
                foreach (var el in tEl.EnumerateArray())
                    if (el.TryGetInt32(out int tid) && tid >= 1 && tid <= 9999 && !a.TargetItemIds.Contains(tid))
                        a.TargetItemIds.Add(tid);
            }
            if (a.TargetItemIds.Count == 0)
                a.TargetItemIds.Add(NrbInventory.ItemNrbPouchDefault);
            if (o.TryGetProperty("stack_priority_ids", out var spEl) && spEl.ValueKind == JsonValueKind.Array)
            {
                foreach (var el in spEl.EnumerateArray())
                    if (el.TryGetInt32(out int sid2) && sid2 >= 1 && sid2 <= 9999 && !a.StackPriorityIds.Contains(sid2))
                        a.StackPriorityIds.Add(sid2);
            }
            if (o.TryGetProperty("avoid_zones", out var azEl) && azEl.ValueKind == JsonValueKind.Array)
            {
                foreach (var el in azEl.EnumerateArray())
                    if (el.TryGetInt32(out int az) && az >= 0 && az <= 99 && !a.AvoidZones.Contains(az))
                        a.AvoidZones.Add(az);
            }
            return a;
        }
    }

    /// <summary>
    /// SSOT nhận diện, bảo vệ và thống kê Túi Ngọc Rồng Băng + Ngọc Rồng Băng 1-7 sao (đồng bộ 1-1 với Rust nrb_inventory.rs).
    /// </summary>
    public static class NrbInventory
    {
        public const int ItemNrbPouchDefault = 1958;
        public const int ItemNrbBallMin = 925;
        public const int ItemNrbBallMax = 931;
        public const int OptNonTradable = 30;
        public const int MapDaoKame = 5;
        public const int MapSieuThi = 84;
        public const int MaxTradeSlots = 8;

        public static bool IsNrbPouchTemplateName(string rawName)
        {
            if (string.IsNullOrWhiteSpace(rawName)) return false;
            string compact = ModConfig.Fold(rawName).Replace(" ", "");
            return compact.Contains("tui") && compact.Contains("ngocrong") && compact.Contains("bang");
        }

        public static List<int> ResolveNrbPouchIds(UpSmProConfig cfg)
        {
            var set = new SortedSet<int>();
            if (cfg?.NrbPouchItemIds != null)
            {
                for (int i = 0; i < cfg.NrbPouchItemIds.Count; i++)
                    if (cfg.NrbPouchItemIds[i] > 0) set.Add(cfg.NrbPouchItemIds[i]);
            }
            if (set.Count == 0) set.Add(ItemNrbPouchDefault);
            if (cfg == null || cfg.AutoDetectNrbPouch)
            {
                try
                {
                    var ht = ItemTemplates.itemTemplates;
                    if (ht != null)
                    {
                        var en = ht.GetEnumerator();
                        while (en.MoveNext())
                        {
                            if (en.Value is ItemTemplate tpl && tpl.id > 0 && IsNrbPouchTemplateName(tpl.name))
                                set.Add(tpl.id);
                        }
                    }
                }
                catch { }
            }
            var outList = new List<int>(set.Count);
            foreach (int id in set) outList.Add(id);
            return outList;
        }

        public static bool IsNrbProtectedId(int tplId, IList<int> configuredPouches = null)
        {
            if (tplId == ItemNrbPouchDefault || (tplId >= ItemNrbBallMin && tplId <= ItemNrbBallMax))
                return true;
            if (configuredPouches != null)
            {
                for (int i = 0; i < configuredPouches.Count; i++)
                    if (configuredPouches[i] == tplId) return true;
            }
            return false;
        }

        public static List<MatchedItemStat> SummarizeBagItems(Item[] bag, int maxItems = 40)
        {
            var res = new List<MatchedItemStat>();
            if (bag == null || maxItems <= 0) return res;
            var map = new SortedDictionary<int, (string name, int qty, int slots)>();
            for (int i = 0; i < bag.Length; i++)
            {
                var it = bag[i];
                if (it?.template == null || it.template.id < 0 || it.quantity <= 0) continue;
                int id = it.template.id;
                string nm = string.IsNullOrEmpty(it.template.name) ? $"Item #{id}" : it.template.name;
                if (map.TryGetValue(id, out var cur))
                    map[id] = (cur.name, cur.qty + it.quantity, cur.slots + 1);
                else
                    map[id] = (nm, it.quantity, 1);
            }
            foreach (var kv in map)
            {
                if (res.Count >= maxItems) break;
                res.Add(new MatchedItemStat(kv.Key, kv.Value.name, kv.Value.qty, kv.Value.slots));
            }
            return res;
        }

        public static void CountNrbBalls(Item[] bag, Item[] box, out int totalCount, out int mask7)
        {
            totalCount = 0;
            mask7 = 0;
            CountBallsIn(bag, ref totalCount, ref mask7);
            CountBallsIn(box, ref totalCount, ref mask7);
        }

        private static void CountBallsIn(Item[] arr, ref int totalCount, ref int mask7)
        {
            if (arr == null) return;
            for (int i = 0; i < arr.Length; i++)
            {
                var it = arr[i];
                if (it?.template == null) continue;
                int id = it.template.id;
                if (id >= ItemNrbBallMin && id <= ItemNrbBallMax)
                {
                    totalCount += System.Math.Max(1, it.quantity);
                    mask7 |= 1 << (id - ItemNrbBallMin);
                }
            }
        }

        public static bool IsTradable(Item item)
        {
            if (item == null || item.template == null) return false;
            if (item.itemOption != null)
            {
                for (int i = 0; i < item.itemOption.Length; i++)
                {
                    var opt = item.itemOption[i];
                    if (opt?.optionTemplate != null && opt.optionTemplate.id == OptNonTradable)
                        return false;
                }
            }
            return true;
        }

        public static bool IsTarget(int templateId, IList<int> targetIds)
        {
            if (targetIds == null || targetIds.Count == 0) return false;
            for (int i = 0; i < targetIds.Count; i++)
                if (targetIds[i] == templateId) return true;
            return false;
        }

        public static int CountFreeSlots(Item[] arr)
        {
            if (arr == null) return 0;
            int free = 0;
            for (int i = 0; i < arr.Length; i++)
                if (arr[i] == null) free++;
            return free;
        }

        public static void CountAllPouches(Item[] arr, IList<int> targetIds, out int totalQty, out int slotCount)
        {
            totalQty = 0;
            slotCount = 0;
            if (arr == null || targetIds == null || targetIds.Count == 0) return;
            for (int i = 0; i < arr.Length; i++)
            {
                var it = arr[i];
                if (it?.template == null) continue;
                if (!IsTarget(it.template.id, targetIds)) continue;
                totalQty += System.Math.Max(1, it.quantity);
                slotCount++;
            }
        }

        public static void CountMatched(Item[] arr, IList<int> targetIds, out int totalQty, out int slotCount)
        {
            totalQty = 0;
            slotCount = 0;
            if (arr == null || targetIds == null || targetIds.Count == 0) return;
            for (int i = 0; i < arr.Length; i++)
            {
                var it = arr[i];
                if (it?.template == null) continue;
                if (!IsTarget(it.template.id, targetIds) || !IsTradable(it)) continue;
                totalQty += System.Math.Max(1, it.quantity);
                slotCount++;
            }
        }

        public static SortedDictionary<int, int> SnapshotBagCounts(Item[] bag, IList<int> targetIds)
        {
            var map = new SortedDictionary<int, int>();
            if (bag == null || targetIds == null || targetIds.Count == 0) return map;
            for (int i = 0; i < bag.Length; i++)
            {
                var it = bag[i];
                if (it?.template == null) continue;
                if (!IsTarget(it.template.id, targetIds) || !IsTradable(it)) continue;
                int id = it.template.id;
                int qty = System.Math.Max(1, it.quantity);
                map[id] = map.TryGetValue(id, out int prev) ? prev + qty : qty;
            }
            return map;
        }

        public static List<MatchedItemStat> DiffTransferred(
            SortedDictionary<int, int> before,
            SortedDictionary<int, int> after,
            bool isGiver,
            out int totalDelta)
        {
            totalDelta = 0;
            var res = new List<MatchedItemStat>();
            var keys = new SortedSet<int>();
            foreach (var k in before.Keys) keys.Add(k);
            foreach (var k in after.Keys) keys.Add(k);
            foreach (int id in keys)
            {
                int b = before.TryGetValue(id, out int bv) ? bv : 0;
                int a = after.TryGetValue(id, out int av) ? av : 0;
                int delta = isGiver ? (b - a) : (a - b);
                if (delta > 0)
                {
                    totalDelta += delta;
                    res.Add(new MatchedItemStat(id, ResolveTemplateName(id), delta, 0));
                }
            }
            return res;
        }

        public static List<MatchedItemStat> SummarizeMatched(Item[] bag, Item[] box, IList<int> targetIds, bool scanBox)
        {
            var qtyMap = new SortedDictionary<int, int>();
            var slotMap = new SortedDictionary<int, int>();
            var nameMap = new Dictionary<int, string>();
            Accumulate(bag, targetIds, qtyMap, slotMap, nameMap);
            if (scanBox) Accumulate(box, targetIds, qtyMap, slotMap, nameMap);
            var list = new List<MatchedItemStat>(qtyMap.Count);
            foreach (var kv in qtyMap)
            {
                nameMap.TryGetValue(kv.Key, out string nm);
                slotMap.TryGetValue(kv.Key, out int sl);
                list.Add(new MatchedItemStat(kv.Key, nm ?? ResolveTemplateName(kv.Key), kv.Value, sl));
            }
            return list;
        }

        private static void Accumulate(Item[] arr, IList<int> targetIds, SortedDictionary<int, int> qtyMap, SortedDictionary<int, int> slotMap, Dictionary<int, string> nameMap)
        {
            if (arr == null || targetIds == null || targetIds.Count == 0) return;
            for (int i = 0; i < arr.Length; i++)
            {
                var it = arr[i];
                if (it?.template == null) continue;
                if (!IsTarget(it.template.id, targetIds) || !IsTradable(it)) continue;
                int id = it.template.id;
                qtyMap[id] = (qtyMap.TryGetValue(id, out int q) ? q : 0) + System.Math.Max(1, it.quantity);
                slotMap[id] = (slotMap.TryGetValue(id, out int sl) ? sl : 0) + 1;
                if (!string.IsNullOrEmpty(it.template.name)) nameMap[id] = it.template.name;
            }
        }

        public static void FindMatchedBagSlots(Item[] bag, IList<int> targetIds, HashSet<int> rejectedUi, int maxSlots, List<(int arrIdx, sbyte uiIdx)> dst, IList<int> priorityIds = null)
        {
            dst.Clear();
            if (bag == null || targetIds == null || targetIds.Count == 0 || maxSlots <= 0) return;
            var rest = (priorityIds != null && priorityIds.Count > 0) ? new List<(int arrIdx, sbyte uiIdx)>() : null;
            for (int i = 0; i < bag.Length; i++)
            {
                var it = bag[i];
                if (it?.template == null) continue;
                if (!IsTarget(it.template.id, targetIds) || !IsTradable(it)) continue;
                sbyte ui = (sbyte)i;
                if (rejectedUi != null && rejectedUi.Contains(ui)) continue;
                if (rest != null)
                {
                    if (IsTarget(it.template.id, priorityIds))
                    {
                        if (dst.Count < maxSlots) dst.Add((i, ui));
                    }
                    else rest.Add((i, ui));
                }
                else
                {
                    dst.Add((i, ui));
                    if (dst.Count >= maxSlots) break;
                }
            }
            if (rest != null)
            {
                for (int i = 0; i < rest.Count && dst.Count < maxSlots; i++) dst.Add(rest[i]);
            }
        }

        public static List<int> CollectBagStackableIds(Item[] bag, IList<int> targetIds)
        {
            var list = new List<int>();
            if (bag == null || targetIds == null || targetIds.Count == 0) return list;
            for (int i = 0; i < bag.Length; i++)
            {
                var it = bag[i];
                if (it?.template == null) continue;
                int tid = it.template.id;
                if (!IsTarget(tid, targetIds) || !IsTradable(it)) continue;
                bool stackable = it.template.isUpToUp || it.quantity > 1;
                int maxSafe = tid == 457 ? 4500 : 45;
                if (stackable && it.quantity < maxSafe && !list.Contains(tid))
                    list.Add(tid);
            }
            list.Sort();
            return list;
        }

        public static int FindFirstMatchedSlot(Item[] arr, IList<int> targetIds, HashSet<int> skipSlots = null)
        {
            if (arr == null || targetIds == null || targetIds.Count == 0) return -1;
            for (int i = 0; i < arr.Length; i++)
            {
                if (skipSlots != null && skipSlots.Contains(i)) continue;
                var it = arr[i];
                if (it?.template == null) continue;
                if (IsTarget(it.template.id, targetIds) && IsTradable(it))
                    return i;
            }
            return -1;
        }

        public static string ResolveTemplateName(int templateId)
        {
            try
            {
                var tpl = ItemTemplates.get((short)templateId);
                if (tpl != null && !string.IsNullOrEmpty(tpl.name)) return tpl.name;
            }
            catch { }
            return "";
        }
    }
}
