// Bộ chọn nhanh ID Vật Phẩm từ Hành Trang live các acc đang chạy + Preset gốc NRO
window.BAG_PICKER = {
  _mode: "ignore", // "ignore" | "drop" | "use" | "pick"

  // Bảng ID gốc đối chiếu trực tiếp từ nro-data.json
  dropPresets: [
    { id: 925, name: "NR Băng 1★" },
    { id: 926, name: "NR Băng 2★" },
    { id: 927, name: "NR Băng 3★" },
    { id: 928, name: "NR Băng 4★" },
    { id: 929, name: "NR Băng 5★" },
    { id: 930, name: "NR Băng 6★" },
    { id: 931, name: "NR Băng 7★" },
    { id: 1958, name: "Túi NR Băng" },
    { id: 225, name: "Mảnh đá vụn" },
    { id: 220, name: "Đá lục bảo" },
    { id: 221, name: "Đá Saphia" },
    { id: 222, name: "Đá Ruby" },
    { id: 223, name: "Đá Titan" },
    { id: 224, name: "Đá thạch anh tím" },
    { id: 441, name: "SPL Đỏ" },
    { id: 442, name: "SPL Lam" },
    { id: 443, name: "SPL Hồng" },
    { id: 444, name: "SPL Tím" },
    { id: 445, name: "SPL Cam" },
    { id: 446, name: "SPL Vàng" },
    { id: 447, name: "SPL Lục" }
  ],
  usePresets: [
    { id: 381, name: "Cuồng nộ" },
    { id: 382, name: "Bổ huyết" },
    { id: 383, name: "Bổ khí" },
    { id: 384, name: "Giáp Xên" },
    { id: 385, name: "Ẩn danh" }
  ],

  _inputIdFor(mode) {
    if (mode === "ignore") return "tIgnorePickIds";
    if (mode === "use") return "tUseIds";
    if (mode === "pick") return "tPickIds";
    return "tDropIds";
  },

  _parseIds(inputId) {
    const raw = document.getElementById(inputId)?.value || "";
    const minId = inputId === "tUseIds" ? 1 : 0;
    const out = [];
    const seen = new Set();
    for (const part of raw.split(/[,\s;]+/)) {
      const n = parseInt(part, 10);
      if (Number.isFinite(n) && n >= minId && n <= 9999 && !seen.has(n)) {
        seen.add(n);
        out.push(n);
      }
    }
    return out;
  },

  isProtectedForDrop(id) {
    // Đã bỏ khóa NRB (925..931, 1958) để khách tự chọn vứt/bỏ nhặt thoải mái; chỉ giữ khóa đồ VIP/sinh tồn.
    if ((id >= 555 && id <= 567) || (id >= 650 && id <= 662) || (id >= 691 && id <= 693) || (id >= 1048 && id <= 1062)) return true;
    if ([454, 921, 1884, 457, 521, 1523, 1524, 193, 194, 211, 212].includes(id)) return true;
    return false;
  },

  isProtectedForIgnore(_id) {
    return false;
  },

  toggleNrbBallsPreset() {
    if (this._mode !== "ignore" && this._mode !== "drop") return;
    const inputId = this._inputIdFor(this._mode);
    const inp = document.getElementById(inputId);
    if (!inp) return;
    const ids = this._parseIds(inputId);
    const nrbBalls = [925, 926, 927, 928, 929, 930, 931];
    const hasAll = nrbBalls.every((x) => ids.includes(x));
    const next = hasAll
      ? ids.filter((x) => !nrbBalls.includes(x))
      : Array.from(new Set([...ids, ...nrbBalls]));
    inp.value = next.join(",");
    if (!hasAll && this._mode === "drop") {
      const chk = document.getElementById("tDropItems");
      if (chk && !chk.checked) chk.checked = true;
    }
    APP_STATE.dirtyTabs.train = true;
    this.syncHighlights();
    FMT.toast(hasAll ? "Đã gỡ 7 viên NR Băng (925–931)" : "Đã thêm nhanh 7 viên NR Băng (925–931) — bấm Lưu & Đồng Bộ Ngay!", "info");
  },

  setMode(mode) {
    if (mode !== "ignore" && mode !== "drop" && mode !== "use" && mode !== "pick") return;
    this._mode = mode;
    this.refreshBox();
  },

  toggleBtn(btn) {
    if (!btn) return;
    const id = parseInt(btn.getAttribute("data-iid"), 10);
    const name = btn.getAttribute("data-iname") || "";
    if (Number.isFinite(id) && id >= 0) this.toggleItem(id, name);
  },

  toggleItem(id, name) {
    const mode = this._mode;
    if (mode === "drop" && this.isProtectedForDrop(id)) {
      FMT.toast(`#${id} (${name || "Vật phẩm"}) được khóa bảo vệ, không thể thêm vào danh sách vứt!`, "warn");
      return;
    }
    if (mode === "ignore" && this.isProtectedForIgnore(id)) {
      FMT.toast(`#${id} (${name || "Vật phẩm NRB"}) được khóa bảo vệ, không thể chặn nhặt!`, "warn");
      return;
    }
    const inputId = this._inputIdFor(mode);
    const inp = document.getElementById(inputId);
    if (!inp) return;
    const ids = this._parseIds(inputId);
    const idx = ids.indexOf(id);
    if (idx >= 0) {
      ids.splice(idx, 1);
    } else {
      ids.push(id);
      if (mode === "drop") {
        const chk = document.getElementById("tDropItems");
        if (chk && !chk.checked) {
          chk.checked = true;
          FMT.toast("Đã tự bật 🗑 Tự vứt item theo ID — nhớ bấm Lưu & Đồng Bộ Ngay!", "info");
        }
      } else if (mode === "use") {
        const chk = document.getElementById("tUseItems");
        if (chk && !chk.checked) {
          chk.checked = true;
          FMT.toast("Đã tự bật 🧪 Tự dùng item theo ID — nhớ bấm Lưu & Đồng Bộ Ngay!", "info");
        }
      }
    }
    inp.value = ids.join(",");
    APP_STATE.dirtyTabs.train = true;
    this.syncHighlights();
  },

  syncHighlights() {
    const activeSet = new Set(this._parseIds(this._inputIdFor(this._mode)));
    document.querySelectorAll("#tLiveBagBox button.skill-chip[data-iid]").forEach((btn) => {
      const id = parseInt(btn.getAttribute("data-iid"), 10);
      btn.classList.toggle("active", activeSet.has(id));
    });
  },

  refreshBox() {
    const box = document.getElementById("tLiveBagBox");
    if (!box) return;
    box.innerHTML = this.renderHtml(APP_STATE.collectLiveBagItems());
  },

  renderHtml(liveItems) {
    const mode = this._mode;
    const cfg = APP_STATE.snapshot.settings || {};
    const inputEl = document.getElementById(this._inputIdFor(mode));
    const activeSet = inputEl
      ? new Set(this._parseIds(this._inputIdFor(mode)))
      : new Set((mode === "ignore" ? cfg.ignore_pick_item_ids : mode === "use" ? cfg.use_item_ids : mode === "pick" ? cfg.pick_item_ids : cfg.drop_item_ids) || []);

    const modeCls = mode === "use" ? "support" : "";
    const liveChips = (liveItems || []).length
      ? `<div class="skill-chip-grid">${liveItems.map((it) => {
          const locked = (mode === "drop" && this.isProtectedForDrop(it.item_id)) || (mode === "ignore" && this.isProtectedForIgnore(it.item_id));
          const act = !locked && activeSet.has(it.item_id);
          const safeName = FMT.esc(it.name || `Item #${it.item_id}`);
          return `<button type="button" class="skill-chip ${modeCls} ${act ? "active" : ""}" data-iid="${it.item_id}" data-iname="${safeName}"
            style="${locked ? "opacity:0.55" : ""}"
            title="${locked ? "Khóa bảo vệ chống vứt/chặn nhầm" : `Bấm để thêm/bỏ #${it.item_id} (${safeName})`}"
            onclick="BAG_PICKER.toggleBtn(this)">#${it.item_id} ${safeName} ×${it.qty}${locked ? " 🔒" : ""}</button>`;
        }).join("")}</div>`
      : `<div class="text-dim" style="font-size:11.5px">Chưa có acc nào vào game — bật acc lên sẽ tự hiện đủ <strong>#ID + Tên vật phẩm</strong> đang có trong Hành Trang tại đây (trong game bấm xem đồ cũng hiện sẵn <code>ID: ...</code>).</div>`;

    const presetList = mode === "use" ? this.usePresets : this.dropPresets;
    const presetTitle = mode === "use"
      ? "⚡ Buff hay dùng (bấm để thêm/bỏ)"
      : mode === "ignore"
        ? "⚡ ID rác bãi hay chặn không nhặt (bấm 1 chạm để thêm/bỏ)"
        : "⚡ ID rác bãi hay vứt (bấm 1 chạm để thêm/bỏ)";
    const presetChips = presetList.map((it) => {
      const act = activeSet.has(it.id);
      const safeName = FMT.esc(it.name);
      return `<button type="button" class="skill-chip ${modeCls} ${act ? "active" : ""}" data-iid="${it.id}" data-iname="${safeName}"
        onclick="BAG_PICKER.toggleBtn(this)">#${it.id} ${safeName}</button>`;
    }).join("");

    return `
      <div style="margin-top:10px;padding-top:10px;border-top:1px solid var(--border)">
        <div style="display:flex;justify-content:space-between;align-items:center;gap:6px;flex-wrap:wrap;margin-bottom:6px">
          <span style="font-size:12px;font-weight:600;color:var(--green-hover)">🎒 Hành Trang Live các acc đang chạy (${(liveItems || []).length} loại)</span>
          <div style="display:flex;gap:4px;flex-wrap:wrap">
            <button type="button" class="btn-xs ${mode === "ignore" ? "ok" : ""}" onclick="BAG_PICKER.setMode('ignore')">🚫 Chọn Không Nhặt</button>
            <button type="button" class="btn-xs ${mode === "drop" ? "ok" : ""}" onclick="BAG_PICKER.setMode('drop')">🗑 Chọn để Vứt</button>
            <button type="button" class="btn-xs ${mode === "use" ? "ok" : ""}" onclick="BAG_PICKER.setMode('use')">🧪 Chọn để Dùng</button>
            <button type="button" class="btn-xs ${mode === "pick" ? "ok" : ""}" onclick="BAG_PICKER.setMode('pick')">🧲 Chọn Nhặt thêm</button>
          </div>
        </div>
        ${liveChips}
        <div style="margin-top:8px">
          <div style="display:flex;justify-content:space-between;align-items:center;gap:6px;flex-wrap:wrap;margin-bottom:4px">
            <span class="text-dim" style="font-size:11px">${presetTitle}</span>
            ${(mode === "ignore" || mode === "drop") ? `<button type="button" class="btn-xs" onclick="BAG_PICKER.toggleNrbBallsPreset()">❄️ Chọn/Bỏ nhanh 7 viên NR Băng (925–931)</button>` : ""}
          </div>
          <div class="skill-chip-grid">${presetChips}</div>
        </div>
      </div>`;
  }
};
