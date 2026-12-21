// Tab Auto Gom Túi Ngọc Rồng Băng về 1 Acc Nhận (khóa cứng CharID, phiên live, hàng đợi & lịch sử)
window.TAB_GOM = {
  _mounted: false,

  render(force = false) {
    const el = document.getElementById("tab-gom");
    if (!el) return;
    const snap = APP_STATE.snapshot;
    const cfg = snap.settings || {};

    if (!this._mounted || (force && !APP_STATE.dirtyTabs.gom)) {
      this._mounted = true;
      const pouchIdsStr = (cfg.nrb_pouch_item_ids && cfg.nrb_pouch_item_ids.length
        ? cfg.nrb_pouch_item_ids
        : [1958]).join(",");

      el.innerHTML = `
        <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;margin-bottom:10px">
          <div class="text-dim">Cài đặt chỉ tiêu <strong>2 túi/ngày</strong> &amp; gom tự động về <strong>1 Acc Nhận</strong> cùng Server (khóa cứng CharID chống GD nhầm).</div>
          <div style="display:flex;gap:6px;flex-wrap:wrap">
            <button class="btn btn-sm" onclick="TAB_GOM.gomNowAll()" title="Đưa toàn bộ acc Farm đang có Túi NRB vào hàng đợi gom ngay">📦 Gom Ngay Hết</button>
            <button class="btn btn-sm btn-danger" onclick="TAB_GOM.cancelAll()" title="Hủy toàn bộ phiên giao dịch và hàng đợi hiện tại">⏹ Hủy Hết GD</button>
            <button class="btn btn-primary" onclick="TAB_GOM.save()">💾 Lưu Cấu Hình NR Băng &amp; Gom</button>
          </div>
        </div>

        <div class="pro-card">
          <div class="pro-card-hdr">
            <span class="pro-card-title">❄️ 1. Cấu Hình Farm Bộ NR Băng &amp; Auto Gom Túi</span>
            <span class="badge badge-live" id="gDetectedBadge">ID đang nhận diện: ${(snap.detected_nrb_ids || [1958]).join(", ")}</span>
          </div>
          <div class="form-grid">
            <div class="form-field">
              <label>Chỉ tiêu Túi NR Băng / acc / ngày</label>
              <input id="gTargetPouches" type="number" min="1" max="50" value="${cfg.nrb_target_pouches || 2}" />
            </div>
            <div class="form-field">
              <label>ID Túi NR Băng (cách nhau dấu phẩy)</label>
              <input id="gPouchIds" value="${FMT.esc(pouchIdsStr)}" placeholder="1958" />
            </div>
            <div class="form-field">
              <label>Giữ trống tối thiểu N ô hành trang</label>
              <input id="gMinBagSlots" type="number" min="1" max="10" value="${cfg.nrb_min_free_bag_slots ?? 2}" />
            </div>
            <div class="form-field">
              <label>Map hẹn Giao Dịch</label>
              <select id="gMeetMap">
                <option value="5" ${(cfg.meet_map_id || 5) === 5 ? "selected" : ""}>🏝 Đảo Kamê (Map 5)</option>
                <option value="84" ${cfg.meet_map_id === 84 ? "selected" : ""}>🏪 Siêu Thị (Map 84)</option>
              </select>
            </div>
            <div class="form-field">
              <label>Khu hẹn (-1 = tự chọn khu vắng)</label>
              <input id="gMeetZone" type="number" min="-1" max="99" value="${cfg.meet_zone_id ?? -1}" />
            </div>
            <div class="form-field">
              <label>Timeout 1 phiên GD (giây)</label>
              <input id="gTimeoutSec" type="number" min="30" max="600" value="${cfg.trade_timeout_sec || 120}" />
            </div>
          </div>
          <div class="toggle-row">
            <label class="chk-pill"><input type="checkbox" id="gAutoDetect" ${cfg.auto_detect_nrb_pouch !== false ? "checked" : ""} /> 🔍 Tự nhận diện ID Túi NR Sao Băng live theo tên game</label>
            <label class="chk-pill"><input type="checkbox" id="gAutoGom" ${cfg.auto_gom_enabled !== false ? "checked" : ""} /> 📦 Tự gom Túi về Acc Nhận khi đạt chỉ tiêu</label>
            <label class="chk-pill"><input type="checkbox" id="gScanBox" ${cfg.scan_box !== false ? "checked" : ""} /> 🧰 Quét &amp; rút Túi trong Rương nhà acc Farm</label>
            <label class="chk-pill"><input type="checkbox" id="gAutoStoreBox" ${cfg.auto_store_box !== false ? "checked" : ""} /> 🏠 Acc Nhận tự cất Túi vào Rương khi gần đầy</label>
            <label class="chk-pill"><input type="checkbox" id="gKeepRecv" ${cfg.keep_receiver_open ? "checked" : ""} /> 🟢 Giữ Acc Nhận online liên tục (bỏ tick = tự ngủ khi hết lượt)</label>
            <label class="chk-pill"><input type="checkbox" id="gAutoStopDone" ${cfg.auto_stop_when_done !== false ? "checked" : ""} /> ⏹ Đủ 2/2 &amp; gom sạch thì dừng acc Farm</label>
            <label class="chk-pill"><input type="checkbox" id="gAutoRotate" ${cfg.auto_rotate_queue !== false ? "checked" : ""} /> 🔁 Tự bật acc Farm tiếp theo khi acc xong</label>
            <label class="chk-pill"><input type="checkbox" id="gStrictChar" ${cfg.strict_char_id_lock !== false ? "checked" : ""} /> 🔒 Khóa cứng CharID Acc Nhận (cấm GD nhầm)</label>
          </div>
        </div>

        <div id="gomLiveWrap"></div>`;
    }

    this._renderLive();
  },

  _renderLive() {
    const snap = APP_STATE.snapshot;
    const detBadge = document.getElementById("gDetectedBadge");
    if (detBadge) {
      const ids = snap.detected_nrb_ids && snap.detected_nrb_ids.length ? snap.detected_nrb_ids : [1958];
      detBadge.textContent = `ID đang bảo vệ & gom: ${ids.join(", ")}`;
    }
    const wrap = document.getElementById("gomLiveWrap");
    if (!wrap) return;

    const accounts = snap.accounts || [];
    const receivers = accounts.filter((r) => r.account.role === "receiver");
    const trade = snap.trade || { sessions: [], queue: [] };
    const sessions = trade.sessions || [];
    const queue = trade.queue || [];
    const history = (snap.trade_history || []).slice(0, 60);

    const recvRows = receivers.map((row) => {
      const a = row.account;
      const rt = row.runtime || {};
      const bagQ = rt.connected ? (rt.nrb_pouch_bag || 0) : (a.bag_matched_qty || 0);
      const boxQ = rt.connected ? (rt.nrb_pouch_box || 0) : (a.box_matched_qty || 0);
      const lockBadge = a.char_id_mismatch
        ? `<span class="badge badge-die">⚠️ Lệch CharID (Khóa #${a.locked_char_id})</span>`
        : (a.locked_char_id > 0
          ? `<span class="badge badge-live">🔒 #${a.locked_char_id}</span>`
          : `<span class="badge">Chưa khóa (tự khóa lần đầu vào game)</span>`);
      const fullBadge = a.storage_full ? `<span class="badge badge-die" style="margin-left:4px">Đầy kho</span>` : "";
      const runBadge = rt.status === "running"
        ? `<span class="badge badge-live">${rt.running_mode === "headless" ? "👻" : "👁"} ${FMT.esc(rt.status_text || "Đang chạy")}</span>`
        : `<span class="badge">Đang ngủ (tự đánh thức khi gom)</span>`;
      return `
        <tr>
          <td><strong>${FMT.esc(row.display_label)}</strong><div class="text-muted" style="font-size:11px">${FMT.esc(row.server_name)} · ${FMT.esc(rt.char_name || a.char_name || "—")}</div></td>
          <td>${lockBadge}${fullBadge}</td>
          <td class="mono"><strong class="text-gold">${bagQ + boxQ} túi</strong> <span class="text-dim">(Túi ${bagQ} · Rương ${boxQ})</span></td>
          <td class="mono">Trống: Túi ${rt.connected ? rt.bag_free : a.bag_free} · Rương ${rt.connected ? rt.box_free : a.box_free}</td>
          <td>${runBadge}</td>
          <td>
            <div class="action-mini-group">
              ${a.locked_char_id > 0 ? `<button class="btn-xs" title="Mở khóa CharID để nhận nhân vật mới" onclick="TAB_GOM.unlockChar('${a.id}')">🔓 Mở khóa ID</button>` : ""}
              ${a.storage_full ? `<button class="btn-xs ok" title="Xóa cờ đầy kho" onclick="TAB_GOM.resetFlags('${a.id}')">↺ Reset Kho</button>` : ""}
            </div>
          </td>
        </tr>`;
    }).join("");

    const sessRows = sessions.map((s) => `
      <tr>
        <td class="mono">${FMT.esc(s.server)}</td>
        <td><strong>${FMT.esc(s.giver_name)}</strong> <span class="text-dim mono">#${s.giver_char_id}</span></td>
        <td>→ <strong>${FMT.esc(s.receiver_name)}</strong> <span class="text-dim mono">#${s.receiver_char_id}</span></td>
        <td class="mono">M${s.meet_map_id} · K${s.meet_zone_id >= 0 ? s.meet_zone_id : "Auto"}</td>
        <td><span class="badge badge-warn">${FMT.esc(s.stage)}</span> <span class="text-dim mono">(${s.planned_slots} ô · thử #${s.retry_count})</span></td>
        <td><button class="btn-xs danger" onclick="TAB_GOM.cancelSession('${FMT.esc(s.session_id)}')">✕ Hủy</button></td>
      </tr>`).join("");

    const queueRows = queue.map((q, idx) => `
      <tr>
        <td class="mono">#${idx + 1}</td>
        <td class="mono">${FMT.esc(q.server)}</td>
        <td><strong>${FMT.esc(q.username)}</strong> <span class="text-dim">(${FMT.esc(q.char_name || "—")})</span></td>
        <td class="mono">Túi: ${q.bag_matched_qty} (${q.bag_matched_slots} ô) · Rương: ${q.box_matched_qty}</td>
        <td class="mono">${FMT.time(q.enqueued_at)}</td>
        <td><button class="btn-xs danger" onclick="TAB_GOM.cancelAccount('${FMT.esc(q.account_id)}')">✕ Bỏ</button></td>
      </tr>`).join("");

    const histRows = history.map((h) => {
      const cls = h.status === "success" ? "badge-live" : (h.status === "cancelled" ? "" : "badge-die");
      return `
        <tr>
          <td class="mono">${FMT.time(h.timestamp)}</td>
          <td class="mono">${FMT.esc(h.server)}</td>
          <td>${FMT.esc(h.giver_name)} <span class="text-dim">→</span> <strong>${FMT.esc(h.receiver_name)}</strong></td>
          <td class="mono text-gold"><strong>+${h.total_qty} túi</strong></td>
          <td class="mono">M${h.meet_map_id}·K${h.meet_zone_id}</td>
          <td><span class="badge ${cls}">${FMT.esc(h.status)}</span></td>
          <td class="text-dim" style="font-size:11.5px">${FMT.esc(h.note || "")}</td>
        </tr>`;
    }).join("");

    wrap.innerHTML = `
      <div class="pro-card">
        <div class="pro-card-hdr">
          <span class="pro-card-title">📦 2. Danh Sách Acc Nhận Kho (${receivers.length})</span>
          <span class="text-dim" style="font-size:11.5px">Mỗi Server đặt 1 Acc Nhận ở tab Tài Khoản (nút Đặt Nhận hoặc sửa acc).</span>
        </div>
        <div class="table-wrap">
          <table class="data-table">
            <thead><tr><th>Acc Nhận / SV</th><th>Khóa CharID</th><th>Tổng Túi Đang Giữ</th><th>Ô Trống</th><th>Trạng Thái</th><th>Thao Tác</th></tr></thead>
            <tbody>${recvRows || `<tr><td colspan="6" style="text-align:center;padding:16px;color:var(--text-muted)">Chưa có Acc Nhận nào. Sang tab <strong>Tài Khoản</strong>, tick 1 acc rồi bấm <strong>📦 Đặt Acc Nhận</strong>.</td></tr>`}</tbody>
          </table>
        </div>
      </div>

      <div class="grid-2">
        <div class="pro-card">
          <div class="pro-card-hdr"><span class="pro-card-title">🤝 3. Phiên Giao Dịch Đang Chạy (${sessions.length})</span></div>
          <div class="table-wrap">
            <table class="data-table">
              <thead><tr><th>SV</th><th>Acc Chuyển</th><th>Acc Nhận</th><th>Điểm Hẹn</th><th>Giai Đoạn</th><th></th></tr></thead>
              <tbody>${sessRows || `<tr><td colspan="6" style="text-align:center;padding:14px;color:var(--text-muted)">Không có phiên giao dịch nào đang chạy.</td></tr>`}</tbody>
            </table>
          </div>
        </div>

        <div class="pro-card">
          <div class="pro-card-hdr"><span class="pro-card-title">⏳ 4. Hàng Đợi Chờ Gom (${queue.length})</span></div>
          <div class="table-wrap">
            <table class="data-table">
              <thead><tr><th>#</th><th>SV</th><th>Acc Farm</th><th>Túi Đang Có</th><th>Vào Hàng</th><th></th></tr></thead>
              <tbody>${queueRows || `<tr><td colspan="6" style="text-align:center;padding:14px;color:var(--text-muted)">Hàng đợi trống.</td></tr>`}</tbody>
            </table>
          </div>
        </div>
      </div>

      <div class="pro-card">
        <div class="pro-card-hdr">
          <span class="pro-card-title">📜 5. Lịch Sử Gom Túi NR Băng (${history.length})</span>
          <button class="btn btn-sm" onclick="TAB_GOM.clearHistory()">🗑 Xóa Lịch Sử</button>
        </div>
        <div class="table-wrap" style="max-height:290px;overflow-y:auto">
          <table class="data-table">
            <thead><tr><th>Thời Gian</th><th>SV</th><th>Chuyển → Nhận</th><th>Số Lượng</th><th>Map/Khu</th><th>Kết Quả</th><th>Ghi Chú</th></tr></thead>
            <tbody>${histRows || `<tr><td colspan="7" style="text-align:center;padding:16px;color:var(--text-muted)">Chưa có giao dịch gom túi nào.</td></tr>`}</tbody>
          </table>
        </div>
      </div>`;
  },

  async save() {
    const rawIds = (document.getElementById("gPouchIds")?.value || "1958")
      .split(/[,\s;]+/).map((x) => parseInt(x, 10)).filter((n) => Number.isFinite(n) && n > 0 && n <= 9999);
    const pouchIds = rawIds.length ? rawIds : [1958];
    const ok = await APP_STATE.saveSettingsPatch({
      nrb_target_pouches: Math.max(1, Math.min(50, parseInt(document.getElementById("gTargetPouches").value, 10) || 2)),
      nrb_pouch_item_ids: pouchIds,
      target_item_ids: pouchIds,
      nrb_min_free_bag_slots: Math.max(1, Math.min(10, parseInt(document.getElementById("gMinBagSlots").value, 10) || 2)),
      meet_map_id: parseInt(document.getElementById("gMeetMap").value, 10) === 84 ? 84 : 5,
      meet_zone_id: parseInt(document.getElementById("gMeetZone").value, 10),
      trade_timeout_sec: Math.max(30, Math.min(600, parseInt(document.getElementById("gTimeoutSec").value, 10) || 120)),
      auto_detect_nrb_pouch: document.getElementById("gAutoDetect").checked,
      auto_gom_enabled: document.getElementById("gAutoGom").checked,
      scan_box: document.getElementById("gScanBox").checked,
      auto_store_box: document.getElementById("gAutoStoreBox").checked,
      keep_receiver_open: document.getElementById("gKeepRecv").checked,
      auto_stop_when_done: document.getElementById("gAutoStopDone").checked,
      auto_rotate_queue: document.getElementById("gAutoRotate").checked,
      strict_char_id_lock: document.getElementById("gStrictChar").checked
    });
    if (ok) { APP_STATE.dirtyTabs.gom = false; this._mounted = false; this.render(true); }
  },

  async gomNowAll() {
    try {
      const r = await API.gomNow([]);
      FMT.toast(`Đã đưa ${r.triggered || 0} acc Farm vào lệnh Gom Túi ngay!`, "success");
    } catch (e) { FMT.toast(e.message, "error"); }
  },
  async cancelAll() {
    try {
      await API.cancelTrade({ all: true, reason: "Hủy từ Web QLTK" });
      FMT.toast("Đã hủy toàn bộ phiên giao dịch & hàng đợi!", "info");
    } catch (e) { FMT.toast(e.message, "error"); }
  },
  async cancelSession(sid) {
    try {
      await API.cancelTrade({ session_id: sid, reason: "Hủy phiên từ Web QLTK" });
      FMT.toast("Đã hủy phiên giao dịch!", "info");
    } catch (e) { FMT.toast(e.message, "error"); }
  },
  async cancelAccount(aid) {
    try {
      await API.cancelTrade({ account_id: aid, reason: "Rút khỏi hàng đợi" });
      FMT.toast("Đã rút khỏi hàng đợi gom!", "info");
    } catch (e) { FMT.toast(e.message, "error"); }
  },
  async unlockChar(aid) {
    if (!confirm("Mở khóa CharID của Acc Nhận này? Lần vào game tiếp theo sẽ tự khóa CharID mới.")) return;
    try {
      await API.unlockReceiverChar(aid);
      FMT.toast("Đã mở khóa CharID Acc Nhận!", "success");
    } catch (e) { FMT.toast(e.message, "error"); }
  },
  async resetFlags(aid) {
    try {
      await API.resetTradeFlags(aid);
      FMT.toast("Đã xóa cờ đầy kho / hoàn tất!", "success");
    } catch (e) { FMT.toast(e.message, "error"); }
  },
  async clearHistory() {
    if (!confirm("Xóa toàn bộ lịch sử giao dịch gom túi?")) return;
    try {
      await API.clearTradeHistory();
      FMT.toast("Đã xóa lịch sử giao dịch!", "info");
    } catch (e) { FMT.toast(e.message, "error"); }
  }
};
