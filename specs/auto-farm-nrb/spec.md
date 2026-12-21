# SPEC MOD/AUTO: Auto Farm Bộ Ngọc Rồng Băng & Gom Túi (`auto-farm-nrb`)

- **Mã spec:** `auto-farm-nrb`
- **Dự án đích:** `auto-farm-nrb`
- **Nền client & Clean-Room:** Go `1.20.14` Web QLTK (`CGO_ENABLED=0`, Win 7/2012+ – Win 11) + Rust `1.77.2-x86_64-pc-windows-gnu` IOCP Swarm (`nro-swarm.exe`, `msvcrt.dll`, ~1 MB RAM/acc) + `.NET 10` Win32 Client (`NroClient250.exe`) — kế thừa sạch 100% khung `auto-up-sm-pro` + `tradehub` v1.0.2 từ `auto-gom-vp`, 0 mã bên thứ ba, 0 file `data/` rác.
- **Loại:** `tinh-nang-moi`
- **Trạng thái:** `da-chot`
- **Cập nhật:** `2026-12-21`

## 1. Mục tiêu & Phạm vi (What / Why)
- **Làm gì:**
  1. Chọn/gán/rải map farm và treo dàn acc farm quái nhanh (AIMD, TĐLT / up chay, 27 skill, 127 map + Capsule, tách khu, đổi khu hết quái, Goback, Boss Radar) đến khi đạt đủ chỉ tiêu ngày (`NrbTargetPouches = 2` Túi Ngọc Rồng Sao Băng / ngày, tự reset lúc `04:00` hoặc sau bảo trì).
  2. Tự giữ tối thiểu ô trống hành trang (`NrbMinFreeBagSlots = 2`), khóa cứng bảo vệ không bao giờ vứt/bán Túi NR Băng (`1958` + ID tự nhận diện theo `ItemTemplates` tên `"túi ngọc rồng...băng"` + ID cấu hình tay) và Ngọc Rồng Băng `925..=931`.
  3. Thống kê tập trung theo từng acc & toàn dàn: số quái giết hôm nay (`mobs_killed_daily`), túi nhận hôm nay (`0/2`), tổng túi trong hành trang + rương, tổng túi đã gom về Acc Nhận, số acc hoàn thành, lịch sử giao dịch.
  4. **Auto Gom Túi NR Băng về 1 Acc Nhận:** gán vai trò `farm` / `receiver` (khóa cứng `PartnerCharID > 0`), tự đánh thức Acc Nhận khi có acc farm đủ `2/2` túi (hoặc bấm `Gom Ngay`), giao dịch `cmd -86`, tự rút/cất rương nhà, xong thì dừng acc farm & tự xoay sang acc farm tiếp theo trong danh sách.
- **KHÔNG làm gì:** không săn Boss (KuKu/MĐĐ/Rambo/Chilled/Cumber/Xên/Cooler), không mở túi, không gọi Rồng Thần Băng / ước, không ký gửi.

## 2. Khai báo Tài nguyên, Hợp đồng 4 Tầng & Chống đụng
| Hạng mục | Khai báo của module này | Hợp đồng UI ↔ Go ↔ Rust ↔ C# |
|---|---|---|
| Cổng / Port / Mutex | Web QLTK `127.0.0.1:20349`, Socket Hub `127.0.0.1:20348`, Binary `ModX_HTeam_AutoFarmNRB.exe` | Khác toàn bộ tool khác (`20298/99`, `20308/09`, `20328/29`, `20338/39`, `20344/45`) |
| Vai trò & Khóa ID | `Account.Role` (`"farm"` \| `"receiver"`), `Account.LockedCharID` | Khóa cứng `PartnerCharID > 0` cả 3 tầng; cấm fallback theo tên |
| Bảo vệ & Nhận diện ID | `NrbPouchItemIDs` (`[1958]`) + `AutoDetectNrbPouch` (`fold_vi` khớp `"tui"`+`"ngoc rong"`+`"bang"`) + `925..=931` | 1 hàm SSOT `is_nrb_protected_item` / `NrbInventory.IsProtected`; chặn bán/vứt & tự nhặt |
| Mốc ngày (`daily_runtime.json`) | `CycleKey` (`04:00` / bảo trì), `NrbMobsKilled`, `NrbPouchesEarned`, `NrbPouchesGommed`, `NrbDailyDone`, `NrbGomDone` | Cộng dồn delta dương ngoài phiên GD (không tụt ngược sau khi giao túi đi!) |
| Trọng tài Farm vs Gom | `P0 Captcha/Dead` > `P1 TradeActive / ReceiverStandby` > `P2–P5 Farm` | Khi `trade_active` hoặc `role == "receiver"`: dừng hẳn combat/shop/goback & chặn `checkZoneCollision` |
| Kênh IPC mới | Client→Go: `telemetry` (thêm trường NRB/box/trade), `inventory_synced`, `trade_progress`, `trade_zone_locked`; Go→Client: `trade_assign`, `trade_zone_update`, `trade_cancel`, `post_trade_action`, `sync_inventory`, `nrb_goal_reached` | Đồng bộ 1-1 tên JSON snake_case ở `socket/hub.go`, `swarm-rs/src/ipc.rs`, `UpSmProBridge.cs` |
| Captcha / Proxy / Luồng | `captcha_seq` reset ảnh mới (Rust), percent-decode URI `user:pass` (Rust + C#), `rotate_on_relog` xoay session sticky (Rust), `MaxTabs` tính cả acc đang chạy + nút `⚡ Luồng & Cỡ` ở Tab Tài Khoản | Đủ 4 tầng UI ↔ Go ↔ Rust ↔ C# |

## 3. Bảng đối chiếu Callee / Bytecode / Dữ liệu Thật *(Ground-Truth)*
| Hạng mục | Nguồn gốc (`file:dòng`) | Hành vi thật / Hằng số | Trạng thái |
|---|---|---|---|
| Túi & Ngọc Rồng Băng | `modx-portal/public/assets/nro-data.json` | `1958` (`Túi ngọc rồng băng`, `type=27`, `upToUp=false`); `925..=931` (`Ngọc rồng băng 1..7 sao`, `type=12`) | **ĐÃ ĐO** *(tự dò thêm ID > 2113 từ `ItemTemplates` live)* |
| Giao dịch `cmd -86` | `client/src/Game/Network/Controller.cs:675-786`, `swarm-rs/src/proto/rx.rs:448-490`, `tx.rs:429-442` | `0`=mời, `1`=mở bảng, `2`=từ chối ô (`rejected_slots`), `5`=khóa, `6`=đối tác khóa, `7`=chốt/đóng; đồ lẻ `qty<=1` gửi `wire_qty=0` | **ĐÃ ĐO** |
| Lọc đồ không GD (opt 30) | `auto-gom-vp/swarm-rs/src/bot/inventory.rs`, `GomInventory.cs` | Bỏ mọi item có option ID `30` + ô bị server trả `action=2` | **ĐÃ ĐO** |
| Rút/Cất Rương Nhà (`cmd -40`) | `swarm-rs/src/proto/tx.rs:238`, `Controller.cs` | `getItem(0, boxIdx)` = BOX→BAG, `getItem(1, bagIdx)` = BAG→BOX tại Map `21 + gender` | **ĐÃ ĐO** |
| Multi-round TradeHub sync | `auto-gom-vp/internal/tradehub/lifecycle.go:111-256` | Chờ `InventorySynced("trade_completed")` thật của Acc Nhận (safety net 4s), giữ `BagMatchedSlots/BoxMatchedSlots`, không trừ mò `BagFree` | **ĐÃ ĐO** |
| ID thật `"Túi Ngọc Rồng Sao Băng"` | `// FILL:` verify live server Dec 2026 | Kiểm tra trên server thật: ID `1958` hay ID mới, có `option 30` không | **CẦN TEST LIVE** |

## 4. Bảng State Machine & Lối thoát lỗi
| Trạng thái | Hành động | Chuyển trạng thái | Lối thoát lỗi |
|---|---|---|---|
| `FARMING` | Chọn/tới map farm → chọn khu → đánh quái nhanh + nhặt đồ + giữ `>= 2` ô trống | `NrbPouchesEarned >= NrbTargetPouches` → `GOAL_REACHED` | Chết/Captcha → P0; mất mạng → relog fail-closed |
| `GOAL_REACHED` | Dừng đánh quái; nếu `AutoGomEnabled` và có túi → gửi `inventory_synced` xếp hàng `TradeHub` | Nhận `trade_assign` → `TRADE_EXEC`; không bật gom → `DONE_STOP` | Nếu không có Acc Nhận sẵn trên SV → báo vàng QLTK & dừng an toàn |
| `PREP_HOME` | Acc Chuyển về nhà `21+g` rút túi từ rương (nếu `ScanBox`); Acc Nhận về nhà cất túi khi túi gần đầy | Đủ đồ / đủ ô trống → `MEET_NAV` | Hết retry ô kẹt → skip ô đó + abort báo QLTK |
| `MEET_NAV` | XMap tới `MeetMapID` (`5` Kamê / `84` Siêu Thị), hạ cánh `2.4s`, chọn/vào khu vắng + phát `trade_zone_locked` | Cả 2 cùng khu → `TRADE_EXEC` | Timeout `timeout_sec` → hủy & trả về hàng đợi |
| `TRADE_EXEC` | Khóa cứng `PartnerCharID > 0`, bỏ tối đa 8 ô túi (`wire_qty=0` nếu `qty<=1`), khóa `5`, kiểm 100% đúng ID, chốt `7`, chờ `VerifyingResult` | `delta > 0` → `completed` + `inventory_synced("trade_completed")` | `action=2` hoặc sai ID → hủy GD ngay |
| `POST_TRADE` | `done_stop` (dừng acc farm, Go xoay sang acc kế tiếp), `stay_for_next` (còn >8 túi giao tiếp), `sleep` (Acc Nhận ngủ sau 20s rảnh), `resume_farm` (gom tay xong quay lại farm) | Kết thúc sạch | Xóa hẹn giờ `_doneStopAt` nếu có `trade_assign` mới cắt ngang |

## 5. Tiêu chí Hội tụ 3 Tầng (Converge)
- **Tầng 1 (Unit / DST / Race):**
  - `go test -race -count=1 ./...` PASS toàn bộ (bao gồm `tradehub` multi-round, `manager` daily NRB delta không tụt sau khi gom, xoay vòng queue, `store` normalize).
  - `cargo +1.77.2-x86_64-pc-windows-gnu test` PASS toàn bộ (bảo vệ NRB, auto-detect template name, lọc opt 30, `wire_qty`, trade state machine, preemption Farm vs Trade).
  - `NroClient250.exe --selftest` ALL PASS (kèm unit test NRB + Trade C#).
  - `node --check frontend/js/*.js` & `checksize.exe .` (`0 FAIL`).
- **Tầng 2 (Build & Binary):**
  - Build sạch đủ 3 binary (`NroClient250.exe`, `nro-swarm.exe`, `ModX_HTeam_AutoFarmNRB.exe`) qua `build.bat` (Go `1.20.14` + Rust `1.77.2` Win 2012+ `msvcrt.dll`).
- **Tầng 3 (Live Target):**
  - Khởi chạy `ModX_HTeam_AutoFarmNRB.exe` + kiểm tra Web QLTK API/SSE + chạy live test kiểm tra `ItemTemplates` thật trên server TeaMobi (xác nhận ID Túi NR Sao Băng + farm + trade nếu có acc test phù hợp).
