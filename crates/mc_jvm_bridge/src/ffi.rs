//! Minimal POSIX dynamic loader and OpenJDK 21 JNI C ABI bindings.
//!
//! Function-table slot indices were verified directly against OpenJDK 21's
//! `include/jni.h`:
//! * `JNIInvokeInterface_`: 3=DestroyJavaVM, 4=AttachCurrentThread, 5=DetachCurrentThread, 6=GetEnv
//! * `JNINativeInterface_`: 6=FindClass, 15=ExceptionOccurred, 16=ExceptionDescribe,
//!   17=ExceptionClear, 19=PushLocalFrame, 20=PopLocalFrame, 21=NewGlobalRef,
//!   22=DeleteGlobalRef, 23=DeleteLocalRef, 31=GetObjectClass, 33=GetMethodID,
//!   36=CallObjectMethodA, 63=CallVoidMethodA, 113=GetStaticMethodID,
//!   116=CallStaticObjectMethodA, 134=CallStaticLongMethodA, 143=CallStaticVoidMethodA,
//!   167=NewStringUTF, 169=GetStringUTFChars, 170=ReleaseStringUTFChars,
//!   228=ExceptionCheck, 229=NewDirectByteBuffer.

use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_void};
use std::path::Path;

use crate::error::JvmError;

pub const JNI_OK: c_int = 0;
pub const JNI_VERSION_21: c_int = 0x0015_0000;
pub const JNI_EDETACHED: c_int = -2;

const RTLD_NOW: c_int = 2;
const RTLD_GLOBAL: c_int = if cfg!(target_os = "macos") {
    0x8
} else {
    0x100
};

pub type JObject = *mut c_void;
pub type JClass = *mut c_void;
pub type JString = *mut c_void;
pub type JThrowable = *mut c_void;
pub type JMethodId = *mut c_void;
pub type JBoolean = u8;
pub type JInt = i32;
pub type JLong = i64;

#[repr(C)]
#[derive(Copy, Clone)]
pub union JValue {
    pub z: JBoolean,
    pub i: JInt,
    pub j: JLong,
    pub l: JObject,
}

#[repr(C)]
pub struct JavaVMOption {
    pub option_string: *mut c_char,
    pub extra_info: *mut c_void,
}

#[repr(C)]
pub struct JavaVMInitArgs {
    pub version: JInt,
    pub n_options: JInt,
    pub options: *mut JavaVMOption,
    pub ignore_unrecognized: JBoolean,
}

/// Opaque JNI `JavaVM` pointer (`const JNIInvokeInterface_ **`).
pub type RawJavaVM = *mut *const *const c_void;
/// Opaque JNI `JNIEnv` pointer (`const JNINativeInterface_ **`).
pub type RawJNIEnv = *mut *const *const c_void;

type CreateJavaVmFn = unsafe extern "C" fn(*mut RawJavaVM, *mut *mut c_void, *mut c_void) -> JInt;

extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
    fn dlerror() -> *const c_char;
}

/// Dynamically loaded handle to `libjvm.so` / `libjvm.dylib`.
pub struct JvmLibrary {
    handle: *mut c_void,
    pub create_java_vm: CreateJavaVmFn,
}

// SAFETY: Dynamic library handles returned by `dlopen` are process-global and
// thread-safe to retain/drop once loaded.
unsafe impl Send for JvmLibrary {}
unsafe impl Sync for JvmLibrary {}

impl JvmLibrary {
    /// Load `libjvm` from an explicit path.
    pub fn load(path: &Path) -> Result<Self, JvmError> {
        let c_path = CString::new(path.to_string_lossy().as_bytes())
            .map_err(|err| JvmError::DynamicLoad(format!("invalid path: {err}")))?;
        // SAFETY: `c_path` is a valid NUL-terminated string. `RTLD_NOW | RTLD_GLOBAL`
        // resolves symbols eagerly and makes JVM symbols visible to native JDK libs.
        let handle = unsafe { dlopen(c_path.as_ptr(), RTLD_NOW | RTLD_GLOBAL) };
        if handle.is_null() {
            return Err(JvmError::DynamicLoad(last_dlerror()));
        }
        let sym_name = c"JNI_CreateJavaVM";
        // SAFETY: `handle` is a live `dlopen` handle and `sym_name` is NUL-terminated.
        let sym = unsafe { dlsym(handle, sym_name.as_ptr()) };
        if sym.is_null() {
            let err = last_dlerror();
            // SAFETY: `handle` is valid and owned exclusively here.
            unsafe {
                dlclose(handle);
            }
            return Err(JvmError::DynamicLoad(format!(
                "symbol JNI_CreateJavaVM not found: {err}"
            )));
        }
        // SAFETY: `JNI_CreateJavaVM` is guaranteed by the JNI spec to have the C signature
        // `jint (JavaVM **, void **, void *)`.
        let create_java_vm: CreateJavaVmFn = unsafe { std::mem::transmute(sym) };
        Ok(Self {
            handle,
            create_java_vm,
        })
    }
}

impl Drop for JvmLibrary {
    fn drop(&mut self) {
        // Note: HotSpot does not support clean unloading after DestroyJavaVM, so
        // keeping the handle loaded until process exit avoids rare shutdown segfaults.
        let _ = self.handle;
    }
}

fn last_dlerror() -> String {
    // SAFETY: `dlerror` returns either NULL or a valid NUL-terminated error string.
    unsafe {
        let err = dlerror();
        if err.is_null() {
            "unknown dlopen error".to_owned()
        } else {
            CStr::from_ptr(err).to_string_lossy().into_owned()
        }
    }
}

/// Read a typed function pointer from a JNI invoke or native interface vtable.
///
/// # Safety
/// `vtable` must be a valid JNI table pointer and `index` must match the exact
/// function signature `F` in OpenJDK 21's `jni.h`.
#[inline]
pub unsafe fn invoke_slot<F: Copy>(vm: RawJavaVM, index: usize) -> F {
    // SAFETY: Caller guarantees `vm` is a live `JavaVM*` and `index` matches `F`.
    let table = *vm;
    let fp = *table.add(index);
    std::mem::transmute_copy::<*const c_void, F>(&fp)
}

/// Read a typed function pointer from a `JNIEnv` native interface vtable.
///
/// # Safety
/// `env` must be a live `JNIEnv*` on the current thread and `index` must match `F`.
#[inline]
pub unsafe fn env_slot<F: Copy>(env: RawJNIEnv, index: usize) -> F {
    // SAFETY: Caller guarantees `env` is a live `JNIEnv*` and `index` matches `F`.
    let table = *env;
    let fp = *table.add(index);
    std::mem::transmute_copy::<*const c_void, F>(&fp)
}

// Verified OpenJDK 21 slot indices.
pub mod vm_slot {
    pub const ATTACH_CURRENT_THREAD: usize = 4;
    pub const GET_ENV: usize = 6;
}

pub mod env_slot {
    pub const FIND_CLASS: usize = 6;
    pub const EXCEPTION_OCCURRED: usize = 15;
    pub const EXCEPTION_CLEAR: usize = 17;
    pub const PUSH_LOCAL_FRAME: usize = 19;
    pub const POP_LOCAL_FRAME: usize = 20;
    pub const NEW_GLOBAL_REF: usize = 21;
    pub const DELETE_GLOBAL_REF: usize = 22;
    pub const DELETE_LOCAL_REF: usize = 23;
    pub const GET_OBJECT_CLASS: usize = 31;
    pub const GET_METHOD_ID: usize = 33;
    pub const CALL_OBJECT_METHOD_A: usize = 36;
    pub const GET_STATIC_METHOD_ID: usize = 113;
    pub const CALL_STATIC_INT_METHOD_A: usize = 131;
    pub const CALL_STATIC_LONG_METHOD_A: usize = 134;
    pub const CALL_STATIC_VOID_METHOD_A: usize = 143;
    pub const NEW_STRING_UTF: usize = 167;
    pub const GET_STRING_UTF_CHARS: usize = 169;
    pub const RELEASE_STRING_UTF_CHARS: usize = 170;
    pub const EXCEPTION_CHECK: usize = 228;
    pub const NEW_DIRECT_BYTE_BUFFER: usize = 229;
}
