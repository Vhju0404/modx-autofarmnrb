package manager

import (
	"bufio"
	"encoding/json"
	"fmt"
	"net"
	"testing"
	"time"

	"auto-farm-nrb/internal/model"
	"auto-farm-nrb/internal/socket"
	"auto-farm-nrb/internal/store"
)

type testHubClient struct {
	conn net.Conn
	sc   *bufio.Scanner
	cmds chan socket.ServerCmd
}

func dialTestHubClient(t *testing.T, port int, accID, user string) *testHubClient {
	t.Helper()
	conn, err := net.DialTimeout("tcp", fmt.Sprintf("127.0.0.1:%d", port), 3*time.Second)
	if err != nil {
		t.Fatalf("dial hub: %v", err)
	}
	hello := fmt.Sprintf(`{"type":"hello","account_id":%q,"username":%q,"pid":1,"sig":%q}`+"\n",
		accID, user, store.ComputeSessionSig(accID))
	if _, err := conn.Write([]byte(hello)); err != nil {
		t.Fatalf("write hello: %v", err)
	}
	tc := &testHubClient{
		conn: conn,
		sc:   bufio.NewScanner(conn),
		cmds: make(chan socket.ServerCmd, 64),
	}
	go func() {
		for tc.sc.Scan() {
			var cmd socket.ServerCmd
			if err := json.Unmarshal(tc.sc.Bytes(), &cmd); err == nil {
				tc.cmds <- cmd
			}
		}
		close(tc.cmds)
	}()
	return tc
}

func (tc *testHubClient) waitCmd(t *testing.T, wantCmd string, pred func(map[string]interface{}) bool) map[string]interface{} {
	t.Helper()
	deadline := time.After(2500 * time.Millisecond)
	for {
		select {
		case cmd, ok := <-tc.cmds:
			if !ok {
				t.Fatalf("hub closed while waiting for %s", wantCmd)
			}
			if cmd.Cmd != wantCmd {
				continue
			}
			m, _ := cmd.Data.(map[string]interface{})
			if pred == nil || pred(m) {
				return m
			}
		case <-deadline:
			t.Fatalf("timeout waiting for cmd=%s", wantCmd)
		}
	}
}

func (tc *testHubClient) close() { _ = tc.conn.Close() }

func TestCoopBossRallyOrderFromFirstToLastAccAndZoneResplit(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	cfg := st.GetSettings()
	cfg.FarmMapID = 68
	cfg.FarmZoneID = -1
	cfg.AutoSplitZones = true
	cfg.DodgeBossPk = true
	cfg.CoopBossKill = true
	if _, err := st.SaveSettings(cfg); err != nil {
		t.Fatalf("SaveSettings: %v", err)
	}

	// Thứ tự acc: acc1 (đầu, KAuto) -> acc2 (giữa, KAuto) -> acc3 (cuối, ghim K6) + accOtherMap (M70) + accRecv (Nhận)
	accs := []model.Account{
		{ID: "acc_1", Username: "u1", Password: "p", Server: "sv7", Role: model.RoleFarm, FarmMapID: 68, FarmZoneID: -1, Enabled: true},
		{ID: "acc_2", Username: "u2", Password: "p", Server: "sv7", Role: model.RoleFarm, FarmMapID: 68, FarmZoneID: -1, Enabled: true},
		{ID: "acc_3", Username: "u3", Password: "p", Server: "sv7", Role: model.RoleFarm, FarmMapID: 68, FarmZoneID: 6, Enabled: true},
		{ID: "acc_m70", Username: "u70", Password: "p", Server: "sv7", Role: model.RoleFarm, FarmMapID: 70, FarmZoneID: -1, Enabled: true},
		{ID: "acc_recv", Username: "urecv", Password: "p", Server: "sv7", Role: model.RoleReceiver, FarmMapID: -1, FarmZoneID: -1, Enabled: true},
	}
	if err := st.SaveAccounts(accs); err != nil {
		t.Fatalf("SaveAccounts: %v", err)
	}

	// Tìm 1 cổng trống local cho Socket Hub thật
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatalf("ephemeral port: %v", err)
	}
	port := ln.Addr().(*net.TCPAddr).Port
	_ = ln.Close()

	m := New(st, nil)
	m.SetSocketPortOverride(port)
	if err := m.Start(); err != nil {
		t.Fatalf("Manager.Start: %v", err)
	}
	defer m.Stop()

	c1 := dialTestHubClient(t, port, "acc_1", "u1")
	defer c1.close()
	c2 := dialTestHubClient(t, port, "acc_2", "u2")
	defer c2.close()
	c3 := dialTestHubClient(t, port, "acc_3", "u3")
	defer c3.close()
	c70 := dialTestHubClient(t, port, "acc_m70", "u70")
	defer c70.close()
	cRecv := dialTestHubClient(t, port, "acc_recv", "urecv")
	defer cRecv.close()

	// Đợi cả 5 kết nối lên Hub
	for _, id := range []string{"acc_1", "acc_2", "acc_3", "acc_m70", "acc_recv"} {
		deadline := time.Now().Add(2 * time.Second)
		for !m.hub.IsConnected(id) && time.Now().Before(deadline) {
			time.Sleep(15 * time.Millisecond)
		}
		if !m.hub.IsConnected(id) {
			t.Fatalf("%s did not connect to hub", id)
		}
	}

	// Giả lập trạng thái đang đứng M68 ở các khu riêng (K1, K4, K6)
	m.mu.Lock()
	m.runtimes["acc_1"].MapID, m.runtimes["acc_1"].ZoneID = 68, 1
	m.runtimes["acc_2"].MapID, m.runtimes["acc_2"].ZoneID = 68, 4
	m.runtimes["acc_3"].MapID, m.runtimes["acc_3"].ZoneID = 68, 6
	m.runtimes["acc_m70"].MapID, m.runtimes["acc_m70"].ZoneID = 70, 2
	m.mu.Unlock()

	// 1. Acc #2 gặp Boss Kuku ở K4 -> cả 3 acc M68 (acc_1, acc_2, acc_3) lập tức nhận lệnh dồn về M68 K4!
	m.RecordBossSpotted("acc_2", 68, 4, "Kuku")
	for _, tc := range []*testHubClient{c1, c2, c3} {
		d := tc.waitCmd(t, "boss_rally", func(m map[string]interface{}) bool {
			return m["active"] == true && int(m["zone_id"].(float64)) == 4
		})
		if int(d["map_id"].(float64)) != 68 || d["boss_name"] != "Kuku" {
			t.Fatalf("unexpected rally payload: %+v", d)
		}
	}

	// Đang hội đồng -> checkZoneCollision KHÔNG được đá acc khỏi K4 dù cả 3 đứng chung K4!
	m.mu.Lock()
	m.runtimes["acc_1"].ZoneID = 4
	m.runtimes["acc_2"].ZoneID = 4
	m.runtimes["acc_3"].ZoneID = 4
	m.mu.Unlock()
	if !m.IsMapInBossRally("sv7", 68) {
		t.Fatalf("expected M68 to be in active boss rally")
	}
	m.checkZoneCollision("acc_1")
	m.SweepZoneCollisions()

	// 2. Trong lúc đang đánh K4, Acc #3 (cuối) báo Boss Rambo ở K6, rồi Acc #1 (đầu) báo Boss Mập Đầu Đinh ở K1
	//    -> Hàng đợi PHẢI tự sắp thứ tự acc đầu -> acc cuối: K1 (acc_1) TRƯỚC K6 (acc_3)!
	m.RecordBossSpotted("acc_3", 68, 6, "Rambo")
	m.RecordBossSpotted("acc_1", 68, 1, "Mập Đầu Đinh")

	// 3. Xác nhận K4 xong -> cả 3 acc phải chuyển sang K1 (acc đầu) TRƯỚC!
	m.HandleBossCleared("acc_2", 68, 4)
	for _, tc := range []*testHubClient{c1, c2, c3} {
		d := tc.waitCmd(t, "boss_rally", func(m map[string]interface{}) bool {
			return m["active"] == true && int(m["zone_id"].(float64)) == 1
		})
		if d["boss_name"] != "Mập Đầu Đinh" {
			t.Fatalf("expected acc_1 boss K1 first, got %+v", d)
		}
	}

	// 4. Xác nhận K1 xong -> cả 3 acc chuyển tiếp sang K6 (acc cuối)!
	m.HandleBossCleared("acc_1", 68, 1)
	for _, tc := range []*testHubClient{c1, c2, c3} {
		d := tc.waitCmd(t, "boss_rally", func(m map[string]interface{}) bool {
			return m["active"] == true && int(m["zone_id"].(float64)) == 6
		})
		if d["boss_name"] != "Rambo" {
			t.Fatalf("expected acc_3 boss K6 second, got %+v", d)
		}
	}

	// 5. Xác nhận K6 xong -> kết thúc hội đồng (`active: false`) + tách khu (acc_2 KAuto nhận switch_zone tránh K6, acc_3 giữ K6)
	m.HandleBossCleared("acc_3", 68, 6)
	for _, tc := range []*testHubClient{c1, c2, c3} {
		tc.waitCmd(t, "boss_rally", func(m map[string]interface{}) bool {
			return m["active"] == false
		})
	}
	if m.IsMapInBossRally("sv7", 68) {
		t.Fatalf("expected rally cleared after final boss_cleared")
	}
	// acc_2 (KAuto, không phải keeper acc_1) phải nhận switch_zone(zone_id=-1) tránh K6
	sw := c2.waitCmd(t, "switch_zone", func(m map[string]interface{}) bool {
		return int(m["zone_id"].(float64)) == -1
	})
	if sw == nil {
		t.Fatalf("expected acc_2 to receive auto-resplit switch_zone")
	}

	// 6. Acc khác map (M70) & Acc Nhận KHÔNG được nhận bất kỳ lệnh boss_rally nào!
	drainNoRally := func(name string, tc *testHubClient) {
		for {
			select {
			case cmd, ok := <-tc.cmds:
				if !ok {
					return
				}
				if cmd.Cmd == "boss_rally" {
					t.Fatalf("%s should NOT receive boss_rally for M68: %+v", name, cmd)
				}
			default:
				return
			}
		}
	}
	drainNoRally("acc_m70", c70)
	drainNoRally("acc_recv", cRecv)

	// 7. Solo fallback (M70 chỉ có 1 acc) -> không hội đồng, rơi về blacklist bossZones như cũ
	m.RecordBossSpotted("acc_m70", 70, 2, "Kuku")
	if m.IsMapInBossRally("sv7", 70) {
		t.Fatalf("solo acc on M70 must not start coop boss rally")
	}
	// 8. Manual zone unlock mở khóa khu riêng K6 của acc_3 về -1
	m.HandleManualZoneSelected("acc_3", 68, 9)
	acc3After, _ := st.GetAccountByID("acc_3")
	if acc3After.FarmZoneID != -1 {
		t.Fatalf("expected HandleManualZoneSelected to unlock FarmZoneID to -1, got %d", acc3After.FarmZoneID)
	}
}
