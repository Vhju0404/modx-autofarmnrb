// Tab 4: Thống Kê Farm Bộ Ngọc Rồng Băng (2 túi/ngày) & Gom Túi
window.TAB_STATS = {
  render() {
    const el = document.getElementById("tab-stats");
    if (!el) return;
    const snap = APP_STATE.snapshot || {};
    const accounts = Array.isArray(snap.accounts) ? snap.accounts : [];
    const summary = snap.summary || {};
    const settings = snap.settings || {};
    const trade_history = Array.isArray(snap.trade_history) ? snap.trade_history : [];

    const totalSuccessTrades = trade_history.filter((h) => h.status === "success").length;
    const totalSuccessQty = trade_history
      .filter((h) => h.status === "success")
      .reduce((acc, h) => acc + (h.total_qty || 0), 0);

    const kpiHtml = `
      <div class="kpi-strip">
        <div class="kpi-card">
          <div class="kpi-label">Tổng Túi NRB Hôm Nay</div>
          <div class="kpi-value text-gold">${summary.nrb_total_pouches_today || 0} túi</div>
          <div class="kpi-sub">Đạt chỉ tiêu: <strong>${summary.nrb_done_accounts || 0}/${summary.farm_account_count || 0}</strong> acc Farm</div>
        </div>
        <div class="kpi-card">
          <div class="kpi-label">Tổng Túi Đã Gom</div>
          <div class="kpi-value text-green">${summary.nrb_total_gommed_today || 0} hôm nay</div>
          <div class="kpi-sub">Lịch sử: ${totalSuccessQty} túi (${totalSuccessTrades} lượt thành công)</div>
        </div>
        <div class="kpi-card">
          <div class="kpi-label">Kho Trên Acc Nhận</div>
          <div class="kpi-value text-sky">${summary.nrb_receiver_pouches || 0} túi</div>
          <div class="kpi-sub">Còn trên acc Farm: ${summary.nrb_total_pouches_bag_box || 0} túi</div>
        </div>
        <div class="kpi-card">
          <div class="kpi-label">Tổng Quái Giết Hôm Nay</div>
          <div class="kpi-value">${FMT.num(summary.nrb_total_mobs_today || 0)}</div>
          <div class="kpi-sub">Đang chạy: ${summary.running_count || 0} acc · RAM ${summary.total_ram_mb || 0} MB</div>
        </div>
      </div>`;

    const rows = accounts.map((row) => {
      const a = row.account;
      const rt = row.runtime || {};
      const s = rt.stats || {};
      const isRecv = a.role === "receiver";
      const targetP = rt.nrb_target_pouches || a.target_nrb_pouches || settings.nrb_target_pouches || 2;
      const bagQ = rt.connected ? (rt.nrb_pouch_bag || 0) : (a.bag_matched_qty || 0);
      const boxQ = rt.connected ? (rt.nrb_pouch_box || 0) : (a.box_matched_qty || 0);
      const progCell = isRecv
        ? `<span class="badge badge-warn">📦 Acc Nhận</span>`
        : `<strong class="${rt.nrb_daily_done ? "text-green" : "text-gold"}">${rt.nrb_pouches_today || 0} / ${targetP}</strong>${rt.nrb_daily_done ? ` <span class="badge badge-live" style="font-size:10px">XONG</span>` : ""}`;

      return `
        <tr>
          <td>
            <div style="font-weight:600">${FMT.esc(row.display_label)}</div>
            <div class="text-muted" style="font-size:11px">${FMT.esc(row.server_name)} · M${rt.map_id >= 0 ? rt.map_id : "—"} K${rt.zone_id >= 0 ? rt.zone_id : "—"}</div>
          </td>
          <td class="mono">${progCell}</td>
          <td class="mono text-sky"><strong>${bagQ + boxQ}</strong> <span class="text-dim">(${bagQ}+${boxQ})</span></td>
          <td class="mono text-green"><strong>${isRecv ? "—" : (rt.nrb_pouches_gommed_today || 0)}</strong></td>
          <td class="mono">${rt.nrb_balls_count > 0 ? FMT.nrbStars(rt.nrb_balls_mask) : "—"}</td>
          <td class="mono"><strong>${isRecv ? "—" : FMT.num(rt.nrb_mobs_today || 0)}</strong></td>
          <td class="mono">${isRecv ? "—" : `<strong class="text-green">${Number(s.mobs_per_min || 0).toFixed(1)} q/p</strong>${s.effective_cd_ms ? ` <span class="text-dim">· ${s.effective_cd_ms}ms</span>` : ""}`}</td>
          <td class="mono">${FMT.dur(rt.daily_online_sec || s.elapsed_sec)}</td>
          <td class="mono">${s.deaths || 0} / ${s.relogs || 0}</td>
          <td>
            ${!isRecv ? `<button class="btn-xs" title="Reset NRB hôm nay cho acc này" onclick="TAB_ACCOUNTS.resetDailyOne('${a.id}')">↺</button>` : "—"}
          </td>
        </tr>`;
    }).join("");

    el.innerHTML = `
      ${kpiHtml}
      <div class="pro-card">
        <div class="pro-card-hdr">
          <span class="pro-card-title">📊 Bảng Thống Kê Farm Bộ Ngọc Rồng Băng &amp; Gom Túi Theo Tài Khoản</span>
          <div style="display:flex;gap:6px">
            <button class="btn btn-sm" onclick="TAB_ACCOUNTS.resetDailyAll()">↺ Reset Bộ Đếm NRB Ngày</button>
            <button class="btn btn-sm" onclick="API.hotAction('all','reset_stats').then(()=>FMT.toast('Đã reset đồng hồ tốc độ!','success'))">⏱ Reset Tốc Độ</button>
          </div>
        </div>
        <div class="table-wrap">
          <table class="data-table">
            <thead>
              <tr>
                <th>Tài Khoản / SV</th>
                <th>Tiến Độ Ngày</th>
                <th>Túi+Rương</th>
                <th>Đã Gom</th>
                <th>Viên NRB (1-7★)</th>
                <th>Quái Hôm Nay</th>
                <th>Tốc Độ Quái</th>
                <th>Online Ngày</th>
                <th>Chết/Relog</th>
                <th>Reset</th>
              </tr>
            </thead>
            <tbody>
              ${rows || `<tr><td colspan="10" style="text-align:center;color:var(--text-muted);padding:20px">Chưa có dữ liệu thống kê.</td></tr>`}
            </tbody>
          </table>
        </div>
      </div>`;
  }
};
