//! Wardrobe Anywhere: opens the game's own wardrobe (outfits and vehicle trunk storage, the same
//! screen a safehouse wardrobe opens) wherever you stand, as Jason or Lucia on foot in free roam.
//!
//! Ported from Kerosene's `src/native_wardrobe.cpp` (Solilord, Kerosene pull request #206,
//! <https://github.com/ACDevkit/Kerosene>, MIT License, Copyright (c) 2026 ACDevkit and the
//! Kerosene contributors). The approach is Kerosene's: find the story script's wardrobe controller
//! in the script GC heap, prepare its provider once if needed, then call the story script function
//! that starts a wardrobe session with your position and your character.
//!
//! Differences from Kerosene: Menyoo runs this from its own main-thread tick instead of a script
//! thread, so it enters the GC scope and switches the VM onto the main story script thread first
//! (the same route as Menyoo's Direct Mission Replay), then validates that VM context exactly as
//! Kerosene validates its TLS-resolved one before calling anything.
//!
//! Build-specific: the defaults below are for Xbox Series 1.0.2.1 (PE timestamp 1794606036). Every
//! address can be overridden in `rvas.json` (`wardrobe_*` keys); on any other build the defaults are
//! ignored, and the feature refuses unless all of them are given there.

use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_READWRITE, VirtualQuery,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

use super::{RvaTable, ScrFnDesc16, VmCtxBuf, VmThreadScopeGuard, trainer};

const KEROSENE_BUILD: u32 = 1_794_606_036;
const JASON: u32 = 0x072B_3FF4;
const LUCIA: u32 = 0xD058_819F;
const PROG_SHARED: u32 = 0x08D1_7348;
const PROG_SHARED_STORY: u32 = 0xC360_7FD5;
const OBJECT_TYPE_MASK: u64 = 0x00FF_FFFF_FFFF_FFFF;
const CONTROLLER_PROVIDER: u64 = 0x128;
const HEAP_SCAN_BUDGET: usize = 32 * 1024 * 1024;

const DEFAULT_SCRIPT_CALL: u64 = 0x03DE_1F10;
const DEFAULT_PC_START: u64 = 0x0016_7C57;
const DEFAULT_PC_PREPARE: u64 = 0x0065_CCB5;
const DEFAULT_YOUNG_SPACE: u64 = 0x0ABC_E178;
const DEFAULT_OLD_SPACE: u64 = 0x0ABC_E1E8;

/// Set after a script call faulted or did not return cleanly: the VM may be in an unknown state,
/// so (like Kerosene) the feature stays off until the game restarts.
static VM_UNCERTAIN: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug)]
struct Offsets {
    script_call: u64,
    pc_start: u32,
    pc_prepare: u32,
    young_space: u64,
    old_space: u64,
}

#[derive(Clone, Copy, Debug, Default)]
struct ScriptContext {
    thread: u64,
    shared: u64,
    root: u64,
}

#[derive(Clone, Copy, Debug, Default)]
struct ControllerSearch {
    controller: u64,
    story_owned: bool,
}

fn toast(body: &str) {
    super::push_coop_toast("Wardrobe Anywhere".into(), body.into());
}

/// `ReadProcessMemory`-backed read: returns `T::default()` on failure, like Kerosene's `read<T>`.
fn rd<T: Copy + Default>(address: u64) -> T {
    let mut value = T::default();
    if address == 0 {
        return value;
    }
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address as usize as *const core::ffi::c_void,
            (&mut value as *mut T).cast(),
            size_of::<T>(),
            std::ptr::null_mut(),
        )
    };
    if ok == 0 { T::default() } else { value }
}

fn raw_rva(rvas: &RvaTable, key: &str) -> Option<u64> {
    rvas.raw_rvas
        .get(&trainer::fnv1a_64(key))
        .copied()
        .filter(|&v| v != 0)
}

/// PE `TimeDateStamp` of the title image (the build id Kerosene checks), if the header is mapped.
fn title_build(base: u64) -> Option<u32> {
    if rd::<u16>(base) != 0x5A4D {
        return None;
    }
    let pe = base + u64::from(rd::<u32>(base + 0x3C));
    (rd::<u32>(pe) == 0x0000_4550).then(|| rd::<u32>(pe + 8))
}

fn resolve_offsets(base: u64, rvas: &RvaTable) -> Option<Offsets> {
    let known_build = title_build(base) == Some(KEROSENE_BUILD);
    let pick = |key: &str, default: u64| raw_rva(rvas, key).or(known_build.then_some(default));
    Some(Offsets {
        script_call: pick("wardrobe_script_call", DEFAULT_SCRIPT_CALL)?,
        pc_start: pick("wardrobe_pc_start", DEFAULT_PC_START)? as u32,
        pc_prepare: pick("wardrobe_pc_prepare", DEFAULT_PC_PREPARE)? as u32,
        young_space: pick("wardrobe_gc_young_space", DEFAULT_YOUNG_SPACE)?,
        old_space: pick("wardrobe_gc_old_space", DEFAULT_OLD_SPACE)?,
    })
}

/// The script-call entry Kerosene checks before calling it (`compatibleEntry`).
fn compatible_entry(address: u64) -> bool {
    const PREFIX: [u8; 21] = [
        0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x48,
        0x8B, 0x41, 0x08, 0x48, 0x89, 0xCE,
    ];
    rd::<[u8; 21]>(address) == PREFIX
}

fn import_program(root: u64, name: u32) -> u64 {
    if root == 0 {
        return 0;
    }
    if rd::<u32>(root + 0x10) == name {
        return root;
    }
    let table = rd::<u64>(root + 0x148);
    let count = rd::<u32>(root + 0x144);
    if table == 0 || count > 512 {
        return 0;
    }
    for i in 0..u64::from(count) {
        let entry = table + 24 * i;
        if rd::<u32>(entry + 8) != name {
            continue;
        }
        let program = rd::<u64>(entry);
        if rd::<u32>(program + 0x10) == name {
            return program;
        }
    }
    0
}

/// Kerosene's check that a VM thread object runs the story script: its root program imports the
/// shared program (with the two marker words Kerosene expects) and the two story programs.
fn validate_story_vm(thread: u64) -> Option<ScriptContext> {
    if thread <= 0x10000 {
        return None;
    }
    let root = rd::<u64>(thread + 0x20);
    let shared = import_program(root, PROG_SHARED);
    if shared == 0
        || rd::<u32>(shared + 0x24) != 0x07AF_8090
        || rd::<u32>(shared + 0xF8) != 0x009D_2547
    {
        return None;
    }
    (import_program(root, 0x17CA_1D94) != 0 && import_program(root, 0x0E8E_47D1) != 0).then_some(
        ScriptContext {
            thread,
            shared,
            root,
        },
    )
}

/// Kerosene's `currentStoryScript`: the VM thread the game's own code sees through the TLS slots
/// (`gs:[0x58]`, per-slot block `+0x1478`). After `scr_vm_switch_thread` this is the story thread.
fn tls_story_script() -> Option<ScriptContext> {
    let slots: u64;
    unsafe {
        std::arch::asm!("mov {}, gs:[0x58]", out(reg) slots, options(nostack, readonly, preserves_flags));
    }
    if slots == 0 {
        return None;
    }
    (0..128u64).find_map(|i| {
        let block = rd::<u64>(slots + i * 8);
        if block == 0 {
            return None;
        }
        validate_story_vm(rd::<u64>(block + 0x1478))
    })
}

fn allocation_base(ptr: u64) -> u64 {
    if ptr == 0 {
        return 0;
    }
    let mut region: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    let n = unsafe {
        VirtualQuery(
            ptr as usize as *const core::ffi::c_void,
            &mut region,
            size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    };
    if n == 0 {
        0
    } else {
        region.AllocationBase as usize as u64
    }
}

fn type_record(program: u64, index: u32, hash: u64) -> u64 {
    if program == 0 {
        return 0;
    }
    let table = rd::<u64>(program + 0x30);
    if table == 0 || rd::<u32>(program + 0x28) <= index {
        return 0;
    }
    let ty = table + 0x88 * u64::from(index);
    if rd::<u64>(ty + 0x10) == hash
        && rd::<u32>(ty + 0x1C) == index
        && rd::<u64>(ty + 0x50) == program
    {
        ty
    } else {
        0
    }
}

/// Kerosene's `findController`: scans the script GC heap (old space, then young space) for the
/// wardrobe controller, preferring the one the story services object owns.
fn find_controller(base: u64, offs: &Offsets, script: &ScriptContext) -> ControllerSearch {
    let ty = type_record(script.shared, 0x1BFF, 0x3EDA_3A7A_BD00_45D0);
    if ty == 0 {
        return ControllerSearch::default();
    }
    // story000:04F44D creates the controller and :050969 stores it in the story services object.
    let owner_ty = type_record(
        import_program(script.root, PROG_SHARED_STORY),
        0x41A,
        0xE9B5_D96A_49B8_4556,
    );
    let old_heap = allocation_base(rd::<u64>(base + offs.old_space));
    let young_heap = allocation_base(rd::<u64>(base + offs.young_space));
    let mut block = vec![0u64; 32768];
    let (mut controller, mut story_controller) = (0u64, 0u64);
    let (mut controllers, mut story_owners, mut read_failures) = (0u32, 0u32, 0u32);
    let mut budget = HEAP_SCAN_BUDGET;
    for heap in [
        old_heap,
        if young_heap == old_heap {
            0
        } else {
            young_heap
        },
    ] {
        if heap == 0 {
            continue;
        }
        let mut cursor = heap;
        loop {
            if budget == 0 {
                break;
            }
            let mut region: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
            let n = unsafe {
                VirtualQuery(
                    cursor as usize as *const core::ffi::c_void,
                    &mut region,
                    size_of::<MEMORY_BASIC_INFORMATION>(),
                )
            };
            if n == 0 || region.AllocationBase as usize as u64 != heap {
                break;
            }
            let end = region.BaseAddress as usize as u64 + region.RegionSize as u64;
            if end <= cursor {
                break;
            }
            if region.State == MEM_COMMIT && region.Protect == PAGE_READWRITE {
                while cursor < end && budget > 0 {
                    let amount = ((end - cursor) as usize).min(budget).min(block.len() * 8);
                    let mut copied = 0usize;
                    let ok = unsafe {
                        ReadProcessMemory(
                            GetCurrentProcess(),
                            cursor as usize as *const core::ffi::c_void,
                            block.as_mut_ptr().cast(),
                            amount,
                            &mut copied,
                        )
                    };
                    if ok != 0 {
                        for (i, &word) in block[..copied / 8].iter().enumerate() {
                            let object_type = word & OBJECT_TYPE_MASK;
                            let object = cursor + 8 * i as u64;
                            if object_type == ty {
                                controllers += 1;
                                controller = object;
                            } else if owner_ty != 0 && object_type == owner_ty {
                                let owned = rd::<u64>(object + 0x88);
                                if owned != 0 && (rd::<u64>(owned) & OBJECT_TYPE_MASK) == ty {
                                    story_owners += 1;
                                    story_controller = owned;
                                }
                            }
                        }
                    } else {
                        read_failures += 1;
                    }
                    cursor += amount as u64;
                    budget -= amount;
                }
            }
            cursor = end;
        }
    }
    let selected = if story_owners == 1 {
        story_controller
    } else if controllers == 1 {
        controller
    } else {
        0
    };
    tracing::info!(
        controllers,
        story_owners,
        provider = selected != 0 && rd::<u64>(selected + CONTROLLER_PROVIDER) != 0,
        budget_exhausted = budget == 0,
        read_failures,
        "Wardrobe Anywhere: controller scan"
    );
    if budget == 0 || read_failures > 0 || story_owners > 1 {
        return ControllerSearch::default();
    }
    ControllerSearch {
        controller: selected,
        story_owned: story_owners == 1,
    }
}

type ScriptCallFn = extern "system" fn(u64, *const ScrFnDesc16, u32, *const u64, *mut u64, u32);

#[repr(C)]
struct CoreCall {
    entry: ScriptCallFn,
    thread: u64,
    function: *const ScrFnDesc16,
    count: u32,
    returns: u32,
    args: *const u64,
    result: *mut u64,
    previous_state: u8,
    returned: bool,
}

/// Kerosene's `callOnStoryScript` body: mark the thread as being called into (`+0x10 = 1`), call
/// the VM's script-call entry, read whether it returned (`== 2`), restore the previous state.
extern "system" fn core_call_trampoline(ctx: *mut core::ffi::c_void) {
    let call = unsafe { &mut *(ctx as *mut CoreCall) };
    let state = (call.thread + 0x10) as usize as *mut u8;
    unsafe {
        call.previous_state = state.read_volatile();
        state.write_volatile(1);
    }
    (call.entry)(
        call.thread,
        call.function,
        call.count,
        call.args,
        call.result,
        call.returns,
    );
    unsafe {
        call.returned = state.read_volatile() == 2;
        state.write_volatile(call.previous_state);
    }
}

fn call_on_story_script(
    base: u64,
    offs: &Offsets,
    ctx: &ScriptContext,
    pc: u32,
    args: &[u64],
    returns: u32,
    result: &mut u64,
) -> bool {
    let function = ScrFnDesc16 {
        fn_pc: pc,
        flags: 0,
        prog_ptr: ctx.shared,
    };
    let mut call = CoreCall {
        entry: unsafe {
            std::mem::transmute::<usize, ScriptCallFn>((base + offs.script_call) as usize)
        },
        thread: ctx.thread,
        function: &function,
        count: args.len() as u32,
        returns,
        args: args.as_ptr(),
        result,
        previous_state: rd::<u8>(ctx.thread + 0x10),
        returned: false,
    };
    let guarded = unsafe {
        super::call_with_av_guard(core_call_trampoline, (&mut call as *mut CoreCall).cast())
    };
    match guarded {
        Ok(()) => {
            VM_UNCERTAIN.store(!call.returned, Ordering::Release);
            call.returned
        }
        Err((code, addr)) => {
            let _ = trainer::safe_write::<u8>((ctx.thread + 0x10) as usize, call.previous_state);
            VM_UNCERTAIN.store(true, Ordering::Release);
            tracing::warn!(
                code = format_args!("{code:#x}"),
                addr = format_args!("{addr:#x}"),
                pc = format_args!("{pc:#x}"),
                "Wardrobe Anywhere: script VM call faulted"
            );
            false
        }
    }
}

/// `Jason` / `Lucia` persistent-character hash of the local ped, or `None` for any other ped.
fn story_character(base: u64, rvas: &RvaTable, ped: u64) -> Option<u32> {
    let ask = |rva: u64| -> bool {
        if rva == 0 {
            return false;
        }
        let f: extern "system" fn(u64) -> u8 =
            unsafe { std::mem::transmute((base + rva) as usize) };
        f(ped) != 0
    };
    if ask(rvas.fn_is_ped_protag_male) {
        return Some(JASON);
    }
    if ask(rvas.fn_is_ped_protag_female) {
        return Some(LUCIA);
    }
    match super::read_ped_model_hash64(ped).and_then(|h| {
        super::select_protag_slot_by_model_hash(
            h,
            rvas.protag_model_hash_0,
            rvas.protag_model_hash_1,
        )
    }) {
        Some(0) => Some(JASON),
        Some(1) => Some(LUCIA),
        _ => None,
    }
}

fn has_vm_rvas(rvas: &RvaTable) -> bool {
    rvas.g_scr_threads != 0
        && rvas.script_hash_main != 0
        && rvas.scr_thread_script_hash != 0
        && rvas.scr_thread_state != 0
        && rvas.fn_scr_gc_scope_enter != 0
        && rvas.fn_scr_gc_scope_exit != 0
        && rvas.fn_scr_vm_switch_thread != 0
        && rvas.fn_scr_vm_restore_thread != 0
}

/// Main-thread entry (`MainThreadCmd::OpenWardrobeAnywhere`).
pub(super) fn open(base: u64, rvas: &RvaTable) {
    if let Err(msg) = try_open(base, rvas) {
        tracing::info!(reason = msg, "Wardrobe Anywhere refused");
        toast(msg);
    }
}

fn try_open(base: u64, rvas: &RvaTable) -> Result<(), &'static str> {
    if VM_UNCERTAIN.load(Ordering::Acquire) {
        return Err("Restart the game before trying again.");
    }
    let offs = resolve_offsets(base, rvas).ok_or("Unsupported game build.")?;
    if !compatible_entry(base + offs.script_call) || !has_vm_rvas(rvas) {
        return Err("Unsupported game build.");
    }

    const ON_FOOT: &str = "Use Jason or Lucia on foot in free roam.";
    let ped = super::read_local_ped(base, rvas).ok_or(ON_FOOT)?;
    if super::APPEARANCE_SWAP_ARMED.load(Ordering::Relaxed)
        || super::read_current_vehicle(base, rvas).is_some()
        || super::read_ped_vehicle_ptr(base, rvas, ped).is_some()
    {
        return Err(ON_FOOT);
    }
    if super::is_ped_dead_safe(base, rvas, ped)
        || super::is_world_transition_or_loading_live(base, rvas)
    {
        return Err("Not now: wait until you're back in control.");
    }
    let character = story_character(base, rvas, ped).ok_or(ON_FOOT)?;

    let (_, fwd, _, pos) =
        trainer::read_entity_basis_and_pos(ped, rvas).ok_or("Player position unavailable.")?;
    // GTA VI headings are radians (`GET_ENTITY_HEADING`, which Kerosene passes as-is; Kerosene's
    // `headingTo` uses the same `atan2(-dx, dy)` convention). An optional extra turn for testing can
    // be set with `wardrobe_heading_offset_deg` in rvas.json (whole degrees).
    let offset =
        raw_rva(rvas, "wardrobe_heading_offset_deg").map_or(0.0, |d| (d as f32).to_radians());
    let heading = (-fwd[0]).atan2(fwd[1]) + offset;
    if !pos.iter().all(|v| v.is_finite()) || !heading.is_finite() {
        return Err("Player position unavailable.");
    }

    // Enter the GC scope and switch the VM onto the main story script thread (as Direct Mission
    // Replay does); the guard restores the thread and leaves the scope on every return path.
    let mut reader = trainer::FastSafeReader::new();
    let story_thread = super::find_main_story_script_thread(base, rvas, &mut reader)
        .ok_or("The story script is not ready.")?;
    let tstate = reader
        .read::<u8>((story_thread + rvas.scr_thread_state) as usize)
        .unwrap_or(0xFF);
    if !super::is_story_thread_state_ready_for_direct_replay(tstate) {
        return Err("The story script is not ready.");
    }
    let enter_gc: extern "system" fn(*mut [u32; 2], u32) =
        unsafe { std::mem::transmute((base + rvas.fn_scr_gc_scope_enter) as usize) };
    let exit_gc: extern "system" fn(*mut [u32; 2]) =
        unsafe { std::mem::transmute((base + rvas.fn_scr_gc_scope_exit) as usize) };
    let switch_vm: extern "system" fn(u64, *mut core::ffi::c_void, *mut u8, u8, u8) =
        unsafe { std::mem::transmute((base + rvas.fn_scr_vm_switch_thread) as usize) };
    let restore_vm: extern "system" fn(*mut u8) =
        unsafe { std::mem::transmute((base + rvas.fn_scr_vm_restore_thread) as usize) };
    let mut scope = VmThreadScopeGuard {
        gc_guard: Box::new([0u32; 2]),
        vm_ctx: Box::new(VmCtxBuf([0u8; 0x68])),
        switched: false,
        restore_fn: restore_vm,
        gc_exit_fn: exit_gc,
    };
    enter_gc(std::ptr::from_mut(scope.gc_guard.as_mut()), 2);
    scope.vm_ctx.0[0x60] = 1;
    switch_vm(
        story_thread,
        std::ptr::null_mut(),
        scope.vm_ctx.0.as_mut_ptr(),
        1,
        0,
    );
    scope.switched = true;
    let mut vm_bytes = [0u8; 8];
    vm_bytes.copy_from_slice(&scope.vm_ctx.0[0x18..0x20]);
    let vm = u64::from_le_bytes(vm_bytes);

    // Prefer exactly what Kerosene uses (the TLS-resolved story VM thread); fall back to the VM
    // object the switch returned, under the same validation.
    let script = tls_story_script()
        .or_else(|| validate_story_vm(vm))
        .ok_or("The story script is not ready.")?;
    let vslot = rd::<u64>(rd::<u64>(script.thread) + 0x88);
    tracing::info!(
        thread = format_args!("{:#x}", script.thread),
        switched_vm = format_args!("{vm:#x}"),
        vtable_call_matches = vslot == base + offs.script_call,
        "Wardrobe Anywhere: story VM resolved"
    );

    let search = find_controller(base, &offs, &script);
    let mut controller = search.controller;
    if controller == 0 {
        return Err("The wardrobe controller is not ready.");
    }
    if rd::<u64>(controller + 0x68) != 0 || rd::<u64>(controller + 0x130) != 0 {
        return Err("A wardrobe session is already open.");
    }

    if rd::<u64>(controller + CONTROLLER_PROVIDER) == 0 {
        if !search.story_owned {
            return Err("The wardrobe controller is not ready.");
        }
        // shared:85514E calls this initializer with true before a wardrobe interaction.
        let mut ready = 0u64;
        if !call_on_story_script(
            base,
            &offs,
            &script,
            offs.pc_prepare,
            &[controller, 1],
            1,
            &mut ready,
        ) {
            return Err("The script call failed; restart the game.");
        }
        tracing::info!(
            ready = ready != 0,
            "Wardrobe Anywhere: story provider initialized"
        );
        if ready == 0 {
            return Err("The wardrobe controller is not ready.");
        }
        // Preparing may allocate in the moving VM heap: resolve the owner again.
        let refreshed = find_controller(base, &offs, &script);
        if !refreshed.story_owned || rd::<u64>(refreshed.controller + CONTROLLER_PROVIDER) == 0 {
            return Err("The wardrobe controller is not ready.");
        }
        controller = refreshed.controller;
    }

    // The controller copies six VM cells and sets bit 0x80 in the second word of cell 2. Stock
    // wardrobe traces on this build agree on the non-spatial words except word 6, which is the
    // persistent-character hash of the active lead (Jason or Lucia). (Kerosene's notes.)
    let mut payload: [u32; 12] = [
        0,
        0,
        0,
        0,
        0,
        0x52,
        character,
        0xA5B6_815E,
        0x2E2F_E61D,
        0x402D_9168,
        0xBEB3_B646,
        0,
    ];
    for (slot, v) in payload
        .iter_mut()
        .zip([pos[0], pos[1], pos[2], pos[0], heading])
    {
        *slot = v.to_bits();
    }
    let mut args = [0u64; 9];
    args[0] = controller;
    args[1] = 2;
    for i in 0..6 {
        args[2 + i] = u64::from(payload[2 * i]) | (u64::from(payload[2 * i + 1]) << 32);
    }
    // args[8] stays null, selecting the game's task creation path.
    let mut result = 0u64;
    if !call_on_story_script(base, &offs, &script, offs.pc_start, &args, 1, &mut result) {
        return Err("The script call failed; restart the game.");
    }
    tracing::info!("Wardrobe Anywhere: wardrobe initialization returned");
    drop(scope);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_packs_like_kerosene_memcpy() {
        // Kerosene memcpy's 12 u32 words into 6 u64 argument cells (little endian).
        let payload: [u32; 12] = [
            1,
            2,
            3,
            4,
            5,
            0x52,
            JASON,
            0xA5B6_815E,
            0x2E2F_E61D,
            0x402D_9168,
            0xBEB3_B646,
            0,
        ];
        let mut bytes = [0u8; 48];
        for (i, w) in payload.iter().enumerate() {
            bytes[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
        }
        for i in 0..6 {
            let cell = u64::from(payload[2 * i]) | (u64::from(payload[2 * i + 1]) << 32);
            assert_eq!(cell.to_le_bytes(), bytes[i * 8..i * 8 + 8]);
        }
    }

    #[test]
    fn offsets_need_known_build_or_overrides() {
        let rvas = RvaTable::default();
        // base 0 has no PE header: no defaults, no overrides -> refused.
        assert!(resolve_offsets(0, &rvas).is_none());
        let mut rvas = RvaTable::default();
        for (k, v) in [
            ("wardrobe_script_call", 1u64),
            ("wardrobe_pc_start", 2),
            ("wardrobe_pc_prepare", 3),
            ("wardrobe_gc_young_space", 4),
            ("wardrobe_gc_old_space", 5),
        ] {
            rvas.raw_rvas.insert(trainer::fnv1a_64(k), v);
        }
        let o = resolve_offsets(0, &rvas).expect("overrides");
        assert_eq!(
            (
                o.script_call,
                o.pc_start,
                o.pc_prepare,
                o.young_space,
                o.old_space
            ),
            (1, 2, 3, 4, 5)
        );
    }
}
