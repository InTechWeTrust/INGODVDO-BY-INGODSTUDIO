# ออกรุ่นใหม่และการอัปเดตอัตโนมัติ

แอปที่ติดตั้งแล้วจะเช็กอัปเดตจาก `latest.json` ของ GitHub Release ที่ตั้งเป็น **Latest** เสมอ

```
https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/releases/latest/download/latest.json
```

ลิงก์นี้ชี้ไปรุ่นล่าสุดเอง ไม่ต้องแก้ในแอปเมื่อออกรุ่นใหม่ ตัวติดตั้งทุกตัวลงลายเซ็น (minisign) แอปตรวจลายเซ็นกับ public key ใน `src-tauri/tauri.conf.json` ก่อนติดตั้ง ไฟล์ที่ลายเซ็นไม่ตรงจะไม่ถูกติดตั้ง

## ออกรุ่นด้วยคำสั่งเดียว

```powershell
.\tools\release.ps1
```

สคริปต์ทำตามลำดับนี้ และหยุดทันทีถ้าขั้นใดไม่ผ่าน

1. ตรวจว่าอยู่ที่ `main` ไม่มีไฟล์ค้าง commit และมีกุญแจลงลายเซ็น
2. เลือกเลขรุ่นจาก commit ตั้งแต่แท็ก `v*` ล่าสุด (`tools/bump.py`)
   - `BREAKING CHANGE` หรือ `type!:` → major
   - `feat:` → minor
   - อื่น ๆ → patch
   - ยังไม่มีแท็กเลย ใช้เลขใน `Cargo.toml` เป็นรุ่นแรก
3. เขียนเลขรุ่นใน `Cargo.toml`, `Cargo.lock`, `tauri.conf.json`, ชื่อหน้าต่าง `Ingodvdo-Preview-V{รุ่น}`, `ui/index.html`, README และวันเปลี่ยนไลเซนส์ของรุ่นนั้นใน LICENSE
4. ตรวจรายการส่วนประกอบภายนอก (`tools/third_party.py`) รันเทสทั้งหมด และเทสขอบเขตแพ็กเกจ
5. build หน้าจอ (`trunk build --release`) และตัวติดตั้ง NSIS ที่ลงลายเซ็น (`cargo tauri build`)
   ตัวติดตั้งไม่มี runtime ในตัว หลังคัดลอกโปรแกรมมันรัน `ingodvdo.exe --setup-runtime` ซึ่งดาวน์โหลด Tela, Basalt
   และ Bandit v2 (ไม่มี Python สำหรับเสียงแล้ว) ทุกไฟล์ล็อกขนาดและ SHA-256 ไว้ใน `src-tauri/src/runtime_setup.rs`
   ไฟล์ Basalt (`basalt-runtime-v0.7.3.zip` บีบจาก `runtime/basalt-v0.7.3` ที่ `tools/prepare_basalt.py` ประกอบ) และ
   `bandit-v2-multi.onnx` อยู่ใน GitHub Release แท็ก `runtime-v1` ถ้าเปลี่ยนไฟล์ใด ต้องออกแท็ก `runtime-v2` และแก้ค่าที่ล็อกไว้
6. สร้าง `latest.json` และ `SHA256SUMS.txt` (`tools/prepare-update.ps1`)
7. commit `release: v{รุ่น}` สร้างแท็ก แล้ว push
8. ออก GitHub Release ชื่อ `Ingodvdo-Preview-V{รุ่น}` ตั้งเป็น Latest แนบตัวติดตั้ง `.sig`, `latest.json` และ `SHA256SUMS.txt`
   และสำเนาชื่อ `INGODVDO_x64-setup.exe` (ไม่มีเลขรุ่น) ให้ลิงก์ใน README `releases/latest/download/INGODVDO_x64-setup.exe` ได้รุ่นล่าสุดเสมอ
9. อ่าน `latest.json` จากลิงก์ข้างบนอีกครั้ง ต้องได้เลขรุ่นใหม่

ตัวเลือก

- `-Version 1.2.0` กำหนดเลขรุ่นเอง
- `-NoPublish` build, commit และแท็กในเครื่อง ไม่ push และไม่ออก Release

## กุญแจลงลายเซ็น

- กุญแจส่วนตัวอยู่ที่ `%USERPROFILE%\.tauri\ingodvdo-by-ingodstudio.key` (เปลี่ยนได้ด้วย `-KeyPath`) **ห้ามใส่ในเรโป**
- สคริปต์ส่งกุญแจผ่านตัวแปรแวดล้อมเฉพาะตอน build แล้วลบทิ้งทันที
- ถ้ากุญแจหาย แอปที่ติดตั้งไว้จะอัปเดตเองไม่ได้อีก ต้องดาวน์โหลดตัวติดตั้งรุ่นใหม่ไปลงเอง ควรเก็บสำเนากุญแจไว้ในที่ปลอดภัยนอกเครื่อง

## ตรวจหลังออกรุ่น

```powershell
Invoke-RestMethod https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/releases/latest/download/latest.json
```

ค่า `version` ต้องเป็นรุ่นที่เพิ่งออก และ `platforms.windows-x86_64.url` ต้องชี้ไปตัวติดตั้งของรุ่นนั้น
