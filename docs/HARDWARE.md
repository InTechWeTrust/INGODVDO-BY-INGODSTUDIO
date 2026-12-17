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

## RTX 5090

1280×720 at 24 fps with AAC decoded for Tela VRAM budgets 8, 12, 16, 24 and 32 GiB. On a matched 720×720 FL2VA test, INT8 took 23.33 s, INT4 16.20 s and NVFP4 14.95 s. These measurements apply to the test workload and model.
