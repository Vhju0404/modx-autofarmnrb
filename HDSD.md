# HƯỚNG DẪN SỬ DỤNG — Auto Farm Bộ Ngọc Rồng Băng & Gom Túi v1.0.7

## Điểm mới v1.0.7
- **Tùy chọn mua 3 gói TĐLT tại Santa (Map 5):** ngay mục 2 tab **⚔️ Map & Farm Nhanh**, chọn **TĐLT 1 — 20 phút (1 ngọc · ID `521`)**, **TĐLT 2 — 200 phút (9 ngọc · ID `1523`)** hoặc **TĐLT 3 — 500 phút (22 ngọc · ID `1524`)** để hạn chế chạy đi chạy lại Santa. Đồng bộ 1-1 trên cả **Chạy Hiện (`.NET 10`)** lẫn **Chạy Ẩn (`Rust IOCP`)**, tự kiểm đúng ngưỡng ngọc (`1 / 9 / 22` ngọc) trước khi chạy qua Santa và hỗ trợ fallback Hồng ngọc (`buyType=3`) theo đúng gói đã chọn.

## Điểm mới v1.0.6
- **Vá triệt để kẹt `Vào game [Booting/GameScr/offline] retry-ready` trên tab Chạy Hiện (`.NET 10`):** tự đóng socket cũ và đưa về màn đăng nhập để vào lại game mỗi khi rớt mạng / proxy chập chờn; giữ nguyên thời gian chờ server (`Cooldown`) và tự cắt kết nối treo sau `15–18s`. *(Khi treo nhiều luồng vẫn khuyên dùng nút **👻 Chạy Ẩn** ~1 MB/acc cho siêu nhẹ).*

## Điểm mới v1.0.5
- **Hết kẹt NPC Cui ở Thành phố Vegeta (M19 → M68 Nappa)** cho acc đang làm NV Kuku / Mập Đầu Đinh / Rambo / Fide / Xên (chưa mở Hành tinh Cold): tự chọn đúng **`Đồng ý`** (0 tốn ngọc, không bấm nhầm `Từ chối` hay nút 5 ngọc).
- **Đánh quái bay chuẩn xác ở `TĐLT Đứng im`:** hễ quái bay lệch vị trí hụt 1 phát là tự bám ngay tọa độ sống `±20px`, không ăn chuỗi 3 miss.
- **Khóa menu NPC trên Xmap:** chống bấm nhầm vào menu cũ còn sót từ Cây đậu / Rương / Santa.

## 1. Chuẩn bị nhanh
- Giải nén toàn bộ file `.zip` ra một thư mục riêng (ví dụ `C:\ModX_AutoFarmNRB\`), giữ nguyên thư mục `game\`.
- Mở `ModX_HTeam_AutoFarmNRB.exe` (trình duyệt tự mở `http://127.0.0.1:20349`).
- **Trên Windows Server 2012 / 2012 R2 / VPS yếu:** dùng nút **👻 Chạy Ẩn** (Rust 1.77.2 IOCP ~1 MB RAM/acc · 0% GPU).
- **Trên Windows 10 / 11:** dùng **👁 Chạy Hiện** (.NET 10 Win32) để soi trực tiếp hoặc **👻 Chạy Ẩn** để treo nhiều acc siêu nhẹ.

## 2. Nhập tài khoản, chỉnh Luồng & phân vai
- Vào tab **👥 Tài Khoản** → bấm **+ Thêm Acc** hoặc **📥 Nhập Nhiều**.
- Định dạng nhập nhanh mỗi dòng: `user|pass|sv|proxy|mapId|role` (cột `role` điền `farm` hoặc `nhan`, bỏ trống mặc định là `farm`).
- Hoặc tick chọn 1 acc sau khi nhập rồi bấm **📦 Đặt Nhận** để chọn làm Acc Nhận Kho cho Server đó.
- Bấm nút **⚡ Luồng & Cỡ** ngay thanh công cụ để chỉnh nhanh **Số luồng chạy song song**, **Kích thước cửa sổ hiện tab** và chế độ Eco.

## 3. Chọn Map, Kỹ năng, Không Nhặt Theo ID (Mới v1.0.3) & Hội đồng diệt Boss
- Bấm **🗺 Gán / Rải Map** để gán chung 1 map (ví dụ cụm Nappa) hoặc rải mỗi acc 1 map theo tên tiếng Việt rõ ràng.
- Sang tab **⚔️ Map & Farm Nhanh**:
  - Chọn **TĐLT Blink** hoặc **Up Chay** (v1.0.3 chạy BFS địa hình `<= 96px` không kẹt map / không kẹt quái, tự tách tick nhặt đồ với di chuyển cho mượt).
  - **Combo 27 Skill 3 hành tinh:** bấm trực tiếp vào skill trên acc đang chạy hoặc bảng 27 skill.
  - **🚫 Không nhặt vật phẩm theo ID (mục 6 — Mới v1.0.3):** gõ trực tiếp danh sách ID cách nhau dấu phẩy (ví dụ `225, 220, 441, 190`) hoặc chọn thẻ **🚫 Chọn Không Nhặt** trong **🎒 Hành Trang Live** / preset rác bãi để bấm 1 chạm. Tool chặn nhặt các ID này kể cả khi bật `Nhặt tất cả`, riêng **Túi NRB (`1958`)** và **bộ NRB (`925..931`)** luôn được khóa bảo vệ tuyệt đối.
  - **⚔️ Hội đồng diệt Boss cùng map:** khi tick chọn và nhiều acc đang farm chung 1 map, cả dàn cùng map & cùng Server sẽ tự dồn về khu có Boss đánh hẹo rồi tự tách khu farm tiếp.
  - **🛡 Vá an toàn Tự bán rác trắng (Mới v1.0.4):** Tính năng `Tự bán rác trắng` mặc định **TẮT** (tự tắt khi nâng cấp từ v1.0.3). Khi người dùng chủ động bật, bộ lọc SSOT + **Login Baseline Bag Guard** bảo vệ 100% mọi trang bị mang sẵn từ lúc đăng nhập, khóa tuyệt đối Đồ Thần Linh / Hủy Diệt / Thiên Sứ / Quần đi biển / đồ nâng cấp (`[+1..+8]`) / đồ đã ép sao / đồ SKH (cả các set mới) / đồ khóa không giao dịch, chỉ bán rác trắng mới rớt trong phiên và dừng ngay khi đủ số ô trống nhận NRB.
  - **⚡ Farm thông minh & Tự vứt theo ID (Mới v1.0.4):** Lõi đánh thông minh chuẩn Up SM Pro (AIMD Auto-Tuner v2 `+28ms`, mặc định `TĐLT Đứng im`, xử lý quái bay lơ lửng chuẩn xác, tự né K0). Mục **🗑 Tự vứt item theo ID** hỗ trợ cả `ID 0` (`Áo vải 3 lỗ`), tự tick bật ngay khi nhập ID và tự gửi xác nhận `cmd -43` tại bãi (vẫn khóa cứng toàn bộ đồ giá trị & bộ NRB).

## 4. Auto Gom Túi NR Băng
- Sang tab **📦 Auto Gom Túi**:
  - **Chỉ tiêu Túi/ngày:** mặc định `2` (đúng giới hạn sự kiện 2 túi/ngày/acc).
  - **ID Túi NR Băng:** mặc định `1958` + bật **Tự nhận diện ID Túi NR Sao Băng live**.
  - **Map hẹn GD:** chọn `Đảo Kamê (5)` hoặc `Siêu Thị (84)` — v1.0.4 tự né khu lag / ẩn nhân vật (`avoid_zones`), tự chờ đếm ngược 2 phút đăng nhập và chống kẹt `GD: MEET_NAV`.
  - **Khóa cứng CharID Acc Nhận:** lần đầu Acc Nhận vào game tool tự khóa `CharID`; muốn đổi nhân vật bấm **🔓 Mở khóa ID**.
  - Muốn gom sớm giữa ngày: bấm **📦 Gom Ngay**.

## 5. Proxy, Captcha & Thống kê ngày
- Tab **⚡ Proxy & FlashProxy**: nhập Proxy tĩnh HTTP/SOCKS5 hoặc key FlashProxy xoay tự động (fail-closed không tụt về IP thật).
- Tab **⚙ Cài Đặt & Captcha**: dán API Key `antibug.online` (hoặc API giải Captcha tùy chỉnh), cấu hình Telegram.
- Tab **📊 Thống Kê NR Băng**: xem tổng túi nhận hôm nay, số acc xong `2/2`, tổng đã gom, tồn kho trên Acc Nhận, số viên NRB `1–7★` và số quái đã giết từng acc. Tự reset lúc `04:00` mỗi ngày hoặc khi phát hiện bảo trì.
