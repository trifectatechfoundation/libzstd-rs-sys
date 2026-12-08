#![no_main]
#![allow(non_snake_case)]

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use libzstd_rs_sys::lib::common::huf::*;
use libzstd_rs_sys::lib::zstd::ZSTD_error_tableLog_tooLarge;
use libzstd_rs_sys::lib::zstd::{ZSTD_ErrorCode, ZSTD_error_maxCode};
use libzstd_rs_sys::*;
use std::ffi::*;
use std::mem::MaybeUninit;

#[derive(Arbitrary, Debug)]
struct HufRoundTripInput {
    /// Use 1X (false) or 4X (true) stream compression
    streams: bool,
    /// Use X1 (false) or X2 (true) decompression table
    symbols: bool,
    /// HUF compression flags
    flags: HufFlags,
    /// Compression buffer size multiplier (0-4)
    cbuf_size_mult: u8,
    /// Initial table log value (will be clamped to 1-12)
    table_log: u8,
    /// The data to compress
    data: Vec<u8>,
}

#[derive(Arbitrary, Debug)]
struct HufFlags {
    bmi2: bool,
    optimal_depth: bool,
    prefer_repeat: bool,
    suspect_uncompressible: bool,
    disable_asm: bool,
    disable_fast: bool,
}

impl HufFlags {
    fn to_flags(&self) -> HUF_flags {
        HUF_flags::empty()
            .with(HUF_flags::BMI2, self.bmi2)
            .with(HUF_flags::OPTIMAL_DEPTH, self.optimal_depth)
            .with(HUF_flags::PREFER_REPEAT, self.prefer_repeat)
            .with(
                HUF_flags::SUSPECT_UNCOMPRESSIBLE,
                self.suspect_uncompressible,
            )
            .with(HUF_flags::DISABLE_ASM, self.disable_asm)
            .with(HUF_flags::DISABLE_FAST, self.disable_fast)
    }
}

/// Adjust table log based on alphabet size (port of C helper function)
fn adjust_table_log(table_log: usize, max_symbol: usize) -> usize {
    let alphabet_size: usize = max_symbol + 1;
    let mut min_table_log: usize = (alphabet_size as u32).bit_width() as usize;

    // If not a power of 2, need one more bit
    if (alphabet_size & (alphabet_size - 1)) != 0 {
        min_table_log += 1;
    }

    debug_assert!(min_table_log <= 9);

    if table_log < min_table_log {
        min_table_log
    } else {
        table_log
    }
}

fuzz_target!(|input: HufRoundTripInput| {
    // Limit input size to 256KB like the C version
    const MAX_SIZE: usize = 256 * 1024;
    let size = Ord::min(input.data.len(), MAX_SIZE);

    // C version checks size <= 1
    if size <= 1 {
        return;
    }
    let flags = input.flags.to_flags();

    // Calculate compression buffer size (0 to 4 * size)
    let cbuf_size = (input.cbuf_size_mult as usize % 5) * size;
    if cbuf_size == 0 {
        return; // Need some buffer space
    }

    // Clamp table_log to valid range (1-12)
    let mut table_log = input.table_log as c_uint % 12 + 1;

    // Step 1: Get histogram
    const HUF_SYMBOLVALUE_MAX: u8 = 255;
    let mut count = vec![0u32; 256];
    let mut max_symbol = HUF_SYMBOLVALUE_MAX;

    // SAFETY: `MaybeUninit<u32>` has the same layout as `u32`, and `HIST_count` only writes.
    let count_uninit =
        unsafe { &mut *(count.as_mut_slice() as *mut [u32] as *mut [MaybeUninit<u32>]) };
    let most_frequent =
        lib::compress::hist::HIST_count(count_uninit, &mut max_symbol, &input.data[..size])
            .unwrap();

    // Skip RLE (all bytes the same)
    if most_frequent as usize == size {
        return;
    }

    // Step 2: Adjust table_log based on alphabet size
    table_log = adjust_table_log(table_log as usize, max_symbol as usize) as u32;

    // Step 3: Allocate buffers
    let mut workspace = vec![MaybeUninit::<u32>::uninit(); HUF_WORKSPACE_SIZE / 4];
    let mut r_buf = vec![0u8; size];
    let mut c_buf = vec![0u8; cbuf_size];

    // Compression table size: (maxSymbol + 2) * sizeof(usize)
    let mut ct = CTable::default();

    // C code does: dt[0] = tableLog * 0x01000001
    // This initializes the DTable description with the tableLog
    // In Rust, we need to set this via the description field
    let mut dt = lib::decompress::huf_decompress::DTable::default();
    let [maxTableLog, tableType, tableLog, reserved] = (table_log * 0x01000001).to_le_bytes();
    dt.description = lib::decompress::huf_decompress::DTableDesc {
        maxTableLog,
        tableType,
        tableLog,
        reserved,
    };

    // Step 4: Optimize table log
    let table_log = unsafe {
        lib::compress::huf_compress::HUF_optimalTableLog(
            table_log,
            size,
            max_symbol,
            workspace.first_chunk_mut().unwrap(),
            &mut ct,
            &count,
            flags,
        )
    };
    assert!(table_log <= 12);

    // Step 5: Build compression table (returns actual tableLog)
    let table_log = lib::compress::huf_compress::HUF_buildCTable_wksp(
        &mut ct,
        &count,
        max_symbol,
        table_log,
        &mut core::mem::MaybeUninit::uninit(),
    )
    .unwrap();

    // Step 6: Write compression table to buffer
    let Ok(table_size) = (unsafe {
        lib::compress::huf_compress::HUF_writeCTable_wksp(
            // SAFETY: `MaybeUninit<u8>` has the same layout as `u8`, and the table writer only
            // writes initialized bytes.
            &mut *(c_buf.as_mut_slice() as *mut [u8] as *mut [MaybeUninit<u8>]),
            &ct,
            max_symbol,
            table_log as c_uint,
            workspace.first_chunk_mut().unwrap(),
        )
    }) else {
        return;
    };

    // Step 7: Read decompression table (X1 or X2)
    let dt_read_size = if input.symbols {
        // Try X2 first
        let mut x2_workspace: lib::decompress::huf_decompress::HUF_ReadDTableX2_Workspace =
            lib::decompress::huf_decompress::HUF_ReadDTableX2_Workspace::default();
        let result = lib::decompress::huf_decompress::HUF_readDTableX2_wksp(
            &mut dt,
            &c_buf[..table_size],
            &mut x2_workspace,
            flags,
        )
        .unwrap_or_else(|err| err.to_error_code());

        // Fall back to X1 if tableLog_tooLarge
        if ERR_getErrorCode(result) == ZSTD_error_tableLog_tooLarge {
            let mut x1_workspace: lib::decompress::Workspace =
                lib::decompress::Workspace::default();
            lib::decompress::huf_decompress::HUF_readDTableX1_wksp(
                &mut dt,
                &c_buf[..table_size],
                &mut x1_workspace,
                flags,
            )
            .unwrap_or_else(|err| err.to_error_code())
        } else {
            result
        }
    } else {
        // Use X1
        let mut x1_workspace: lib::decompress::Workspace = lib::decompress::Workspace::default();
        lib::decompress::huf_decompress::HUF_readDTableX1_wksp(
            &mut dt,
            &c_buf[..table_size],
            &mut x1_workspace,
            flags,
        )
        .unwrap_or_else(|err| err.to_error_code())
    };

    assert!(
        !ERR_isError(dt_read_size),
        "reading the decompression table failed"
    );

    // Step 8: Compress the data (overwrites cBuf)
    let compress_size = unsafe {
        // SAFETY: `MaybeUninit<u8>` has the same layout as `u8`, and compression only writes
        // initialized bytes.
        let c_buf_uninit = &mut *(c_buf.as_mut_slice() as *mut [u8] as *mut [MaybeUninit<u8>]);
        if !input.streams {
            // 1X stream
            lib::compress::huf_compress::HUF_compress1X_usingCTable(
                c_buf_uninit,
                &input.data[..size],
                &ct,
                flags,
            )
        } else {
            // 4X streams
            lib::compress::huf_compress::HUF_compress4X_usingCTable(
                c_buf_uninit,
                &input.data[..size],
                &ct,
                flags,
            )
        }
    }
    .expect("compression failed");

    // C code skips decompression if cSize == 0
    if compress_size == 0 {
        return;
    }

    // Step 9: Decompress the data
    let writer = unsafe {
        lib::decompress::huf_decompress::Writer::from_raw_parts(r_buf.as_mut_ptr(), r_buf.len())
    };

    let decompress_size = if !input.streams {
        // 1X stream
        lib::decompress::huf_decompress::HUF_decompress1X_usingDTable(
            writer,
            &c_buf[..compress_size],
            &dt,
            flags,
        )
        .expect("decompression should succeed")
    } else {
        // 4X streams
        lib::decompress::huf_decompress::HUF_decompress4X_usingDTable(
            writer,
            &c_buf[..compress_size],
            &dt,
            flags,
        )
        .expect("decompression should succeed")
    };

    // Step 10: Verify decompression
    assert_eq!(
        decompress_size, size,
        "Decompressed size doesn't match original"
    );
    assert_eq!(
        &r_buf[..size],
        &input.data[..size],
        "Decompressed data doesn't match original"
    );
});

#[allow(non_snake_case)]
const fn ERR_isError(code: usize) -> bool {
    code > -(ZSTD_error_maxCode as core::ffi::c_int) as usize
}

#[allow(non_snake_case)]
const fn ERR_getErrorCode(code: usize) -> ZSTD_ErrorCode {
    if !ERR_isError(code) {
        return 0;
    }

    code.wrapping_neg() as _
}
