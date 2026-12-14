# Basalt สำหรับ Qwen4 ในเครื่อง

INGODVDO ใช้ Basalt เป็นตัวเลือกสำหรับงานภาษา ส่วนงานสร้างภาพและวิดีโอใช้ Tela ชุดติดตั้ง Windows x64 แยกเอนจินภาษาออกจากไฟล์น้ำหนักโมเดล

## สร้างแพ็กเกจจากโค้ดที่เพิ่งเช็กเอาต์

ใช้ Python 3.11 ขึ้นไปสำหรับเตรียมไฟล์ จากโฟลเดอร์หลักโปรเจ้คให้เตรียม runtime ก่อน build แอปหรือรันชุดทดสอบ Tauri

~~~powershell
python -B tools/prepare_basalt.py
python -B tools/test_prepare_basalt.py
cargo test --locked -p ingodvdo basalt_install::tests
~~~

สคริปต์ตรวจ ZIP ที่มีอยู่ในเครื่องก่อน หากไม่มีจะดึงจาก [Basalt v0.7.3](https://github.com/jesdga95/basalt/releases/tag/v0.7.3) และใช้แคชใน `.work/basalt-packages` สำหรับไฟล์ที่ต้องโหลด ระบุ ZIP ต้นฉบับเองได้ด้วย `--archive <path>` ไฟล์ Python และ wheel ต้องมีเครือข่ายในรอบแรกที่แคชว่าง

ผลลัพธ์อยู่ที่ `runtime/basalt-v0.7.3/` และ Tauri จะบรรจุโฟลเดอร์นี้เป็น resource ตาม `src-tauri/tauri.conf.json` สคริปต์จะตรวจของเดิมเมื่อสั่งซ้ำ หากต้องสร้างสำเนาเพื่อเทียบให้ใช้ `--output <โฟลเดอร์ใหม่>` ไม่ควรนำ virtual environment ส่วนตัว การตั้งค่าผู้ใช้ หรือโมเดลมาวางในโฟลเดอร์นี้

## ไฟล์และสิทธิ์ที่มากับแพ็กเกจ

- ZIP ต้นฉบับ `basalt-v0.7.3-windows-x64.zip` มี SHA-256 `7da2e73c36262bec8d7d320eea5ac13eb8257989ff031332bd4975535ab11fbb` คงไฟล์ `LICENSE` ของ Basalt (MIT) และ `THIRD_PARTY_LICENSES` ไว้กับ `bin/`, `serve/`, `data/` และส่วนประกอบอื่นจากผู้เผยแพร่
- [CPython 3.14.7 แบบ embeddable สำหรับ Windows x64](https://www.python.org/downloads/release/python-3147/) อยู่ใต้ `python/` พร้อม `LICENSE.txt` กำหนดเส้นทางนำเข้าใน `python314._pth` ให้ใช้โมดูลในชุดนี้
- `tools/basalt-wheels.json` ตรึงชื่อ URL และ SHA-256 ของ wheel จำนวน 10 ไฟล์ตามข้อกำหนดเซิร์ฟเวอร์ รวม colorama สำหรับ Windows ไฟล์สิทธิ์ในแต่ละ `.dist-info/` ยังคงอยู่ใต้ `python/packages/`
- ปรับ Pillow ในแพ็กเกจและ `requirements.txt` ที่จัดส่งจาก 12.3.0 เป็น [13.0.0](https://pypi.org/project/pillow/13.0.0/) ตามผลตรวจไลบรารี รุ่นนี้ใช้เฉพาะงานข้อความ ไม่มีการเปลี่ยนไบนารีของ Basalt หรือไฟล์ ZIP ต้นทาง
- `tools/basalt-runtime.sha256` ตรึงแฮชของ `INGOD-SHA256SUMS.txt` ทั้งสคริปต์เตรียมไฟล์และตัวตรวจใน Rust ใช้ค่าเดียวกัน เมื่อต้องอัปเกรดให้ตรวจแหล่งที่มา สิทธิ์ และความต่างของไฟล์ก่อนเปลี่ยนค่าที่ตรึงไว้

## โมเดลและข้อจำกัด

ผู้ใช้สั่งติดตั้งโมเดลแยกต่างหาก แอปจะตรวจไฟล์ที่มีอยู่ก่อนเพื่อหลีกเลี่ยงการดาวน์โหลดซ้ำ การติดตั้งใหม่ใช้ [Qwen4-35B-A3B-NVFP4.basalt จาก jesdga](https://huggingface.co/jesdga/Qwen4-35B-A3B-Basalt/tree/fde27ca96fb02865c677d689a453ae23e826ddfb) ขนาด 34,384,266,513 ไบต์ ภายใต้ Apache 2.0 ตรวจขนาดและ SHA-256 ก่อนนำไฟล์ไปใช้ และไม่เขียนทับไฟล์เดิม รองรับไฟล์จาก [รุ่นเดิม 8d5b276](https://huggingface.co/jesdga/Qwen4-35B-A3B-Basalt/tree/8d5b27684bcfd9c4950f443ac727a8802716aa4d) เมื่อแฮชตรงกันด้วย

ค่าเริ่มต้นสำหรับไฟล์ใหม่อยู่ใต้ `Models\LLM\Qwen4-35B-A3B-NVFP4-Basalt-fde27ca` ในโฟลเดอร์ Models ที่ตั้งไว้ (ค่าเริ่มต้นคือ `models\` ในโฟลเดอร์โปรแกรม) หรือเลือกโฟลเดอร์อื่นก่อนดาวน์โหลด หรือชี้ไฟล์ `.basalt` ที่มีอยู่แล้วในตั้งค่าสมอง เลือกไดรฟ์ที่ว่างอย่างน้อย 35 GB และรองรับไฟล์ขนาดใหญ่ เช่น NTFS หรือ exFAT แอปจะปฏิเสธ FAT32 ก่อนเริ่มดาวน์โหลด การตรวจไฟล์ครั้งแรกอาจใช้เวลาตามความเร็ว SSD และ CPU

บน Windows แอปเปลี่ยนชื่อไฟล์ที่ตรวจแฮชผ่านแล้วในโฟลเดอร์เดิมด้วย [MoveFileW](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefilew) หากมีกระบวนการอื่นสร้างไฟล์ชื่อนี้ระหว่างดาวน์โหลด แอปจะเก็บไฟล์เดิมและแจ้งตำแหน่งไฟล์ที่ตรวจผ่านแล้วซึ่งยังลงท้ายด้วย `.incomplete` เพื่อให้เก็บกลับเป็นไฟล์ `.basalt` แยกไว้ได้

Basalt ชุดนี้ต้องใช้ GPU NVIDIA Blackwell รุ่น sm_120, ไดรเวอร์ที่เหมาะสม และ CUDA 13 พร้อม cuBLAS ซึ่งต้องติดตั้งแยก ดู [ข้อกำหนด Windows ของ Basalt](https://github.com/jesdga95/basalt/blob/v0.7.3/docs/platforms.md#release-archives) และ [แผนการใช้หน่วยความจำของ Qwen4](https://github.com/jesdga95/basalt/blob/v0.7.3/docs/models/qwen4-35b-a3b.md#memory-and-cards) เป้าหมาย VRAM 8 GB และ RAM 16 GB ของงานวิดีโอไม่ได้รับรองว่าโมเดลภาษานี้จะทำงานได้ในงบเดียวกัน

คำสั่งทดสอบข้างต้นตรวจไฟล์และจำลองการถ่ายโอนด้วย CPU โดยไม่เริ่ม Basalt หรือโหลดโมเดลเข้าการ์ดจอ
