# HƯỚNG DẪN SỬ DỤNG — Auto Farm Bộ Ngọc Rồng Băng & Gom Túi v1.0.0

## 1. Chuẩn bị nhanh
- Giải nén toàn bộ file `.zip` ra một thư mục riêng (ví dụ `C:\ModX_AutoFarmNRB\`), giữ nguyên thư mục `game\`.
- Mở `ModX_HTeam_AutoFarmNRB.exe` (trình duyệt tự mở `http://127.0.0.1:20349`).
- **Trên Windows Server 2012 / 2012 R2 / VPS yếu:** dùng nút **👻 Chạy Ẩn** (Rust IOCP ~1 MB RAM/acc · 0% GPU).
- **Trên Windows 10 / 11:** dùng **👁 Chạy Hiện** (.NET 10 Win32) để soi trực tiếp hoặc **👻 Chạy Ẩn** để treo nhiều acc siêu nhẹ.

## 2. Nhập tài khoản, chỉnh Luồng & phân vai
- Vào tab **👥 Tài Khoản** → bấm **+ Thêm Acc** hoặc **📥 Nhập Nhiều**.
- Định dạng nhập nhanh mỗi dòng: `user|pass|sv|proxy|mapId|role` (cột `role` điền `farm` hoặc `nhan`, bỏ trống mặc định là `farm`).
- Hoặc tick chọn 1 acc sau khi nhập rồi bấm **📦 Đặt Nhận** để chọn làm Acc Nhận Kho cho Server đó.
- Bấm nút **⚡ Luồng & Cỡ** ngay thanh công cụ để chỉnh nhanh **Số luồng chạy song song**, **Kích thước cửa sổ hiện tab** và chế độ Eco.

## 3. Chọn Map, Kỹ năng & Hội đồng diệt Boss
- Bấm **🗺 Gán / Rải Map** để gán chung 1 map (ví dụ cụm Nappa) hoặc rải mỗi acc 1 map theo tên tiếng Việt rõ ràng.
- Bấm vào tên map/khu trên từng dòng acc để đổi nhanh Map, gõ số khu cố định hoặc bấm **🔓 Mở khóa khu (`KAuto`)** để tool tự chia khu trống.
- Sang tab **⚔️ Map & Farm Nhanh**:
  - Chọn **TĐLT Blink** hoặc **Up Chay**, tự đổi khu trống khi hết quái, tự bán rác chừa ô trống hành trang nhận Túi NR Băng.
  - **Chọn Combo 27 Skill 3 hành tinh:** bấm trực tiếp vào skill trên acc đang chạy hoặc bảng 27 skill (tool tự chuyển sang `Tùy chọn Combo` và đồng bộ xuống game ngay).
  - **Hiện ID vật phẩm để vứt / dùng / nhặt thêm (mục 6):** khi có acc đang chạy, bảng **🎒 Hành Trang Live** tự hiện đủ `#ID + Tên + Số lượng` đồ đang có trên acc — bấm 1 chạm để thêm vào ô **Tự vứt** / **Tự dùng** / **Nhặt thêm** (đồ bảo vệ như Túi NRB, Thỏi vàng, TĐLT, Capsule có biểu tượng `🔒` chống vứt nhầm); mở túi trực tiếp trong game (Chạy Hiện) cũng hiển thị sẵn `ID: ...`.
  - **⚔️ Hội đồng diệt Boss cùng map:** khi tick chọn và nhiều acc đang farm chung 1 map, hễ acc nào trong khu có Boss thì **toàn bộ acc cùng map & cùng Server sẽ tự dồn về khu đó đánh hẹo Boss** lần lượt từ acc đầu đến acc cuối, diệt xong tự tách khu farm tiếp. (Bỏ tick = né Boss sang khu vắng).

## 4. Auto Gom Túi NR Băng
- Sang tab **📦 Auto Gom Túi**:
  - **Chỉ tiêu Túi/ngày:** mặc định `2` (đúng giới hạn sự kiện 2 túi/ngày/acc).
  - **ID Túi NR Băng:** mặc định `1958` + bật **Tự nhận diện ID Túi NR Sao Băng live** để tự bắt thêm nếu game mở ID túi mới; có thể điền thêm ID thủ công cách nhau dấu phẩy.
  - **Map hẹn GD:** chọn `Đảo Kamê (5)` hoặc `Siêu Thị (84)`.
  - **Khóa cứng CharID Acc Nhận:** lần đầu Acc Nhận vào game tool tự khóa `CharID` nhân vật; muốn đổi sang nhân vật khác phải bấm **🔓 Mở khóa ID**.
  - Muốn gom sớm giữa ngày: bấm **📦 Gom Ngay** (acc chưa đủ 2/2 sẽ tự quay lại farm tiếp sau khi giao dịch xong).

## 5. Proxy, Captcha & Thống kê ngày
- Tab **⚡ Proxy & FlashProxy**: nhập danh sách Proxy tĩnh HTTP/SOCKS5 hoặc key FlashProxy xoay tự động (fail-closed không tụt về IP thật).
- Tab **⚙ Cài Đặt & Captcha**: dán API Key `antibug.online` (hoặc API giải Captcha tùy chỉnh), cấu hình Telegram.
- Tab **📊 Thống Kê NR Băng**: xem tổng túi nhận hôm nay, số acc xong `2/2`, tổng đã gom, tồn kho trên Acc Nhận, số viên NRB `1–7★` và số quái đã giết từng acc. Tự reset lúc `04:00` mỗi ngày hoặc khi phát hiện bảo trì.
