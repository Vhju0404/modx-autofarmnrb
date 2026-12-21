// Kho trạng thái toàn cục Web QLTK — Auto Farm Bộ Ngọc Rồng Băng & Gom Túi
window.APP_STATE = {
  activeTab: "accounts",
  snapshot: {
    accounts: [],
    servers: [],
    proxies: [],
    settings: {},
    summary: {},
    trade: { sessions: [], queue: [] },
    trade_history: [],
    detected_nrb_ids: [1958],
    logs: []
  },
  selectedIds: new Set(),
  logFilter: "ALL",
  logSearch: "",
  dirtyTabs: { gom: false, train: false, proxies: false, settings: false },

  setSnapshot(snap) {
    this.snapshot = snap || this.snapshot;
    const valid = new Set((this.snapshot.accounts || []).map((r) => r.account.id));
    for (const id of Array.from(this.selectedIds)) {
      if (!valid.has(id)) this.selectedIds.delete(id);
    }
  },

  collectLiveSkills() {
    const map = new Map();
    for (const row of this.snapshot.accounts || []) {
      for (const sk of row.runtime?.learned_skills || []) {
        if (!map.has(sk.id)) map.set(sk.id, sk);
      }
    }
    return Array.from(map.values()).sort((a, b) => a.id - b.id);
  },

  collectLiveBagItems() {
    const map = new Map();
    for (const row of this.snapshot.accounts || []) {
      const rt = row.runtime;
      if (!rt || !rt.connected) continue;
      for (const it of rt.bag_items || []) {
        const id = Number(it.item_id) || 0;
        if (id <= 0) continue;
        const cur = map.get(id);
        if (cur) {
          cur.qty += Number(it.qty) || 0;
          cur.accs += 1;
          if ((!cur.name || cur.name.startsWith("Item #")) && it.name) cur.name = it.name;
        } else {
          map.set(id, { item_id: id, name: it.name || `Item #${id}`, qty: Number(it.qty) || 0, accs: 1 });
        }
      }
    }
    return Array.from(map.values()).sort((a, b) => a.item_id - b.item_id);
  },

  async saveSettingsPatch(patch, silent = false) {
    const merged = Object.assign({}, this.snapshot.settings || {}, patch);
    try {
      const res = await API.saveSettings(merged);
      if (res && res.settings) this.snapshot.settings = res.settings;
      if (!silent) FMT.toast("Đã lưu & đồng bộ ngay tới toàn dàn acc!", "success");
      return true;
    } catch (e) {
      FMT.toast("Lỗi lưu cài đặt: " + e.message, "error");
      return false;
    }
  }
};
