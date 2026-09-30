//! Host reference values for HOS-CORE-01 (tokenizer parity between
//! the OHOS NAPI build and desktop): prints spmInfo + encode ids +
//! decode round-trip for the fixture sentence using the SAME model
//! file and SAME spm crate the device run uses.
//!
//! Run: cargo test -p ambient-napi-ohos -- --nocapture hos_core_reference

#[test]
fn hos_core_reference() {
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../apps/harmony/entry/src/main/resources/rawfile/models/source.spm"
    ))
    .expect("source.spm rawfile");
    let model = spm::UnigramModel::load(&bytes).expect("parse");
    println!(
        "SPM_INFO {}",
        serde_json::json!({
            "vocabSize": model.vocab_size(),
            "unkId": model.unk_id(),
            "eosId": model.eos_id(),
        })
    );
    let fixture = "The compiler emits warnings for unused variables.";
    let ids = model.encode(fixture, true);
    println!("SPM_ENCODE {:?}", ids);
    let round = model.decode(&ids).expect("decode");
    println!("SPM_DECODE {}", round);
    let pieces: Vec<String> = ids
        .iter()
        .filter_map(|&i| model.piece(i).ok().map(|s| s.to_string()))
        .collect();
    println!("SPM_PIECES {}", pieces.join(" "));
    assert_eq!(round, fixture);
}
