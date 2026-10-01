// Streaming zipformer ASR on the MindSpore NDK C API (protocol and
// DSP mirror the Kotlin P10 implementation; see asr_fbank.rs header).
// All tensors use the STABLE-buffer pattern: SetData once at init,
// mutate in place afterwards.

use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::Ordering;

use super::*;
use super::hilog_diag;
use super::asr_fbank::KaldiFbank;

const ZF_CHUNK_FRAMES: usize = 45;
const ZF_CHUNK_SHIFT: usize = 32;
const ZF_BINS: usize = 80;

pub struct AsrState {
    enc: *mut c_void,
    dec: *mut c_void,
    join: *mut c_void,
    enc_in: Vec<*mut c_void>,
    dec_in: Vec<*mut c_void>,
    join_in: Vec<*mut c_void>,
    // stable buffers
    x_buf: Vec<u8>,           // [1,45,80] f32
    lens_buf: Vec<u8>,        // [1] int
    lens_is64: bool,
    state_bufs: Vec<Vec<u8>>, // cached-state inputs (by position)
    state_is64: Vec<bool>,
    dec_y_buf: Vec<u8>,       // [1,2] int
    dec_y_is64: bool,
    join_e_buf: Vec<u8>,      // [1,D] f32
    join_d_buf: Vec<u8>,      // [1,D] f32
    // carried state values (from new_* outputs, positional)
    states: Vec<Vec<f32>>,
    tokens: Vec<i64>,         // seeded [-1, 0]
    vocab: Vec<String>,
    fbank: KaldiFbank,
    emitted: Vec<u32>,
    processed: usize,         // frames already fed (32k)
}

unsafe impl Send for AsrState {}

pub static ASR: Mutex<Option<AsrState>> = Mutex::new(None);

pub fn asr_init(dir: &str, threads: i32) -> Result<(), String> {
    let mut guard = ASR.lock().unwrap();
    if guard.is_some() {
        return Ok(());
    }
    unsafe {
        let mkctx = || {
            let c = OH_AI_ContextCreate();
            OH_AI_ContextSetThreadNum(c, threads);
            OH_AI_ContextSetThreadAffinityMode(c, 0);
            let d = OH_AI_DeviceInfoCreate(0);
            OH_AI_ContextAddDeviceInfo(c, d);
            c
        };
        let build = |path: String| -> Result<*mut c_void, String> {
            let m = OH_AI_ModelCreate();
            let mut p = path.into_bytes();
            p.push(0);
            // MSL caps live contexts: every context ever created here
            // stayed alive and poisoned later builds (the decoder built
            // fine standalone but failed after 6+ leaked contexts).
            // One context per attempt, destroyed after use.
            for _ in 0..3 {
                let ctx = mkctx();
                let rc = OH_AI_ModelBuildFromFile(m, p.as_ptr(), 0, ctx);
                let mut cp = ctx;
                OH_AI_ContextDestroy(&mut cp);
                if rc == 0 {
                    return Ok(m);
                }
            }
            Err(format!("build failed {:#?}", String::from_utf8_lossy(&p))
                .trim_end_matches('\0').to_string())
        };
        // Diagnostic battery kept BEHIND the real init (context budget):
        // prefix sub-graphs of the zf decoder all build rc=0.
        // ORDER SWAP (diagnosis): the decoder failed when built AFTER
        // the 262MB encoder; build the small models FIRST.
        hilog_diag("asr: building DECODER first...");
        let dec = build(format!("{dir}/zf_decoder.ms"))?;
        hilog_diag("asr: decoder built, building joiner...");
        let join = build(format!("{dir}/zf_joiner.ms"))?;
        hilog_diag("asr: joiner built, building encoder...");
        let enc = build(format!("{dir}/zf_encoder.ms"))?;


        let get_in = |m: *mut c_void| -> Vec<*mut c_void> {
            let a = OH_AI_ModelGetInputs(m);
            (0..a.handle_num).map(|i| *a.handle_list.add(i)).collect()
        };
        let enc_in = get_in(enc);
        let dec_in = get_in(dec);
        let join_in = get_in(join);

        // MSL reports dataSize 0 pre-resize for these tensors; an
        // explicit ModelResize with the declared shapes materializes
        // them (predict failed without it).
        {
            let n = enc_in.len();
            let mut infos = Vec::with_capacity(n);
            for t in &enc_in {
                let mut cnt: usize = 0;
                let p = OH_AI_TensorGetShape(*t, &mut cnt);
                let mut si = AiShapeInfo { shape_num: cnt.min(32), shape: [0i64; 32] };
                if !p.is_null() {
                    for k in 0..si.shape_num {
                        // dynamic dims read as -1: clamp to the working
                        // batch (resize rejected -1 with PARAM_INVALID)
                        si.shape[k] = (*p.add(k)).max(1);
                    }
                }
                infos.push(si);
            }
            let arr = AiTensorArray {
                handle_num: n,
                handle_list: enc_in.as_ptr() as *mut *mut c_void,
            };
            let rc = OH_AI_ModelResize(enc, arr, infos.as_mut_ptr(), n);
            hilog_diag(&format!("asr: enc resize rc={rc}"));
            // dec + joiner are dynamic too ([N,2], [N,512]): same
            // clamped resize or predict blocks forever at 0% CPU.
            for (label, model, ins) in [("dec", dec, &dec_in), ("join", join, &join_in)] {
                let mut infos2 = Vec::with_capacity(ins.len());
                for t in ins {
                    let mut cnt: usize = 0;
                    let p = OH_AI_TensorGetShape(*t, &mut cnt);
                    let mut si = AiShapeInfo { shape_num: cnt.min(32), shape: [0i64; 32] };
                    if !p.is_null() {
                        for k in 0..si.shape_num {
                            si.shape[k] = (*p.add(k)).max(1);
                        }
                    }
                    infos2.push(si);
                }
                let arr2 = AiTensorArray {
                    handle_num: ins.len(),
                    handle_list: ins.as_ptr() as *mut *mut c_void,
                };
                let rc2 = OH_AI_ModelResize(model, arr2, infos2.as_mut_ptr(), ins.len());
                hilog_diag(&format!("asr: {label} resize rc={rc2}"));
            }
        }
        hilog_diag("asr: encoder built, classifying inputs...");

        // classify encoder inputs: x = f32 45*80*4 bytes; lens = tiny int;
        // states = the rest (float caches)
        let size = |t: *mut c_void| OH_AI_TensorGetDataSize(t);
        let elem = |t: *mut c_void| OH_AI_TensorGetElementNum(t).max(1) as usize;
        let dtype = |t: *mut c_void| OH_AI_TensorGetDataType(t);
        // Dynamic-shape inputs report dataSize/elementNum = 0 before
        // the first SetData, so classify by dtype+order: x = FIRST
        // float32 input (the onnx input order [x, processed_lens,
        // cached_*] is preserved), lens = the only int scalar.
        let x_t = *enc_in.iter().find(|t| dtype(**t) == 43)
            .ok_or("x input not found")?;
        let lens_t = *enc_in.iter().find(|t| dtype(**t) >= 34 && dtype(**t) <= 40 && elem(**t) == 1)
            .ok_or("lens input not found")?;
        let state_ts: Vec<*mut c_void> = enc_in.iter()
            .copied()
            .filter(|t| *t != x_t && *t != lens_t)
            .collect();
        // Buffer sizes from the tensor SHAPE (dataSize is unreliable
        // pre-SetData): all zf cached states are float32 with static
        // dims like [128,1,128] — product * 4 bytes.
        let shape_bytes = |t: *mut c_void| -> usize {
            unsafe {
                let mut n: usize = 0;
                let p = OH_AI_TensorGetShape(t, &mut n);
                if p.is_null() || n == 0 {
                    return 0;
                }
                let dims = std::slice::from_raw_parts(p, n);
                dims.iter().map(|d| (*d).max(1) as usize).product::<usize>() * 4
            }
        };
        let mut state_bufs = Vec::new();
        let mut state_is64 = Vec::new();
        for (si, t) in state_ts.iter().enumerate() {
            let sz = shape_bytes(*t);
            hilog_diag(&format!("asr: state {si} bytes={sz}"));
            if sz == 0 {
                return Err("state shape unreadable".into());
            }
            let b = vec![0u8; sz];
            OH_AI_TensorSetData(*t, b.as_ptr() as *mut c_void);
            state_bufs.push(b);
            state_is64.push(false);
        }
        // Dynamic tensors report dataSize 0 — allocate the KNOWN
        // working shapes ourselves: x = [1,45,80] f32, lens = [1].
        let x_bytes = ZF_CHUNK_FRAMES * ZF_BINS * 4;
        let x_buf = vec![0u8; x_bytes];
        OH_AI_TensorSetData(x_t, x_buf.as_ptr() as *mut c_void);
        // int64 inputs may be LOWERED to int32 by the converter (the
        // NMT models were): derive elem width from the post-resize
        // tensor, not the onnx declaration.
        let elem_bits = |t: *mut c_void| size(t) / elem(t).max(1);
        let lens_is64 = elem_bits(lens_t) != 4;
        let lens_bytes = if lens_is64 { 8 } else { 4 };
        let lens_buf = vec![0u8; lens_bytes];
        OH_AI_TensorSetData(lens_t, lens_buf.as_ptr() as *mut c_void);

        // decoder y input ([1,2] int) — the only dec input; dynamic →
        // width from the tensor (an int32 y fed int64 bytes reads as
        // [token, 0] — the token-duplication bug).
        let y_t = dec_in[0];
        let dec_y_is64 = elem_bits(y_t) != 4;
        let dec_y_bytes = if dec_y_is64 { 16 } else { 8 };
        let dec_y_buf = vec![0u8; dec_y_bytes];
        hilog_diag(&format!("asr: lens_is64={lens_is64} y_is64={dec_y_is64}"));
        OH_AI_TensorSetData(y_t, dec_y_buf.as_ptr() as *mut c_void);

        // joiner inputs: two f32 [1,D]; first = encoder_out (match onnx order)
        let join_e_buf = vec![0u8; size(join_in[0])];
        OH_AI_TensorSetData(join_in[0], join_e_buf.as_ptr() as *mut c_void);
        let join_d_buf = vec![0u8; size(join_in[1])];
        OH_AI_TensorSetData(join_in[1], join_d_buf.as_ptr() as *mut c_void);

        let tokens_text = std::fs::read_to_string(format!("{dir}/tokens.txt"))
            .map_err(|e| format!("tokens: {e}"))?;
        let vocab: Vec<String> = tokens_text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.split(' ').next().unwrap_or("").to_string())
            .collect();

        let states = vec![Vec::new(); state_ts.len()];
        *guard = Some(AsrState {
            enc, dec, join, enc_in, dec_in, join_in,
            x_buf, lens_buf, lens_is64,
            state_bufs, state_is64,
            dec_y_buf, dec_y_is64,
            join_e_buf, join_d_buf,
            states,
            tokens: vec![-1, 0],
            vocab,
            fbank: KaldiFbank::new(),
            emitted: Vec::new(),
            processed: 0,
        });
        Ok(())
    }
}

unsafe fn run_predict(m: *mut c_void, ins: &[*mut c_void]) -> Result<Vec<Vec<f32>>, String> {
    let mut outs = OH_AI_ModelGetOutputs(m);
    let arr = AiTensorArray {
        handle_num: ins.len(),
        handle_list: ins.as_ptr() as *mut *mut c_void,
    };
    if OH_AI_ModelPredict(m, arr, &mut outs, std::ptr::null(), std::ptr::null()) != 0 {
        return Err("predict failed".into());
    }
    // Re-fetch AFTER predict: dynamic outputs (encoder_out [N,T,512])
    // only materialize post-run; the pre-run array reports 0 elements.
    outs = OH_AI_ModelGetOutputs(m);
    let mut result = Vec::new();
    for i in 0..outs.handle_num {
        let t = *outs.handle_list.add(i);
        let n = OH_AI_TensorGetElementNum(t).max(0) as usize;
        let dt = OH_AI_TensorGetDataType(t);
        if dt == 43 {
            let p = OH_AI_TensorGetData(t) as *const f32;
            result.push(std::slice::from_raw_parts(p, n).to_vec());
        } else {
            result.push(Vec::new());
        }
    }
    Ok(result)
}

/// Feed PCM16 (16 kHz mono); runs windows as they become ready and
/// appends emitted tokens. Returns count of new tokens.
pub fn asr_feed_pcm16(samples: &[i16]) -> Result<usize, String> {
    let mut guard = ASR.lock().unwrap();
    let Some(st) = guard.as_mut() else {
        return Err("asr not initialized".into());
    };
    st.fbank.accept_pcm16(samples);
    unsafe {
        let mut new_tokens = 0usize;
        loop {
            let need = st.processed + ZF_CHUNK_FRAMES;
            if st.fbank.num_frames_ready() < need {
                break;
            }
            // window [processed, processed+45)
            for t in 0..ZF_CHUNK_FRAMES {
                let f = st.fbank.frame(st.processed + t);
                let off = t * ZF_BINS * 4;
                for (i, v) in f.iter().enumerate() {
                    st.x_buf[off + i * 4..off + i * 4 + 4].copy_from_slice(&v.to_le_bytes());
                }
            }
            // processed_lens
            let pl = st.processed as u64;
            if st.lens_is64 {
                st.lens_buf.copy_from_slice(&pl.to_le_bytes());
            } else {
                st.lens_buf.copy_from_slice(&(pl as u32).to_le_bytes());
            }
            // state values (first chunk: zeros — buffers already zeroed)
            for (si, buf) in st.state_bufs.iter_mut().enumerate() {
                if let Some(vals) = st.states.get(si) {
                    if !vals.is_empty() {
                        if st.state_is64[si] {
                            // states are float32 in this model family
                        }
                        for (i, v) in vals.iter().enumerate() {
                            buf[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
                        }
                    }
                }
            }
            hilog_diag(&format!("asr: window {} predicting (processed={})", st.processed / ZF_CHUNK_SHIFT, st.processed));
            let outs = run_predict(st.enc, &st.enc_in)?;
            hilog_diag("asr: window predict done");
            // Output order matches the onnx: [0] = encoder_out
            // ([1, NEW_FRAMES, 512] — the encoder emits ONLY the new
            // decode-able frames per window, ~8 for a 32-frame shift),
            // then new_* states in input order.
            {
                let sizes: Vec<usize> = outs.iter().map(|o| o.len()).collect();
                hilog_diag(&format!("asr: out sizes {:?}", &sizes[..6.min(sizes.len())]));
            }
            if outs.is_empty() || outs[0].is_empty() {
                return Err("enc no outputs".into());
            }
            let enc_out = outs[0].clone();
            for (i, o) in outs.iter().skip(1).enumerate() {
                if i < st.states.len() {
                    st.states[i] = o.clone();
                }
            }
            // frames emitted by THIS window: [processed+13, processed+45)
            // (first 13 frames were covered by the previous window)
            let dims = 512usize;
            let frames = enc_out.len() / dims;
            hilog_diag(&format!("asr: window frames={frames}"));
            for fi in 0..frames {
                let frame: Vec<f32> =
                    enc_out[fi * dims..(fi + 1) * dims].to_vec();
                if decode_frame(st, &frame)? {
                    new_tokens += 1;
                }
            }
            st.processed += ZF_CHUNK_SHIFT;
        }
        Ok(new_tokens)
    }
}

/// One joiner evaluation; true if a token was emitted.
unsafe fn decode_frame(st: &mut AsrState, enc_frame: &[f32]) -> Result<bool, String> {
    // decoder: y = last 2 tokens
    let y = [st.tokens[st.tokens.len() - 2], st.tokens[st.tokens.len() - 1]];
    if st.dec_y_is64 {
        for i in 0..2 {
            st.dec_y_buf[i * 8..i * 8 + 8].copy_from_slice(&y[i].to_le_bytes());
        }
    } else {
        for i in 0..2 {
            st.dec_y_buf[i * 4..i * 4 + 4].copy_from_slice(&(y[i] as i32).to_le_bytes());
        }
    }
    let douts = run_predict(st.dec, &st.dec_in)?;
    let dec_out = douts.first().cloned().unwrap_or_default();
    if dec_out.is_empty() {
        return Err("dec no output".into());
    }
    for (i, v) in enc_frame.iter().enumerate() {
        st.join_e_buf[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    for (i, v) in dec_out.iter().enumerate() {
        st.join_d_buf[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    let louts = run_predict(st.join, &st.join_in)?;
    let logits = louts.first().cloned().unwrap_or_default();
    if logits.is_empty() {
        return Err("joiner no output".into());
    }
    let mut best = 0usize;
    for (i, v) in logits.iter().enumerate() {
        if *v > logits[best] {
            best = i;
        }
    }
    if best != 0 && best != 2 {
        st.emitted.push(best as u32);
        st.tokens.push(best as i64);
        return Ok(true);
    }
    Ok(false)
}

pub fn asr_transcript() -> String {
    let guard = ASR.lock().unwrap();
    let Some(st) = guard.as_ref() else {
        return String::new();
    };
    let mut s = String::new();
    for t in &st.emitted {
        let i = *t as usize;
        if i < st.vocab.len() {
            s.push_str(&st.vocab[i]);
        }
    }
    s.replace('\u{2581}', " ").trim().to_string()
}

pub fn asr_reset() {
    let mut guard = ASR.lock().unwrap();
    if let Some(st) = guard.as_mut() {
        st.fbank.reset();
        st.tokens = vec![-1, 0];
        st.emitted.clear();
        st.states.clear();
        st.states.resize(st.state_bufs.len(), Vec::new());
        for b in st.state_bufs.iter_mut() {
            b.fill(0);
        }
        st.processed = 0;
    }
}
