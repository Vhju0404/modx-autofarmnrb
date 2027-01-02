# MOD X · H TEAM — Auto Farm Bộ Ngọc Rồng Băng & Gom Túi v1.0.8

Tool chuyên dụng farm **Túi Ngọc Rồng Sao Băng / Bộ Ngọc Rồng Băng (tối đa 2 túi/ngày/acc)** trên nền farm siêu tốc & tự động gom toàn bộ túi về **1 Acc Nhận** cùng Server. 100% Clean-Room, mã nguồn mở, 0% Keylog.

## Điểm mới v1.0.8
- **Mở khóa NRB chủ động cho 🚫 Không nhặt & 🗑 Tự vứt (đồng bộ 4 tầng UI ↔ Go ↔ Rust ↔ C#):** nếu người dùng chủ động nhập ID bộ viên NRB (`925..931`) hoặc Túi NRB (`1958`) vào `Không nhặt` / `Tự vứt`, tool sẽ thực thi đúng danh sách đã nhập (thêm nút chọn nhanh **❄️ 7 viên NRB** trong Hành Trang Live). Khi không nhập vẫn giữ bảo vệ NRB mặc định; `Tự dùng` và `Tự bán rác` vẫn khóa cứng NRB và đồ giá trị.
- **Port lõi đánh quái siêu mượt Up SM Pro v2.6.4 + Fresh DNS (`Rust & C# 1-1`):** bộ điều tiết nhịp đánh FIFO 16 đòn (`415..560ms`, khóa tường `60s`), xác nhận đòn `cmd=74`, blacklist ngắn `3.5s` tự mở khóa `0ms` ngay khi quái hồi sinh (`cmd=-13`), cầu dao 3 quái hụt `3.5s` + đổi khu chống loop tele, tách nhịp đánh thường (`Không TĐLT` đúng 1 mục tiêu/đòn) song hành mượt với `TĐLT`, và Fresh DNS UDP:53 (`1.1.1.1`/`8.8.8.8`) + Win2012R2 TCP KeepAlive (`15s/5s`) chống kẹt vào lại game.
- **Cảnh báo ⚡ Hết thể lực & tự xoay acc farm tiếp theo:** phát hiện acc hết thể lực (`<= 0` quá `3s` khi hết đậu / tắt ăn đậu), gắn nhãn **⚡ Hết thể lực** trên bảng QLTK (lưu bền trong `daily_runtime.json`, tự xóa khi sang ngày mới / Reset NRB / hồi thể lực), báo Nhật ký + Telegram, dừng acc cạn thể lực và tự động chạy acc farm tiếp theo trong danh sách.
- **🧠 Rải Map Thông Minh Theo Nhiệm Vụ (`TaskID`) trong nhóm map bạn chọn:** tự đọc `TaskID` live của từng acc, lọc đúng các map hợp lệ theo nhiệm vụ trong danh sách map người dùng tick, ưu tiên tránh 4 map đầu đông người nếu nhóm tick có map cao hơn, cân bằng tải theo từng Server và tự bật tách khu.
- **Tích hợp trình cập nhật tự động `update.exe` (Pure Rust Win32 — Win Server 2012 R2–Win 11):** tự kiểm tra bản mới từ `antibug.online` / GitHub Releases, tải & cập nhật toàn bộ QLTK + client bằng 1 bấm **⬆ Cập nhật** mà **bảo toàn cứng 100% thư mục `data/`**.

## Điểm mới v1.0.7
- **Tùy chọn mua 3 gói TĐLT tại NPC Santa (Map 5) đồng bộ 4 tầng (`UI ↔ Go ↔ C# ↔ Rust`):** hỗ trợ chọn trực tiếp **TĐLT 1 (`521` · 20 phút · 1 ngọc)**, **TĐLT 2 (`1523` · 200 phút · 9 ngọc)** hoặc **TĐLT 3 (`1524` · 500 phút · 22 ngọc)** trong mục 2 tab **⚔️ Map & Farm Nhanh**, giúp giảm số lần chạy qua lại Santa. Khóa chặt allowlist `521/1523/1524`, kiểm ngưỡng ngọc thật (`1/9/22` ngọc), tiếp cận Santa theo bước `<= 96px` chống `RESET_POINT` khi hết TĐLT, chừa nhịp settle `1.2s` + thử lại 1 lần (fallback `521` nếu túi chưa có `521`) và vá fallback Hồng ngọc (`buyType=3`) theo đúng gói đang mua.

## Điểm mới v1.0.6
- **Vá triệt để kẹt `Vào game [Booting/GameScr/offline] retry-ready` trên tab Chạy Hiện (`.NET 10` `SessionGuard.cs`):**
  - Tự phát hiện màn hình kẹt ngoài cụm đăng nhập (`GameScr`, `TransportScr`, `ClientInput`, `ServerScr`) khi rớt mạng / proxy chập chờn / `ForceRelog`, xóa sạch cờ `Controller.isLoadingData` / socket cũ rồi gọi `doResetToLoginScr(serverScreen)` để đăng nhập lại hoàn toàn tự động.
  - Bổ sung `IsTransitioningWorldMap` tránh báo nhầm `left-world` khi đang tải map, giữ nguyên `Cooldown` chờ server khi socket đóng và thêm watchdog cắt socket chết `15s` Auth / `18s` Boot / `30s` Download.

## Điểm mới v1.0.5
- **Vá triệt để kẹt NPC Cui (Map 19 → Map 68 Thung lũng Nappa) cho acc NV Kuku / chưa mở Cold (`Rust & C# 1-1`):** Ưu tiên khớp `"nappa"` trước (acc đã mở Cold) rồi tới `"dongy"` / `"agree"` / `"yes"` (acc NV Kuku / MĐĐ / Rambo / Fide / Xên hiện `["Đồng ý", "Từ chối", "Đến chỗ Kuku 5 ngọc"]`), hạ `fallback = -1` (cấm bấm nhầm `"Từ chối"` hay tốn 5 ngọc) và mở `min_task_id = 20`.
- **Tăng chuẩn xác quái bay ở chế độ `TĐLT Đứng im` (`Rust & C# 1-1`):** Riêng quái bay (như `Ốc mượn hồn` tại M68), hễ trượt 1 đòn là tự nhả đứng im + bám `±20px` vào tọa độ sống `(live_x, live_y)` ngay (quái đất vẫn đứng im 100%, không còn ăn 3 miss + bơm cooldown + blacklist 10s).
- **Khóa chống bấm nhầm menu NPC cũ trên Xmap Rust:** Tự dọn `st.menu` còn sót từ NPC khác (Cây đậu / Rương / Santa) trước khi mở đúng NPC của bước Xmap hiện tại.

## Điểm mới v1.0.4
- **Vá Nóng P0 An Toàn Hành Trang (Chặn Tuyệt Đối Bán Nhầm Trang Bị):** Tắt mặc định `Tự bán rác trắng` (`auto_sell_trash = false`, tự động tắt khi nâng cấp từ bản cũ `v1.0.0–v1.0.3` mà vẫn giữ nguyên lựa chọn nếu người dùng tự bật lại ở `v1.0.4`).
- **Login Baseline Bag Guard + Bộ Lọc Trắng SSOT (Rust & C# 1-1):** Tự chụp danh sách toàn bộ trang bị có sẵn trong hành trang lúc đăng nhập để bảo vệ tuyệt đối (kể cả trang bị trắng 0 sao như `Áo vàng Goku`), khóa cứng Đồ Thần Linh / Hủy Diệt / Thiên Sứ / Quần đi biển / đồ đã nâng cấp (`[+1..+8]`) / đồ đã ép sao / đồ SKH (cả các set mới) / đồ khóa không giao dịch, chỉ bán rác trắng mới rớt thêm trong phiên, tự dừng ngay khi đủ ô trống nhận NRB và blacklist ô không bán được chống kẹt Santa.
- **Nâng Cấp Lõi Farm Thông Minh Chuẩn Up SM Pro v2.6.2 (Rust & C# 1-1):** Cân bằng AIMD Auto-Tuner v2 (`+28ms`, tách riêng đòn thừa vào xác quái, cửa sổ trượt 10 đòn), đánh quái bay chuẩn tọa độ (`FlyMeleeRangeY=20`, lơ lửng đứng lệch `±20px` + giữ trên không `±4px/2.5s`, tự thả đứng im TĐLT khi quái ngoài tầm, blacklist 10s sau 3 miss), chốt mặc định `TĐLT Đứng im` (`tele_to_mob_tdlt = false`), chống `RESET_POINT` 15s + nghỉ 350ms, ưu tiên dứt điểm quái 1 HP / đã mất máu, đổi khu tránh K0.
- **Khắc Phục Triệt Để Kẹt `GD: MEET_NAV` & Tối Ưu Giao Dịch Gom (Chuẩn Auto Gom VP v1.0.4):** Đồng bộ `avoid_zones` 2 chiều khi gặp ghost-zone / lag ẩn NV (tự reset `zone_locked_sent`, thoát `ApproachPartner` chọn khu mới sạch), nhận thông báo chờ 2 phút đăng nhập server (`wait_cooldown` tự nới deadline), chống yo-yo tọa độ trời `y <= 24`, rút/cất rương theo ACK thật 2.5s không bỏ sót ô 0, ưu tiên stack cùng ID tránh bóp 1 ô/lượt.
- **Vá Lỗi Tự Vứt Item Theo ID (`0..9999`):** Hỗ trợ đầy đủ cả `ID 0` (`Áo vải 3 lỗ`) trên cả 4 tầng UI / Go / Rust / C#, tự tick bật `🗑 Tự vứt item theo ID` khi người dùng nhập ID, cho phép vứt đúng ID rác trắng người dùng chủ động cấu hình (kể cả đang có sẵn lúc đăng nhập) mà vẫn giữ chặt khóa bảo vệ Thần Linh / Hủy Diệt / Thiên Sứ / SKH / `+cấp` / sao ép / Porata / Thỏi Vàng / TĐLT / Túi & bộ NRB.

## Điểm mới v1.0.3
- **Vá Triệt Để Kẹt Map & Kẹt Quái Khi Farm Chay (Không TĐLT):** Bỏ hoàn toàn bước nhảy dài qua map không có TĐLT gây `RESET_POINT` lặp (cả C# lẫn Rust chuyển sang đi bộ/lướt BFS theo lưới địa hình `<= 96px`), cấm phạt cổng duy nhất trên map một chiều, dùng BFS TileGrid khi áp sát quái ở chế độ Up Chay + tự động tạm bỏ qua quái kẹt địa hình 12s (`MobWatchdog`).
- **Tính Năng Không Nhặt Vật Phẩm Theo ID (Chuẩn Mod DP):** Thêm ô **🚫 ID Không Nhặt** ngay mục 6 tab **⚔️ Map & Farm Nhanh**, đi kèm nút 1-chạm trong **🎒 Hành Trang Live** & preset rác bãi (đá nâng cấp, sao pha lê, vàng, đồ trắng...); ưu tiên lọc chặn trước cả `Nhặt tất cả` / `Nhặt vàng` nhưng **luôn khóa cứng bảo vệ Túi NRB (`1958`) và bộ Ngọc Rồng Băng (`925..931`)**.
- **Hết Giật Khung Khi Vừa Pem Vừa Nhặt:** Siết tầm nhặt đồ thường ở chế độ Up Chay chuẩn `<= 36px` (không gửi lệnh nhặt xa bị server từ chối lặp) và tách riêng tick nhặt đồ với tick di chuyển (`charMove`) để pem quái mượt ổn định.

## Điểm nổi bật
- **Chạy mượt từ Win 7 / Windows Server 2012 / 2012 R2+ tới Win 10/11:** QLTK viết bằng Go 1.20.14 (`http://127.0.0.1:20349`) + Engine chạy ẩn Rust 1.77.2 IOCP (`msvcrt.dll`, ~1 MB RAM/acc · 0% GPU) + Client hiện tab `.NET 10` Win32 (0 Unity).
- **Chọn / rải map & farm siêu nhanh:** Hỗ trợ gán chung 1 map hoặc rải mỗi acc 1 map, chia khu đều, mở khóa khu tự tách khu (`KAuto`), đổi khu trống khi hết quái, Next map 127 map chuẩn Mod PC (Nappa 3-shot, bỏ tàu vũ trụ 0 ngọc + Capsule), TĐLT Blink hoặc Up Chay mượt, AIMD Auto-Tuner & Goback.
- **⚔️ Hội đồng diệt Boss cùng map (tùy chọn):** Khi nhiều acc cùng farm chung 1 map, bật tính năng này để cả dàn cùng map tự dồn sang đánh hẹo Boss rồi tự tách trả về khu riêng farm tiếp (tắt mặc định = né Boss sang khu vắng).
- **Combo 27 Skill & Hiện ID Vật Phẩm Live:** Tick trực tiếp kỹ năng thật trên acc hoặc bảng 27 skill; bảng **🎒 Hành Trang Live** cho bấm 1 chạm vào **🚫 Không nhặt** / **🗑 Tự vứt** / **💊 Tự dùng** / **🧲 Nhặt thêm**.
- **Auto Gom Túi về 1 Acc Nhận an toàn 3 lớp:** Khóa cứng `CharID` Acc Nhận chống giao dịch nhầm, tự đánh thức Acc Nhận khi có acc xong `2/2` (hoặc bấm **Gom Ngay**), tự rút/cất Rương, xong `2/2` + gom sạch tự dừng xoay acc Farm kế tiếp.
- **Tích hợp sẵn Captcha & Proxy:** Tự giải Captcha + phản hồi chất lượng AI, hỗ trợ Proxy tĩnh HTTP/SOCKS5 fail-closed & FlashProxy xoay 0s, mã hóa tài khoản AES-256-GCM cục bộ, báo Telegram.

## Khởi chạy nhanh
1. Giải nén toàn bộ file ZIP ra một thư mục riêng (ví dụ `C:\ModX_AutoFarmNRB\`) — không chạy trực tiếp trong WinRAR.
2. Mở `ModX_HTeam_AutoFarmNRB.exe` — Web QLTK tự mở tại `http://127.0.0.1:20349`.
3. Thêm tài khoản (`+ Thêm Acc` hoặc `📥 Nhập Nhiều`), đặt **1 acc làm Acc Nhận** (`📦 Đặt Nhận`) cho mỗi Server cần gom.
4. Chọn Map Farm (`🗺 Gán / Rải Map` hoặc tab `⚔️ Map & Farm Nhanh`), chọn TĐLT hoặc Up Chay, thêm **🚫 ID Không Nhặt** nếu muốn lọc rác bãi → bấm `👻 Chạy Ẩn` (khuyên dùng trên VPS Win 2012+ ~1 MB/acc) hoặc `👁 Chạy Hiện` (Win 10/11).
