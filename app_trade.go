package main

import (
	"net/http"
	"strings"

	"auto-farm-nrb/internal/model"
)

func (a *App) handleTradeGomNow(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	var req struct {
		IDs      []string `json:"ids"`
		Headless *bool    `json:"headless,omitempty"`
	}
	_ = decodeJSON(r, &req)
	n, err := a.Manager.TriggerGomNow(req.IDs, req.Headless)
	if err != nil {
		writeJSONError(w, http.StatusBadRequest, err.Error())
		return
	}
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "triggered": n})
}

func (a *App) handleTradeCancel(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	var req struct {
		SessionID string `json:"session_id"`
		AccountID string `json:"account_id"`
		All       bool   `json:"all"`
		Reason    string `json:"reason"`
	}
	_ = decodeJSON(r, &req)
	a.Manager.CancelTrade(req.SessionID, req.AccountID, req.All, req.Reason)
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true})
}

func (a *App) handleTradeClearHistory(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	if err := a.Store.ClearTradeHistory(); err != nil {
		writeJSONError(w, http.StatusInternalServerError, err.Error())
		return
	}
	a.NotifyStateChanged()
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true})
}

func (a *App) handleSetAccountRole(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	var req struct {
		IDs  []string `json:"ids"`
		Role string   `json:"role"`
	}
	if err := decodeJSON(r, &req); err != nil || len(req.IDs) == 0 {
		writeJSONError(w, http.StatusBadRequest, "thiếu danh sách tài khoản")
		return
	}
	role := model.RoleFarm
	low := strings.ToLower(strings.TrimSpace(req.Role))
	if low == "receiver" || low == "nhan" || low == "nhận" {
		role = model.RoleReceiver
	}
	idSet := make(map[string]bool, len(req.IDs))
	for _, id := range req.IDs {
		idSet[id] = true
	}
	accs := a.Store.GetAccounts()
	updated := 0
	for i := range accs {
		if !idSet[accs[i].ID] {
			continue
		}
		accs[i].Role = role
		updated++
	}
	if err := a.Store.SaveAccounts(accs); err != nil {
		writeJSONError(w, http.StatusInternalServerError, err.Error())
		return
	}
	a.Manager.BroadcastConfigSync()
	a.NotifyStateChanged()
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "updated": updated, "role": role})
}

func (a *App) handleUnlockReceiverChar(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	var req struct {
		AccountID string `json:"account_id"`
	}
	if err := decodeJSON(r, &req); err != nil || req.AccountID == "" {
		writeJSONError(w, http.StatusBadRequest, "thiếu account_id")
		return
	}
	if err := a.Manager.UnlockReceiverCharID(req.AccountID); err != nil {
		writeJSONError(w, http.StatusBadRequest, err.Error())
		return
	}
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true})
}

func (a *App) handleResetTradeFlags(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	var req struct {
		AccountID string `json:"account_id"`
	}
	_ = decodeJSON(r, &req)
	n := a.Manager.ResetAccountTradeFlags(req.AccountID)
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "reset": n})
}

func (a *App) handleResetDailyNrb(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	var req struct {
		AccountID string `json:"account_id"`
	}
	_ = decodeJSON(r, &req)
	n := a.Manager.ResetDailyNrb(req.AccountID)
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "reset": n})
}
