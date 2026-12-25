# คู่มือการออกแบบระบบ Auto-Patcher สำหรับปลั๊กอิน Paper/Bukkit บนเซิร์ฟเวอร์ Rust

เอกสารฉบับนี้อธิบายสถาปัตยกรรมและแนวทางการพัฒนา **ระบบตรวจจับและ Patch ปลั๊กอินอัตโนมัติ (Automated Plugin Patcher)** เมื่อผู้ใช้งานวางไฟล์ `.jar` ลงในโฟลเดอร์ `plugins/` ของเซิร์ฟเวอร์ Minecraft ที่เขียนด้วยภาษา Rust

---

## 1. สถาปัตยกรรมการทำงาน (System Pipeline)

เมื่อมีไฟล์ `.jar` ถูกเพิ่มหรือแก้ไขในโฟลเดอร์ `plugins/` ระบบจะทำงานตามลำดับดังนี้:

```text
+-------------------------------------------------------------------+
| 1. File Watcher (Crate: notify)                                   |
|    - เฝ้าดูโฟลเดอร์ plugins/ แบบ Real-time + Debounce (500ms)       |
+---------------------------------|---------------------------------+
                                  |
                                  v
+-------------------------------------------------------------------+
| 2. Hash & Cache Check (Crate: sha2)                               |
|    - คำนวณ SHA-256 ของไฟล์ต้นฉบับ                                   |
|    - หากมีไฟล์ใน plugins/.patched/<hash>.jar แล้ว -> ข้ามไปข้อ 5     |
+---------------------------------|---------------------------------+
                                  | (ยังไม่เคย Patch)
                                  v
+-------------------------------------------------------------------+
| 3. JAR & Bytecode Inspection (Crates: zip, cafebabe)              |
|    - อ่าน plugin.yml / paper-plugin.yml                           |
|    - สแกน Constant Pool หาการเรียกใช้ Bukkit, Paper และ NMS          |
+---------------------------------|---------------------------------+
                                  |
                                  v
+-------------------------------------------------------------------+
| 4. Bytecode Remapping / Shimming                                  |
|    - แปลงเส้นทาง Class/Method ให้ชี้ไปที่ Shim API ของเซิร์ฟเวอร์ Rust  |
|    - บันทึกไฟล์ที่แปลงแล้วลง plugins/.patched/<hash>.jar             |
+---------------------------------|---------------------------------+
                                  |
                                  v
+-------------------------------------------------------------------+
| 5. Runtime Loading (JNI / Embedded JVM / Java Agent)              |
|    - โหลดปลั๊กอินที่ผ่านการ Patch เข้าสู่ระบบและเริ่มทำงาน (onEnable)  |
+-------------------------------------------------------------------+
```

---

## 2. การเตรียม Dependencies ใน `Cargo.toml`

```toml
[dependencies]
notify = "6.1"           # ตรวจจับการเปลี่ยนแปลงไฟล์ในโฟลเดอร์
zip = "2.1"              # แตกไฟล์และสร้างไฟล์ .jar (.zip)
cafebabe = "0.8"         # อ่านโครงสร้าง Java .class bytecode
sha2 = "0.10"            # สร้าง Hash สำหรับระบบ Cache
serde = { version = "1.0", features = ["derive"] }
serde_yaml = "0.9"       # อ่านไฟล์ plugin.yml
tokio = { version = "1", features = ["full"] }
```

---

## 3. โครงสร้างการทำงานแต่ละส่วน (Implementation Details)

### 3.1 การตรวจจับไฟล์ใหม่พร้อม Debounce (File Watcher)
ป้องกันปัญหาระบบพยายามอ่านไฟล์ขณะที่ผู้ใช้ยังอัปโหลดหรือก๊อปปี้ไฟล์ `.jar` ไม่เสร็จสมบูรณ์

```rust
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::time::Duration;

pub fn watch_plugins_dir(plugins_dir: &Path) -> notify::Result<()> {
    let (tx, rx) = channel();
    let mut watcher = RecommendedWatcher::new(tx, Config::default())?;
    watcher.watch(plugins_dir, RecursiveMode::NonRecursive)?;

    println!("กำลังเฝ้าดูโฟลเดอร์: {:?}", plugins_dir);

    for res in rx {
        if let Ok(Event { kind: EventKind::Create(_) | EventKind::Modify(_), paths, .. }) = res {
            for path in paths {
                if path.extension().and_then(|s| s.to_str()) == Some("jar") {
                    // หน่วงเวลา 500ms เพื่อให้มั่นใจว่าไฟล์ถูกเขียนลงดิสก์เสร็จสมบูรณ์
                    std::thread::sleep(Duration::from_millis(500));
                    process_plugin_jar(&path);
                }
            }
        }
    }
    Ok(())
}
```

### 3.2 การตรวจสอบ Hash และสแกน Bytecode (Inspection)
อ่านไฟล์ `.jar` เพื่อแยกแยะระดับความเข้ากันได้ (Compatibility Tier) ก่อนทำการ Patch

```rust
use cafebabe::{parse_class, constant_pool::Literal};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, BufReader};
use std::path::Path;
use zip::ZipArchive;

#[derive(Debug)]
pub enum CompatibilityLevel {
    PureBukkit,      // รองรับเต็มรูปแบบ (ใช้ org.bukkit.*)
    PaperApi,        // รองรับผ่าน Shim (ใช้ io.papermc.paper.*)
    UsesNmsWarning,  // พบการใช้ net.minecraft.* หรือ CraftBukkit (เสี่ยงพัง)
}

pub fn process_plugin_jar(jar_path: &Path) {
    let mut file = match File::open(jar_path) {
        Ok(f) => f,
        Err(_) => return,
    };

    // 1. คำนวณ SHA-256 สำหรับ Cache
    let mut hasher = Sha256::new();
    let mut buffer = Vec::new();
    file.read_to_end(&mut buffer).unwrap();
    hasher.update(&buffer);
    let hash_hex = format!("{:x}", hasher.finalize());

    let cache_path = jar_path
        .parent()
        .unwrap()
        .join(".patched")
        .join(format!("{}.jar", hash_hex));

    if cache_path.exists() {
        println!("[Cache Hit] โหลดปลั๊กอินที่ Patch แล้ว: {:?}", cache_path);
        return;
    }

    // 2. เปิดอ่านไฟล์ .jar และสแกนไฟล์ .class
    let reader = BufReader::new(std::io::Cursor::new(&buffer));
    let mut archive = ZipArchive::new(reader).unwrap();
    let mut level = CompatibilityLevel::PureBukkit;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).unwrap();
        if entry.name().ends_with(".class") {
            let mut class_bytes = Vec::new();
            entry.read_to_end(&mut class_bytes).unwrap();

            if let Ok(class_file) = parse_class(&class_bytes) {
                for item in class_file.constant_pool.iter().flatten() {
                    if let cafebabe::constant_pool::Item::Class(class_info) = item {
                        let name = class_info.name.as_ref();
                        if name.starts_with("net/minecraft/") || name.starts_with("org/bukkit/craftbukkit/") {
                            level = CompatibilityLevel::UsesNmsWarning;
                        } else if name.starts_with("io/papermc/paper/") && !matches!(level, CompatibilityLevel::UsesNmsWarning) {
                            level = CompatibilityLevel::PaperApi;
                        }
                    }
                }
            }
        }
    }

    println!("[Analysis] ไฟล์ {:?} -> สถานะความเข้ากันได้: {:?}", jar_path.file_name().unwrap(), level);
    // ขั้นตอนถัดไป: ส่งต่อไปยัง Bytecode Patcher และบันทึกผลลัพธ์ลง cache_path
}
```

---

## 4. กลยุทธ์การ Patch 2 รูปแบบ (Patching Strategies)

### รูปแบบที่ A: Static Bytecode Rewriting (แก้ไฟล์ `.jar` ล่วงหน้า)
* **วิธีการ:** ใช้ไลบรารีอย่าง `ristretto_classfile` (ใน Rust) หรือเรียกเครื่องมืออย่าง `Tiny Remapper` เพื่อแก้ไขชื่อ Class ใน Constant Pool จาก `org/bukkit/...` เป็น `com/yourserver/shim/bukkit/...` แล้วแพ็กเป็นไฟล์ `.jar` ใหม่ลงในโฟลเดอร์ `.patched/`
* **ข้อดี:** ตรวจสอบผลลัพธ์ได้ง่าย เปิดเซิร์ฟเวอร์ครั้งถัดไปได้ทันทีโดยไม่ต้องแปลงซ้ำ
* **ข้อเสีย:** ไม่สามารถดักจับโค้ดที่เรียกใช้ Reflection แบบ Dynamic (เช่น `Class.forName(...)`)

### รูปแบบที่ B: On-the-fly Java Agent (แนะนำสำหรับ Production)
* **วิธีการ:** ฝังไฟล์ `patcher-agent.jar` ขนาดเล็ก (ที่ใช้ไลบรารี **OW2 ASM**) ไว้ใน Binary ของ Rust ด้วย `include_bytes!` และส่ง Flag `-javaagent:patcher-agent.jar` ตอนสั่งรัน JVM
* **การทำงาน:** เมื่อ JVM โหลดคลาสใด ๆ เข้าสู่หน่วยความจำ ตัว `ClassFileTransformer` ของ Java Agent จะดักจับ Bytecode และแปลง Method Call ทันทีก่อนที่คลาสนั้นจะถูกรัน
* **ข้อดี:** จัดการปัญหา Reflection และ Version Mapping ได้แม่นยำกว่า รวมถึงไม่ต้องเขียนไฟล์ `.jar` ซ้ำซ้อนลงดิสก์

---

## 5. แนวทางจัดการกรณีพิเศษ (Edge Cases)

1. **การจัดการ Reflection (`Class.forName`):**
   * สร้าง Custom `PluginClassLoader` ในฝั่ง Java Bridge เพื่อดักจับการค้นหาคลาสที่ขึ้นต้นด้วย `org.bukkit.craftbukkit.v1_XX_RX` และ Redirect ไปยังคลาสจำลอง (Shim) ที่เตรียมไว้
2. **การแจ้งเตือนผู้ดูแลเซิร์ฟเวอร์ (Developer Feedback):**
   * หากตัวสแกนพบการใช้ Method หรือ NMS ที่เซิร์ฟเวอร์ Rust ยังไม่รองรับ ให้สร้างไฟล์รายงาน `<plugin-name>-report.txt` ไว้ในโฟลเดอร์ `plugins/` เพื่อระบุชื่อ Class และ Method ที่ขาดหายไป ช่วยให้ผู้พัฒนาปลั๊กอินแก้ไขได้ตรงจุด
3. **การปิดการใช้งาน/ลบปลั๊กอิน (Unload & Cleanup):**
   * เมื่อ File Watcher ตรวจพบ Event `Remove` ของไฟล์ต้นฉบับใน `plugins/` ให้สั่งปิดการทำงานของปลั๊กอินนั้น (ถ้าทำได้) และลบไฟล์แคชใน `plugins/.patched/` ที่คู่กันออกอัตโนมัติ
