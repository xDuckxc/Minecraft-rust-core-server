# คู่มือการติดตั้งระบบ Monitoring และหน้า Status Page สำหรับ Minecraft Server (รองรับ Auto Scaling และ Static Server)

เอกสารฉบับนี้อธิบายสถาปัตยกรรมและขั้นตอนการติดตั้งระบบตรวจสอบประสิทธิภาพ (Monitoring) และหน้าแสดงสถานะ (Public Status Page) สำหรับผู้เล่นทั่วไป (Guest) โดยรองรับทั้งเครื่องเซิร์ฟเวอร์แบบคงที่ (**Static: VPS, Dedicated Server**) และระบบที่มีการขยายตัวอัตโนมัติ (**Auto Scaling: Docker, Kubernetes**) รวมถึงการดึงค่าจากทั้ง **PaperMC** และ **เซิร์ฟเวอร์ภาษา Rust (Pumpkin / Valence)**

---

## 1. สถาปัตยกรรมภาพรวมของระบบ (System Architecture)

```text
+-------------------------------------------------------------------+
|                        Infrastructure Layer                       |
|                                                                   |
|  [Static Server: VPS / DDC]       [Auto Scaling: Docker / K8s]    |
|   ├── Minecraft Server             ├── Minecraft Pod / Container  |
|   │    └── Metrics Exporter        │    └── /metrics Endpoint     |
|   └── Node Exporter                └── Node Exporter / cAdvisor   |
+-----------------|---------------------------------|---------------+
                  | (Scrape / Pull Metrics)         |
                  v                                 v
        +---------------------------------------------------+
        |             Prometheus (Time-Series DB)           |
        |  - Static Targets (IP คงที่)                       |
        |  - Service Discovery (ตรวจจับโหนดเกิด/ดับอัตโนมัติ)  |
        +-------------------------|-------------------------+
                                  |
         +------------------------+------------------------+
         |                                                 |
         v                                                 v
+---------------------------------+      +---------------------------------+
|      Grafana (Visualization)    |      |     Uptime Kuma (Status Page)   |
|  - Public Dashboard (Read-only) |      |  - ตรวจ Ping / Port เซิร์ฟเวอร์  |
|  - กราฟ CPU, RAM, TPS, Players   |      |  - แจ้งเตือน & ประกาศปิดปรับปรุง |
+---------------------------------+      +---------------------------------+
```

### บทบาทของแต่ละส่วนประกอบ
1. **Exporters (ตัวส่งข้อมูล):** ดึงค่าทรัพยากรเครื่อง (CPU, RAM, Network) และค่าในเกม (TPS, MSPT, จำนวนผู้เล่น) เปิดเป็น HTTP Endpoint (`/metrics`)
2. **Prometheus (ตัวจัดเก็บข้อมูล):** ทำหน้าที่ดึงข้อมูล (Scrape) จากทุกโหนดมาเก็บไว้ในฐานข้อมูลแบบอนุกรมเวลา รองรับทั้งการระบุ IP ตรง ๆ และการค้นหาโหนดอัตโนมัติ (Service Discovery)
3. **Grafana (หน้ากราฟเชิงลึก):** นำข้อมูลจาก Prometheus มาสร้างกราฟแบบ Real-time พร้อมระบบ **Public Dashboards** ให้ Guest เข้าดูได้โดยไม่ต้องล็อกอิน
4. **Uptime Kuma (หน้าสถานะหลัก):** หน้าเว็บ Status Page ที่ดูเข้าใจง่ายสำหรับผู้เล่นทั่วไป แสดงสถานะออนไลน์/ออฟไลน์ ค่า Ping และประกาศแจ้งข่าวสาร

---

## 2. การเตรียมตัวส่งข้อมูล (Exporters)

### 2.1 ระดับเครื่องเซิร์ฟเวอร์ (Host Metrics)
ติดตั้ง **Node Exporter** บนเครื่อง VPS, Dedicated Server หรือรันเป็น DaemonSet/Container บนระบบ Auto Scaling เพื่อเก็บค่า CPU, Memory, Disk I/O และ Network Bandwidth

```bash
# ตัวอย่างการรัน Node Exporter ด้วย Docker
docker run -d \
  --name=node-exporter \
  --net="host" \
  --pid="host" \
  -v "/:/host:ro,rslave" \
  quay.io/prometheus/node-exporter:latest \
  --path.rootfs=/host
```

### 2.2 ระดับซอฟต์แวร์ Minecraft Server

#### กรณีใช้ PaperMC (Java)
* ติดตั้งปลั๊กอิน **UnifiedMetrics** หรือ **minecraft-prometheus-exporter** ลงในโฟลเดอร์ `plugins/`
* ระบบจะเปิดพอร์ต (ค่าเริ่มต้นมักเป็น `9100` หรือ `9225`) เพื่อให้ Prometheus เข้ามาดึงค่า TPS, MSPT, จำนวนผู้เล่น และจำนวน Entity

#### กรณีใช้เซิร์ฟเวอร์ภาษา Rust (เช่น Valence หรือ Pumpkin)
สามารถฝัง HTTP Server ขนาดเล็ก (เช่น `axum` หรือ `tiny_http`) ร่วมกับ Crate `prometheus` เพื่อเปิด Endpoint `/metrics` ในตัว Binary เดียวได้ทันที:

```toml
# ตัวอย่าง Dependency ใน Cargo.toml
[dependencies]
prometheus = "0.13"
```

```rust
// ตัวอย่างแนวคิดการสร้าง Metric นับจำนวนผู้เล่นและ Tick Time ใน Rust
use prometheus::{Encoder, IntGauge, Histogram, TextEncoder, register_int_gauge, register_histogram};

pub struct ServerMetrics {
    pub online_players: IntGauge,
    pub tick_duration_seconds: Histogram,
}

impl ServerMetrics {
    pub fn new() -> Self {
        Self {
            online_players: register_int_gauge!("mc_online_players", "Current online players").unwrap(),
            tick_duration_seconds: register_histogram!("mc_tick_duration_seconds", "Server tick duration").unwrap(),
        }
    }

    pub fn export(&self) -> String {
        let encoder = TextEncoder::new();
        let metric_families = prometheus::gather();
        let mut buffer = Vec::new();
        encoder.encode(&metric_families, &mut buffer).unwrap();
        String::from_utf8(buffer).unwrap()
    }
}
```

---

## 3. การตั้งค่า Prometheus ให้รองรับทั้ง Static และ Auto Scaling

สร้างไฟล์ `prometheus.yml` โดยแยกกลุ่มเป้าหมาย (`scrape_configs`) ออกเป็น 2 ส่วน เพื่อรองรับทั้งเครื่องแบบคงที่และเครื่องที่ขยายตัวอัตโนมัติ

```yaml
global:
  scrape_interval: 15s      # ดึงข้อมูลทุก ๆ 15 วินาที
  evaluation_interval: 15s

scrape_configs:
  # ---------------------------------------------------------
  # 1. สำหรับเครื่อง Static (VPS / Dedicated Server)
  # ---------------------------------------------------------
  - job_name: 'static-vps-nodes'
    static_configs:
      - targets:
          - '10.0.1.10:9100'   # Node Exporter เครื่องที่ 1
          - '10.0.1.11:9100'   # Node Exporter เครื่องที่ 2
        labels:
          environment: 'production'
          node_type: 'dedicated'

  - job_name: 'static-mc-servers'
    static_configs:
      - targets:
          - '10.0.1.10:9225'   # Minecraft Metrics เครื่องที่ 1
          - '10.0.1.11:9225'   # Minecraft Metrics เครื่องที่ 2

  # ---------------------------------------------------------
  # 2. สำหรับระบบ Auto Scaling (ตัวอย่าง Docker Swarm / Docker Daemon)
  # ---------------------------------------------------------
  - job_name: 'autoscale-docker-mc'
    dockerswarm_sd_configs:
      - host: unix:///var/run/docker.sock
        role: tasks
    relabel_configs:
      # ดึงเฉพาะ Container ที่ติด Label ว่า prometheus.enable=true
      - source_labels: [__meta_dockerswarm_service_label_prometheus_enable]
        regex: 'true'
        action: keep
      # กำหนดพอร์ต Metrics จาก Label ของ Container
      - source_labels: [__address__, __meta_dockerswarm_service_label_prometheus_port]
        regex: '([^:]+)(?::\d+)?;(\d+)'
        replacement: '$1:$2'
        target_label: '__address__'
```

> **หมายเหตุสำหรับ Kubernetes:** หากใช้ Kubernetes สามารถเปลี่ยนจาก `dockerswarm_sd_configs` เป็น `kubernetes_sd_configs` และติด Annotation `prometheus.io/scrape: "true"` บน Pod ของเซิร์ฟเวอร์ Minecraft ได้ทันที

---

## 4. การติดตั้งระบบแสดงผลด้วย Docker Compose

สามารถรวม **Prometheus**, **Grafana** และ **Uptime Kuma** ไว้ในไฟล์ `docker-compose.yml` เดียวบนเครื่อง Monitoring กลาง (Management Node)

```yaml
version: '3.8'

services:
  prometheus:
    image: prom/prometheus:latest
    container_name: mc-prometheus
    restart: unless-stopped
    volumes:
      - ./prometheus.yml:/etc/prometheus/prometheus.yml:ro
      - prometheus_data:/prometheus
    command:
      - '--config.file=/etc/prometheus/prometheus.yml'
      - '--storage.tsdb.retention.time=15d' # เก็บข้อมูลย้อนหลัง 15 วัน
    ports:
      - "127.0.0.1:9090:9090" # เปิดเฉพาะ Localhost เพื่อความปลอดภัย

  grafana:
    image: grafana/grafana:latest
    container_name: mc-grafana
    restart: unless-stopped
    volumes:
      - grafana_data:/var/lib/grafana
    environment:
      - GF_SECURITY_ADMIN_USER=admin
      - GF_SECURITY_ADMIN_PASSWORD=ChangeThisStrongPassword!
      - GF_USERS_ALLOW_SIGN_UP=false
      # เปิดใช้งานฟีเจอร์ Public Dashboards สำหรับ Guest
      - GF_FEATURE_TOGGLES_ENABLE=publicDashboards
    ports:
      - "3000:3000"
    depends_on:
      - prometheus

  uptime-kuma:
    image: louislam/uptime-kuma:1
    container_name: mc-uptime-kuma
    restart: unless-stopped
    volumes:
      - uptime_kuma_data:/app/data
    ports:
      - "3001:3001"

volumes:
  prometheus_data:
  grafana_data:
  uptime_kuma_data:
```

---

## 5. การตั้งค่าให้ Guest เข้าดูได้อย่างปลอดภัย (Public Access)

### 5.1 การแชร์กราฟบน Grafana (Public Dashboard)
1. เข้าสู่ระบบ Grafana (`http://your-ip:3000`) และเพิ่ม **Prometheus** (`http://prometheus:9090`) เป็น Data Source
2. สร้าง Dashboard แสดงค่าที่ต้องการให้ผู้เล่นเห็น เช่น:
   * **Server TPS / Tick Duration:** แสดงความลื่นไหลของเซิร์ฟเวอร์
   * **Online Players (Total & Per Node):** แสดงจำนวนผู้เล่นรวมและแยกตามโหนดที่ Auto Scale
   * **CPU & RAM Usage (%):** แสดงภาระการทำงานของเครื่องเซิร์ฟเวอร์
3. กดปุ่ม **Share (แชร์)** ที่มุมบนของ Dashboard เลือกแท็บ **Public dashboard** และกด **Enable**
4. คัดลอกลิงก์สาธารณะที่ได้ไปแปะบนเว็บไซต์หลัก (Guest จะดูได้เฉพาะกราฟแบบ Read-only ไม่สามารถแก้ไข Query หรือเข้าถึงหน้าตั้งค่าได้)

### 5.2 การตั้งค่าหน้าสถานะบน Uptime Kuma
1. เข้าสู่ระบบ Uptime Kuma (`http://your-ip:3001`) และสร้างบัญชีผู้ดูแลระบบ
2. กด **Add New Monitor** เลือกประเภทเป็น **TCP Port** (สำหรับ Java ใส่พอร์ต `25565`) หรือ **Ping** เพื่อตรวจเช็กสถานะของ Proxy / Lobby / Dedicated Server
3. ไปที่เมนู **Status Pages** -> **New Status Page** ตั้งชื่อและ URL Slug (เช่น `/status/minecraft`)
4. เพิ่ม Monitor ที่สร้างไว้ลงในหน้า Status Page และแปะลิงก์ **Grafana Public Dashboard** ไว้ในส่วนคำอธิบายด้านบนของหน้า เพื่อให้ผู้เล่นคลิกดูกราฟทรัพยากรเชิงลึกต่อได้ทันที

---

## 6. ข้อแนะนำด้านความปลอดภัยสำหรับ Production

* **Reverse Proxy & HTTPS:** ควรวาง **Nginx** หรือ **Caddy** ไว้หน้า Grafana และ Uptime Kuma เพื่อบังคับใช้งาน HTTPS (SSL) และซ่อนพอร์ต `3000` / `3001`
* **ปิดพอร์ต Exporter จากภายนอก:** ใช้ Firewall (เช่น `ufw` หรือ Security Group) อนุญาตให้เฉพาะ IP ของเครื่อง **Prometheus** เท่านั้นที่เข้าถึงพอร์ต `9100` และ `9225` ได้ เพื่อป้องกันไม่ให้บุคคลภายนอกยิง Request ถล่ม Endpoint `/metrics`
* **Rate Limiting:** ตั้งค่า Rate Limit บน Reverse Proxy สำหรับหน้า Public Dashboard เพื่อป้องกันการรีเฟรชหน้าเว็บถี่เกินไปจนกระทบฐานข้อมูล Prometheus
