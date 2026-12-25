mod compress2_strats {
    use crate::assert_eq_rs_c;
    use std::ffi::c_void;

    const INPUT: &[u8] = cfg_select! {
        any(miri, bsan) => include_bytes!("../test-data/compress-input-tiny.dat"),
        _ => include_bytes!("../test-data/compress-input-small.dat"),
    };

    const DICT: &[u8] = include_bytes!("../test-data/compression-corpus.zstd");

    #[derive(Clone, Copy)]
    enum DictSetup {
        None,
        Prefix,
        CDict,
    }

    const DICT_SETUPS: [DictSetup; 3] = [DictSetup::None, DictSetup::Prefix, DictSetup::CDict];

    macro_rules! compress_with_param {
        ($strategy:expr, $dict_setup:expr $(, $param:expr, $value:expr)?) => {{
            let cctx = ZSTD_createCCtx();
            assert!(!cctx.is_null());

            let err = ZSTD_CCtx_setParameter(cctx, ZSTD_cParameter::ZSTD_c_strategy, $strategy);
            assert_eq!(ZSTD_isError(err), 0);

            $(
                let err = ZSTD_CCtx_setParameter(cctx, $param, $value);
                assert_eq!(ZSTD_isError(err), 0);
            )?

            let cdict = match $dict_setup {
                DictSetup::None => core::ptr::null_mut(),
                DictSetup::Prefix => {
                    let err = ZSTD_CCtx_refPrefix(cctx, DICT.as_ptr() as *const c_void, DICT.len());
                    assert_eq!(ZSTD_isError(err), 0);
                    core::ptr::null_mut()
                }
                DictSetup::CDict => {
                    let cdict = ZSTD_createCDict(DICT.as_ptr() as *const c_void, DICT.len(), 3);
                    assert!(!cdict.is_null());
                    let err = ZSTD_CCtx_refCDict(cctx, cdict);
                    assert_eq!(ZSTD_isError(err), 0);
                    cdict
                }
            };

            let bound = ZSTD_compressBound(INPUT.len());
            let mut dst = vec![0u8; bound];

            let written = ZSTD_compress2(
                cctx,
                dst.as_mut_ptr() as *mut c_void,
                dst.len(),
                INPUT.as_ptr() as *const c_void,
                INPUT.len(),
            );
            assert_eq!(ZSTD_isError(written), 0);
            dst.truncate(written);

            ZSTD_freeCCtx(cctx);
            if !cdict.is_null() {
                ZSTD_freeCDict(cdict);
            }

            dst
        }};
    }

    mod basic {
        use super::*;

        #[track_caller]
        fn check_strategy(strategy: i32) {
            if cfg!(any(miri, bsan)) {
                // Pick just one combination to save time
                let dict_setup = DICT_SETUPS[(strategy as usize - 1) % DICT_SETUPS.len()];
                assert_eq_rs_c!({ compress_with_param!(strategy, dict_setup) });
            } else {
                for dict_setup in DICT_SETUPS {
                    assert_eq_rs_c!({ compress_with_param!(strategy, dict_setup) });
                }
            }
        }

        #[test]
        fn fast() {
            check_strategy(1);
        }

        #[test]
        fn dfast() {
            check_strategy(2);
        }

        #[test]
        #[cfg_attr(miri, ignore = "slow")]
        fn btlazy2() {
            check_strategy(6);
        }

        #[test]
        fn btopt() {
            check_strategy(7);
        }

        #[test]
        #[cfg_attr(miri, ignore = "slow")]
        fn btultra() {
            check_strategy(8);
        }

        #[test]
        #[cfg_attr(miri, ignore = "slow")]
        fn btultra2() {
            check_strategy(9);
        }
    }

    /// `ZSTD_c_useRowMatchFinder` only affects greedy/lazy/lazy2
    /// (see`ZSTD_rowMatchFinderSupported` in zstd_compress.rs)]
    mod row_match_finder {
        use super::*;

        macro_rules! compress {
            ($strategy:expr, $use_row_match_finder:expr, $dict_setup:expr) => {
                compress_with_param!(
                    $strategy,
                    $dict_setup,
                    ZSTD_cParameter::ZSTD_c_experimentalParam14, // ZSTD_c_useRowMatchFinder
                    $use_row_match_finder
                )
            };
        }

        // The full cross product of (useRowMatchFinder, dictSetup), in a fixed order
        const COMBOS: [(i32, DictSetup); 6] = [
            (1, DictSetup::None),
            (1, DictSetup::Prefix),
            (1, DictSetup::CDict),
            (2, DictSetup::None),
            (2, DictSetup::Prefix),
            (2, DictSetup::CDict),
        ];

        #[track_caller]
        fn check_strategy(strategy: i32) {
            if cfg!(any(miri, bsan)) {
                // Pick just one combination to save time
                let (use_row_match_finder, dict_setup) =
                    COMBOS[(strategy as usize - 1) % COMBOS.len()];
                assert_eq_rs_c!({ compress!(strategy, use_row_match_finder, dict_setup) });
            } else {
                for (use_row_match_finder, dict_setup) in COMBOS {
                    assert_eq_rs_c!({ compress!(strategy, use_row_match_finder, dict_setup) });
                }
            }
        }

        #[test]
        #[cfg_attr(miri, ignore = "slow")]
        fn greedy() {
            check_strategy(3);
        }

        #[test]
        fn lazy() {
            check_strategy(4);
        }

        #[test]
        fn lazy2() {
            check_strategy(5);
        }
    }

    /// Only interesting for btopt/btultra/btultra2 which use zstd_opt.rs, and fast
    mod target_length {
        use super::*;

        macro_rules! compress {
            ($strategy:expr, $dict_setup:expr, $target_length:expr) => {
                compress_with_param!(
                    $strategy,
                    $dict_setup,
                    ZSTD_cParameter::ZSTD_c_targetLength,
                    $target_length
                )
            };
        }

        #[track_caller]
        fn check_strategy(strategy: i32, target_length: i32) {
            if cfg!(any(miri, bsan)) {
                let dict_setup = DICT_SETUPS[(strategy as usize) % DICT_SETUPS.len()];
                assert_eq_rs_c!({ compress!(strategy, dict_setup, target_length) });
            } else {
                for dict_setup in DICT_SETUPS {
                    assert_eq_rs_c!({ compress!(strategy, dict_setup, target_length) });
                }
            }
        }

        /// For fast targetLength sets the match-sampling step size in zstd_fast.rs
        #[test]
        fn fast() {
            check_strategy(1, 64);
        }

        #[test]
        fn btopt() {
            check_strategy(7, 64);
        }

        #[test]
        #[cfg_attr(miri, ignore = "slow")]
        fn btultra() {
            check_strategy(8, 64);
        }

        #[test]
        #[cfg_attr(miri, ignore = "slow")]
        fn btultra2() {
            check_strategy(9, 64);
        }
    }

    mod min_match {
        use super::*;

        macro_rules! compress {
            ($strategy:expr, $dict_setup:expr, $min_match:expr) => {
                compress_with_param!(
                    $strategy,
                    $dict_setup,
                    ZSTD_cParameter::ZSTD_c_minMatch,
                    $min_match
                )
            };
        }

        #[track_caller]
        fn check_strategy(strategy: i32, min_match: i32) {
            if cfg!(any(miri, bsan)) {
                let dict_setup = DICT_SETUPS[(strategy as usize) % DICT_SETUPS.len()];
                assert_eq_rs_c!({ compress!(strategy, dict_setup, min_match) });
            } else {
                for dict_setup in DICT_SETUPS {
                    assert_eq_rs_c!({ compress!(strategy, dict_setup, min_match) });
                }
            }
        }

        /// minMatch=7 is the highest value (d)fast's dispatch handles distinctly
        #[test]
        fn fast_7() {
            check_strategy(1, 7);
        }

        #[test]
        #[cfg_attr(miri, ignore = "slow")]
        fn dfast_7() {
            check_strategy(2, 7);
        }

        /// test top and bottom of the clamped [4, 6] range (default is 5)
        #[test]
        fn greedy_4() {
            check_strategy(3, 4);
        }

        #[test]
        fn lazy_6() {
            check_strategy(4, 6);
        }

        #[test]
        fn fast_6() {
            check_strategy(1, 6);
        }

        #[test]
        #[cfg_attr(miri, ignore = "slow")]
        fn dfast_6() {
            check_strategy(2, 6);
        }

        #[test]
        fn btlazy2_6() {
            check_strategy(6, 6);
        }

        /// minMatch=3 enables the HC3 hash-table shortcut in `ZSTD_insertBtAndGetAllMatches`
        #[test]
        fn btopt_3() {
            check_strategy(7, 3);
        }

        #[test]
        #[cfg_attr(miri, ignore = "slow")]
        fn btultra_3() {
            check_strategy(8, 3);
        }

        #[test]
        #[cfg_attr(miri, ignore = "slow")]
        fn btultra2_3() {
            check_strategy(9, 3);
        }
    }

    mod target_cblock_size {
        use super::*;

        const INCOMPRESSIBLE_INPUT: &[u8] = include_bytes!("../test-data/random-input.dat");

        macro_rules! compress_target {
            ($strategy:expr, $target_size:expr, $input:expr) => {{
                let cctx = ZSTD_createCCtx();
                assert!(!cctx.is_null());

                let err = ZSTD_CCtx_setParameter(cctx, ZSTD_cParameter::ZSTD_c_strategy, $strategy);
                assert_eq!(ZSTD_isError(err), 0);

                // set targetCBlockSize to use ZSTD_compressSuperBlock
                let err = ZSTD_CCtx_setParameter(
                    cctx,
                    ZSTD_cParameter::ZSTD_c_targetCBlockSize,
                    $target_size,
                );
                assert_eq!(ZSTD_isError(err), 0);

                let bound = ZSTD_compressBound($input.len());
                let mut dst = vec![0u8; bound];

                let written = ZSTD_compress2(
                    cctx,
                    dst.as_mut_ptr() as *mut c_void,
                    dst.len(),
                    $input.as_ptr() as *const c_void,
                    $input.len(),
                );
                assert_eq!(ZSTD_isError(written), 0);
                dst.truncate(written);

                ZSTD_freeCCtx(cctx);

                dst
            }};
        }

        cfg_select! {
            any(miri, bsan) => {
                const STRATEGIES: [i32; 1] = [1];
            }
            _ => {
                const STRATEGIES: [i32; 4] = [1, 3, 6, 9];
            }
        }

        #[test]
        fn compressible_input() {
            for strategy in STRATEGIES {
                // test both ZSTD_TARGETCBLOCKSIZE_MIN and ZSTD_TARGETCBLOCKSIZE_MAX
                for target_size in [1340, 131072] {
                    assert_eq_rs_c!({ compress_target!(strategy, target_size, INPUT) });
                }
            }
        }

        #[test]
        #[cfg_attr(miri, ignore = "slow")]
        fn incompressible_input() {
            for strategy in STRATEGIES {
                assert_eq_rs_c!({ compress_target!(strategy, 1340, INCOMPRESSIBLE_INPUT) });
            }
        }
    }
}

#[test]
#[cfg_attr(any(miri, bsan), ignore = "slow")]
fn test_compress_stream_2() {
    use libzstd_rs_sys::lib::compress::zstd_compress::*;
    use libzstd_rs_sys::lib::decompress::zstd_decompress::ZSTD_decompress;
    use libzstd_rs_sys::{ZSTD_ResetDirective, ZSTD_cParameter, ZSTD_inBuffer, ZSTD_outBuffer};

    const INPUT: &[u8] = include_bytes!("../test-data/compress-input.dat");

    let c_size = 3388908;
    let compressed_buffer_size = 10731528;

    let mut buffer = vec![0; 847227];

    unsafe {
        let mut out_buf = ZSTD_outBuffer {
            dst: buffer.as_mut_ptr().cast(),
            size: buffer.len(),
            pos: 0,
        };

        let mut in_buf = ZSTD_inBuffer {
            src: INPUT.as_ptr().cast(),
            size: INPUT.len(),
            pos: 0,
        };

        let cctx = ZSTD_createCCtx();
        assert!(!cctx.is_null());

        let err = ZSTD_CCtx_reset(cctx, ZSTD_ResetDirective::ZSTD_reset_session_and_parameters);
        assert_eq!(libzstd_rs_sys::ZSTD_isError(err), 0);

        let err = ZSTD_CCtx_setParameter(cctx, ZSTD_cParameter::ZSTD_c_checksumFlag, 1);
        assert_eq!(libzstd_rs_sys::ZSTD_isError(err), 0);

        // ZSTD_c_experimentalParam9 is ZSTD_c_stableInBuffer
        let err = ZSTD_CCtx_setParameter(cctx, ZSTD_cParameter::ZSTD_c_experimentalParam9, 1);
        assert_eq!(libzstd_rs_sys::ZSTD_isError(err), 0);

        out_buf.size = c_size / 4;
        loop {
            let ret = ZSTD_compressStream2(
                cctx,
                &mut out_buf,
                &mut in_buf,
                zstd_sys::ZSTD_EndDirective::ZSTD_e_end as _,
            );
            assert_eq!(libzstd_rs_sys::ZSTD_isError(ret), 0);
            if ret == 0 {
                break;
            }
            out_buf.size = Ord::min(out_buf.size + c_size / 4, compressed_buffer_size);
        }

        let mut decoded = vec![0; INPUT.len()];

        let ret = ZSTD_decompress(
            decoded.as_mut_ptr().cast(),
            decoded.len(),
            out_buf.dst,
            out_buf.pos,
        );
        assert_eq!(libzstd_rs_sys::ZSTD_isError(ret), 0);
    }
}

#[test]
#[cfg(feature = "multithread")]
#[cfg_attr(any(miri, bsan), ignore = "slow")]
fn test_compress_stream_2_multiple_workers() {
    use libzstd_rs_sys::lib::zstd::{ZSTD_e_continue, ZSTD_e_end};
    use libzstd_rs_sys::*;

    // Several jobs, even at the minimum job size. Leave the pledged size unknown
    // and start with ZSTD_e_continue so initialization takes the streaming path.
    let input = pseudo_random(2 * 1024 * 1024, 42);
    let mut compressed = Vec::new();
    let mut output = [0u8; 16 * 1024];

    unsafe {
        let cctx = ZSTD_createCCtx();
        assert!(!cctx.is_null());

        for (parameter, value) in [
            (ZSTD_cParameter::ZSTD_c_nbWorkers, 2),
            (ZSTD_cParameter::ZSTD_c_jobSize, 512 * 1024),
            (ZSTD_cParameter::ZSTD_c_compressionLevel, 1),
            (ZSTD_cParameter::ZSTD_c_checksumFlag, 1),
        ] {
            let ret = ZSTD_CCtx_setParameter(cctx, parameter, value);
            assert_eq!(ZSTD_isError(ret), 0);
        }

        for chunk in input.chunks(64 * 1024) {
            let mut in_buf = ZSTD_inBuffer {
                src: chunk.as_ptr().cast(),
                size: chunk.len(),
                pos: 0,
            };
            while in_buf.pos < in_buf.size {
                let mut out_buf = ZSTD_outBuffer {
                    dst: output.as_mut_ptr().cast(),
                    size: output.len(),
                    pos: 0,
                };
                let ret = ZSTD_compressStream2(cctx, &mut out_buf, &mut in_buf, ZSTD_e_continue);
                assert_eq!(ZSTD_isError(ret), 0);
                compressed.extend_from_slice(&output[..out_buf.pos]);
            }
        }

        let mut in_buf = ZSTD_inBuffer {
            src: input.as_ptr().cast(),
            size: 0,
            pos: 0,
        };
        loop {
            let mut out_buf = ZSTD_outBuffer {
                dst: output.as_mut_ptr().cast(),
                size: output.len(),
                pos: 0,
            };
            let ret = ZSTD_compressStream2(cctx, &mut out_buf, &mut in_buf, ZSTD_e_end);
            assert_eq!(ZSTD_isError(ret), 0);
            compressed.extend_from_slice(&output[..out_buf.pos]);
            if ret == 0 {
                break;
            }
        }
        assert_eq!(ZSTD_freeCCtx(cctx), 0);

        let mut decoded = vec![0u8; input.len()];
        let ret = ZSTD_decompress(
            decoded.as_mut_ptr().cast(),
            decoded.len(),
            compressed.as_ptr().cast(),
            compressed.len(),
        );
        assert_eq!(ZSTD_isError(ret), 0);
        assert_eq!(ret, input.len());
        assert_eq!(decoded, input);
    }
}

fn pseudo_random_step(state: &mut u64) -> u64 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    *state >> 33
}

fn pseudo_random(len: usize, seed: u64) -> Vec<u8> {
    let mut state = seed | 1;

    (0..len)
        .map(|_| pseudo_random_step(&mut state) as u8)
        .collect()
}

/// Long-distance matching (see `lib/compress/zstd_ldm.rs`).
mod long_distance_matching {
    use super::{pseudo_random, pseudo_random_step};
    use crate::assert_eq_rs_c;
    use std::ffi::c_void;

    const SIZE: usize = cfg_select! {
        any(miri, bsan) => 1 << 13,
        _ => 1 << 18,
    };

    /// Random data with many short repeats copied from the first half into the
    /// second, at lengths around the default `ldmMinMatch` of 64.
    fn mosaic() -> Vec<u8> {
        let mut input = pseudo_random(SIZE, 5);

        let mut state = 12345u64;
        let mut next = move || pseudo_random_step(&mut state) as usize;

        for _ in 0..SIZE / 512 {
            let len = 40 + next() % 200;
            let from = next() % (SIZE / 2);
            let to = SIZE / 2 + next() % (SIZE / 2 - len - 1);
            let piece = input[from..from + len].to_vec();
            input[to..to + len].copy_from_slice(&piece);
        }

        input
    }

    /// One long verbatim block repeated far enough away that only LDM can reach
    /// back to it.
    fn far_repeat() -> Vec<u8> {
        let mut input = pseudo_random(SIZE, 1);
        let chunk = SIZE / 8;
        let tail = input[..chunk].to_vec();
        input.truncate(SIZE - chunk);
        input.extend_from_slice(&tail);
        input
    }

    fn run_of_zeros() -> Vec<u8> {
        vec![0u8; SIZE]
    }

    fn periodic() -> Vec<u8> {
        Vec::from_fn(SIZE, |i| (i % 7) as u8)
    }

    macro_rules! compress_ldm {
        ($input:expr, $strategy:expr, $min_match:expr, $hash_rate_log:expr, $bucket_size_log:expr) => {{
            let cctx = ZSTD_createCCtx();
            assert!(!cctx.is_null());

            for (parameter, value) in [
                (ZSTD_cParameter::ZSTD_c_enableLongDistanceMatching, 1),
                (ZSTD_cParameter::ZSTD_c_strategy, $strategy),
                (ZSTD_cParameter::ZSTD_c_ldmMinMatch, $min_match),
                (ZSTD_cParameter::ZSTD_c_ldmHashRateLog, $hash_rate_log),
                (ZSTD_cParameter::ZSTD_c_ldmBucketSizeLog, $bucket_size_log),
            ] {
                let err = ZSTD_CCtx_setParameter(cctx, parameter, value);
                assert_eq!(ZSTD_isError(err), 0);
            }

            let bound = ZSTD_compressBound($input.len());
            let mut dst = vec![0u8; bound];

            let written = ZSTD_compress2(
                cctx,
                dst.as_mut_ptr() as *mut c_void,
                dst.len(),
                $input.as_ptr() as *const c_void,
                $input.len(),
            );
            assert_eq!(ZSTD_isError(written), 0);
            dst.truncate(written);

            ZSTD_freeCCtx(cctx);

            dst
        }};
    }

    // 1 = fast, 6 = btlazy2, 9 = btultra2.
    cfg_select! {
        any(miri, bsan) => {
            const STRATEGIES: [i32; 1] = [1];
        }
        _ => {
            const STRATEGIES: [i32; 3] = [1, 6, 9];
        }
    }

    #[test]
    fn many_short_repeats() {
        let input = mosaic();
        for strategy in STRATEGIES {
            assert_eq_rs_c!({ compress_ldm!(input, strategy, 64, 7, 3) });
        }
    }

    #[test]
    fn one_long_repeat() {
        let input = far_repeat();
        for strategy in STRATEGIES {
            assert_eq_rs_c!({ compress_ldm!(input, strategy, 64, 7, 3) });
        }
    }

    #[test]
    fn overlapping_matches_all_zeros() {
        let input = run_of_zeros();
        for strategy in STRATEGIES {
            assert_eq_rs_c!({ compress_ldm!(input, strategy, 64, 7, 3) });
        }
    }

    #[test]
    fn overlapping_matches_periodic() {
        let input = periodic();
        for strategy in STRATEGIES {
            assert_eq_rs_c!({ compress_ldm!(input, strategy, 8, 0, 3) });
        }
    }

    #[test]
    fn no_matches() {
        let input = pseudo_random(SIZE, 2);
        for strategy in STRATEGIES {
            assert_eq_rs_c!({ compress_ldm!(input, strategy, 64, 7, 3) });
        }
    }

    #[test]
    fn min_match_lengths() {
        let input = mosaic();
        for min_match in [4, 5, 7, 32, 64, 999, 4096] {
            assert_eq_rs_c!({ compress_ldm!(input, 1, min_match, 7, 3) });
        }
    }

    #[test]
    #[cfg_attr(miri, ignore = "slow")]
    fn hash_rate_logs() {
        let input = mosaic();

        let hash_rate_logs = cfg_select! {
            any(miri, bsan) => [0, 1, 12],
            _ => [0, 1, 4, 7, 12],
        };

        for hash_rate_log in hash_rate_logs {
            assert_eq_rs_c!({ compress_ldm!(input, 1, 64, hash_rate_log, 3) });
        }
    }

    #[test]
    fn bucket_size_logs() {
        let input = mosaic();
        for bucket_size_log in [1, 3, 8] {
            assert_eq_rs_c!({ compress_ldm!(input, 1, 64, 7, bucket_size_log) });
        }
    }

    #[test]
    fn with_prefix_dictionary() {
        let input = mosaic();
        // The dictionary is the half of the input the repeats were copied from,
        // so filling the table from it actually produces matches.
        let dict = input[..SIZE / 2].to_vec();

        for strategy in STRATEGIES {
            assert_eq_rs_c!({
                let cctx = ZSTD_createCCtx();
                assert!(!cctx.is_null());

                for (parameter, value) in [
                    (ZSTD_cParameter::ZSTD_c_enableLongDistanceMatching, 1),
                    (ZSTD_cParameter::ZSTD_c_strategy, strategy),
                    (ZSTD_cParameter::ZSTD_c_ldmMinMatch, 64),
                ] {
                    let err = ZSTD_CCtx_setParameter(cctx, parameter, value);
                    assert_eq!(ZSTD_isError(err), 0);
                }

                let err = ZSTD_CCtx_refPrefix(cctx, dict.as_ptr() as *const c_void, dict.len());
                assert_eq!(ZSTD_isError(err), 0);

                let bound = ZSTD_compressBound(input.len());
                let mut dst = vec![0u8; bound];

                let written = ZSTD_compress2(
                    cctx,
                    dst.as_mut_ptr() as *mut c_void,
                    dst.len(),
                    input.as_ptr() as *const c_void,
                    input.len(),
                );
                assert_eq!(ZSTD_isError(written), 0);
                dst.truncate(written);

                ZSTD_freeCCtx(cctx);

                dst
            });
        }
    }

    #[test]
    fn streaming_in_chunks() {
        let input = mosaic();

        assert_eq_rs_c!({
            let cctx = ZSTD_createCCtx();
            assert!(!cctx.is_null());

            for (parameter, value) in [
                (ZSTD_cParameter::ZSTD_c_enableLongDistanceMatching, 1),
                (ZSTD_cParameter::ZSTD_c_ldmMinMatch, 64),
            ] {
                let err = ZSTD_CCtx_setParameter(cctx, parameter, value);
                assert_eq!(ZSTD_isError(err), 0);
            }

            let mut dst = vec![0u8; ZSTD_compressBound(input.len())];
            let mut out_buffer = ZSTD_outBuffer {
                dst: dst.as_mut_ptr() as *mut c_void,
                size: dst.len(),
                pos: 0,
            };

            // A chunk size that is not a multiple of four, so the gear hash sees
            // a different tail remainder on every call.
            for chunk in input.chunks(1021) {
                let mut in_buffer = ZSTD_inBuffer {
                    src: chunk.as_ptr() as *const c_void,
                    size: chunk.len(),
                    pos: 0,
                };
                while in_buffer.pos < in_buffer.size {
                    let err = ZSTD_compressStream(cctx, &mut out_buffer, &mut in_buffer);
                    assert_eq!(ZSTD_isError(err), 0);
                }
            }

            while ZSTD_endStream(cctx, &mut out_buffer) != 0 {}

            ZSTD_freeCCtx(cctx);

            dst.truncate(out_buffer.pos);
            dst
        });
    }

    #[test]
    fn roundtrip() {
        use libzstd_rs_sys::*;

        let input = mosaic();

        let (compressed, written, decompressed) = unsafe {
            let compressed = compress_ldm!(input, 1, 64, 7, 3);

            let mut decompressed = vec![0u8; input.len()];
            let written = ZSTD_decompress(
                decompressed.as_mut_ptr() as *mut c_void,
                decompressed.len(),
                compressed.as_ptr() as *const c_void,
                compressed.len(),
            );
            (compressed, written, decompressed)
        };

        assert_eq!(ZSTD_isError(written), 0);
        assert_eq!(written, input.len());
        assert_eq!(decompressed, input);
        assert!(compressed.len() < input.len());
    }
}

mod sequences_and_literals {
    use super::pseudo_random;
    use crate::assert_eq_rs_c;
    use libzstd_rs_sys::ZSTD_Sequence;
    use std::ffi::c_void;

    const INPUT: &[u8] = cfg_select! {
        any(miri, bsan) => include_bytes!("../test-data/compress-input-tiny.dat"),
        _ => include_bytes!("../test-data/compress-input-small.dat"),
    };

    /// A sequence with `offset == 0` and `matchLength == 0` ends a block,
    /// its `litLength` are the literals that follow the last match of the block.
    const DELIMITER: ZSTD_Sequence = ZSTD_Sequence {
        offset: 0,
        litLength: 0,
        matchLength: 0,
        rep: 0,
    };

    /// The literals buffer must be at least 8 bytes larger than the literals
    const LITERALS_PADDING: usize = 8;

    // `ZSTD_ParamSwitch_e` values for `ZSTD_c_repcodeResolution`
    const ENABLE: i32 = 1;
    const DISABLE: i32 = 2;
    const REPCODE_RESOLUTIONS: [i32; 2] = [ENABLE, DISABLE];

    struct Case {
        input: Vec<u8>,
        seqs: Vec<ZSTD_Sequence>,
        /// The literals, followed by `LITERALS_PADDING` bytes
        literals: Vec<u8>,
    }

    impl Case {
        fn new(input: &[u8], max_block_size: Option<i32>) -> Self {
            use libzstd_rs_sys::*;

            let seqs = unsafe {
                let cctx = ZSTD_createCCtx();
                assert!(!cctx.is_null());

                if let Some(max_block_size) = max_block_size {
                    let param = ZSTD_cParameter::ZSTD_c_experimentalParam18; // ZSTD_c_maxBlockSize
                    let err = ZSTD_CCtx_setParameter(cctx, param, max_block_size);
                    assert_eq!(ZSTD_isError(err), 0);
                }

                let mut seqs = vec![DELIMITER; ZSTD_sequenceBound(input.len())];
                let n = ZSTD_generateSequences(
                    cctx,
                    seqs.as_mut_ptr(),
                    seqs.len(),
                    input.as_ptr() as *const c_void,
                    input.len(),
                );
                assert_eq!(ZSTD_isError(n), 0);
                seqs.truncate(n);

                ZSTD_freeCCtx(cctx);
                seqs
            };
            assert_eq!(seqs.last().map(|seq| seq.matchLength), Some(0));

            let mut literals = Vec::new();
            let mut pos = 0;
            for seq in &seqs {
                literals.extend_from_slice(&input[pos..][..seq.litLength as usize]);
                pos += (seq.litLength + seq.matchLength) as usize;
            }
            assert_eq!(pos, input.len());
            literals.extend_from_slice(&[0; LITERALS_PADDING]);

            Self {
                input: input.to_vec(),
                seqs,
                literals,
            }
        }

        /// Splits the single block of `self` into blocks of `k` sequences,
        /// each followed by a delimiter without literals.
        fn regroup(&self, k: usize) -> Self {
            let (last, body) = self.seqs.split_last().unwrap();
            assert!(body.iter().all(|seq| seq.matchLength != 0));

            let mut seqs = Vec::new();
            for chunk in body.chunks(k) {
                seqs.extend_from_slice(chunk);
                seqs.push(DELIMITER);
            }
            seqs.push(*last);

            Self {
                input: self.input.clone(),
                seqs,
                literals: self.literals.clone(),
            }
        }

        /// Test `ZSTD_compressSequencesAndLiterals`
        fn check(&self) {
            for repcode_resolution in REPCODE_RESOLUTIONS {
                assert_eq_rs_c!({
                    let cctx = ZSTD_createCCtx();
                    assert!(!cctx.is_null());

                    for (parameter, value) in [
                        (ZSTD_cParameter::ZSTD_c_experimentalParam11, 1), // ZSTD_c_blockDelimiters = ZSTD_sf_explicitBlockDelimiters
                        (
                            ZSTD_cParameter::ZSTD_c_experimentalParam19, // ZSTD_c_repcodeResolution
                            repcode_resolution,
                        ),
                    ] {
                        let err = ZSTD_CCtx_setParameter(cctx, parameter, value);
                        assert_eq!(ZSTD_isError(err), 0);
                    }

                    let mut dst = vec![0u8; ZSTD_compressBound(self.input.len())];
                    let written = ZSTD_compressSequencesAndLiterals(
                        cctx,
                        dst.as_mut_ptr() as *mut c_void,
                        dst.len(),
                        self.seqs.as_ptr().cast(),
                        self.seqs.len(),
                        self.literals.as_ptr() as *const c_void,
                        self.literals.len() - LITERALS_PADDING,
                        self.literals.len(),
                        self.input.len(),
                    );
                    assert_eq!(ZSTD_isError(written), 0);
                    dst.truncate(written);

                    ZSTD_freeCCtx(cctx);

                    dst
                });
            }
        }

        /// The sequences of `self` with every delimiter folded into the literals of the next
        /// sequence. The literals of the final delimiter are implied by the source size.
        fn without_delimiters(&self) -> Vec<ZSTD_Sequence> {
            let mut seqs = Vec::new();
            let mut lit_length = 0;
            for seq in &self.seqs {
                if seq.offset == 0 && seq.matchLength == 0 {
                    lit_length += seq.litLength;
                } else {
                    seqs.push(ZSTD_Sequence {
                        litLength: seq.litLength + lit_length,
                        ..*seq
                    });
                    lit_length = 0;
                }
            }
            seqs
        }

        /// Test `ZSTD_compressSequences`
        fn check_sequences(&self, explicit_delimiters: bool, max_block_size: i32) {
            let seqs = if explicit_delimiters {
                self.seqs.clone()
            } else {
                self.without_delimiters()
            };

            for repcode_resolution in REPCODE_RESOLUTIONS {
                assert_eq_rs_c!({
                    let cctx = ZSTD_createCCtx();
                    assert!(!cctx.is_null());

                    for (parameter, value) in [
                        (
                            ZSTD_cParameter::ZSTD_c_experimentalParam11, // ZSTD_c_blockDelimiters
                            i32::from(explicit_delimiters),
                        ),
                        (ZSTD_cParameter::ZSTD_c_experimentalParam12, 1), // ZSTD_c_validateSequences
                        (
                            ZSTD_cParameter::ZSTD_c_experimentalParam18, // ZSTD_c_maxBlockSize
                            max_block_size,
                        ),
                        (
                            ZSTD_cParameter::ZSTD_c_experimentalParam19, // ZSTD_c_repcodeResolution
                            repcode_resolution,
                        ),
                        (ZSTD_cParameter::ZSTD_c_checksumFlag, 1),
                    ] {
                        let err = ZSTD_CCtx_setParameter(cctx, parameter, value);
                        assert_eq!(ZSTD_isError(err), 0);
                    }

                    let mut dst = vec![0u8; ZSTD_compressBound(self.input.len())];
                    let written = ZSTD_compressSequences(
                        cctx,
                        dst.as_mut_ptr() as *mut c_void,
                        dst.len(),
                        seqs.as_ptr().cast(),
                        seqs.len(),
                        self.input.as_ptr() as *const c_void,
                        self.input.len(),
                    );
                    assert_eq!(ZSTD_isError(written), 0);
                    dst.truncate(written);

                    ZSTD_freeCCtx(cctx);

                    dst
                });
            }
        }
    }

    #[test]
    fn many_blocks() {
        Case::new(INPUT, Some(1024)).check();
    }

    #[test]
    #[cfg_attr(miri, ignore = "slow")]
    fn small_blocks() {
        let case = Case::new(INPUT, None);
        for k in 1..=5 {
            case.regroup(k).check();
        }
    }

    #[test]
    #[cfg_attr(miri, ignore = "slow")]
    fn long_lengths() {
        // Literal and match lengths above 65535 need the `longLengthType` escape
        let mut input = pseudo_random(66_000, 3);
        input.extend(std::iter::repeat_n(0u8, 200_000));

        let case = Case::new(&input, None);
        assert!(case.seqs.iter().any(|seq| seq.litLength > 65535));
        assert!(case.seqs.iter().any(|seq| seq.matchLength > 65535 + 3));
        case.check();
    }

    #[test]
    fn merge_block_delimiters() {
        let case = Case::new(INPUT, Some(1024));
        let merged = assert_eq_rs_c!({
            let mut seqs = case.seqs.clone();
            let n = ZSTD_mergeBlockDelimiters(seqs.as_mut_ptr().cast(), seqs.len());
            seqs[..n]
                .iter()
                .map(|seq| (seq.offset, seq.litLength, seq.matchLength, seq.rep))
                .collect::<Vec<_>>()
        });

        let expected: Vec<_> = case
            .without_delimiters()
            .iter()
            .map(|seq| (seq.offset, seq.litLength, seq.matchLength, seq.rep))
            .collect();
        assert_eq!(merged, expected);
    }

    #[test]
    fn compress_sequences_explicit_delimiters() {
        Case::new(INPUT, Some(1024)).check_sequences(true, 1024);
    }

    #[test]
    fn compress_sequences_no_delimiters() {
        // Blocks no longer line up with the sequences, so matches get split.
        let case = Case::new(INPUT, Some(1024));
        for max_block_size in [1024, 1500, 4096] {
            case.check_sequences(false, max_block_size);
        }
    }
}

mod pre_split {
    use core::mem::MaybeUninit;
    use libzstd_rs_sys::lib::compress::zstd_preSplit::{
        SplitBlockWorkspace, ZSTD_splitBlock, CHUNKSIZE,
    };

    #[test]
    #[cfg_attr(any(miri, bsan), ignore = "slow")]
    fn chunk_split_positions() {
        // These split positions agree with zstd_preSplit.c for all four sampling
        // rates: an early, middle, or final transition, and a uniform block.
        let mut block = vec![0u8; 128 << 10];
        let mut workspace = MaybeUninit::<SplitBlockWorkspace>::uninit();
        for boundary in [1, 8, 15, 16] {
            let split = boundary * CHUNKSIZE;
            block.fill(0);
            block[split..].fill(255);
            for level in 1..=4 {
                // The first call must initialize raw storage. Subsequent calls
                // must reset statistics left by earlier blocks and levels.
                let actual =
                    ZSTD_splitBlock(block.as_slice().try_into().unwrap(), level, &mut workspace);
                assert_eq!(actual, split, "boundary={boundary}, level={level}");
            }
        }
    }
}

mod stream_interrupted_by_one_shot {
    use crate::assert_eq_rs_c;
    use core::ffi::c_void;

    const INPUT: [u8; 100] = [b'a'; 100];

    // One-shot compression drops the stream buffers, so continuing the stream is an error.
    macro_rules! resume_stream {
        ($resume:expr) => {
            assert_eq_rs_c!({
                let cctx = ZSTD_createCCtx();
                assert!(!cctx.is_null());

                let mut dst = [0u8; 1000];
                let mut output = ZSTD_outBuffer {
                    dst: dst.as_mut_ptr() as *mut c_void,
                    size: dst.len(),
                    pos: 0,
                };
                let mut input = ZSTD_inBuffer {
                    src: INPUT.as_ptr() as *const c_void,
                    size: 50,
                    pos: 0,
                };
                let err = ZSTD_compressStream(cctx, &mut output, &mut input);
                assert_eq!(ZSTD_isError(err), 0);

                let mut one_shot = [0u8; 1000];
                let err = ZSTD_compressCCtx(
                    cctx,
                    one_shot.as_mut_ptr() as *mut c_void,
                    one_shot.len(),
                    INPUT.as_ptr() as *const c_void,
                    46,
                    3,
                );
                assert_eq!(ZSTD_isError(err), 0);

                output.pos = 0;
                let result = $resume(cctx, &mut output);
                assert_ne!(ZSTD_isError(result), 0);
                ZSTD_freeCCtx(cctx);

                (result, output.pos)
            })
        };
    }

    #[test]
    fn end_stream() {
        resume_stream!(ZSTD_endStream);
    }

    #[test]
    fn flush_stream() {
        resume_stream!(ZSTD_flushStream);
    }
}
