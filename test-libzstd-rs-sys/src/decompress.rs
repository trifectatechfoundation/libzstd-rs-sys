use std::{
    ffi::{c_void, CStr},
    mem::MaybeUninit,
};

use crate::assert_eq_rs_c;

#[track_caller]
fn decompress(compressed: &[u8], dict: Option<&[u8]>) -> Vec<u8> {
    assert_eq_rs_c!({
        // Allocate and initialize a decompression context
        let dctx = ZSTD_createDCtx();
        if dctx.is_null() {
            panic!("Failed to create DCtx");
        }

        let ddict = if let Some(dict) = dict {
            // Initialize decompression with the dictionary
            let ddict = ZSTD_createDDict(dict.as_ptr() as *const c_void, dict.len());
            if ddict.is_null() {
                panic!("Failed to create DDict");
            }

            // Reference the dictionary in the decompression context
            let res = ZSTD_DCtx_refDDict(dctx, ddict);
            assert_eq!(ZSTD_isError(res), 0, "Failed to reference DDict");
            ddict
        } else {
            core::ptr::null_mut()
        };

        let mut size =
            ZSTD_getFrameContentSize(compressed.as_ptr() as *const c_void, compressed.len());

        if size == ZSTD_CONTENTSIZE_UNKNOWN as _ {
            size = 16_000; // use default size of 16kb
        }

        if size == ZSTD_CONTENTSIZE_ERROR as _ {
            panic!("ZSTD_CONTENTSIZE_ERROR")
        };

        let mut output_buf = vec![0u8; size as usize];

        let size = ZSTD_decompressDCtx(
            dctx,
            output_buf.as_mut_ptr() as *mut c_void,
            size as usize,
            compressed.as_ptr() as *const c_void,
            compressed.len(),
        );

        if ZSTD_isError(size) != 0 {
            let err = ZSTD_getErrorName(size);
            panic!(
                "ZSTD_decompressStream failed: {}",
                std::ffi::CStr::from_ptr(err).to_string_lossy()
            );
        }

        ZSTD_freeDCtx(dctx);
        ZSTD_freeDDict(ddict);

        output_buf.truncate(size);

        output_buf
    })
}

mod fastest_wasm_zlib {
    use super::*;

    const DECOMPRESSED: &[u8] = include_bytes!("../test-data/The fastest WASM zlib.md");

    #[track_caller]
    fn helper(compressed: &[u8]) {
        assert_eq!(DECOMPRESSED, decompress(compressed, None));
    }

    #[test]
    fn zstd_1() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-1.zst"
        ));
    }

    #[test]
    fn zstd_19() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-19.zst"
        ));
    }

    #[test]
    fn zstd_long27_19() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-long27-19.zst"
        ));
    }

    #[test]
    fn zstd_long_ultra_22() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-ultra-22.zst"
        ));
    }

    #[test]
    fn zstd_custom_dict() {
        const DICT: &[u8] = include_bytes!("../test-data/compression-corpus.zstd");
        const COMPRESSED: &[u8] =
            include_bytes!("../test-data/The fastest WASM zlib.md.zstd-custom-dict.zst");

        assert_eq!(DECOMPRESSED, decompress(COMPRESSED, Some(DICT)));
    }

    #[test]
    fn zstd_custom_dict_v07() {
        const DICT: &[u8] = include_bytes!("../test-data/compression-corpus-0.7.4.zstd");
        const COMPRESSED: &[u8] =
            include_bytes!("../test-data/The fastest WASM zlib.md.zstd-0.7.4-custom-dict.zst");

        assert_eq!(DECOMPRESSED, decompress(COMPRESSED, Some(DICT)));
    }

    #[test]
    fn zstd_v05_5() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-0.5.1-5.zst"
        ));
    }

    #[test]
    fn zstd_v06_10() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-0.6.1-10.zst"
        ));
    }

    #[test]
    fn zstd_v07_19() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-0.7.4-19.zst"
        ));
    }
}

#[track_caller]
fn decompress_overlapping(compressed: &[u8], dict: Option<&[u8]>) -> Vec<u8> {
    assert_eq_rs_c!({
        // Allocate and initialize a decompression context
        let dctx = ZSTD_createDCtx();
        if dctx.is_null() {
            panic!("Failed to create DCtx");
        }

        let ddict = if let Some(dict) = dict {
            // Initialize decompression with the dictionary
            let ddict = ZSTD_createDDict(dict.as_ptr() as *const c_void, dict.len());
            if ddict.is_null() {
                panic!("Failed to create DDict");
            }

            // Reference the dictionary in the decompression context
            let res = ZSTD_DCtx_refDDict(dctx, ddict);
            assert_eq!(ZSTD_isError(res), 0, "Failed to reference DDict");
            ddict
        } else {
            core::ptr::null_mut()
        };

        let mut size =
            ZSTD_getFrameContentSize(compressed.as_ptr() as *const c_void, compressed.len());

        if size == ZSTD_CONTENTSIZE_UNKNOWN as _ {
            size = 16_000; // use default size of 16kb
        }

        if size == ZSTD_CONTENTSIZE_ERROR as _ {
            panic!("ZSTD_CONTENTSIZE_ERROR")
        };

        // Allocate buffer for decompressed output
        let margin = ZSTD_decompressionMargin(compressed.as_ptr().cast(), compressed.len());
        assert_eq!(ZSTD_isError(margin), 0, "could not determine margin");

        size += margin as u64;
        size = Ord::max(size, compressed.len() as u64);
        let mut output_buf = vec![0u8; size as usize];

        output_buf[size as usize - compressed.len()..].copy_from_slice(compressed);

        let size = ZSTD_decompressDCtx(
            dctx,
            output_buf.as_mut_ptr() as *mut c_void,
            output_buf.len(),
            output_buf
                .as_mut_ptr()
                .add(size as usize)
                .sub(compressed.len())
                .cast(),
            compressed.len(),
        );

        if ZSTD_isError(size) != 0 {
            let err = ZSTD_getErrorName(size);
            panic!(
                "ZSTD_decompressStream failed: {}",
                std::ffi::CStr::from_ptr(err).to_string_lossy()
            );
        }

        ZSTD_freeDCtx(dctx);
        ZSTD_freeDDict(ddict);

        output_buf.truncate(size);

        output_buf
    })
}

mod fastest_wasm_zlib_overlapping {
    use super::*;

    const DECOMPRESSED: &[u8] = include_bytes!("../test-data/The fastest WASM zlib.md");

    #[track_caller]
    fn helper(compressed: &[u8]) {
        assert_eq!(DECOMPRESSED, decompress_overlapping(compressed, None));
    }

    #[test]
    fn zstd_1() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-1.zst"
        ));
    }

    #[test]
    fn zstd_19() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-19.zst"
        ));
    }

    #[test]
    fn zstd_long27_19() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-long27-19.zst"
        ));
    }

    #[test]
    fn zstd_long_ultra_22() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-ultra-22.zst"
        ));
    }
}

#[track_caller]
fn decompress_stream(compressed: &[u8], dict: Option<&[u8]>) -> Vec<u8> {
    assert_eq_rs_c!({
        // Allocate and initialize a decompression context
        let dctx = ZSTD_createDCtx();
        if dctx.is_null() {
            panic!("Failed to create DCtx");
        }

        let ddict = if let Some(dict) = dict {
            // Initialize decompression with the dictionary
            let ddict = ZSTD_createDDict(dict.as_ptr() as *const c_void, dict.len());
            if ddict.is_null() {
                panic!("Failed to create DDict");
            }

            // Reference the dictionary in the decompression context
            let res = ZSTD_DCtx_refDDict(dctx, ddict);
            assert_eq!(ZSTD_isError(res), 0, "Failed to reference DDict");
            ddict
        } else {
            core::ptr::null_mut()
        };

        // Prepare input/output buffers for streaming
        let mut input = ZSTD_inBuffer {
            src: compressed.as_ptr() as *const c_void,
            size: compressed.len(),
            pos: 0,
        };

        let mut size =
            ZSTD_getFrameContentSize(compressed.as_ptr() as *const c_void, compressed.len());

        if size == ZSTD_CONTENTSIZE_UNKNOWN as _ {
            size = 16_000; // use default size of 16kb
        }

        if size == ZSTD_CONTENTSIZE_ERROR as _ {
            panic!("ZSTD_CONTENTSIZE_ERROR")
        };

        let mut output_buf = vec![0u8; size as usize];
        let mut output = ZSTD_outBuffer {
            dst: output_buf.as_mut_ptr() as *mut c_void,
            size: output_buf.len(),
            pos: 0,
        };
        let mut size = 0; // recount size in case default size was used

        loop {
            let remaining = ZSTD_decompressStream(dctx, &mut output, &mut input);
            if ZSTD_isError(remaining) != 0 {
                let err = ZSTD_getErrorName(remaining);
                panic!(
                    "ZSTD_decompressStream failed: {}",
                    std::ffi::CStr::from_ptr(err).to_string_lossy()
                );
            }

            if output.pos > 0 {
                size += output.pos;
                // print!("{}", String::from_utf8_lossy(&output_buf[..output.pos]));
                output.pos = 0; // reset for next chunk
            }

            if remaining == 0 {
                break; // finished
            }
        }

        ZSTD_freeDCtx(dctx);
        ZSTD_freeDDict(ddict);

        output_buf.truncate(size);

        output_buf
    })
}

mod fastest_wasm_zlib_stream {
    use super::*;

    const DECOMPRESSED: &[u8] = include_bytes!("../test-data/The fastest WASM zlib.md");

    #[track_caller]
    fn helper(compressed: &[u8]) {
        assert_eq!(DECOMPRESSED, decompress_stream(compressed, None));
    }

    #[test]
    fn zstd_1() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-1.zst"
        ));
    }

    #[test]
    fn zstd_19() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-19.zst"
        ));
    }

    #[test]
    fn zstd_long27_19() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-long27-19.zst"
        ));
    }

    #[test]
    fn zstd_long_ultra_22() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-ultra-22.zst"
        ));
    }

    #[test]
    fn zstd_custom_dict() {
        const DICT: &[u8] = include_bytes!("../test-data/compression-corpus.zstd");
        const COMPRESSED: &[u8] =
            include_bytes!("../test-data/The fastest WASM zlib.md.zstd-custom-dict.zst");

        assert_eq!(DECOMPRESSED, decompress_stream(COMPRESSED, Some(DICT)));
    }

    #[test]
    fn zstd_custom_dict_v07() {
        const DICT: &[u8] = include_bytes!("../test-data/compression-corpus-0.7.4.zstd");
        const COMPRESSED: &[u8] =
            include_bytes!("../test-data/The fastest WASM zlib.md.zstd-0.7.4-custom-dict.zst");

        assert_eq!(DECOMPRESSED, decompress_stream(COMPRESSED, Some(DICT)));
    }

    #[test]
    fn zstd_v05_5() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-0.5.1-5.zst"
        ));
    }

    #[test]
    fn zstd_v06_10() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-0.6.1-10.zst"
        ));
    }

    #[test]
    fn zstd_v07_19() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-0.7.4-19.zst"
        ));
    }
}

#[track_caller]
fn decompress_stream_simple_args(compressed: &[u8], dict: Option<&[u8]>) -> Vec<u8> {
    assert_eq_rs_c!({
        // Allocate and initialize a decompression context
        let dctx = ZSTD_createDCtx();
        if dctx.is_null() {
            panic!("Failed to create DCtx");
        }

        let ddict = if let Some(dict) = dict {
            // Initialize decompression with the dictionary
            let ddict = ZSTD_createDDict(dict.as_ptr() as *const c_void, dict.len());
            if ddict.is_null() {
                panic!("Failed to create DDict");
            }

            // Reference the dictionary in the decompression context
            let res = ZSTD_DCtx_refDDict(dctx, ddict);
            assert_eq!(ZSTD_isError(res), 0, "Failed to reference DDict");
            ddict
        } else {
            core::ptr::null_mut()
        };

        // Prepare input/output buffers for streaming
        let src = compressed.as_ptr() as *const c_void;
        let src_size = compressed.len();
        let mut src_pos = 0;

        let mut size =
            ZSTD_getFrameContentSize(compressed.as_ptr() as *const c_void, compressed.len());

        if size == ZSTD_CONTENTSIZE_UNKNOWN as _ {
            size = 16_000; // use default size of 16kb
        }

        if size == ZSTD_CONTENTSIZE_ERROR as _ {
            panic!("ZSTD_CONTENTSIZE_ERROR")
        };

        let mut output_buf = vec![0u8; size as usize];
        let dst = output_buf.as_mut_ptr() as *mut c_void;
        let dst_capacity = output_buf.len();
        let mut dst_pos = 0;

        let mut size = 0; // recount size in case default size was used

        loop {
            let remaining = ZSTD_decompressStream_simpleArgs(
                dctx,
                dst,
                dst_capacity,
                &mut dst_pos,
                src,
                src_size,
                &mut src_pos,
            );
            if ZSTD_isError(remaining) != 0 {
                let err = ZSTD_getErrorName(remaining);
                panic!(
                    "ZSTD_decompressStream failed: {}",
                    std::ffi::CStr::from_ptr(err).to_string_lossy()
                );
            }

            if dst_pos > 0 {
                size += dst_pos;
                // print!("{}", String::from_utf8_lossy(&output_buf[..output.pos]));
                dst_pos = 0; // reset for next chunk
            }

            if remaining == 0 {
                break; // finished
            }
        }

        ZSTD_freeDCtx(dctx);
        ZSTD_freeDDict(ddict);

        output_buf.truncate(size);

        output_buf
    })
}

mod fastest_wasm_zlib_stream_simple_args {
    use super::*;

    const DECOMPRESSED: &[u8] = include_bytes!("../test-data/The fastest WASM zlib.md");

    #[track_caller]
    fn helper(compressed: &[u8]) {
        assert_eq!(
            DECOMPRESSED,
            decompress_stream_simple_args(compressed, None)
        );
    }

    #[test]
    fn zstd_1() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-1.zst"
        ));
    }

    #[test]
    fn zstd_19() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-19.zst"
        ));
    }

    #[test]
    fn zstd_long27_19() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-long27-19.zst"
        ));
    }

    #[test]
    fn zstd_long_ultra_22() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-ultra-22.zst"
        ));
    }

    #[test]
    fn zstd_custom_dict() {
        const DICT: &[u8] = include_bytes!("../test-data/compression-corpus.zstd");
        const COMPRESSED: &[u8] =
            include_bytes!("../test-data/The fastest WASM zlib.md.zstd-custom-dict.zst");

        assert_eq!(
            DECOMPRESSED,
            decompress_stream_simple_args(COMPRESSED, Some(DICT))
        );
    }

    #[test]
    fn zstd_custom_dict_v07() {
        const DICT: &[u8] = include_bytes!("../test-data/compression-corpus-0.7.4.zstd");
        const COMPRESSED: &[u8] =
            include_bytes!("../test-data/The fastest WASM zlib.md.zstd-0.7.4-custom-dict.zst");

        assert_eq!(
            DECOMPRESSED,
            decompress_stream_simple_args(COMPRESSED, Some(DICT))
        );
    }

    #[test]
    fn zstd_v05_5() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-0.5.1-5.zst"
        ));
    }

    #[test]
    fn zstd_v06_10() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-0.6.1-10.zst"
        ));
    }

    #[test]
    fn zstd_v07_19() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-0.7.4-19.zst"
        ));
    }
}

#[track_caller]
fn decompress_continue(compressed: &[u8], dict: Option<&[u8]>) -> Vec<u8> {
    assert_eq_rs_c!({
        let dctx = ZSTD_createDCtx();
        if dctx.is_null() {
            panic!("Failed to create DCtx");
        }

        let init_res = if let Some(dict) = dict {
            ZSTD_decompressBegin_usingDict(dctx, dict.as_ptr() as *const c_void, dict.len())
        } else {
            ZSTD_decompressBegin(dctx)
        };

        if ZSTD_isError(init_res) != 0 {
            let err = ZSTD_getErrorName(init_res);
            panic!(
                "Failed to begin decompression: {}",
                CStr::from_ptr(err).to_string_lossy()
            );
        }

        let size = ZSTD_getFrameContentSize(compressed.as_ptr() as *const c_void, compressed.len());

        if size == ZSTD_CONTENTSIZE_UNKNOWN as _ {
            panic!("ZSTD_CONTENTSIZE_UNKNOWN");
        }
        if size == ZSTD_CONTENTSIZE_ERROR as _ {
            panic!("ZSTD_CONTENTSIZE_ERROR");
        }

        let mut output_buf = vec![0u8; size as usize];
        let mut out_pos = 0;

        let mut in_pos = 0;
        while in_pos < compressed.len() {
            // how many bytes does the decoder expect next?
            let needed = ZSTD_nextSrcSizeToDecompress(dctx);

            if needed == 0 {
                break; // done
            }
            if in_pos + needed > compressed.len() {
                panic!("Truncated input, expected {} more bytes", needed);
            }

            let chunk = &compressed[in_pos..in_pos + needed];

            let decompressed = ZSTD_decompressContinue(
                dctx,
                output_buf[out_pos..].as_mut_ptr() as *mut c_void,
                (output_buf.len() - out_pos) as usize,
                chunk.as_ptr() as *const c_void,
                needed,
            );

            if ZSTD_isError(decompressed) != 0 {
                let err = ZSTD_getErrorName(decompressed);
                panic!(
                    "ZSTD_decompressContinue failed: {}",
                    CStr::from_ptr(err).to_string_lossy()
                );
            }

            out_pos += decompressed;
            in_pos += needed;
        }

        ZSTD_freeDCtx(dctx);

        output_buf.truncate(out_pos);
        output_buf
    })
}

mod fastest_wasm_zlib_continue {
    use super::*;

    const DECOMPRESSED: &[u8] = include_bytes!("../test-data/The fastest WASM zlib.md");

    #[track_caller]
    fn helper(compressed: &[u8]) {
        assert_eq!(DECOMPRESSED, decompress_continue(compressed, None));
    }

    #[test]
    fn zstd_1() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-1.zst"
        ));
    }

    #[test]
    fn zstd_19() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-19.zst"
        ));
    }

    #[test]
    fn zstd_long27_19() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-long27-19.zst"
        ));
    }

    #[test]
    fn zstd_long_ultra_22() {
        helper(include_bytes!(
            "../test-data/The fastest WASM zlib.md.zstd-ultra-22.zst"
        ));
    }

    #[test]
    fn zstd_custom_dict() {
        const DICT: &[u8] = include_bytes!("../test-data/compression-corpus.zstd");
        const COMPRESSED: &[u8] =
            include_bytes!("../test-data/The fastest WASM zlib.md.zstd-custom-dict.zst");

        assert_eq!(DECOMPRESSED, decompress_continue(COMPRESSED, Some(DICT)));
    }
}

#[test]
#[cfg_attr(miri, ignore = "slow")]
fn decompress_using_dict() {
    use std::ffi::c_void;

    let input_data = "The quick brown fox jumps high";

    let samples: [&str; 16] = [
        "The quick brown fox jumps over the lazy dog",
        "The quick brown fox jumps high",
        "The slow turtle crawls under the energetic cat",
        "Lorem ipsum dolor sit amet, consectetur adipiscing elit",
        "Pack my box with five dozen liquor jugs",
        "Bright vixens jump; dozy fowl quack",
        "Sphinx of black quartz, judge my vow",
        "How razorback-jumping frogs can level six piqued gymnasts",
        "Crazy Fredrick bought many very exquisite opal jewels",
        "Five quacking zephyrs jolt my wax bed",
        "Jackdaws love my big sphinx of quartz",
        "Two driven jocks help fax my big quiz",
        "The wizard quickly jinxed the gnomes before they vaporized",
        "Quick zephyrs blow, vexing daft Jim",
        "Heavy boxes perform quick waltzes and jigs",
        "Jovial harpooned sharks quizzed exotic men drinking water",
    ];

    assert_eq_rs_c!({
        let (compressed, dict_buffer) = unsafe {
            let mut sample_data = Vec::new();

            let mut sample_sizes = Vec::new();

            for &s in &samples {
                sample_data.extend_from_slice(s.as_bytes());

                sample_sizes.push(s.len());
            }

            let dict_capacity = 16 * 1024;

            let mut dict_buffer = vec![0u8; dict_capacity];

            let dict_size = ZDICT_trainFromBuffer(
                dict_buffer.as_mut_ptr() as *mut c_void,
                dict_buffer.len(),
                sample_data.as_ptr() as *const c_void,
                sample_sizes.as_ptr(),
                sample_sizes.len() as u32,
            );

            assert_eq!(
                ZDICT_isError(dict_size),
                0,
                "Dict training failed {:?}",
                CStr::from_ptr(ZDICT_getErrorName(dict_size)).to_str(),
            );

            dict_buffer.truncate(dict_size);

            println!("Dictionary size: {}", dict_size);

            let cctx = ZSTD_createCCtx();

            assert!(!cctx.is_null());

            let max_compressed_size = ZSTD_compressBound(input_data.len());

            let mut compressed = vec![0u8; max_compressed_size];

            let compressed_size = ZSTD_compress_usingDict(
                cctx,
                compressed.as_mut_ptr() as *mut c_void,
                compressed.len(),
                input_data.as_bytes().as_ptr() as *const c_void,
                input_data.len(),
                dict_buffer.as_ptr() as *const c_void,
                dict_buffer.len(),
                3, // compression level
            );

            assert_eq!(ZSTD_isError(compressed_size), 0, "Compression failed");

            compressed.truncate(compressed_size);

            println!("Compressed size: {}", compressed_size);

            ZSTD_freeCCtx(cctx);

            (compressed, dict_buffer)
        };

        unsafe {
            let dctx = ZSTD_createDCtx();

            assert!(!dctx.is_null());

            // Initialize decompression with the raw dictionary buffer

            let res = ZSTD_decompressBegin_usingDict(
                dctx,
                dict_buffer.as_ptr() as *const c_void,
                dict_buffer.len(),
            );

            assert_eq!(ZSTD_isError(res), 0, "Init decompression failed");

            let mut decompressed = vec![0u8; input_data.len()];

            let decompressed_size = ZSTD_decompress_usingDict(
                dctx,
                decompressed.as_mut_ptr() as *mut c_void,
                decompressed.len(),
                compressed.as_ptr() as *const c_void,
                compressed.len(),
                dict_buffer.as_ptr() as *const c_void,
                dict_buffer.len(),
            );

            assert_eq!(ZSTD_isError(decompressed_size), 0, "Decompression failed");

            ZSTD_freeDCtx(dctx);

            assert_eq!(input_data, String::from_utf8(decompressed).unwrap());
        }
    });
}

#[test]
fn test_find_decompressed_size() {
    let src = include_bytes!("../test-data/The fastest WASM zlib.md.zstd-1.zst");
    let v = assert_eq_rs_c!({ ZSTD_findDecompressedSize(src.as_ptr().cast(), src.len()) });
    assert_eq!(v, 5929);

    let src = include_bytes!("../test-data/The fastest WASM zlib.md.zstd-19.zst");
    let v = assert_eq_rs_c!({ ZSTD_findDecompressedSize(src.as_ptr().cast(), src.len()) });
    assert_eq!(v, 5929);

    let src = include_bytes!("../test-data/The fastest WASM zlib.md.zstd-custom-dict.zst");
    let v = assert_eq_rs_c!({ ZSTD_findDecompressedSize(src.as_ptr().cast(), src.len()) });
    assert_eq!(v, 5929);

    let src = &[0u8];
    let v = assert_eq_rs_c!({ ZSTD_findDecompressedSize(src.as_ptr().cast(), src.len()) });
    assert_eq!(v, u64::MAX - 1);

    let v = assert_eq_rs_c!({ ZSTD_findDecompressedSize(core::ptr::null(), 0) });
    assert_eq!(v, 0);
}

#[test]
#[cfg_attr(any(miri, bsan), ignore = "slow")]
fn test_decompress_stream_with_dict() {
    const DICT: &[u8] = include_bytes!("../test-data/decompress-stream-dict.dat");
    const INPUT: &[u8] = include_bytes!("../test-data/decompress-stream-input.dat");

    unsafe {
        use libzstd_rs_sys::*;

        let mut zd: Box<core::mem::MaybeUninit<ZSTD_DStream>> = Box::new_uninit();
        core::ptr::write_bytes(zd.as_mut_ptr(), 0u8, 1);
        let zd = zd.assume_init_mut();
        ZSTD_initDStream_usingDict(zd, DICT.as_ptr().cast(), DICT.len());

        let ret = ZSTD_DCtx_setParameter(
            zd,
            ZSTD_dParameter::ZSTD_d_windowLogMax as _,
            (ZSTD_WINDOWLOG_LIMIT_DEFAULT + 1) as _,
        );
        assert_eq!(ZSTD_isError(ret), 0);

        let mut buffer = vec![0; 10485760];

        let remaining = {
            let mut out_buf = ZSTD_outBuffer {
                dst: buffer.as_mut_ptr().cast(),
                size: buffer.len(),
                pos: 0,
            };

            let mut in_buf = ZSTD_inBuffer {
                src: INPUT.as_ptr().cast(),
                size: INPUT.len(),
                pos: 204808,
            };

            ZSTD_decompressStream(zd, &mut out_buf, &mut in_buf)
        };

        assert_eq!(remaining, 0);

        remaining
    };
}

#[test]
#[cfg_attr(any(miri, bsan), ignore = "slow")]
fn decompression_by_small_increment() {
    const DICT: &[u8] = include_bytes!("../test-data/decompress-stream-dict.dat");
    const INPUT: &[u8] = include_bytes!("../test-data/decompress-stream-input.dat");

    let mut buffer = vec![0; 10485760];
    let mut core_seed = 42;

    #[allow(non_snake_case)]
    fn FUZ_rand(_: &mut i32) -> usize {
        0xFFFF
    }

    unsafe {
        use libzstd_rs_sys::*;

        let zd = ZSTD_createDStream()
            .cast::<MaybeUninit<ZSTD_DStream>>()
            .as_mut()
            .unwrap();
        ZSTD_initDStream_usingDict(zd.as_mut_ptr(), DICT.as_ptr().cast(), DICT.len());

        let ret = ZSTD_DCtx_setParameter(
            zd.as_mut_ptr(),
            ZSTD_dParameter::ZSTD_d_windowLogMax as _,
            ZSTD_WINDOWLOG_LIMIT_DEFAULT + 1,
        );
        assert_eq!(ZSTD_isError(ret), 0);

        let mut r = 1;

        let mut out_buf = ZSTD_outBuffer {
            dst: buffer.as_mut_ptr().cast(),
            size: 10485760,
            pos: 0,
        };

        let mut in_buf = ZSTD_inBuffer {
            src: INPUT.as_ptr().cast(),
            size: 3464494,
            pos: 0,
        };

        while r != 0 {
            /* skippable frame */
            let in_size = (FUZ_rand(&mut core_seed) & 15) + 1;
            let out_size = (FUZ_rand(&mut core_seed) & 15) + 1;
            in_buf.size = in_buf.pos + in_size;
            out_buf.size = out_buf.pos + out_size;

            r = ZSTD_decompressStream(zd.as_mut_ptr(), &mut out_buf, &mut in_buf);
            if ZSTD_isError(r) != 0 {
                let err = ZSTD_getErrorName(r);
                panic!(
                    "ZSTD_decompressStream failed: {}",
                    std::ffi::CStr::from_ptr(err).to_string_lossy()
                );
            }
        }

        /* normal frame */
        ZSTD_initDStream_usingDict(zd.as_mut_ptr(), DICT.as_ptr().cast(), DICT.len());

        r = 1;
        while r != 0 {
            let in_size = FUZ_rand(&mut core_seed) & 15;
            // Avoid having both sizes at 0 => would trigger a no_forward_progress error.
            let out_size = (FUZ_rand(&mut core_seed) & 15) + ((in_size == 0) as usize);
            in_buf.size = in_buf.pos + in_size;
            out_buf.size = out_buf.pos + out_size;
            r = ZSTD_decompressStream(zd.as_mut_ptr(), &mut out_buf, &mut in_buf);
            assert_eq!(
                ZSTD_isError(r),
                0,
                "ZSTD_decompressStream failed: {}",
                std::ffi::CStr::from_ptr(ZSTD_getErrorName(r)).to_string_lossy()
            )
        }

        assert_eq!(in_buf.pos, INPUT.len());
    }
}

#[test]
#[cfg_attr(miri, ignore = "slow")]
fn test_multi_fragments_decompression() {
    const DICT: &[u8] = include_bytes!("../test-data/multi-fragments-dict.dat");
    const INPUT: &[u8] = include_bytes!("../test-data/multi-fragments-input.dat");

    let mut buffer = vec![0; 10485760];
    let dst_buffer_size = buffer.len();

    unsafe {
        use libzstd_rs_sys::*;

        let zd = ZSTD_createDStream();
        let ret = ZSTD_initDStream_usingDict(zd, DICT.as_ptr().cast(), DICT.len());
        assert_eq!(ZSTD_isError(ret), 0);

        let ret = ZSTD_DCtx_setParameter(
            zd,
            ZSTD_dParameter::ZSTD_d_windowLogMax as _,
            (zstd_sys::ZSTD_WINDOWLOG_LIMIT_DEFAULT + 1) as _,
        );
        assert_eq!(ZSTD_isError(ret), 0);

        let mut decompression_result = 1;

        let mut in_buf = ZSTD_inBuffer {
            src: INPUT.as_ptr().cast(),
            size: INPUT.len(),
            pos: 0,
        };

        let mut out_buf = ZSTD_outBuffer {
            dst: buffer.as_mut_ptr().cast(),
            size: buffer.len(),
            pos: 0,
        };

        let total_gen_size = 0;

        while decompression_result != 0 {
            let (read_csrc_size, random_dst_size) = (512, 512);
            let dst_buf_size = Ord::min(dst_buffer_size - total_gen_size, random_dst_size);

            in_buf.size = in_buf.pos + read_csrc_size;
            out_buf.size = out_buf.pos + dst_buf_size;

            decompression_result = ZSTD_decompressStream(zd, &mut out_buf, &mut in_buf);

            assert_eq!(
                ZSTD_isError(decompression_result),
                0,
                "ZSTD_decompressStream failed: {}",
                std::ffi::CStr::from_ptr(ZSTD_getErrorName(decompression_result)).to_string_lossy()
            );
        }
    }
}

mod is_frame {
    use super::*;
    use libzstd_rs_sys::lib::decompress::zstd_decompress::*;

    const MAGIC: [u8; 4] = u32::to_le_bytes(libzstd_rs_sys::ZSTD_MAGICNUMBER);
    const MAGIC_V1: [u8; 4] = u32::to_le_bytes(ZSTDv01_magicNumberLE);
    const MAGIC_V2: [u8; 4] = u32::to_le_bytes(ZSTDv02_MAGICNUMBER);
    const MAGIC_V3: [u8; 4] = u32::to_le_bytes(ZSTDv03_MAGICNUMBER);
    const MAGIC_V4: [u8; 4] = u32::to_le_bytes(ZSTDv04_MAGICNUMBER);
    const MAGIC_V5: [u8; 4] = u32::to_le_bytes(ZSTDv05_MAGICNUMBER);
    const MAGIC_V6: [u8; 4] = u32::to_le_bytes(ZSTDv06_MAGICNUMBER);
    const MAGIC_V7: [u8; 4] = u32::to_le_bytes(ZSTDv07_MAGICNUMBER);

    const SKIPABLE: [u8; 4] = u32::to_le_bytes(libzstd_rs_sys::ZSTD_MAGIC_SKIPPABLE_START);
    const SKIPABLE_MODIFIED_1: [u8; 4] =
        u32::to_le_bytes(libzstd_rs_sys::ZSTD_MAGIC_SKIPPABLE_START + 1);
    const SKIPABLE_MODIFIED_2: [u8; 4] =
        u32::to_le_bytes(libzstd_rs_sys::ZSTD_MAGIC_SKIPPABLE_START + 15);
    const SKIPABLE_MODIFIED_INCORRECT: [u8; 4] =
        u32::to_le_bytes(libzstd_rs_sys::ZSTD_MAGIC_SKIPPABLE_START + 16);

    const WRONG_MAGIC: [u8; 4] = u32::to_le_bytes(0xDEADBEEF);

    fn is_frame(buf: &[u8]) -> bool {
        assert_eq_rs_c!({ ZSTD_isFrame(buf.as_ptr().cast(), buf.len()) }) != 0
    }

    #[test]
    fn is_frame_happy_path() {
        assert!(is_frame(&MAGIC));
        assert!(is_frame(&MAGIC_V1));
        assert!(is_frame(&MAGIC_V2));
        assert!(is_frame(&MAGIC_V3));
        assert!(is_frame(&MAGIC_V4));
        assert!(is_frame(&MAGIC_V5));
        assert!(is_frame(&MAGIC_V6));
        assert!(is_frame(&MAGIC_V7));

        assert!(is_frame(&SKIPABLE));
        assert!(is_frame(&SKIPABLE_MODIFIED_1));
        assert!(is_frame(&SKIPABLE_MODIFIED_2));
    }

    #[test]
    fn is_frame_unhappy_path() {
        assert!(!is_frame(&WRONG_MAGIC));
        assert!(!is_frame(&SKIPABLE_MODIFIED_INCORRECT));

        // not enough bytes
        assert!(!is_frame(&[]));
        assert!(!is_frame(&[MAGIC[0], MAGIC[1], MAGIC[2]]));

        // null pointer
        assert_eq!(assert_eq_rs_c!({ ZSTD_isFrame(core::ptr::null(), 0) }), 0);
    }

    fn is_skippable_frame(buf: &[u8]) -> bool {
        assert_eq_rs_c!({ ZSTD_isSkippableFrame(buf.as_ptr().cast(), buf.len()) }) != 0
    }

    #[test]
    fn is_skippable_frame_happy_path() {
        assert!(is_skippable_frame(&SKIPABLE));
        assert!(is_skippable_frame(&SKIPABLE_MODIFIED_1));
        assert!(is_skippable_frame(&SKIPABLE_MODIFIED_2));
    }

    #[test]
    fn is_skippable_frame_unhappy_path() {
        assert!(!is_skippable_frame(&MAGIC));
        assert!(!is_skippable_frame(&WRONG_MAGIC));
        assert!(!is_skippable_frame(&SKIPABLE_MODIFIED_INCORRECT));

        // not enough bytes
        assert!(!is_skippable_frame(&[]));
        assert!(!is_skippable_frame(&[
            SKIPABLE[0],
            SKIPABLE[1],
            SKIPABLE[2]
        ]));

        // null pointer
        assert_eq!(
            assert_eq_rs_c!({ ZSTD_isSkippableFrame(core::ptr::null(), 0) }),
            0
        );
    }
}

mod ddict {
    use super::*;

    macro_rules! get_ddict_size {
        ($dict:expr) => {{
            let ddict = ZSTD_createDDict($dict.as_ptr() as *const c_void, $dict.len());
            assert!(!ddict.is_null(), "Failed to create DDict");

            let size = ZSTD_sizeof_DDict(ddict);

            ZSTD_freeDDict(ddict);

            size
        }};
    }

    #[test]
    fn test_sizeof_ddict() {
        const DICT: &[u8] = include_bytes!("../test-data/compression-corpus.zstd");
        assert_eq_rs_c!({ get_ddict_size!(DICT) });
    }

    #[test]
    fn test_sizeof_ddict_v07() {
        const DICT: &[u8] = include_bytes!("../test-data/compression-corpus-0.7.4.zstd");
        assert_eq_rs_c!({ get_ddict_size!(DICT) });
    }

    #[test]
    fn test_sizeof_null_ptr() {
        assert_eq!(assert_eq_rs_c!({ ZSTD_sizeof_DDict(core::ptr::null()) }), 0);
    }

    macro_rules! get_ddict_id {
        ($dict:expr) => {{
            let ddict = ZSTD_createDDict($dict.as_ptr() as *const c_void, $dict.len());
            assert!(!ddict.is_null(), "Failed to create DDict");

            let id = ZSTD_getDictID_fromDDict(ddict);

            ZSTD_freeDDict(ddict);

            id
        }};
    }

    #[test]
    fn get_dict_id() {
        const DICT: &[u8] = include_bytes!("../test-data/compression-corpus.zstd");
        assert_eq_rs_c!({ get_ddict_id!(DICT) });
    }

    #[test]
    fn get_dict_id_v07() {
        const DICT: &[u8] = include_bytes!("../test-data/compression-corpus-0.7.4.zstd");
        assert_eq_rs_c!({ get_ddict_id!(DICT) });
    }

    #[test]
    fn get_dict_id_null_ptr() {
        assert_eq!(
            assert_eq_rs_c!({ ZSTD_getDictID_fromDDict(core::ptr::null()) }),
            0
        );
    }

    /// Based on the "ZSTD_decompressDCtx() with multiple ddicts" test in `tests/fuzzer.c`
    #[test]
    #[cfg_attr(miri, ignore = "slow")]
    fn decompress_with_multiple_ddicts() {
        const DICT: &[u8] = include_bytes!("../test-data/test-dict.dat");
        const INPUT: &[u8] = include_bytes!("../test-data/The fastest WASM zlib.md");

        // Enough dicts to make the ddict hash set expand
        const NUM_DICTS: usize = if cfg!(any(miri, bsan)) { 20 } else { 128 };

        // Index of the dict used to compress each frame
        const FRAME_DICTS: [usize; 4] = [3, NUM_DICTS - 1, NUM_DICTS / 2, 17];

        assert_eq_rs_c!({
            let mut dict = DICT.to_vec();
            let mut ddicts = Vec::new();
            let mut cdicts = Vec::new();

            // Create a bunch of DDicts with random dict IDs
            for i in 0..=NUM_DICTS {
                let dict_id = (i as u32 + 1).wrapping_mul(0x9E37_79B1);
                dict[4..8].copy_from_slice(&dict_id.to_le_bytes());

                let ddict = ZSTD_createDDict(dict.as_ptr().cast(), dict.len());
                let cdict = ZSTD_createCDict(dict.as_ptr().cast(), dict.len(), 3);
                assert!(!ddict.is_null() && !cdict.is_null());
                assert_eq!(ZSTD_getDictID_fromDDict(ddict), dict_id);
                ddicts.push(ddict);
                cdicts.push(cdict);
            }

            let compress = |src: &[u8], dict_idx: usize| {
                let cctx = ZSTD_createCCtx();
                let mut frame = vec![0u8; ZSTD_compressBound(src.len())];
                let cdict = cdicts[dict_idx];
                let size = ZSTD_compress_usingCDict(
                    cctx,
                    frame.as_mut_ptr().cast(),
                    frame.len(),
                    src.as_ptr().cast(),
                    src.len(),
                    cdict,
                );
                assert_eq!(ZSTD_isError(size), 0);
                ZSTD_freeCCtx(cctx);
                frame.truncate(size);
                frame
            };

            // Compress each segment of the input using a different dict
            let segment_size = INPUT.len().div_ceil(FRAME_DICTS.len());
            let mut compressed = Vec::new();
            for (segment, &dict_idx) in INPUT.chunks(segment_size).zip(&FRAME_DICTS) {
                compressed.extend(compress(segment, dict_idx));
            }

            // We should succeed to decompression even though different dicts were used on different frames
            let dctx = ZSTD_createDCtx();
            assert!(!dctx.is_null());
            let param = ZSTD_dParameter::ZSTD_d_experimentalParam4; // ZSTD_d_refMultipleDDicts
            assert_eq!(ZSTD_isError(ZSTD_DCtx_setParameter(dctx, param, 1)), 0);
            for &ddict in &ddicts[..NUM_DICTS] {
                assert_eq!(ZSTD_isError(ZSTD_DCtx_refDDict(dctx, ddict)), 0);
            }

            let mut one_shot = vec![0u8; INPUT.len()];
            let size = ZSTD_decompressDCtx(
                dctx,
                one_shot.as_mut_ptr().cast(),
                one_shot.len(),
                compressed.as_ptr().cast(),
                compressed.len(),
            );
            assert_eq!(ZSTD_isError(size), 0);
            assert_eq!(&one_shot[..size], INPUT);

            // Streaming decompression should also work
            let mut streaming = vec![0u8; INPUT.len()];
            let mut in_buf = ZSTD_inBuffer {
                src: compressed.as_ptr().cast(),
                size: compressed.len(),
                pos: 0,
            };
            let mut out_buf = ZSTD_outBuffer {
                dst: streaming.as_mut_ptr().cast(),
                size: streaming.len(),
                pos: 0,
            };
            while in_buf.pos < in_buf.size {
                let ret = ZSTD_decompressStream(dctx, &mut out_buf, &mut in_buf);
                assert_eq!(ZSTD_isError(ret), 0);
            }
            assert_eq!(&streaming[..out_buf.pos], INPUT);

            ZSTD_freeDCtx(dctx);
            for (ddict, cdict) in ddicts.into_iter().zip(cdicts) {
                ZSTD_freeDDict(ddict);
                ZSTD_freeCDict(cdict);
            }
        });
    }
}

// These frames exercise retained history pointers after the output buffer wraps.
mod output_history {
    use libzstd_rs_sys::lib::decompress::zstd_decompress::{
        ZSTDv05_MAGICNUMBER, ZSTDv06_MAGICNUMBER, ZSTDv07_MAGICNUMBER,
    };
    use libzstd_rs_sys::*;

    fn check(frame: &[u8], expected_len: usize) {
        unsafe {
            let ctx = ZSTD_createDCtx();
            assert!(!ctx.is_null());
            let mut decoded = vec![0u8; expected_len];
            let mut input = ZSTD_inBuffer {
                src: frame.as_ptr().cast(),
                size: frame.len(),
                pos: 0,
            };
            let mut output = ZSTD_outBuffer {
                dst: decoded.as_mut_ptr().cast(),
                size: decoded.len(),
                pos: 0,
            };
            loop {
                let previous = (input.pos, output.pos);
                let result = ZSTD_decompressStream(ctx, &mut output, &mut input);
                assert_eq!(ZSTD_isError(result), 0);
                if result == 0 {
                    break;
                }
                assert_ne!(
                    (input.pos, output.pos),
                    previous,
                    "decoder made no progress"
                );
            }
            ZSTD_freeDCtx(ctx);
            assert_eq!(input.pos, frame.len());
            assert_eq!(output.pos, expected_len);
            assert_eq!(decoded, vec![b'x'; expected_len]);
        }
    }

    #[test]
    fn current() {
        check(
            &[
                ZSTD_MAGICNUMBER.to_le_bytes().as_slice(),
                &[
                    0, 0, // frame header, unknown content size, 1 KiB window
                    0x02, 0x20, 0, b'x', // RLE block, 1024 bytes
                    0x02, 0x20, 0, b'x', // RLE block, 1024 more bytes
                    // The buffer wraps after output exceeds window + block size + 64 bytes.
                    0x0a, 0x02, 0, b'x', // RLE block, 65 more bytes
                    0x3d, 0, 0, // Last compressed block, 7 bytes
                    0, // No literals
                    1, 0x54, 0, 2, 0, 4, // One match: offset 1, length 3
                ],
            ]
            .concat(),
            2116,
        );
    }

    #[test]
    fn v05() {
        check(
            &[
                ZSTDv05_MAGICNUMBER.to_le_bytes().as_slice(),
                &[
                    0, // frame header, 2 KiB window
                    0, 0, 3, 0xc9, b'x', 0, // 9 RLE literals to trigger output buffer wrap
                    0, 0, 9, 0x80, 1, 0x54, 0, 0, 0, 0, 0, 1, // match: offset 1, length 4
                    0x40, 0, 3, b'x', b'x', b'x', // raw block
                    0xc0, 0, 0, // end of frame
                ],
            ]
            .concat(),
            16,
        );
    }

    #[test]
    fn v06() {
        check(
            &[
                ZSTDv06_MAGICNUMBER.to_le_bytes().as_slice(),
                &[
                    0, // frame header, 4 KiB window
                    0, 0, 5, 0xf0, 0x10, 0, b'x', 0, // 4096 RLE literals
                    0, 0, 3, 0xd1, b'x', 0, // 17 more literals trigger output-buffer wrap
                    0, 0, 9, 0x80, 1, 0x54, 0, 0, 0, 0, 0, 1, // match: offset 1, length 3
                    0x40, 0, 3, b'x', b'x', b'x', // raw block
                    0xc0, 0, 0, // end of frame
                ],
            ]
            .concat(),
            4119,
        );
    }

    #[test]
    fn v07() {
        check(
            &[
                ZSTDv07_MAGICNUMBER.to_le_bytes().as_slice(),
                &[
                    0, 0, // frame header, 1 KiB window
                    0, 0, 4, 0xe4, 0, b'x', 0, // 1024 RLE literals
                    0, 0, 3, 0xd1, b'x', 0, // 17 more literals trigger output-buffer wrap
                    0, 0, 9, 0x80, 1, 0x54, 0, 2, 0, 0, 0, 4, // match: offset 1, length 3
                    0x40, 0, 3, b'x', b'x', b'x', // raw block
                    0xc0, 0, 0, // end of frame
                ],
            ]
            .concat(),
            1047,
        );
    }
}

mod window_growth {
    use libzstd_rs_sys::*;

    // Text-like data with matches at all distances up to its length.
    fn data(len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(len + 64);
        let mut x = 0x2545_f491_u32;
        // Miri and BorrowSanitizer are too slow for much more than repeats of a short text.
        let unique = if cfg!(any(miri, bsan)) {
            len.min(2000)
        } else {
            len
        };
        while out.len() < unique {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            let n = 4 + (x >> 27) as usize;
            if x & 3 != 0 && out.len() > 64 {
                let start = (x >> 2) as usize % (out.len() - 40);
                out.extend_from_within(start..start + n);
            } else {
                out.extend((0..n).map(|i| b'a' + (x >> (i % 24)) as u8 % 26));
            }
        }
        while out.len() < len {
            out.extend_from_within(..out.len().min(len - out.len()));
        }
        out.truncate(len);
        out
    }

    fn compress(src: &[u8], window_log: i32, dict: &[u8], known_size: bool) -> Vec<u8> {
        unsafe {
            let cctx = ZSTD_createCCtx();
            let set = |p, v| assert_eq!(ZSTD_isError(ZSTD_CCtx_setParameter(cctx, p, v)), 0);
            set(ZSTD_cParameter::ZSTD_c_compressionLevel, 1);
            set(ZSTD_cParameter::ZSTD_c_windowLog, window_log);
            set(ZSTD_cParameter::ZSTD_c_checksumFlag, 1);
            set(ZSTD_cParameter::ZSTD_c_contentSizeFlag, known_size as i32);
            ZSTD_CCtx_loadDictionary(cctx, dict.as_ptr().cast(), dict.len());
            let mut dst = vec![0u8; ZSTD_compressBound(src.len())];
            let size = ZSTD_compress2(
                cctx,
                dst.as_mut_ptr().cast(),
                dst.len(),
                src.as_ptr().cast(),
                src.len(),
            );
            assert_eq!(ZSTD_isError(size), 0);
            ZSTD_freeCCtx(cctx);
            dst.truncate(size);
            dst
        }
    }

    unsafe fn decompress(
        dctx: *mut ZSTD_DCtx,
        src: &[u8],
        in_chunk: usize,
        out_chunk: usize,
    ) -> Vec<u8> {
        let mut result = Vec::new();
        let mut buf = vec![0u8; out_chunk];
        let mut last = 1;
        for chunk in src.chunks(in_chunk) {
            let mut input = ZSTD_inBuffer {
                src: chunk.as_ptr().cast(),
                size: chunk.len(),
                pos: 0,
            };
            loop {
                let mut output = ZSTD_outBuffer {
                    dst: buf.as_mut_ptr().cast(),
                    size: buf.len(),
                    pos: 0,
                };
                last = ZSTD_decompressStream(dctx, &mut output, &mut input);
                assert_eq!(ZSTD_isError(last), 0);
                result.extend_from_slice(&buf[..output.pos]);
                if input.pos == input.size && (last == 0 || output.pos < output.size) {
                    break;
                }
            }
        }
        assert_eq!(last, 0, "frame should be complete");
        result
    }

    const KB: usize = 1024;

    #[test]
    fn sizes_and_windows() {
        let sizes: &[usize] = if cfg!(any(miri, bsan)) {
            &[260 * KB]
        } else {
            &[0, 1, 128 * KB + 1, 256 * KB, 256 * KB + 1, 1300 * KB]
        };
        let windows: &[i32] = if cfg!(any(miri, bsan)) {
            &[18]
        } else {
            &[10, 17, 18, 19, 22]
        };
        let chunks: &[(usize, usize)] = if cfg!(any(miri, bsan)) {
            &[(16 * KB, 128 * KB)]
        } else {
            &[(16 * KB, 128 * KB), (usize::MAX, 64 * KB), (1399, 5000)]
        };
        for &size in sizes {
            let src = data(size);
            for &window_log in windows {
                for known_size in [false, true] {
                    if cfg!(any(miri, bsan)) && known_size {
                        continue;
                    }
                    let compressed = compress(&src, window_log, &[], known_size);
                    unsafe {
                        // The same stream again, so that it starts with the buffers it grew to.
                        let dctx = ZSTD_createDCtx();
                        for &(in_chunk, out_chunk) in chunks {
                            let result = decompress(dctx, &compressed, in_chunk, out_chunk);
                            assert!(
                                result == src,
                                "size {size} window {window_log} known {known_size} {in_chunk}"
                            );
                        }
                        ZSTD_freeDCtx(dctx);
                    }
                }
            }
        }
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "`ZSTD_execSequence` offsets a pointer past the end of the dictionary"
    )]
    fn dictionary_matches_across_growth() {
        let all = data(if cfg!(any(miri, bsan)) {
            230 * KB
        } else {
            900 * KB
        });
        let (dict, src) = all.split_at(60 * KB);
        let windows: &[i32] = if cfg!(any(miri, bsan)) {
            &[18]
        } else {
            &[18, 20, 21]
        };
        for &window_log in windows {
            let compressed = compress(src, window_log, dict, false);
            for by_ref in [false, true] {
                unsafe {
                    let dctx = ZSTD_createDCtx();
                    let r = if by_ref {
                        ZSTD_DCtx_refPrefix(dctx, dict.as_ptr().cast(), dict.len())
                    } else {
                        ZSTD_DCtx_loadDictionary(dctx, dict.as_ptr().cast(), dict.len())
                    };
                    assert_eq!(ZSTD_isError(r), 0);
                    assert!(decompress(dctx, &compressed, 16 * KB, 128 * KB) == src);
                    ZSTD_freeDCtx(dctx);
                }
            }
        }
    }

    #[test]
    fn small_frames_stay_small() {
        let src = data(100 * KB);
        let compressed = compress(&src, 21, &[], false);
        unsafe {
            let dctx = ZSTD_createDCtx();
            let empty = ZSTD_sizeof_DCtx(dctx);
            assert!(decompress(dctx, &compressed, 16 * KB, 128 * KB) == src);
            assert!(ZSTD_sizeof_DCtx(dctx) - empty <= 384 * KB);
            ZSTD_freeDCtx(dctx);
        }
    }
}
