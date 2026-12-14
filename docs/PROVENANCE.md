# ที่มาของส่วนประกอบ / Component provenance

## สิ่งที่อยู่ในเรโปนี้

โค้ดทั้งหมดในเรโปนี้ (Rust, Yew UI, Tauri, สคริปต์ใน `tools/`) และงานภาพในเรโปเขียนและสร้างโดย INGODSTUDIO
ส่วนต่อประสานผู้ใช้เขียนด้วย Rust และ Yew ใน Tauri ระบบคิวและโปรเจ้คอยู่ในแอป การเรนเดอร์ใช้ Tela ที่ติดตั้งแยก

| ส่วนประกอบ | ที่มา |
| --- | --- |
| แอป, UI, คิว, ฐานข้อมูล, CLI | เขียนโดย INGODSTUDIO, ไลเซนส์ [BSL 1.1](../LICENSE) |
| GODO (`crates/godo`, `src-tauri/src/godo.rs`, `ui/src/web/godo.rs`) | เขียนใหม่สำหรับรุ่น 1.0.0 แนวคิด (ผู้ช่วยในแอป ขออนุญาตก่อนงานหนัก แชตหลายห้อง) มาจากแอป EASYVDO ของ INGODSTUDIO เอง ไม่ได้คัดลอกโค้ดจากแอปนั้น |
| ตัวจัดการสกิล (`src-tauri/src/skills.rs`) | เขียนโดย INGODSTUDIO สกิล h3-prompt-writing ของ MiniMax ไม่ได้อยู่ในเรโป แอปดาวน์โหลดจากเรโปของ MiniMax ตอนเปิดครั้งแรก |
| การติดตามใบหน้าและงานซ่อมหน้า | [ตัวตรวจ](../crates/media/src/faces.rs) · [มาสก์](../crates/media/src/face_mask.rs) · [ส่งงานซ่อม](../crates/project/src/jobs.rs) เขียนเอง น้ำหนักตัวตรวจผู้ใช้หามาเองตามสิทธิ์ของเจ้าของ |
| ไบนารีเรนเดอร์และ CUDA | [Tela 0.5.20 รุ่นทางการ](https://github.com/sfumato-ai/tela/releases/tag/v0.5.20) ติดตั้งแยก ตรวจกับ [รายการ SHA-256](../crates/tela/src/release/manifest.rs) ไฟล์ CUDA เป็นสิทธิ์ของ NVIDIA |
| CUDA 12 ของ Drama-3 | รายการติดตั้งดึง cudart, cuBLAS และ cuFFT จากแพ็กเกจ `nvidia-*-cu12` ทางการของ NVIDIA บน PyPI (รุ่น 12.9 ตรึง SHA-256 ใน [`install_extras.rs`](../src-tauri/src/install_extras.rs)) ลงเครื่องผู้ใช้โดยตรง แอปไม่แจกจ่ายไฟล์เหล่านี้เอง สิทธิ์เป็นของ NVIDIA |
| Basalt และ Python | [ตัวจัดชุด](../tools/prepare_basalt.py) ดึง Basalt v0.7.3 (MIT) และ CPython 3.14.7 embeddable จากผู้เผยแพร่โดยตรง ตรวจแฮชก่อนจัดชุด ใบอนุญาตของแต่ละแพ็กเกจอยู่ใน runtime |
| `libffi-8.dll` | มาจาก CPython 3.14.7 Windows embeddable x64 SHA-256 `eff52743773eb550fcc6ce3efc37c85724502233b6b002a35496d828bd7b280a` ตรงกับไฟล์ของ python.org |
| Rust crates | ตาม `Cargo.lock` รายชื่อและไลเซนส์ใน [`third-party/DEPENDENCIES.txt`](../third-party/DEPENDENCIES.txt) สร้างด้วย `tools/third_party.py` |
| ฟอนต์ Anuphan และ Mali (`ui/fonts`) | Cadson Demak, SIL Open Font License 1.1 ไฟล์ไลเซนส์อยู่ข้างฟอนต์ |
| ไอคอน, รูป GODO, โลโก้และแบนเนอร์ INGOD Studio | งานภาพของ INGODSTUDIO รูป GODO สร้างด้วย GPT Image จากตัวละครของ INGODSTUDIO |
| น้ำหนักโมเดล | ผู้ใช้เลือกหรือสั่งดาวน์โหลดแยกตามสิทธิ์ของเจ้าของแต่ละโมเดล |

## กติกาการพัฒนา

1. เขียนข้อกำหนดจากปัญหาของผู้ใช้ อินพุต ผลที่ต้องการ และเอกสาร API ที่มีสิทธิ์ใช้ ไม่เปิดหรือแกะซอร์ส ไฟล์ หรือหน้าจอของโปรแกรมผู้อื่นระหว่างพัฒนา
2. ถ้าต้องศึกษาโปรแกรมอื่น ให้คนหรือเอเจนต์ที่ศึกษาเขียนเฉพาะข้อกำหนดเชิงพฤติกรรม แล้วให้ผู้พัฒนาอีกคนเขียนโค้ดจากข้อกำหนดนั้น ห้ามส่งซอร์ส ข้อความเฉพาะ ภาพ หรือกราฟของโปรแกรมอื่นต่อ
3. บันทึกที่มา รุ่น แฮช และเงื่อนไขของไลบรารีและ runtime ทุกตัว สร้าง `third-party/DEPENDENCIES.txt` ใหม่เมื่อ `Cargo.lock` เปลี่ยน
4. ก่อนออกรุ่น ตรวจไฟล์ที่ Git ติดตามและไฟล์จริงในตัวติดตั้ง ถ้าพบไฟล์ตรงกับของผู้อื่น ให้ตรวจย้อนถึงผู้เผยแพร่ หากยืนยันสิทธิ์ไม่ได้ให้เอาออกก่อน

---

**English summary.** All code and artwork in this repository are INGODSTUDIO's own. GODO's design follows INGODSTUDIO's own EASYVDO app; its code is new.
Tela, Basalt, Python, Rust crates, fonts, model weights and MiniMax's h3-prompt-writing skill keep their owners' licenses; the skill is downloaded from MiniMax at first start, not redistributed.
Development rules: specify features from users' needs and documentation the project may use, keep sources, text and images of other programs out of the work,
record the origin, version, hash and license of every library and runtime, and check the tracked files and the installer before each release.
