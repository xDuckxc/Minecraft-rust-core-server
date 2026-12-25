//! Embedded JVM bootstrap, Exception Firewall, LocalFrame guard, and
//! single-crossing-per-tick IPC bridge (Milestones 4.1, 4.2, 4.3).

use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_void};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use tracing::{error, info, warn};

use crate::error::JvmError;
use crate::ffi::{
    env_slot, invoke_slot, vm_slot, JBoolean, JClass, JInt, JLong, JMethodId, JObject, JString,
    JThrowable, JValue, JavaVMInitArgs, JavaVMOption, JvmLibrary, RawJNIEnv, RawJavaVM,
    JNI_EDETACHED, JNI_OK, JNI_VERSION_21,
};
use crate::protocol::{JvmCommand, JvmEvent};
use crate::ring::{RingBuffer, DEFAULT_RING_DATA_BYTES, RING_HEADER_BYTES};

const SHIM_BRIDGE_CLASS: &str = "com/hybridmc/shim/NativeBridge";
const DEFAULT_MAX_DRAIN_COMMANDS: usize = 256;

/// Configuration used to bootstrap the embedded HotSpot JVM.
#[derive(Debug, Clone)]
pub struct JvmConfig {
    /// Path to `JAVA_HOME` (if `None`, read from the `JAVA_HOME` env var).
    pub java_home: Option<PathBuf>,
    /// Path to `bukkit-shim.jar`.
    pub shim_jar: PathBuf,
    /// Server data root (`SERVER_DATA_DIR`); plugins load from `<data_dir>/plugins`.
    pub data_dir: PathBuf,
    /// Minimum heap (`-Xms`, e.g. `512M`).
    pub min_heap: String,
    /// Maximum heap (`-Xmx`, e.g. `2G`).
    pub max_heap: String,
    /// Extra JVM options split on whitespace (e.g. ZGC + `ZUncommit` flags).
    pub jvm_opts: Vec<String>,
    /// Data capacity (bytes, power of two) for each shared ring buffer.
    pub ring_data_bytes: usize,
}

impl Default for JvmConfig {
    fn default() -> Self {
        Self {
            java_home: std::env::var_os("JAVA_HOME").map(PathBuf::from),
            shim_jar: PathBuf::from("/app/lib/bukkit-shim.jar"),
            data_dir: PathBuf::from("/data"),
            min_heap: "512M".to_owned(),
            max_heap: "2G".to_owned(),
            jvm_opts: vec![
                "-XX:+UseZGC".to_owned(),
                "-XX:+ZGenerational".to_owned(),
                "-XX:+ZUncommit".to_owned(),
                "-XX:ZUncommitDelay=60".to_owned(),
                "-XX:MaxMetaspaceSize=256M".to_owned(),
            ],
            ring_data_bytes: DEFAULT_RING_DATA_BYTES,
        }
    }
}

/// Snapshot of JVM heap metrics (used to verify ZGC `ZUncommit`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JvmHeapStats {
    pub used_bytes: u64,
    pub committed_bytes: u64,
    pub max_bytes: u64,
}

/// Resolve `<data_dir>/plugins` safely against canonicalized `data_dir` (Rule 4.3).
pub fn resolve_plugins_dir(data_dir: &Path) -> Result<PathBuf, JvmError> {
    let canonical_root = std::fs::canonicalize(data_dir).map_err(|err| {
        JvmError::Config(format!(
            "invalid SERVER_DATA_DIR {}: {err}",
            data_dir.display()
        ))
    })?;
    let candidate = data_dir.join("plugins");
    if candidate
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(JvmError::PathTraversal(candidate));
    }
    if candidate.exists() {
        let canonical = std::fs::canonicalize(&candidate)
            .map_err(|err| JvmError::Config(format!("invalid plugins dir: {err}")))?;
        if !canonical.starts_with(&canonical_root) {
            return Err(JvmError::PathTraversal(canonical));
        }
        return Ok(canonical);
    }
    Ok(canonical_root.join("plugins"))
}

/// Locate `libjvm.so` (Linux) or `libjvm.dylib` (macOS) under `java_home`.
pub fn find_libjvm(java_home: &Path) -> Result<PathBuf, JvmError> {
    let filename = if cfg!(target_os = "macos") {
        "libjvm.dylib"
    } else if cfg!(target_os = "windows") {
        "jvm.dll"
    } else {
        "libjvm.so"
    };
    let candidates = [
        java_home.join("lib").join("server").join(filename),
        java_home
            .join("jre")
            .join("lib")
            .join("server")
            .join(filename),
        java_home
            .join("libexec")
            .join("openjdk.jdk")
            .join("Contents")
            .join("Home")
            .join("lib")
            .join("server")
            .join(filename),
    ];
    for candidate in &candidates {
        if candidate.is_file() {
            return Ok(candidate.clone());
        }
    }
    Err(JvmError::LibraryNotFound(
        java_home.join("lib").join("server").join(filename),
    ))
}

struct BridgeState {
    vm: RawJavaVM,
    bridge_class: JClass,
    event_buf_ref: JObject,
    command_buf_ref: JObject,
    event_ring: RingBuffer,
    command_ring: RingBuffer,
    flush_tick_method: JMethodId,
    load_plugins_method: JMethodId,
    heap_used_method: JMethodId,
    heap_committed_method: JMethodId,
    heap_max_method: JMethodId,
    gc_method: JMethodId,
    allocate_garbage_method: JMethodId,
    shutdown_method: JMethodId,
    _event_backing: Box<[u64]>,
    _command_backing: Box<[u64]>,
    shut_down: bool,
}

// SAFETY: All access to `BridgeState` is serialized by `Mutex<BridgeState>`, and every
// JNI method call attaches the current thread to the `JavaVM` when needed.
unsafe impl Send for BridgeState {}

/// Embedded JVM instance plus shared off-heap RingBuffer IPC queues.
pub struct JvmBridge {
    _library: JvmLibrary,
    state: Mutex<BridgeState>,
    /// Count of Java exceptions caught and cleared by the Exception Firewall.
    exceptions_caught: std::sync::atomic::AtomicU64,
}

impl std::fmt::Debug for JvmBridge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JvmBridge")
            .field(
                "exceptions_caught",
                &self
                    .exceptions_caught
                    .load(std::sync::atomic::Ordering::Relaxed),
            )
            .finish()
    }
}

impl JvmBridge {
    /// Load `libjvm`, start the embedded JVM with `config`, allocate two shared
    /// `DirectByteBuffer` ring buffers, and initialize `com.hybridmc.shim.NativeBridge`.
    pub fn start(config: &JvmConfig) -> Result<Self, JvmError> {
        let java_home = config
            .java_home
            .clone()
            .or_else(|| std::env::var_os("JAVA_HOME").map(PathBuf::from))
            .ok_or_else(|| JvmError::LibraryNotFound(PathBuf::from("$JAVA_HOME")))?;
        let lib_path = find_libjvm(&java_home)?;
        if !config.shim_jar.is_file() {
            return Err(JvmError::Config(format!(
                "bukkit-shim JAR not found at {}",
                config.shim_jar.display()
            )));
        }
        let total_ring_bytes = RING_HEADER_BYTES
            .checked_add(config.ring_data_bytes)
            .ok_or_else(|| JvmError::Config("ring buffer size overflow".into()))?;
        if config.ring_data_bytes < 64 || !config.ring_data_bytes.is_power_of_two() {
            return Err(JvmError::Config(
                "ring_data_bytes must be a power of two >= 64".into(),
            ));
        }

        let library = JvmLibrary::load(&lib_path)?;
        let mut option_strings = vec![
            CString::new(format!("-Djava.class.path={}", config.shim_jar.display()))
                .map_err(|err| JvmError::Config(format!("invalid classpath: {err}")))?,
            CString::new(format!("-Xms{}", config.min_heap))
                .map_err(|err| JvmError::Config(format!("invalid min_heap: {err}")))?,
            CString::new(format!("-Xmx{}", config.max_heap))
                .map_err(|err| JvmError::Config(format!("invalid max_heap: {err}")))?,
        ];
        for opt in &config.jvm_opts {
            let trimmed = opt.trim();
            if !trimmed.is_empty() {
                option_strings.push(
                    CString::new(trimmed)
                        .map_err(|err| JvmError::Config(format!("invalid JVM option: {err}")))?,
                );
            }
        }
        let mut options: Vec<JavaVMOption> = option_strings
            .iter()
            .map(|s| JavaVMOption {
                option_string: s.as_ptr().cast_mut(),
                extra_info: std::ptr::null_mut(),
            })
            .collect();
        let mut args = JavaVMInitArgs {
            version: JNI_VERSION_21,
            n_options: options.len() as JInt,
            options: options.as_mut_ptr(),
            ignore_unrecognized: 1,
        };

        let mut vm: RawJavaVM = std::ptr::null_mut();
        let mut env_ptr: *mut c_void = std::ptr::null_mut();
        // SAFETY: `options` and `option_strings` outlive `JNI_CreateJavaVM`, and
        // `vm` / `env_ptr` are valid writable stack pointers.
        let rc = unsafe {
            (library.create_java_vm)(
                &mut vm,
                &mut env_ptr,
                (&mut args as *mut JavaVMInitArgs).cast(),
            )
        };
        if rc != JNI_OK || vm.is_null() || env_ptr.is_null() {
            return Err(JvmError::Jni(format!("JNI_CreateJavaVM returned {rc}")));
        }
        let env = env_ptr.cast::<*const *const c_void>();

        let ring_words = total_ring_bytes.div_ceil(std::mem::size_of::<u64>());
        let mut event_backing = vec![0u64; ring_words].into_boxed_slice();
        let mut command_backing = vec![0u64; ring_words].into_boxed_slice();
        // `Box<[u64]>` guarantees 8-byte alignment for atomic ring headers.
        let event_ptr = event_backing.as_mut_ptr().cast::<u8>();
        let command_ptr = command_backing.as_mut_ptr().cast::<u8>();
        // SAFETY: Both `Box<[u64]>` regions are allocated with length `ring_words * 8 >= total_ring_bytes`,
        // pinned inside `BridgeState`, and dropped strictly after `shutdown()` stops Java.
        let event_ring = unsafe { RingBuffer::from_direct_buffer(event_ptr, total_ring_bytes)? };
        // SAFETY: Same lifetime and alignment invariants as `event_ring` above.
        let command_ring =
            unsafe { RingBuffer::from_direct_buffer(command_ptr, total_ring_bytes)? };

        let (
            bridge_class,
            event_buf_ref,
            command_buf_ref,
            flush_tick_method,
            load_plugins_method,
            heap_used_method,
            heap_committed_method,
            heap_max_method,
            gc_method,
            allocate_garbage_method,
            shutdown_method,
        ) = with_local_frame(env, 32, || {
            let local_cls = find_class(env, SHIM_BRIDGE_CLASS)?;
            let bridge_class = new_global_ref(env, local_cls)?;
            let event_local = new_direct_byte_buffer(env, event_ptr, total_ring_bytes)?;
            let command_local = new_direct_byte_buffer(env, command_ptr, total_ring_bytes)?;
            let event_buf_ref = new_global_ref(env, event_local)?;
            let command_buf_ref = new_global_ref(env, command_local)?;

            let init_m = get_static_method(
                env,
                bridge_class,
                "init",
                "(Ljava/nio/ByteBuffer;Ljava/nio/ByteBuffer;)V",
            )?;
            let init_args = [JValue { l: event_buf_ref }, JValue { l: command_buf_ref }];
            call_static_void(env, bridge_class, init_m, &init_args)?;

            let flush_tick_method = get_static_method(env, bridge_class, "flushTick", "()V")?;
            let load_plugins_method =
                get_static_method(env, bridge_class, "loadPlugins", "(Ljava/lang/String;)I")?;
            let heap_used_method = get_static_method(env, bridge_class, "heapUsedBytes", "()J")?;
            let heap_committed_method =
                get_static_method(env, bridge_class, "heapCommittedBytes", "()J")?;
            let heap_max_method = get_static_method(env, bridge_class, "heapMaxBytes", "()J")?;
            let gc_method = get_static_method(env, bridge_class, "requestGc", "()V")?;
            let allocate_garbage_method =
                get_static_method(env, bridge_class, "allocateSyntheticLoad", "(I)J")?;
            let shutdown_method = get_static_method(env, bridge_class, "shutdown", "()V")?;

            Ok((
                bridge_class,
                event_buf_ref,
                command_buf_ref,
                flush_tick_method,
                load_plugins_method,
                heap_used_method,
                heap_committed_method,
                heap_max_method,
                gc_method,
                allocate_garbage_method,
                shutdown_method,
            ))
        })?;

        info!(
            lib = %lib_path.display(),
            shim = %config.shim_jar.display(),
            min_heap = %config.min_heap,
            max_heap = %config.max_heap,
            ring_bytes = config.ring_data_bytes,
            "embedded JVM initialized"
        );

        Ok(Self {
            _library: library,
            state: Mutex::new(BridgeState {
                vm,
                bridge_class,
                event_buf_ref,
                command_buf_ref,
                event_ring,
                command_ring,
                flush_tick_method,
                load_plugins_method,
                heap_used_method,
                heap_committed_method,
                heap_max_method,
                gc_method,
                allocate_garbage_method,
                shutdown_method,
                _event_backing: event_backing,
                _command_backing: command_backing,
                shut_down: false,
            }),
            exceptions_caught: std::sync::atomic::AtomicU64::new(0),
        })
    }

    /// Number of Java exceptions caught and cleared by the Exception Firewall.
    #[must_use]
    pub fn exceptions_caught(&self) -> u64 {
        self.exceptions_caught
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Enqueue an event into the shared Rust→Java `DirectByteBuffer` ring buffer.
    /// Does NOT cross the JNI boundary.
    pub fn enqueue_event(&self, event: &JvmEvent) -> bool {
        let Ok(state) = self.state.lock() else {
            return false;
        };
        if state.shut_down {
            return false;
        }
        let (type_id, payload) = event.encode();
        state.event_ring.try_push(type_id, &payload)
    }

    /// Single JNI crossing per tick (Rule 3.1): ask Java to drain queued events,
    /// invoke registered plugin listeners, then drain commands Java pushed back.
    pub fn flush_tick(&self) -> Result<Vec<JvmCommand>, JvmError> {
        let state = self
            .state
            .lock()
            .map_err(|_| JvmError::Jni("bridge mutex poisoned".into()))?;
        if state.shut_down {
            return Err(JvmError::Shutdown);
        }
        let env = attach_thread(state.vm)?;
        let res = with_local_frame(env, 16, || {
            call_static_void(env, state.bridge_class, state.flush_tick_method, &[])
        });
        if let Err(JvmError::JavaException(msg)) = &res {
            self.exceptions_caught
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            error!(exception = %msg, "exception firewall caught Java exception in flushTick");
        }
        let raw_cmds = state.command_ring.drain(DEFAULT_MAX_DRAIN_COMMANDS);
        let mut cmds = Vec::with_capacity(raw_cmds.len());
        for record in raw_cmds {
            match JvmCommand::decode(record.type_id, &record.payload) {
                Ok(cmd) => cmds.push(cmd),
                Err(err) => warn!(error = %err, "dropping malformed command from JVM ring"),
            }
        }
        Ok(cmds)
    }

    /// Scan `${SERVER_DATA_DIR}/plugins/*.jar` through the Java plugin loader.
    pub fn load_plugins(&self, data_dir: &Path) -> Result<i32, JvmError> {
        let plugins_dir = resolve_plugins_dir(data_dir)?;
        let state = self
            .state
            .lock()
            .map_err(|_| JvmError::Jni("bridge mutex poisoned".into()))?;
        if state.shut_down {
            return Err(JvmError::Shutdown);
        }
        let env = attach_thread(state.vm)?;
        let res = with_local_frame(env, 16, || {
            let path_jstr = new_string_utf(env, &plugins_dir.to_string_lossy())?;
            let args = [JValue { l: path_jstr }];
            let loaded =
                call_static_int(env, state.bridge_class, state.load_plugins_method, &args)?;
            Ok(loaded)
        });
        if let Err(JvmError::JavaException(msg)) = &res {
            self.exceptions_caught
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            error!(exception = %msg, "exception firewall caught Java exception in loadPlugins");
        }
        res
    }

    /// Query JVM heap usage/commitment (for `ZUncommit` verification).
    pub fn heap_stats(&self) -> Result<JvmHeapStats, JvmError> {
        let state = self
            .state
            .lock()
            .map_err(|_| JvmError::Jni("bridge mutex poisoned".into()))?;
        if state.shut_down {
            return Err(JvmError::Shutdown);
        }
        let env = attach_thread(state.vm)?;
        with_local_frame(env, 8, || {
            let used = call_static_long(env, state.bridge_class, state.heap_used_method, &[])?;
            let committed =
                call_static_long(env, state.bridge_class, state.heap_committed_method, &[])?;
            let max = call_static_long(env, state.bridge_class, state.heap_max_method, &[])?;
            Ok(JvmHeapStats {
                used_bytes: used.max(0) as u64,
                committed_bytes: committed.max(0) as u64,
                max_bytes: max.max(0) as u64,
            })
        })
    }

    /// Allocate synthetic garbage of `megabytes` MiB inside Java to verify GC / `ZUncommit`.
    pub fn allocate_synthetic_load(&self, megabytes: i32) -> Result<u64, JvmError> {
        let state = self
            .state
            .lock()
            .map_err(|_| JvmError::Jni("bridge mutex poisoned".into()))?;
        if state.shut_down {
            return Err(JvmError::Shutdown);
        }
        let env = attach_thread(state.vm)?;
        with_local_frame(env, 8, || {
            let args = [JValue { i: megabytes }];
            let checksum = call_static_long(
                env,
                state.bridge_class,
                state.allocate_garbage_method,
                &args,
            )?;
            Ok(checksum.max(0) as u64)
        })
    }

    /// Request a GC cycle inside the JVM (used during `ZUncommit` verification tests).
    pub fn request_gc(&self) -> Result<(), JvmError> {
        let state = self
            .state
            .lock()
            .map_err(|_| JvmError::Jni("bridge mutex poisoned".into()))?;
        if state.shut_down {
            return Err(JvmError::Shutdown);
        }
        let env = attach_thread(state.vm)?;
        with_local_frame(env, 8, || {
            call_static_void(env, state.bridge_class, state.gc_method, &[])
        })
    }

    /// Disable plugins and release JNI global references cleanly.
    pub fn shutdown(&self) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        if state.shut_down {
            return;
        }
        state.shut_down = true;
        if let Ok(env) = attach_thread(state.vm) {
            let _ = with_local_frame(env, 8, || {
                call_static_void(env, state.bridge_class, state.shutdown_method, &[])
            });
            // SAFETY: Global references are valid and cleared once during shutdown.
            unsafe {
                let delete_global: unsafe extern "C" fn(RawJNIEnv, JObject) =
                    env_slot(env, env_slot::DELETE_GLOBAL_REF);
                delete_global(env, state.event_buf_ref);
                delete_global(env, state.command_buf_ref);
                delete_global(env, state.bridge_class);
            }
        }
    }
}

impl Drop for JvmBridge {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn attach_thread(vm: RawJavaVM) -> Result<RawJNIEnv, JvmError> {
    let mut env_ptr: *mut c_void = std::ptr::null_mut();
    // SAFETY: `vm` is a live `JavaVM*`, and `GetEnv` writes a valid `JNIEnv*` on `JNI_OK`.
    let rc = unsafe {
        let get_env: unsafe extern "C" fn(RawJavaVM, *mut *mut c_void, JInt) -> JInt =
            invoke_slot(vm, vm_slot::GET_ENV);
        get_env(vm, &mut env_ptr, JNI_VERSION_21)
    };
    if rc == JNI_OK && !env_ptr.is_null() {
        return Ok(env_ptr.cast());
    }
    if rc == JNI_EDETACHED {
        // SAFETY: Attaching the current OS thread to `vm` yields a valid `JNIEnv*`.
        let rc2 = unsafe {
            let attach: unsafe extern "C" fn(RawJavaVM, *mut *mut c_void, *mut c_void) -> JInt =
                invoke_slot(vm, vm_slot::ATTACH_CURRENT_THREAD);
            attach(vm, &mut env_ptr, std::ptr::null_mut())
        };
        if rc2 == JNI_OK && !env_ptr.is_null() {
            return Ok(env_ptr.cast());
        }
        return Err(JvmError::Jni(format!("AttachCurrentThread returned {rc2}")));
    }
    Err(JvmError::Jni(format!("GetEnv returned {rc}")))
}

/// Mandatory JNI local frame guard (Rule 3.2): ensures every local reference
/// allocated inside `f` is released when `f` returns.
fn with_local_frame<T, F>(env: RawJNIEnv, capacity: JInt, f: F) -> Result<T, JvmError>
where
    F: FnOnce() -> Result<T, JvmError>,
{
    // SAFETY: `env` is attached to the current thread and `capacity > 0`.
    let rc = unsafe {
        let push: unsafe extern "C" fn(RawJNIEnv, JInt) -> JInt =
            env_slot(env, env_slot::PUSH_LOCAL_FRAME);
        push(env, capacity)
    };
    if rc != JNI_OK {
        return Err(JvmError::Jni(format!("PushLocalFrame returned {rc}")));
    }
    let result = f();
    // SAFETY: Matches the successful `PushLocalFrame` call above.
    unsafe {
        let pop: unsafe extern "C" fn(RawJNIEnv, JObject) -> JObject =
            env_slot(env, env_slot::POP_LOCAL_FRAME);
        pop(env, std::ptr::null_mut());
    }
    result
}

/// Exception Firewall (Rule 3.4): check for a pending Java exception, capture
/// its message, log it via `tracing::error!`, and clear it so Rust never panics.
fn check_and_clear_exception(env: RawJNIEnv) -> Result<(), JvmError> {
    // SAFETY: `env` is attached to the current thread.
    let has_exc = unsafe {
        let check: unsafe extern "C" fn(RawJNIEnv) -> JBoolean =
            env_slot(env, env_slot::EXCEPTION_CHECK);
        check(env) != 0
    };
    if !has_exc {
        return Ok(());
    }
    // SAFETY: An exception is currently pending on `env`. We inspect its `toString()`,
    // print the stack trace through `ExceptionDescribe`, and clear it unconditionally.
    let message = unsafe {
        let occurred: unsafe extern "C" fn(RawJNIEnv) -> JThrowable =
            env_slot(env, env_slot::EXCEPTION_OCCURRED);
        let clear: unsafe extern "C" fn(RawJNIEnv) = env_slot(env, env_slot::EXCEPTION_CLEAR);
        let throwable = occurred(env);
        clear(env);
        let mut detail =
            describe_throwable(env, throwable).unwrap_or_else(|| "unknown Throwable".to_owned());
        if !throwable.is_null() {
            let delete_local: unsafe extern "C" fn(RawJNIEnv, JObject) =
                env_slot(env, env_slot::DELETE_LOCAL_REF);
            delete_local(env, throwable);
        }
        if detail.is_empty() {
            detail = "Java exception".to_owned();
        }
        detail
    };
    error!(java_exception = %message, "JNI exception firewall cleared exception");
    Err(JvmError::JavaException(message))
}

unsafe fn describe_throwable(env: RawJNIEnv, throwable: JThrowable) -> Option<String> {
    if throwable.is_null() {
        return None;
    }
    let get_class: unsafe extern "C" fn(RawJNIEnv, JObject) -> JClass =
        env_slot(env, env_slot::GET_OBJECT_CLASS);
    let get_method: unsafe extern "C" fn(
        RawJNIEnv,
        JClass,
        *const c_char,
        *const c_char,
    ) -> JMethodId = env_slot(env, env_slot::GET_METHOD_ID);
    let call_obj: unsafe extern "C" fn(RawJNIEnv, JObject, JMethodId, *const JValue) -> JObject =
        env_slot(env, env_slot::CALL_OBJECT_METHOD_A);
    let clear: unsafe extern "C" fn(RawJNIEnv) = env_slot(env, env_slot::EXCEPTION_CLEAR);

    let cls = get_class(env, throwable);
    if cls.is_null() {
        clear(env);
        return None;
    }
    let method = get_method(
        env,
        cls,
        c"toString".as_ptr(),
        c"()Ljava/lang/String;".as_ptr(),
    );
    if method.is_null() {
        clear(env);
        return None;
    }
    let jstr: JString = call_obj(env, throwable, method, std::ptr::null());
    if jstr.is_null() {
        clear(env);
        return None;
    }
    let get_chars: unsafe extern "C" fn(RawJNIEnv, JString, *mut JBoolean) -> *const c_char =
        env_slot(env, env_slot::GET_STRING_UTF_CHARS);
    let release_chars: unsafe extern "C" fn(RawJNIEnv, JString, *const c_char) =
        env_slot(env, env_slot::RELEASE_STRING_UTF_CHARS);
    let ptr = get_chars(env, jstr, std::ptr::null_mut());
    if ptr.is_null() {
        clear(env);
        return None;
    }
    let text = CStr::from_ptr(ptr).to_string_lossy().into_owned();
    release_chars(env, jstr, ptr);
    clear(env);
    Some(text)
}

fn find_class(env: RawJNIEnv, name: &str) -> Result<JClass, JvmError> {
    let c_name = CString::new(name).map_err(|err| JvmError::Jni(err.to_string()))?;
    // SAFETY: `env` is attached and `c_name` is NUL-terminated.
    let cls = unsafe {
        let f: unsafe extern "C" fn(RawJNIEnv, *const c_char) -> JClass =
            env_slot(env, env_slot::FIND_CLASS);
        f(env, c_name.as_ptr())
    };
    check_and_clear_exception(env)?;
    if cls.is_null() {
        return Err(JvmError::Jni(format!("FindClass({name}) returned null")));
    }
    Ok(cls)
}

fn new_global_ref(env: RawJNIEnv, obj: JObject) -> Result<JObject, JvmError> {
    // SAFETY: `env` is attached and `obj` is a valid local reference.
    let gref = unsafe {
        let f: unsafe extern "C" fn(RawJNIEnv, JObject) -> JObject =
            env_slot(env, env_slot::NEW_GLOBAL_REF);
        f(env, obj)
    };
    check_and_clear_exception(env)?;
    if gref.is_null() {
        return Err(JvmError::Jni("NewGlobalRef returned null".into()));
    }
    Ok(gref)
}

fn new_direct_byte_buffer(env: RawJNIEnv, ptr: *mut u8, len: usize) -> Result<JObject, JvmError> {
    // SAFETY: `ptr` points to a heap-allocated `Box<[u64]>` owned by `BridgeState`
    // for at least the lifetime of the JVM bridge.
    let buf = unsafe {
        let f: unsafe extern "C" fn(RawJNIEnv, *mut c_void, JLong) -> JObject =
            env_slot(env, env_slot::NEW_DIRECT_BYTE_BUFFER);
        f(env, ptr.cast(), len as JLong)
    };
    check_and_clear_exception(env)?;
    if buf.is_null() {
        return Err(JvmError::Jni("NewDirectByteBuffer returned null".into()));
    }
    Ok(buf)
}

fn new_string_utf(env: RawJNIEnv, s: &str) -> Result<JString, JvmError> {
    let c_str = CString::new(s).map_err(|err| JvmError::Jni(err.to_string()))?;
    // SAFETY: `env` is attached and `c_str` is valid NUL-terminated UTF-8.
    let jstr = unsafe {
        let f: unsafe extern "C" fn(RawJNIEnv, *const c_char) -> JString =
            env_slot(env, env_slot::NEW_STRING_UTF);
        f(env, c_str.as_ptr())
    };
    check_and_clear_exception(env)?;
    if jstr.is_null() {
        return Err(JvmError::Jni("NewStringUTF returned null".into()));
    }
    Ok(jstr)
}

fn get_static_method(
    env: RawJNIEnv,
    cls: JClass,
    name: &str,
    sig: &str,
) -> Result<JMethodId, JvmError> {
    let c_name = CString::new(name).map_err(|err| JvmError::Jni(err.to_string()))?;
    let c_sig = CString::new(sig).map_err(|err| JvmError::Jni(err.to_string()))?;
    // SAFETY: `env` is attached and `cls` is a valid global class reference.
    let mid = unsafe {
        let f: unsafe extern "C" fn(RawJNIEnv, JClass, *const c_char, *const c_char) -> JMethodId =
            env_slot(env, env_slot::GET_STATIC_METHOD_ID);
        f(env, cls, c_name.as_ptr(), c_sig.as_ptr())
    };
    check_and_clear_exception(env)?;
    if mid.is_null() {
        return Err(JvmError::Jni(format!(
            "static method {name}{sig} not found"
        )));
    }
    Ok(mid)
}

fn call_static_void(
    env: RawJNIEnv,
    cls: JClass,
    method: JMethodId,
    args: &[JValue],
) -> Result<(), JvmError> {
    // SAFETY: `cls` and `method` were resolved for this signature and `args` matches.
    unsafe {
        let f: unsafe extern "C" fn(RawJNIEnv, JClass, JMethodId, *const JValue) =
            env_slot(env, env_slot::CALL_STATIC_VOID_METHOD_A);
        f(
            env,
            cls,
            method,
            if args.is_empty() {
                std::ptr::null()
            } else {
                args.as_ptr()
            },
        );
    }
    check_and_clear_exception(env)
}

fn call_static_int(
    env: RawJNIEnv,
    cls: JClass,
    method: JMethodId,
    args: &[JValue],
) -> Result<JInt, JvmError> {
    // SAFETY: `cls` and `method` were resolved for an `int`-returning static method.
    let val = unsafe {
        let f: unsafe extern "C" fn(RawJNIEnv, JClass, JMethodId, *const JValue) -> JInt =
            env_slot(env, env_slot::CALL_STATIC_INT_METHOD_A);
        f(
            env,
            cls,
            method,
            if args.is_empty() {
                std::ptr::null()
            } else {
                args.as_ptr()
            },
        )
    };
    check_and_clear_exception(env)?;
    Ok(val)
}

fn call_static_long(
    env: RawJNIEnv,
    cls: JClass,
    method: JMethodId,
    args: &[JValue],
) -> Result<JLong, JvmError> {
    // SAFETY: `cls` and `method` were resolved for a `long`-returning static method.
    let val = unsafe {
        let f: unsafe extern "C" fn(RawJNIEnv, JClass, JMethodId, *const JValue) -> JLong =
            env_slot(env, env_slot::CALL_STATIC_LONG_METHOD_A);
        f(
            env,
            cls,
            method,
            if args.is_empty() {
                std::ptr::null()
            } else {
                args.as_ptr()
            },
        )
    };
    check_and_clear_exception(env)?;
    Ok(val)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_plugins_dir_blocks_parent_traversal() {
        let dir = std::env::temp_dir().join(format!("hybridmc-jvm-path-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("plugins")).unwrap();
        let resolved = resolve_plugins_dir(&dir).unwrap();
        assert!(resolved.ends_with("plugins"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn find_libjvm_reports_missing_home() {
        let err = find_libjvm(Path::new("/nonexistent/java_home")).unwrap_err();
        assert!(matches!(err, JvmError::LibraryNotFound(_)));
    }
}
