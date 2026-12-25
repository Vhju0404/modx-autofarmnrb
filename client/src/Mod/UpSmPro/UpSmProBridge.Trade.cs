using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using System.Text.Json;
using Mod.Core;
using ModKit;

namespace Mod.UpSmPro
{
    public sealed partial class UpSmProBridge
    {
        public void SendInventorySynced(bool storageFull, bool bagBlockedFull, string reason, UpSmProConfig cfg)
        {
            Char me = GameOps.Me;
            bool inGame = GameOps.InGame && me != null;
            var pouchIds = NrbInventory.ResolveNrbPouchIds(cfg);
            NrbInventory.CountMatched(inGame ? me.arrItemBag : null, pouchIds, out int bagQty, out int bagSlots);
            NrbInventory.CountMatched(inGame ? me.arrItemBox : null, pouchIds, out int boxQty, out int boxSlots);
            int bagFree = inGame ? NrbInventory.CountFreeSlots(me.arrItemBag) : 0;
            int boxFree = inGame ? NrbInventory.CountFreeSlots(me.arrItemBox) : 0;
            var matched = inGame ? NrbInventory.SummarizeMatched(me.arrItemBag, me.arrItemBox, pouchIds, cfg?.ScanBox ?? true) : new List<MatchedItemStat>();
            var stackIds = inGame ? NrbInventory.CollectBagStackableIds(me.arrItemBag, pouchIds) : new List<int>();

            using var ms = new MemoryStream(1024);
            using (var w = new Utf8JsonWriter(ms))
            {
                w.WriteStartObject();
                w.WriteString("type", "inventory_synced");
                w.WriteString("account_id", ModConfig.AccountId ?? "");
                w.WriteString("username", ModConfig.Username ?? "");
                w.WritePropertyName("payload");
                w.WriteStartObject();
                w.WriteNumber("char_id", inGame ? me.charID : 0);
                w.WriteString("char_name", inGame ? (me.cName ?? "") : "");
                w.WriteNumber("bag_matched_qty", bagQty);
                w.WriteNumber("bag_matched_slots", bagSlots);
                w.WriteNumber("box_matched_qty", boxQty);
                w.WriteNumber("box_matched_slots", boxSlots);
                w.WriteNumber("bag_free", bagFree);
                w.WriteNumber("box_free", boxFree);
                WriteMatchedItems(w, "matched_items", matched);
                if (stackIds.Count > 0)
                {
                    w.WriteStartArray("bag_stackable_ids");
                    for (int i = 0; i < stackIds.Count; i++) w.WriteNumberValue(stackIds[i]);
                    w.WriteEndArray();
                }
                w.WriteBoolean("storage_full", storageFull);
                w.WriteBoolean("bag_blocked_full", bagBlockedFull);
                w.WriteBoolean("ready_to_sleep", false);
                w.WriteString("reason", reason ?? "");
                w.WriteEndObject();
                w.WriteEndObject();
            }
            EnqueueRaw(Encoding.UTF8.GetString(ms.ToArray()));
        }

        public void SendTradeProgress(
            string sessionId, string stage, int actualQty, List<MatchedItemStat> transferredItems,
            int giverAfterBagQty, int giverAfterBoxQty, int giverBagFree,
            int receiverAfterBag, int receiverAfterBox, int receiverBagFree, int receiverBoxFree,
            string reason,
            int giverAfterBagSlots = 0, int giverAfterBoxSlots = 0, int receiverBagMatchedSlots = 0)
        {
            using var ms = new MemoryStream(1024);
            using (var w = new Utf8JsonWriter(ms))
            {
                w.WriteStartObject();
                w.WriteString("type", "trade_progress");
                w.WriteString("account_id", ModConfig.AccountId ?? "");
                w.WriteString("username", ModConfig.Username ?? "");
                w.WritePropertyName("payload");
                w.WriteStartObject();
                w.WriteString("session_id", sessionId ?? "");
                w.WriteString("stage", stage ?? "");
                if (actualQty > 0) w.WriteNumber("actual_qty", actualQty);
                if (transferredItems != null && transferredItems.Count > 0)
                    WriteMatchedItems(w, "transferred_items", transferredItems);
                if (giverAfterBagQty > 0) w.WriteNumber("giver_after_bag_qty", giverAfterBagQty);
                if (giverAfterBagSlots > 0) w.WriteNumber("giver_after_bag_slots", giverAfterBagSlots);
                if (giverAfterBoxQty > 0) w.WriteNumber("giver_after_box_qty", giverAfterBoxQty);
                if (giverAfterBoxSlots > 0) w.WriteNumber("giver_after_box_slots", giverAfterBoxSlots);
                if (giverBagFree > 0) w.WriteNumber("giver_bag_free", giverBagFree);
                if (receiverAfterBag > 0) w.WriteNumber("receiver_after_bag", receiverAfterBag);
                if (receiverAfterBox > 0) w.WriteNumber("receiver_after_box", receiverAfterBox);
                if (receiverBagMatchedSlots > 0) w.WriteNumber("receiver_bag_matched_slots", receiverBagMatchedSlots);
                if (receiverBagFree > 0) w.WriteNumber("receiver_bag_free", receiverBagFree);
                if (receiverBoxFree > 0) w.WriteNumber("receiver_box_free", receiverBoxFree);
                if (!string.IsNullOrEmpty(reason)) w.WriteString("reason", reason);
                w.WriteEndObject();
                w.WriteEndObject();
            }
            EnqueueRaw(Encoding.UTF8.GetString(ms.ToArray()));
        }

        public void SendMeetZoneLocked(string sessionId, int meetMapId, int meetZoneId, int zonePlayers, int zoneMax)
        {
            using var ms = new MemoryStream(256);
            using (var w = new Utf8JsonWriter(ms))
            {
                w.WriteStartObject();
                w.WriteString("type", "meet_zone_locked");
                w.WriteString("account_id", ModConfig.AccountId ?? "");
                w.WritePropertyName("payload");
                w.WriteStartObject();
                w.WriteString("session_id", sessionId ?? "");
                w.WriteNumber("meet_map_id", meetMapId);
                w.WriteNumber("meet_zone_id", meetZoneId);
                w.WriteNumber("zone_players", zonePlayers);
                w.WriteNumber("zone_max", zoneMax);
                w.WriteEndObject();
                w.WriteEndObject();
            }
            EnqueueRaw(Encoding.UTF8.GetString(ms.ToArray()));
        }

        public void SendMeetZoneFailed(string sessionId, int meetMapId, int meetZoneId, string reason)
        {
            using var ms = new MemoryStream(256);
            using (var w = new Utf8JsonWriter(ms))
            {
                w.WriteStartObject();
                w.WriteString("type", "meet_zone_failed");
                w.WriteString("account_id", ModConfig.AccountId ?? "");
                w.WritePropertyName("payload");
                w.WriteStartObject();
                w.WriteString("session_id", sessionId ?? "");
                w.WriteNumber("meet_map_id", meetMapId);
                w.WriteNumber("meet_zone_id", meetZoneId);
                w.WriteString("reason", reason ?? "");
                w.WriteEndObject();
                w.WriteEndObject();
            }
            EnqueueRaw(Encoding.UTF8.GetString(ms.ToArray()));
        }

        private static void WriteMatchedItems(Utf8JsonWriter w, string propName, List<MatchedItemStat> list)
        {
            w.WritePropertyName(propName);
            w.WriteStartArray();
            if (list != null)
            {
                for (int i = 0; i < list.Count; i++)
                {
                    var it = list[i];
                    w.WriteStartObject();
                    w.WriteNumber("item_id", it.ItemId);
                    if (!string.IsNullOrEmpty(it.Name)) w.WriteString("name", it.Name);
                    w.WriteNumber("qty", it.Qty);
                    w.WriteEndObject();
                }
            }
            w.WriteEndArray();
        }
    }
}
