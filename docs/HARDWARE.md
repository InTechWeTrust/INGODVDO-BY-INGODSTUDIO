# ผลทดสอบเครื่อง / Hardware tests

[ภาษาไทย](../README.md) · [English](../README.md#english)

## RTX 5070 Ti · 16 GB VRAM, 64 GB physical RAM

ทดสอบด้วยคิว headless ของ INGODVDO และ Tela 0.5.19 บนเครื่องจริง ใช้ FL2VA INT8, Qwen3-VL NVFP4, Pika Flex, seed เดิม, 6 steps, 1280×720 ที่ 24 fps ทั้งหกไฟล์มี 73 เฟรมและ AAC และถอดรหัสทั้งไฟล์ผ่าน

Real INGODVDO headless queue and Tela 0.5.19 runs on a physical RTX 5070 Ti. Same FL2VA INT8, Qwen3-VL NVFP4 encoder, Pika Flex, seed, six steps and 1280×720 at 24 fps. All six 73-frame H.264/AAC files decoded in full.

| Tela VRAM budget | Tela RAM budget | เวลางาน / Job time | สูงสุดทั้งการ์ด / Peak card use |
|---:|---:|---:|---:|
| 8 GiB | 16 GiB | 72.69 s | 7,977 MiB |
| 8 GiB | 32 GiB | 60.44 s | 7,975 MiB |
| 8 GiB | 64 GiB | 54.02 s | 7,975 MiB |
| 16 GiB | 16 GiB | 51.68 s | 15,237 MiB |
| 16 GiB | 32 GiB | 50.69 s | 15,237 MiB |
| 16 GiB | 64 GiB | 50.59 s | 15,237 MiB |

**งบของ Tela ไม่ใช่การถอดแรมจริง:** RAM ในเครื่องประมาณ 63.84 GiB และ GPU รายงาน 16,303 MiB ค่าในตารางเป็นงบให้ตัวจัดสรรของ Tela ผลไม่ได้รับรองเครื่องที่ติดตั้ง RAM 16 หรือ 32 GB จริง หรือการ์ด 8 GB รุ่นอื่น

**Planner budgets are not physical memory changes.** The host reported 63.84 GiB of RAM and 16,303 MiB of VRAM. The results do not certify other physical RAM configurations or 8 GB cards. [`tools/verify-memory-grid.py`](../tools/verify-memory-grid.py) reproduces the six runs on an isolated workspace.

## VRAM 6 GB + RAM 16 GB (จำลองบน RTX 5090 / simulated on an RTX 5090)

ทดสอบ 22 ธ.ค. 2026 ด้วย Tela 0.5.26 ทางการ กับชุดโมเดลขั้นต่ำ 4 ไฟล์ (10Eros INT8, Qwen3-VL INT8, VAE ภาพ INT8, VAE เสียง) ใช้โปรแกรมอื่นจองการ์ดไว้จนเหลือว่าง 5,444 MiB เท่าการ์ด 6 GB ที่ Windows ใช้ไปบางส่วน และจำกัดแรมของ Tela ไว้ 11 GiB **เวลาเป็นของ RTX 5090 การ์ด 6 GB จริงจะช้ากว่านี้มาก** ส่วนตัวเลข VRAM และ RAM ใช้วางแผนได้

Measured 22 Dec 2026 with official Tela 0.5.26 and the four-file minimum set. Another program held the card until 5,444 MiB was free, as on a 6 GB card with a desktop, and Tela's working set was capped at 11 GiB. **The times are an RTX 5090's; a real 6 GB card is much slower.** The memory figures are what matters.

| คลิป / Clip | เวลา / Time | VRAM ที่ใช้ / used | RAM ที่ใช้ / used |
|---|---:|---:|---:|
| 480p 5 s | 31.3 s | ≤ 5.0 GiB | ≈ 7 GiB |
| 480p 10 s | 36.1 s | ≤ 5.0 GiB | ≈ 7 GiB |
| 720p 3 s | 33.5 s | ≤ 5.0 GiB | ≈ 7 GiB |
| 720p 5 s | 43.5 s | 4.5 GiB | 7.2 GiB |
| 720p 10 s (2 หน้าต่างเวลา / windows) | 102.4 s | 4.9 GiB | 7.3 GiB |
| 720p 15 s (4 หน้าต่างเวลา / windows) | 198.0 s | 4.9 GiB | 7.5 GiB |

โมเดลใหญ่กว่าแรมได้ เพราะ Tela อ่านโมเดลจากดิสก์ทีละบล็อกระหว่างเรนเดอร์ จึงควรเก็บโมเดลไว้ใน SSD โหมด Auto ของแอปเสนอไม่เกิน 720p 5 วินาที หรือ 480p 12 วินาทีบนเครื่องขนาดนี้ เพราะคลิปที่ยาวกว่านั้นถูกแบ่งเป็นหลายหน้าต่างเวลา การ์ด 4 GB เรนเดอร์ไม่ได้ (Tela แจ้งหน่วยความจำไม่พอทั้ง 480p และ 720p)

The models may be larger than the RAM: Tela reads them from the disk block by block, so keep them on an SSD. On such a PC the app's Auto budget offers up to 5 s at 720p or 12 s at 480p, because longer clips are split into time windows. A 4 GB card cannot render: Tela reported out of memory at both sizes.

`INGODVDO_TEST_PC=6,16` makes the app plan and render as on a 6 GB / 16 GB PC, for repeating this on a bigger one.

## RTX 5090

1280×720 at 24 fps with AAC decoded for Tela VRAM budgets 8, 12, 16, 24 and 32 GiB. On a matched 720×720 FL2VA test, INT8 took 23.33 s, INT4 16.20 s and NVFP4 14.95 s. These measurements apply to the test workload and model.
