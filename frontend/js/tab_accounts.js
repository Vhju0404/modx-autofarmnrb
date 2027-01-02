// Tab 1: Quản lý danh sách Tài khoản — Farm Bộ Ngọc Rồng Băng (2 túi/ngày) & Auto Gom Túi
window.TAB_ACCOUNTS = {
  _lastHtml: "",
  render(force = false) {
    const el = document.getElementById("tab-accounts");
    if (!el) return;
    const snap = APP_STATE.snapshot || {};
    const accounts = Array.isArray(snap.accounts) ? snap.accounts : [];
    const summary = snap.summary || {};
    const settings = snap.settings || {};

    const kpiHtml = `
      <div class="kpi-strip">
        <div class="kpi-card">
          <div class="kpi-label">Đang Chạy</div>
          <div class="kpi-value text-green">${summary.running_count || 0} / ${summary.total_accounts || 0}</div>
          <div class="kpi-sub">❄️ ${summary.farm_account_count || 0} Farm · 📦 ${summary.receiver_account_count || 0} Nhận · 👁${summary.visible_count || 0}/👻${summary.headless_count || 0}</div>
        </div>
        <div class="kpi-card">
          <div class="kpi-label">Hoàn Thành 2/2 Hôm Nay</div>
          <div class="kpi-value text-gold">${summary.nrb_done_accounts || 0} / ${summary.farm_account_count || 0} acc</div>
          <div class="kpi-sub">Tổng túi nhận hôm nay: <strong>${summary.nrb_total_pouches_today || 0} túi</strong></div>
        </div>
        <div class="kpi-card">
          <div class="kpi-label">Auto Gom &amp; Kho Nhận</div>
          <div class="kpi-value text-sky">${summary.nrb_total_gommed_today || 0} đã gom · ${summary.nrb_receiver_pouches || 0} kho</div>
          <div class="kpi-sub">Đang GD: ${summary.active_trade_sessions || 0} · Hàng đợi: ${summary.trade_queue_count || 0} · Trên Farm: ${summary.nrb_total_pouches_bag_box || 0}</div>
        </div>
        <div class="kpi-card">
          <div class="kpi-label">Quái Hôm Nay &amp; Hệ Thống</div>
          <div class="kpi-value">${FMT.num(summary.nrb_total_mobs_today || 0)} quái</div>
          <div class="kpi-sub">Boss né: ${summary.active_boss_zones || 0} khu${summary.active_boss_rallies > 0 ? ` · ⚔️ Hội đồng: ${summary.active_boss_rallies}` : ""} · RAM ${summary.total_ram_mb || 0} MB</div>
        </div>
      </div>`;

    const toolbar = `
      <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;margin-bottom:10px;flex-wrap:wrap">
        <div style="display:flex;gap:6px;flex-wrap:wrap">
          <button class="btn btn-sm btn-primary" onclick="MODALS.openAccountModal()">+ Thêm Acc</button>
          <button class="btn btn-sm" onclick="MODALS.openImportModal()">📥 Nhập Nhiều</button>
          <button class="btn btn-sm" onclick="MODALS.openServersModal()">🌐 Server (${(APP_STATE.snapshot.servers || []).length})</button>
          <button class="btn btn-sm" onclick="TAB_ACCOUNTS.startSelected(false)">👁 Chạy Chọn</button>
          <button class="btn btn-sm" onclick="TAB_ACCOUNTS.startSelected(true)">👻 Ẩn Chọn</button>
          <button class="btn btn-sm" onclick="TAB_ACCOUNTS.stopSelected()">⏹ Dừng Chọn</button>
          <button class="btn btn-sm btn-danger" onclick="TAB_ACCOUNTS.deleteSelected()">🗑 Xóa Chọn</button>
        </div>
        <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center">
          <button class="btn btn-sm" onclick="MODALS.openQuickSizeModal()" title="Chỉnh số luồng chạy song song, kích thước cửa sổ game & EcoMode">⚡ Luồng: ${settings.max_tabs || 25} · 🖥 ${settings.window_width || 380}×${settings.window_height || 240}</button>
          <button class="btn btn-sm" style="border-color:var(--sky);color:var(--sky)" onclick="TAB_ACCOUNTS.gomSelected()" title="Đưa acc đang tick (hoặc toàn bộ acc có túi) vào hàng đợi gom về Acc Nhận">📦 Gom Ngay</button>
          <button class="btn btn-sm" onclick="TAB_ACCOUNTS.setRoleSelected('farm')" title="Đặt các acc đang tick làm Acc Farm NR Băng">❄️ Đặt Farm</button>
          <button class="btn btn-sm" onclick="TAB_ACCOUNTS.setRoleSelected('receiver')" title="Đặt acc đang tick làm Acc Nhận Kho">📦 Đặt Nhận</button>
          <button class="btn btn-sm" style="${settings.smart_map_split_enabled ? "border-color:var(--green-hover);color:var(--green-hover)" : ""}" onclick="MODALS.openBulkMapModal()" title="Gán 1 map chung, rải đều hoặc tự quét nhiệm vụ chia map trong danh sách tích sẵn">${settings.smart_map_split_enabled ? `🧠 Rải NV (${(settings.smart_map_pool || []).length} map)` : "🗺 Gán / Rải Map"}</button>
          <button class="btn btn-sm" onclick="MODALS.openSpreadZonesModal()" title="Chia khu đều hoặc tự tách khu">🔀 Chia Khu</button>
          <button class="btn btn-sm" onclick="TAB_ACCOUNTS.resetDailyAll()" title="Reset bộ đếm 2/2 túi & quái ngày cho toàn dàn">↺ Reset NRB Ngày</button>
        </div>
      </div>`;

    const allChecked = accounts.length > 0 && accounts.every((r) => APP_STATE.selectedIds.has(r.account.id));
    const rowsHtml = accounts.map((row) => {
      const a = row.account;
      const rt = row.runtime || {};
      const st = rt.stats || {};
      const isReceiver = a.role === "receiver";
      const running = rt.status === "running" || rt.status === "starting";
      const checked = APP_STATE.selectedIds.has(a.id) ? "checked" : "";
      const effMap = a.farm_map_id >= 0 ? a.farm_map_id : settings.farm_map_id;
      const effMapName = NRO_CATALOG.mapNameById(effMap);
      const mapLbl = rt.map_id >= 0
        ? `<strong>${FMT.esc(rt.map_name || NRO_CATALOG.mapNameById(rt.map_id))}</strong> <span class="mono text-dim">(M${rt.map_id}·K${rt.zone_id})</span>`
        : (isReceiver
          ? `<span class="text-dim">Điểm hẹn:</span> <strong>${settings.meet_map_id === 84 ? "Siêu Thị (84)" : "Đảo Kamê (5)"}</strong>`
          : `<span class="text-dim">Map Farm:</span> <strong>${FMT.esc(effMapName)}</strong> <span class="mono text-dim">(${effMap})</span>`);

      const roleBadge = isReceiver
        ? `<span class="badge badge-warn" style="font-size:10px;padding:1px 5px">📦 Nhận${a.locked_char_id > 0 ? ` #${a.locked_char_id}` : ""}</span>`
        : `<span class="badge" style="font-size:10px;padding:1px 5px">❄️ Farm</span>`;

      const targetP = rt.nrb_target_pouches || a.target_nrb_pouches || settings.nrb_target_pouches || 2;
      const curBag = rt.connected ? (rt.nrb_pouch_bag || 0) : (a.bag_matched_qty || 0);
      const curBox = rt.connected ? (rt.nrb_pouch_box || 0) : (a.box_matched_qty || 0);
      const lowPowerWarn = !isReceiver && rt.power > 0 && rt.power < 2000000000
        ? `<span class="badge badge-die" style="font-size:10px;margin-left:4px" title="Sự kiện yêu cầu nhân vật > 2 tỷ SM">&lt;2B SM</span>`
        : "";
      const minBagReq = settings.nrb_min_free_bag_slots || 2;
      const lowBagWarn = !isReceiver && rt.connected && (rt.bag_free || 0) < minBagReq
        ? `<span class="badge badge-die" style="font-size:10px;margin-left:4px" title="Hành trang cần trống ít nhất ${minBagReq} ô để nhận Túi NR Băng">⚠️ Trống ${rt.bag_free || 0} ô</span>`
        : "";

      const nrbColHtml = isReceiver
        ? `<div class="mono text-gold"><strong>Kho: ${curBag + curBox} túi</strong> <span class="text-dim">(Túi ${curBag} · Rương ${curBox})</span></div>
           <div class="mono" style="font-size:11px;color:var(--text-dim)">Trống: Túi ${rt.connected ? rt.bag_free : a.bag_free} · Rương ${rt.connected ? rt.box_free : a.box_free}${a.storage_full ? ` · <span class="text-red">ĐẦY KHO</span>` : ""}</div>`
        : `<div class="mono">
             <strong class="${rt.nrb_daily_done ? "text-green" : "text-gold"}">${rt.nrb_pouches_today || 0}/${targetP} túi</strong>
             <span class="text-dim">· Đã gom: ${rt.nrb_pouches_gommed_today || 0}</span>
             ${curBag + curBox > 0 ? `<span class="text-sky"> · Còn: ${curBag}+${curBox}</span>` : ""}
             ${lowPowerWarn}${lowBagWarn}
           </div>
           <div class="mono" style="font-size:11px;color:var(--text-dim)">
             ⚔️ ${FMT.num(rt.nrb_mobs_today || 0)} quái (${Number(st.mobs_per_min || 0).toFixed(0)} q/p) · ${rt.tdlt_active ? "🟢 TĐLT" : "⚪ Chay"}${rt.nrb_balls_count > 0 ? ` · 🔵 ${FMT.nrbStars(rt.nrb_balls_mask)}` : ""}
           </div>`;

      const statusCls = rt.trade_active || rt.boss_rally_active
        ? "badge-warn"
        : (rt.stamina_empty
          ? "badge-die"
          : (rt.nrb_daily_done ? "badge-live" : (running ? (rt.paused ? "badge-warn" : "badge-live") : (rt.status === "error" || a.char_id_mismatch ? "badge-die" : ""))));
      const modeIcon = running ? (rt.running_mode === "headless" ? "👻" : "👁") : "•";
      const proxyText = rt.active_proxy || (a.proxy_mode === "flash" ? "⚡ Flash" : (a.proxy ? "Static" : "Mạng nhà"));
      const zoneTag = a.farm_zone_id >= 0 ? `🔒 K${a.farm_zone_id}` : (settings.farm_zone_id >= 0 ? `K${settings.farm_zone_id}` : "KAuto");
      const mapBtnPrefix = a.farm_map_id >= 0 ? "📍" : "🗺";
      const statusText = a.char_id_mismatch
        ? "Lệch CharID khóa!"
        : (rt.trade_active && rt.trade_state
          ? `GD: ${rt.trade_state}`
          : (rt.boss_rally_active
            ? `⚔️ Hội đồng ${rt.boss_rally_name || "Boss"} K${rt.boss_rally_zone}`
            : (rt.stamina_empty
              ? "⚡ Hết thể lực"
              : (rt.nrb_daily_done && !running ? "Xong 2/2 hôm nay" : (rt.status_text || rt.status || "stopped")))));
      const taskNum = rt.task_id > 0 ? rt.task_id : (a.task_id || 0);
      const stamTag = !isReceiver && rt.connected && rt.max_stamina > 0
        ? ` · <span class="${rt.stamina <= 0 ? "text-red" : ""}">TL ${rt.stamina}/${rt.max_stamina}</span>`
        : (!isReceiver && rt.stamina_empty ? ` · <span class="text-red">TL 0</span>` : "");

      return `
        <tr>
          <td><input type="checkbox" ${checked} onchange="TAB_ACCOUNTS.toggleSelect('${a.id}', this.checked)" /></td>
          <td>
            <div style="font-weight:600;display:flex;align-items:center;gap:5px;flex-wrap:wrap">
              <span>${modeIcon} ${FMT.esc(row.display_label)}</span>
              ${roleBadge}
            </div>
            <div class="text-muted" style="font-size:11px">${FMT.esc(row.server_name)} · ${FMT.esc(rt.char_name || a.char_name || a.note || "—")}${rt.power > 0 ? ` · ${FMT.num(rt.power)} SM` : ""}${taskNum > 0 ? ` · NV #${taskNum}` : ""}</div>
          </td>
          <td>${nrbColHtml}</td>
          <td>
            <div style="font-size:11.5px;display:flex;align-items:center;gap:5px;flex-wrap:wrap">
              <span>${mapLbl}</span>
              ${!isReceiver ? `<button class="btn-xs" title="Đổi nhanh Map & Khu Farm" onclick="TAB_ACCOUNTS.quickZone('${a.id}')">${mapBtnPrefix} ${FMT.esc(effMapName)} (${effMap}) · ${zoneTag}</button>` : ""}
              ${!isReceiver && a.farm_zone_id >= 0 ? `<button class="btn-xs" title="Mở khóa khu K${a.farm_zone_id} về KAuto để đổi khu tự do" onclick="TAB_ACCOUNTS.unlockZone('${a.id}')">🔓</button>` : ""}
            </div>
            <div class="text-muted mono" style="font-size:10.5px">Túi trống: ${rt.connected ? `${rt.bag_free}/${rt.bag_max || 20}` : `${a.bag_free || 0}`}${stamTag} · ${rt.ram_mb || 0}MB</div>
          </td>
          <td>
            <span class="badge ${statusCls}">${FMT.esc(statusText)}</span>
            ${rt.last_error ? `<div class="text-red" style="font-size:10.5px">${FMT.esc(rt.last_error)}</div>` : ""}
          </td>
          <td>
            <div class="mono" style="font-size:11px">${FMT.esc(proxyText)}</div>
          </td>
          <td>
            <div class="action-mini-group">
              ${!running
                ? `<button class="btn-xs ok" title="Chạy hiện (.NET)" onclick="TAB_ACCOUNTS.startOne('${a.id}',false)">👁</button>
                   <button class="btn-xs ok" title="Chạy ẩn (Rust IOCP)" onclick="TAB_ACCOUNTS.startOne('${a.id}',true)">👻</button>`
                : `<button class="btn-xs" title="${rt.running_mode === "headless" ? "Chuyển sang Hiện (Soi)" : "Chuyển sang Ẩn (Rust)"}" onclick="TAB_ACCOUNTS.switchMode('${a.id}',${rt.running_mode !== "headless"})">${rt.running_mode === "headless" ? "👁" : "👻"}</button>
                   <button class="btn-xs" title="${rt.paused ? "Tiếp tục" : "Tạm dừng"}" onclick="TAB_ACCOUNTS.togglePause('${a.id}',${!rt.paused})">${rt.paused ? "▶" : "⏸"}</button>
                   <button class="btn-xs danger" title="Dừng" onclick="TAB_ACCOUNTS.stopOne('${a.id}')">⏹</button>`}
              ${!isReceiver
                ? `<button class="btn-xs" title="Gom Túi NRB của acc này về Acc Nhận ngay" onclick="TAB_ACCOUNTS.gomOne('${a.id}')">📦</button>
                   <button class="btn-xs" title="Reset đếm 2/2 NRB hôm nay cho acc này" onclick="TAB_ACCOUNTS.resetDailyOne('${a.id}')">↺</button>`
                : `${a.locked_char_id > 0 ? `<button class="btn-xs" title="Mở khóa CharID Acc Nhận" onclick="TAB_GOM.unlockChar('${a.id}')">🔓</button>` : ""}`}
              <button class="btn-xs" title="Xoay IP FlashProxy mới (0s cooldown)" onclick="API.rotateFlashAccount('${a.id}').then(r=>FMT.toast('IP mới: '+r.proxy,'success')).catch(e=>FMT.toast(e.message,'error'))">🔄</button>
              <button class="btn-xs" title="Sửa tài khoản" onclick="TAB_ACCOUNTS.editOne('${a.id}')">✎</button>
            </div>
          </td>
        </tr>`;
    }).join("");

    const nextHtml = `
      ${kpiHtml}
      ${toolbar}
      <div class="table-wrap">
        <table class="data-table">
          <thead>
            <tr>
              <th style="width:28px"><input type="checkbox" ${allChecked ? "checked" : ""} onchange="TAB_ACCOUNTS.toggleAll(this.checked)" /></th>
              <th>Tài Khoản / Vai Trò</th>
              <th>Tiến Độ NR Băng &amp; Quái</th>
              <th>Bản Đồ / Khu / Ô Trống</th>
              <th>Trạng Thái</th>
              <th>Proxy</th>
              <th>Thao Tác</th>
            </tr>
          </thead>
          <tbody>
            ${rowsHtml || `<tr><td colspan="7" style="text-align:center;padding:28px;color:var(--text-muted)">Chưa có tài khoản nào. Bấm <strong>+ Thêm Acc</strong> hoặc <strong>📥 Nhập Nhiều</strong> (đặt 1 acc làm <strong>📦 Nhận</strong> cùng Server để tự gom Túi NR Băng).</td></tr>`}
          </tbody>
        </table>
      </div>`;
    if (!force && nextHtml === this._lastHtml) return;
    this._lastHtml = nextHtml;
    el.innerHTML = nextHtml;
  },

  toggleSelect(id, on) {
    if (on) APP_STATE.selectedIds.add(id);
    else APP_STATE.selectedIds.delete(id);
  },
  toggleAll(on) {
    APP_STATE.selectedIds.clear();
    if (on) (APP_STATE.snapshot.accounts || []).forEach((r) => APP_STATE.selectedIds.add(r.account.id));
    this.render();
  },
  editOne(id) {
    const row = (APP_STATE.snapshot.accounts || []).find((r) => r.account.id === id);
    if (row) MODALS.openAccountModal(row.account);
  },
  quickZone(id) {
    const row = (APP_STATE.snapshot.accounts || []).find((r) => r.account.id === id);
    if (row) MODALS.openAccountZoneModal(row.account, row.display_label);
  },
  async unlockZone(id) {
    const row = (APP_STATE.snapshot.accounts || []).find((r) => r.account.id === id);
    if (!row || !row.account) return;
    try {
      await API.saveAccount({ ...row.account, password: "", farm_zone_id: -1, goback_zone_id: -1 });
      FMT.toast(`Đã mở khóa khu cho ${row.display_label} về KAuto!`, "success");
    } catch (e) { FMT.toast(e.message, "error"); }
  },
  async startOne(id, headless) {
    try { await API.startAccounts({ ids: [id], headless }); FMT.toast(headless ? "Đang bật phiên ẩn Rust..." : "Đang mở tab hiện .NET...", "info"); }
    catch (e) { FMT.toast(e.message, "error"); }
  },
  async stopOne(id) {
    try { await API.stopAccounts({ ids: [id] }); FMT.toast("Đã dừng tài khoản!", "info"); }
    catch (e) { FMT.toast(e.message, "error"); }
  },
  async togglePause(id, pause) {
    try { await API.hotAction(id, pause ? "pause" : "resume"); FMT.toast(pause ? "Đã tạm dừng auto" : "Đã tiếp tục auto", "info"); }
    catch (e) { FMT.toast(e.message, "error"); }
  },
  async switchMode(id, toHeadless) {
    try { await API.switchMode(id, toHeadless); FMT.toast(toHeadless ? "Đã chuyển sang chạy ẩn Rust" : "Đã mở tab hiện .NET", "info"); }
    catch (e) { FMT.toast(e.message, "error"); }
  },
  async startSelected(headless) {
    const ids = Array.from(APP_STATE.selectedIds);
    if (!ids.length) return FMT.toast("Hãy tick chọn ít nhất 1 tài khoản", "warn");
    try { await API.startAccounts({ ids, headless }); }
    catch (e) { FMT.toast(e.message, "error"); }
  },
  async stopSelected() {
    const ids = Array.from(APP_STATE.selectedIds);
    if (!ids.length) return FMT.toast("Hãy tick chọn tài khoản cần dừng", "warn");
    await API.stopAccounts({ ids });
  },
  async deleteSelected() {
    const ids = Array.from(APP_STATE.selectedIds);
    if (!ids.length) return FMT.toast("Hãy tick chọn tài khoản cần xóa", "warn");
    if (!confirm(`Xóa ${ids.length} tài khoản đã chọn?`)) return;
    await API.deleteAccounts(ids);
    APP_STATE.selectedIds.clear();
  },
  async setRoleSelected(role) {
    const ids = Array.from(APP_STATE.selectedIds);
    if (!ids.length) return FMT.toast("Hãy tick chọn ít nhất 1 tài khoản", "warn");
    try {
      const r = await API.setAccountRole(ids, role);
      FMT.toast(`Đã đặt ${r.updated} acc thành ${role === "receiver" ? "Acc Nhận Kho" : "Acc Farm NRB"}!`, "success");
    } catch (e) { FMT.toast(e.message, "error"); }
  },
  async gomSelected() {
    const ids = Array.from(APP_STATE.selectedIds);
    try {
      const r = await API.gomNow(ids);
      FMT.toast(`Đã đẩy ${r.triggered || 0} acc Farm vào lệnh Gom Túi!`, "success");
    } catch (e) { FMT.toast(e.message, "error"); }
  },
  async gomOne(id) {
    try {
      const r = await API.gomNow([id]);
      FMT.toast(r.triggered > 0 ? "Đã đưa acc vào hàng đợi Gom Túi!" : "Acc chưa có Túi NRB để gom", r.triggered > 0 ? "success" : "warn");
    } catch (e) { FMT.toast(e.message, "error"); }
  },
  async resetDailyOne(id) {
    try {
      await API.resetDailyNrb(id);
      FMT.toast("Đã reset tiến độ NR Băng hôm nay cho acc!", "success");
    } catch (e) { FMT.toast(e.message, "error"); }
  },
  async resetDailyAll() {
    if (!confirm("Đặt lại bộ đếm 2/2 túi & quái hôm nay của toàn dàn acc về 0?")) return;
    try {
      const r = await API.resetDailyNrb("");
      FMT.toast(`Đã reset bộ đếm NR Băng hôm nay cho ${r.reset || 0} acc!`, "success");
    } catch (e) { FMT.toast(e.message, "error"); }
  }
};
