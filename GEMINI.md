# MOD X · H TEAM — Auto Farm Bộ Ngọc Rồng Băng & Gom Túi v1.0.0

## Tổng quan
Hệ thống treo **Auto Farm Bộ Ngọc Rồng Băng (2 túi/ngày/acc)** & **Auto Gom Túi về 1 Acc Nhận** cho Ngọc Rồng Online v250 (Clean-Room Hybrid, chạy được từ **Win 7 / Win Server 2012 / 2012 R2+**, Win 10/11):
- **Go Web QLTK (`ModX_HTeam_AutoFarmNRB.exe`, Go 1.20.14)**: Web `:20349`, Socket Hub `:20348`, chọn/rải map farm nhanh, chia khu & đổi khu hết quái, đếm chuẩn `Túi NR Băng hôm nay (0/2)` + `Quái hôm nay` + `Đã gom`, tự đổi acc tiếp theo khi đủ 2/2, TradeHub gom túi khóa cứng `CharID` Acc Nhận, Proxy tĩnh + FlashProxy xoay, Captcha, Telegram.
- **Engine chạy ẩn Rust IOCP (`game\nro-swarm.exe`, `rustc 1.77.2-x86_64-pc-windows-gnu` `msvcrt.dll`)**: chạy mượt Win 2012+, ~1 MB RAM/acc, đồng bộ 1-1 cơ chế farm nhanh, bảo vệ cứng Túi NR Băng (`1958` + tự nhận diện live) & viên NR Băng (`925..931`), tự giao dịch gom túi & cất rương.
- **Client hiện tab `.NET 10` Win32 (`game\NroClient250.exe`)**: dành cho Win 10/11 khi cần bấm Hiện tab soi trực tiếp, đồng bộ 1-1 Rust & Go.

## Lệnh build & test
```powershell
.\build.bat
.\game\NroClient250.exe --selftest
& "$env:USERPROFILE\sdk\go1.20.14\bin\go.exe" test -race -count=1 ./...
pushd swarm-rs; $env:PATH="C:\Tools\mingw64\bin;$env:PATH"; cargo +1.77.2-x86_64-pc-windows-gnu test; popd
node --check frontend\js\*.js
& "$env:USERPROFILE\.gemini\tools\checksize\checksize.exe" .
.\pack_release.bat
```

## Quy ước
- Mọi file code tự viết < 500 dòng (tối đa < 800 dòng), 0 FAIL `checksize.exe`.
- Không commit `data/`, `release/`, binary `.exe`/`.zip`, thông tin tài khoản/key thật.
- Mọi thay đổi schema giữa Frontend ↔ Go ↔ C# ↔ Rust phải đồng bộ 1 nguồn sự thật theo `specs/auto-farm-nrb/spec.md`.
