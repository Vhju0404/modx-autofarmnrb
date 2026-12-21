# MOD X · H TEAM — Auto Farm Bộ Ngọc Rồng Băng & Gom Túi v1.0.0

Tool chuyên dụng farm **Túi Ngọc Rồng Sao Băng / Bộ Ngọc Rồng Băng (tối đa 2 túi/ngày/acc)** trên nền farm siêu tốc & tự động gom toàn bộ túi về **1 Acc Nhận** cùng Server. 100% Clean-Room, mã nguồn mở, 0% Keylog.

## Điểm nổi bật
- **Chạy mượt từ Win 7 / Windows Server 2012 / 2012 R2+ tới Win 10/11:** QLTK viết bằng Go 1.20.14 (`http://127.0.0.1:20349`) + Engine chạy ẩn Rust IOCP (`msvcrt.dll`, ~1 MB RAM/acc · 0% GPU) + Client hiện tab `.NET 10` Win32 (0 Unity).
- **Chọn / rải map & farm siêu nhanh:** hỗ trợ gán chung 1 map hoặc rải mỗi acc 1 map, chia khu đều, mở khóa khu tự tách khu (`KAuto`), đổi khu trống khi hết quái, Next map 127 map chuẩn Mod PC (Nappa 3-shot, bỏ tàu vũ trụ 0 ngọc + Capsule), TĐLT Blink hoặc Up Chay, AIMD Auto-Tuner, Goback & chỉnh luồng / kích thước tab ngay ở màn hình chính.
- **⚔️ Hội đồng diệt Boss cùng map (tùy chọn):** khi nhiều acc cùng farm chung 1 map, bật tính năng này để **acc nào gặp Boss trong khu thì cả dàn cùng map tự dồn sang đánh hẹo Boss**, ưu tiên lần lượt **từ acc đầu đến acc cuối**, xong Boss tự tách trả từng acc về khu riêng farm tiếp (tắt mặc định = né Boss sang khu vắng như bình thường).
- **Combo 27 Skill & Hiện ID Vật Phẩm Live:** tick trực tiếp kỹ năng thật trên acc hoặc bảng 27 skill; tự hiện danh sách **#ID + Tên vật phẩm đang có trong Hành Trang** các acc chạy ngay tại mục 6 (kèm preset rác bãi & hiện `ID:` ngay khi soi đồ trong game), bấm 1 chạm để thêm vào Tự vứt / Tự dùng / Nhặt thêm (khóa cứng bảo vệ đồ NRB/SKH/TV/TĐLT/Porata).
- **Đếm & thống kê chuẩn theo ngày:** đếm số quái giết hôm nay, số túi nhận hôm nay (`0/2`), tổng túi trong Hành trang + Rương, số túi đã gom, số viên NRB `1–7★`, tự chừa ô trống hành trang để không bị mất túi, tự reset ngày lúc `04:00` hoặc khi phát hiện bảo trì.
- **Khóa bảo vệ tuyệt đối:** mặc định ID `1958` (*Túi ngọc rồng băng*) + tự đọc tên vật phẩm live từ server nếu sự kiện thêm ID túi mới; khóa cứng chống vứt/bán/tự mở túi và bảo vệ trọn bộ Ngọc Rồng Băng `925..931`.
- **Auto Gom Túi về 1 Acc Nhận an toàn 3 lớp:** khóa cứng `CharID` Acc Nhận chống giao dịch nhầm, tự đánh thức Acc Nhận khi có acc xong `2/2` (hoặc bấm **Gom Ngay**), tự rút túi từ Rương acc Farm, tự cất túi vào Rương Acc Nhận, xong `2/2` + gom sạch thì dừng acc và tự xoay sang acc Farm kế tiếp.
- **Tích hợp sẵn Captcha & Proxy:** tự giải Captcha qua `antibug.online` (hoặc API tùy chỉnh), hỗ trợ Proxy tĩnh HTTP/SOCKS5 fail-closed & FlashProxy xoay 0s, mã hóa tài khoản AES-256-GCM cục bộ, báo Telegram.

## Khởi chạy nhanh
1. Giải nén toàn bộ file ZIP ra một thư mục riêng (ví dụ `C:\ModX_AutoFarmNRB\`) — không chạy trực tiếp trong WinRAR.
2. Mở `ModX_HTeam_AutoFarmNRB.exe` — Web QLTK tự mở tại `http://127.0.0.1:20349`.
3. Thêm tài khoản (`+ Thêm Acc` hoặc `📥 Nhập Nhiều`), đặt **1 acc làm Acc Nhận** (`📦 Đặt Nhận`) cho mỗi Server cần gom.
4. Chọn Map Farm (`🗺 Gán / Rải Map` hoặc tab `⚔️ Map & Farm Nhanh`), bật **⚔️ Hội đồng diệt Boss cùng map** nếu muốn cả dàn cùng map dồn vào dọn Boss, và kiểm tra cấu hình gom ở tab `📦 Auto Gom Túi`.
5. Bấm `👻 Chạy Ẩn` (khuyên dùng trên VPS Win 2012+ ~1 MB/acc) hoặc `👁 Chạy Hiện` (Win 10/11).
