//! Diagnostic: dump the Rust spm crate's piece sequence for the MADLAD
//! profile convention so it can be diffed against python sentencepiece.

#[test]
#[ignore]
fn dump_madlad_pieces() {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../runtime-data/models/madlad400-3b-ct2"
    );
    let bytes = std::fs::read(format!("{dir}/sentencepiece.model")).expect("spm");
    let m = spm::UnigramModel::load(&bytes).expect("load");
    for text in [
        "Run npm install to add the dependencies.",
        "The compiler emits warnings for unused variables.",
        "The coastline erodes several meters every winter.",
    ] {
        let ids = m.encode(text, false);
        let pieces: Vec<String> = ids
            .iter()
            .filter_map(|&i| m.piece(i).ok().map(str::to_string))
            .collect();
        println!("{text}\n  pieces: {pieces:?}");
    }
}
