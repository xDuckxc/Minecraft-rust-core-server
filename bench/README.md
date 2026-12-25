# bench — ระบบวัดและเปรียบเทียบประสิทธิภาพ HybridMC-RS vs Purpur

ระบบ benchmark แยกส่วน (standalone) สำหรับวัดประสิทธิภาพของ **HybridMC-RS** (`mc_server` Rust)
เทียบกับเซิร์ฟเวอร์ Minecraft อื่น (**Purpur 1.21.4**) ด้วยไคลเอนต์โปรโตคอล Minecraft 1.21.4
(protocol 769) ชุดเดียวกัน ทั้งสอง target ถูกวัดผ่าน loopback บนเครื่องเดียวกัน ใช้ process ใหม่ทุก
scenario และสลับลำดับ target ทุก repeat

- **ไม่แตะ Rust workspace / Cargo.toml** — ทั้งหมดอยู่ใต้ `bench/`
- **Python standard library เท่านั้น** (ไม่ต้อง `pip install`)
- ผลลัพธ์: `summary.json` (ข้อมูลดิบทุก run + ผลเปรียบเทียบ), `report.md` (รายงานสองภาษาโดยละเอียด),
  console scorecard และ log ของเซิร์ฟเวอร์ทุก run

> ⚠️ **อ่านข้อจำกัดก่อนตีความผล:** HybridMC-RS ในเวอร์ชันที่วัดยัง **join ด้วยไคลเอนต์ vanilla จริงไม่ได้**
> (ยังไม่มี Registry Data / Join Game / chunk streaming), ยังไม่มี entity/block simulation และยังไม่มี
> embedded JVM + Bukkit plugin ดังนั้นชุดนี้จึงเปรียบเทียบเฉพาะ *พื้นผิวที่ทั้งสองรองรับร่วมกัน*:
> status ping, offline login → play, การถือ session ผู้เล่นค้างไว้ และการรับ connection ถี่
> ตัวเลข `login_hold` ของ Purpur รวมงาน chunk streaming + world tick เต็มรูปแบบ ขณะที่ของ HybridMC-RS
> เป็นเพียงต้นทุนของ session/login/keepalive — **ห้ามสรุปว่าใครชนะ gameplay จากรายงานนี้**

---

## 1. ความต้องการของระบบ

| สิ่งที่ต้องมี | หมายเหตุ |
|---|---|
| Python 3.10+ | ใช้เฉพาะ stdlib (`socket`, `threading`, `zlib`, `subprocess`, `json`, ...) |
| `target/release/mc_server` | build ด้วย `cargo build --release -p mc_server` (หรือระบุ `--hybrid-binary`) |
| Java (สำหรับ Purpur) | ทดสอบด้วย Java 26 (`java` ต้องอยู่ใน PATH หรือระบุ `--java`); Purpur 1.21.4 ต้องใช้ Java 21+ |
| Purpur jar | อยู่ใน `bench/.cache/purpur-<version>.jar`; ถ้าไม่มีจะดาวน์โหลดจาก `api.purpurmc.org` ให้อัตโนมัติ (ปิดได้ด้วย `--no-download`) |
| สิทธิ์เปิด port บน loopback | ระบบเลือก port ว่างอัตโนมัติทุก run |

ตรวจความพร้อมของเครื่อง:

```bash
python3 bench/compare.py check
```

## 2. เริ่มต้นใช้งาน

```bash
# ดู targets / scenarios / dimensions ที่รองรับ
python3 bench/compare.py list

# smoke run (1 repeat, หน้าต่างวัดสั้น) — ใช้ตรวจว่าทุกอย่างทำงาน
python3 bench/compare.py run --quick --output bench/results/smoke

# benchmark เต็ม (3 repeats, 5 scenarios, login_hold 30 ผู้เล่น)
python3 bench/compare.py run --output bench/results/full

# เพิ่ม/ลดจำนวนผู้เล่นของ login_hold หลายระดับ
python3 bench/compare.py run --repeats 2 --player-steps 10,30,60 \
  --output bench/results/scaling

# build release binary ก่อนรันในคำสั่งเดียว
python3 bench/compare.py run --build --quick

# render report.md ใหม่จาก summary.json เดิม (ไม่ต้องรันเซิร์ฟเวอร์)
python3 bench/compare.py render bench/results/full/summary.json
```

ค่าเริ่มต้นที่สำคัญ (ดูทั้งหมด: `python3 bench/compare.py run --help`):

| Option | Default | ความหมาย |
|---|---|---|
| `--targets` | `hybridmc,purpur` | comma list ของ target |
| `--scenarios` | `all` (ทั้ง 5) | `all` หรือ comma list: `idle,status_latency,status_throughput,connection_churn,login_hold` |
| `--repeats` | `3` | จำนวน repeat ต่อ target × scenario (ใช้ median) |
| `--quick` | – | 1 repeat + หน้าต่างวัดสั้น (idle 4s, latency 2s, throughput 5s, churn 4s, hold 5s, cooldown 3s) |
| `--players` | `30` | จำนวนบอตของ `login_hold` เมื่อไม่ระบุ `--player-steps` |
| `--player-steps` | – | เช่น `10,30,60` → สร้าง scenario `login_hold_10p`, `login_hold_30p`, `login_hold_60p` |
| `--status-workers` / `--churn-workers` | `16` | จำนวน thread ของไคลเอนต์ใน `status_throughput` / `connection_churn` |
| `--idle-seconds` / `--latency-seconds` / `--throughput-seconds` / `--churn-seconds` / `--hold-seconds` / `--cooldown-seconds` | `6 / 3 / 8 / 6 / 8 / 5` | ความยาวหน้าต่างวัดแต่ละช่วง (วินาที) |
| `--view-distance` / `--max-players` / `--compression-threshold` | `8 / 60 / 256` | config สมมาตรของทั้งสองเซิร์ฟเวอร์ |
| `--warmup-seconds` | `1.5` | เวลารอหลังเซิร์ฟเวอร์พร้อม ก่อนเริ่มวัด |
| `--purpur-jvm-args` | `-Xms512M -Xmx2G` | JVM args ของ Purpur (ไม่ได้ใช้ flag tuning พิเศษ) |
| `--output` | `bench/results/<UTC timestamp>` | โฟลเดอร์ผลลัพธ์ |

## 3. โครงสร้างไฟล์

```
bench/
├── compare.py              # entrypoint → benchkit.cli:main()
├── benchkit/
│   ├── mcproto.py          # VarInt/framing/compression, status_cycle, BotSession (protocol 769)
│   ├── rcon.py             # RCON client สำหรับดึง telemetry ของ Purpur
│   ├── sampler.py          # OS sampler: RSS/CPU ของ process (/proc หรือ ps) ทุก 0.2s
│   ├── loadgen.py          # status_latency / status_throughput / connection_churn / LoginController
│   ├── targets.py          # HybridTarget, PurpurTarget, capability matrix, parser/normalizer
│   ├── runner.py           # orchestration: fresh process ต่อ scenario, marks, sampling
│   ├── scoring.py          # metric spec, dimension, winner logic, capability matrix
│   ├── report.py           # render_markdown / render_console_summary
│   ├── stats.py            # percentile / summarize / median / round_floats
│   └── cli.py              # argparse, scenario builder, meta, incremental summary
├── .cache/purpur-1.21.4.jar  # (gitignored) cache ของ Purpur jar
└── results/<run-id>/       # (gitignored) ผลลัพธ์แต่ละ run
    ├── meta.json           # host, settings, targets, command
    ├── summary.json        # runs[] ดิบทุก run + comparison
    ├── report.md           # รายงานโดยละเอียด
    ├── servers/            # working dir ของเซิร์ฟเวอร์ (Purpur world ใช้ร่วมกันข้ามรอบ)
    └── logs/<target>/r<repeat>_<scenario>.log
```

## 4. Scenarios

ทุก scenario เปิด **process ใหม่** (ทั้งสอง target) แล้วปิดด้วย SIGTERM หลังจากวัดเสร็จ
ทำให้ค่า tick window, counter และ RSS ของแต่ละ scenario ไม่ปนกัน

| Scenario | สิ่งที่วัด |
|---|---|
| `idle` | ไม่มีไคลเอนต์: RSS average/peak, CPU, MSPT/TPS ตอนว่าง (banner idle 6s) |
| `status_latency` | 1 worker ยิง connect → handshake status → status request → ping/pong → close ต่อเนื่อง: latency P50/P95/P99 ของ TCP connect, status response, ping/pong และ full cycle |
| `status_throughput` | 16 workers ยิง full status cycle พร้อมกัน: ops/s, latency ใต้โหลด (P99), error count, server CPU ต่อ 1,000 cycles |
| `connection_churn` | 16 workers เปิด-ปิด connection ถี่ (connect → status → close ทันที) ตามด้วย recovery probe 10 ครั้ง: ops/s, error rate, TCP connect/response latency, latency ของ probe หลังโหลด |
| `login_hold` | บอต offline-mode `N` คนทำ handshake → login start → config → play พร้อมกัน: login→play latency P50/P95, เวลาจนทุกคนเข้า play, RSS average/peak/ต่อผู้เล่นขณะถือค้าง, CPU, MSPT/TPS, และ RSS หลัง disconnect + cooldown (ดูการคืน memory) |

## 5. Metrics และการให้คะแนน

การเปรียบเทียบแบ่งเป็น 6 dimension:

1. **Startup & shutdown** — cold start → ready (ครั้งแรกของ target), warm start → ready (ครั้งถัดไป),
   เวลา graceful shutdown หลัง SIGTERM (idle), จำนวนครั้งที่ต้อง force kill
2. **Idle footprint** — RSS average/peak, CPU (fraction of one core), MSPT average/max
3. **Status ping latency (1 client)** — P50/P99 ของ connect, status response, ping/pong, full cycle
4. **Status throughput** — ops/s, status/cycle P99, error count, server CPU ms ต่อ 1,000 cycles
5. **Connection churn & recovery** — ops/s, error rate (รวม probe), connect latency, response P99, recovery probe P99
6. **Login capacity & held-player scaling** — success rate, login→play P50/P95, time-to-all-play,
   RSS ขณะ hold (avg/peak/ต่อผู้เล่น), CPU, MSPT avg/max, TPS, RSS หลัง cooldown และสัดส่วน memory
   growth ที่ยังค้างอยู่ (ต่อจำนวนผู้เล่นแต่ละระดับที่ตั้งไว้)

กติกา:

- ค่าที่นำเทียบคือ **median ของทุก repeat**; ค่า min–max และ n แสดงในรายงาน
- `Δ% = (HybridMC-RS − Purpur) / |Purpur| × 100` (ค่าลบ = HybridMC-RS น้อยกว่า Purpur)
- **Tie tolerance ±2%** โดยทั่วไป และ **0% สำหรับ error count / error rate** (ต้องเท่ากันเป๊ะจึงเสมอ)
- ไม่ถ่วงน้ำหนักคะแนนเอง: แต่ละ dimension นับ wins/losses/ties ของตัวชี้วัด แล้วผู้ชนะรายด้านคือฝ่ายที่ชนะ
  จำนวนตัวชี้วัดมากกว่า; ถ้าเสมอกันหรือมีตัวชี้วัดที่ข้อมูลไม่พอ → `tie` / `insufficient_data`
- Winner คำนวณจากทิศทางของ metric (`lower` หรือ `higher` is better)

## 6. วิธีวัดที่ทำให้ยุติธรรม

- **ไคลเอนต์เดียวกัน:** `bench/benchkit/mcproto.py` + `loadgen.py` ใช้กับทั้งสอง target ไม่มี branch ตามชื่อ target
- **Process ใหม่ทุก scenario:** ป้องกันค่า tick window และ RSS สะสมข้าม scenario; sampler ภายนอกมี `mark()`
  เป็นขอบเขตหน้าต่างของแต่ละช่วง (join / hold / cooldown)
- **Interleaved repeats:** repeat คู่สลับลำดับ target (hybridmc → purpur, purpur → hybridmc) ลด bias จากความร้อน/ภาระเครื่อง
- **Sampler ภายนอก:** อ่าน RSS และ CPU time ของ process ทุก 0.2s (`/proc` บน Linux, `ps` บน macOS)
  เป็นอิสระจาก telemetry ภายในของเซิร์ฟเวอร์
- **Telemetry ภายใน normalize เป็น key เดียวกัน:**
  - **HybridMC-RS:** อ่าน `SERVER_DATA_DIR/analysis/latest.json` (`ANALYSIS_INTERVAL_SECS=1`,
    `RSS_SAMPLE_INTERVAL_SECS=1`) แล้วคำนวณ delta ของ counter ต่อวินาที; ตั้ง `STANDBY_IDLE_SECS=3600`
    เพื่อปิด standby (1 TPS) ให้ idle เทียบกับ Purpur ที่ 20 TPS ได้
  - **Purpur:** RCON `mspt`, `tps`, `list` (ใช้หน้าต่าง 5s เป็นค่าหลัก), นับ log `Can't keep up!`
- **Config สมมาตร:** offline-mode, flat world, peaceful, ไม่มี structures, view/simulation-distance เท่ากัน,
  compression-threshold เท่ากัน, Purpur ใช้ `-Xms512M -Xmx2G` (JVM args อื่นเป็น default ของโปรเจกต์)
- **Purpur world ใช้ร่วมกันข้าม scenario/repeat:** ดังนั้น cold start ปรากฏเฉพาะ launch แรกสุดของ Purpur
  ส่วน launch ถัดไปเป็น warm start (นิยามเดียวกับ HybridMC-RS ที่ process ใหม่ทุกครั้ง)

## 7. ข้อจำกัด (อ่านก่อนอ้างอิงตัวเลข)

1. **ยังเทียบ gameplay ไม่ได้** — HybridMC-RS ยังไม่ส่ง Registry Data / Join Game / chunks, ไม่มี
   entity/block simulation และไม่มี embedded JVM + Bukkit plugin งานจริงเช่น chunk generation/loading,
   การเคลื่อนที่ของผู้เล่น, redstone, mob, plugin จึงไม่ถูกวัด
2. **`login_hold` ไม่ได้แปลว่า HybridMC-RS "เร็ว/เบากว่า" ใน gameplay** — ของ Purpur รวมต้นทุน chunk
   streaming และ world tick เต็มรูปแบบ ส่วนของ HybridMC-RS เป็นแค่ session/login/keepalive
3. **HybridMC-RS ยังไม่มี JVM** — RSS ที่วัดได้ยังไม่รวม embedded JVM (Milestone 4) ซึ่งจะเพิ่ม RSS ในอนาคต
4. **Client อยู่เครื่องเดียวกับเซิร์ฟเวอร์** — `status_throughput` / `connection_churn` อาจถูกจำกัดด้วย
   Python GIL/CPU ของ load generator; ดู `load.client_cpu_fraction` ใน `summary.json` ประกอบ
5. **นิยาม MSPT ต่างกัน** — HybridMC-RS วัด elapsed ของ tick loop ต่อ tick (rolling window สูงสุด 4096 samples)
   และมี P50/P95/P99; Purpur `/mspt` รายงาน avg/min/max ของหน้าต่าง 5s (ไม่มี percentile)
6. **Standby/throttling ของ HybridMC-RS ไม่ได้ทดสอบ** — ปิด standby เพื่อให้ idle เทียบกันได้ที่ 20 TPS;
   ฟีเจอร์ประหยัด RAM/CPU เมื่อไม่มีผู้เล่นจึงยังไม่ถูกวัด
7. **ตัวเลขสัมบูรณ์ขึ้นกับเครื่อง/OS/JVM** — ไม่ควรเอาไปเทียบข้ามเครื่องโดยตรง ให้ดู Δ% และทิศทาง

## 8. Artifacts: `summary.json` และ `report.md`

`summary.json` (schema_version 1):

```jsonc
{
  "schema_version": 1,
  "meta": { "host", "java_version", "settings", "benchmark", "targets", "command", ... },
  "runs": [
    {
      "repeat": 0, "target": "hybridmc" | "purpur", "scenario": "idle",
      "result": {
        "ok": true, "error": null,
        "startup": { "tcp_secs", "ready_secs", "rcon_secs", "done_log_secs", ... },
        "external": { "rss_avg_mb", "rss_peak_mb", "cpu_fraction", "threads_max", ... },
        "internal": { "tick_mspt_avg", "tick_mspt_p99", "tps", "packets_in_per_sec", ... },
        "internal_raw": { /* ข้อมูลดิบจาก analysis/latest.json หรือ RCON */ },
        "load": { /* latency summarize, errors, ops_per_sec, bot results, ... */ },
        "shutdown": { "shutdown_secs", "exit_code", "forced" },
        "log": { "error_log_lines" | "lag_warning_count", ... }
      }
    }
  ],
  "comparison": {
    "available": true,
    "scorecard": { "hybridmc": {"dimensions_won", "metrics_won"}, "purpur": {...}, "metrics_tied", ... },
    "dimensions": [
      { "id", "title", "title_th", "winner", "wins": {...}, "ties", "metrics": [
        { "key", "label", "unit", "direction", "values": {"hybridmc": {median,min,max,n,samples}, "purpur": {...}},
          "diff_pct", "winner" }
      ]}
    ],
    "capabilities": [ { "feature", "support": {"hybridmc": true, "purpur": false} } ]
  }
}
```

- ระหว่างรัน `summary.json` ถูกเขียนเป็น checkpoint (`"partial": true`) ทุกครั้งที่จบ 1 run;
  ถ้าถูกขัดจังหวะ ข้อมูลดิบยังอยู่ และ `compare.py render` ยังใช้ดูความคืบหน้าได้
- `report.md` ประกอบด้วย: executive summary, dimension scorecard, ตารางตัวชี้วัดทุกตัว,
  capability matrix, ตาราง telemetry ภายในของแต่ละเซิร์ฟเวอร์, methodology, limitations, artifacts

## 9. การเพิ่ม target ใหม่

เพิ่มคลาสใน `bench/benchkit/targets.py` ที่ implement:

- `build_launch(shared_dir, port, rcon_port, log_path, settings) -> Launch`
- `wait_ready(launch, proc, t_spawn, tcp_secs, settings) -> dict` (ต้องมี `ready_secs`)
- `snapshot(launch, settings, previous=None, wait_fresh=False) -> {"norm": {...}, "raw": {...}}`
- `analyze_log(appended_text) -> dict` (ถ้าต้องการ)
- `CAPABILITIES` และ `make_targets()` เพื่อให้เลือกผ่าน `--targets`

`norm` ควรมี key ให้ตรงกับที่ `scoring.py` ใช้: `tick_mspt_avg`, `tick_mspt_min`, `tick_mspt_max`,
`tick_mspt_p50/p95/p99`, `tps`, `players_online`, ... (key ที่ไม่มีให้ใส่ `None`)
