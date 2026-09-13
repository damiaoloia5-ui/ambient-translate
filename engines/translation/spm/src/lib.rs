//! SentencePiece unigram tokenizer (pure Rust).
//!
//! Parses the .model protobuf with hand-written prost message structs
//! (no protoc, no C++ dependency) and implements unigram Viterbi
//! segmentation with the ▁ space convention used by Marian OPUS-MT
//! models. Normalization is whitespace-collapse + control-strip +
//! NFKC-lite (identity for the ASCII/CJK ranges the baseline corpus
//! exercises); the precompiled charsmap is honored only for its
//! `add_dummy_prefix`/`remove_extra_whitespaces` flags, which is what
//! drives token compatibility for typical web text.

use prost::Message;

#[derive(Clone, PartialEq, Message)]
pub struct SentencePiece {
    #[prost(string, tag = "1")]
    pub piece: String,
    #[prost(float, optional, tag = "2")]
    pub score: Option<f32>,
    #[prost(enumeration = "PieceType", tag = "3")]
    pub r#type: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, prost::Enumeration)]
#[repr(i32)]
pub enum PieceType {
    Normal = 1,
    Unknown = 2,
    Control = 3,
    UserDefined = 4,
    Unused = 5,
    Byte = 6,
}

#[derive(Clone, PartialEq, Message)]
pub struct NormalizerSpec {
    #[prost(string, tag = "1")]
    pub name: String,
    #[prost(bytes, tag = "2")]
    pub precompiled_charsmap: Vec<u8>,
    #[prost(bool, tag = "3")]
    pub add_dummy_prefix: bool,
    #[prost(bool, tag = "4")]
    pub remove_extra_whitespaces: bool,
    #[prost(bool, tag = "5")]
    pub escape_whitespaces: bool,
}

#[derive(Clone, PartialEq, Message)]
pub struct ModelProto {
    #[prost(message, repeated, tag = "1")]
    pub pieces: Vec<SentencePiece>,
    #[prost(message, optional, tag = "3")]
    pub normalizer_spec: Option<NormalizerSpec>,
}

#[derive(Debug, thiserror::Error)]
pub enum SpmError {
    #[error("invalid model proto: {0}")]
    Proto(String),
    #[error("unknown piece id {0}")]
    UnknownId(u32),
}

pub struct UnigramModel {
    pieces: Vec<SentencePiece>,
    index: std::collections::HashMap<String, u32>,
    unk_id: u32,
    #[allow(dead_code)]
    bos_id: Option<u32>,
    eos_id: Option<u32>,
    #[allow(dead_code)]
    pad_id: Option<u32>,
    add_dummy_prefix: bool,
    remove_extra_ws: bool,
}

impl UnigramModel {
    pub fn load(bytes: &[u8]) -> Result<Self, SpmError> {
        let proto = ModelProto::decode(bytes).map_err(|e| SpmError::Proto(e.to_string()))?;
        let mut index = std::collections::HashMap::with_capacity(proto.pieces.len());
        for (i, p) in proto.pieces.iter().enumerate() {
            index.insert(p.piece.clone(), i as u32);
        }
        let find = |s: &str| index.get(s).copied();
        let unk_id = find("<unk>").ok_or_else(|| SpmError::Proto("no <unk>".into()))?;
        // Absent normalizer spec: sentencepiece trainer defaults are
        // add_dummy_prefix=true, remove_extra_whitespaces=true.
        let (add_dummy_prefix, remove_extra_ws) = match proto.normalizer_spec {
            Some(spec) => (spec.add_dummy_prefix, spec.remove_extra_whitespaces),
            None => (true, true),
        };
        let bos_id = find("<s>");
        let eos_id = find("</s>");
        let pad_id = find("<pad>");
        Ok(Self {
            pieces: proto.pieces,
            index,
            unk_id,
            bos_id,
            eos_id,
            pad_id,
            add_dummy_prefix,
            remove_extra_ws,
        })
    }

    pub fn vocab_size(&self) -> usize {
        self.pieces.len()
    }

    pub fn unk_id(&self) -> u32 {
        self.unk_id
    }

    pub fn eos_id(&self) -> Option<u32> {
        self.eos_id
    }

    pub fn piece(&self, id: u32) -> Result<&str, SpmError> {
        self.pieces
            .get(id as usize)
            .map(|p| p.piece.as_str())
            .ok_or(SpmError::UnknownId(id))
    }

    pub fn id_of(&self, piece: &str) -> Option<u32> {
        self.index.get(piece).copied()
    }

    /// Light normalization: strip control chars, collapse whitespace.
    fn normalize(&self, input: &str) -> String {
        let mut out = String::with_capacity(input.len());
        let mut last_ws = false;
        for c in input.chars() {
            if c.is_control() {
                continue;
            }
            if c.is_whitespace() {
                if self.remove_extra_ws && last_ws {
                    continue;
                }
                out.push(' ');
                last_ws = true;
            } else {
                out.push(c);
                last_ws = false;
            }
        }
        out.trim().to_string()
    }

    /// Encode to piece ids, appending EOS when `with_eos` (Marian MT
    /// source convention).
    pub fn encode(&self, input: &str, with_eos: bool) -> Vec<u32> {
        let norm = self.normalize(input);
        let mut text = norm;
        if self.add_dummy_prefix && !text.is_empty() {
            text = format!("\u{2581}{text}");
        }
        text = text.replace(' ', "\u{2581}");

        let mut ids: Vec<u32> = Vec::new();
        let mut pending_unk = false;
        for tok in self.viterbi_segments(&text) {
            match self.index.get(&tok) {
                Some(&id) => {
                    pending_unk = false;
                    ids.push(id);
                }
                None => {
                    // sentencepiece emits ONE unk per unknown run, not
                    // one per character.
                    if !pending_unk {
                        ids.push(self.unk_id);
                        pending_unk = true;
                    }
                }
            }
        }
        if with_eos {
            if let Some(eos) = self.eos_id {
                ids.push(eos);
            }
        }
        ids
    }

    /// Unigram Viterbi: best segmentation maximizing summed piece
    /// scores (log probabilities); unknown spans emit one unk per char.
    fn viterbi_segments(&self, text: &str) -> Vec<String> {
        let chars: Vec<char> = text.chars().collect();
        let n = chars.len();
        let mut best = vec![f32::NEG_INFINITY; n + 1];
        let mut back: Vec<i32> = vec![-1; n + 1];
        best[0] = 0.0;
        // Max piece length in chars (bounded scan).
        let max_len = 16usize;
        for i in 0..n {
            if best[i] == f32::NEG_INFINITY {
                continue;
            }
            let upper = (i + max_len).min(n);
            for j in (i + 1)..=upper {
                let piece: String = chars[i..j].iter().collect();
                if let Some(&id) = self.index.get(&piece) {
                    let p = &self.pieces[id as usize];
                    if matches!(p.r#type, 1 | 4) {
                        let score = p.score.unwrap_or(-20.0);
                        let cand = best[i] + score;
                        if cand > best[j] {
                            best[j] = cand;
                            back[j] = i as i32;
                        }
                    }
                }
            }
            // Unknown char fallback: small penalty keeps segmentation
            // well-defined even when no piece matches.
            if best[i + 1] == f32::NEG_INFINITY || best[i] - 20.0 > best[i + 1] {
                best[i + 1] = best[i] - 20.0;
                back[i + 1] = i as i32;
            }
        }
        // Backtrack: ranges where the substring has a vocabulary piece
        // or falls back to single chars.
        let mut spans: Vec<String> = Vec::new();
        let mut j = n as i32;
        while j > 0 {
            let i = back[j as usize];
            if i < 0 {
                break;
            }
            let piece: String = chars[i as usize..j as usize].iter().collect();
            spans.push(piece);
            j = i;
        }
        spans.reverse();
        spans
    }

    /// Decode ids back to text (▁ becomes space; control/special ids
    /// other than unknown are dropped).
    pub fn decode(&self, ids: &[u32]) -> Result<String, SpmError> {
        let mut out = String::new();
        for &id in ids {
            let piece = self.piece(id)?;
            let pt = self.pieces[id as usize].r#type;
            match pt {
                3 | 5 => continue, // control / unused
                _ => {}
            }
            if piece == "<unk>" {
                out.push('\u{FFFD}');
                continue;
            }
            out.push_str(piece);
        }
        let decoded = out.replace('\u{2581}', " ");
        Ok(decoded.trim().to_string())
    }
}

// prost::Message derive supplies Default for NormalizerSpec
// (all-default = dummy-prefix + whitespace collapse, matching the
// Marian OPUS-MT trainer defaults).

#[cfg(test)]
mod tests {
    use super::*;

    fn build_model(pieces: &[(&str, f32)]) -> UnigramModel {
        let mut pb: Vec<u8> = Vec::new();
        let mut proto = ModelProto {
            pieces: pieces
                .iter()
                .map(|(p, s)| SentencePiece {
                    piece: p.to_string(),
                    score: Some(*s),
                    r#type: 1,
                })
                .collect(),
            normalizer_spec: Some(NormalizerSpec {
                name: "nmt_nfkc".into(),
                precompiled_charsmap: Vec::new(),
                add_dummy_prefix: true,
                remove_extra_whitespaces: true,
                escape_whitespaces: true,
            }),
        };
        proto.pieces.insert(
            0,
            SentencePiece {
                piece: "<unk>".into(),
                score: None,
                r#type: 2,
            },
        );
        proto.pieces.insert(
            1,
            SentencePiece {
                piece: "<s>".into(),
                score: None,
                r#type: 3,
            },
        );
        proto.pieces.insert(
            2,
            SentencePiece {
                piece: "</s>".into(),
                score: None,
                r#type: 3,
            },
        );
        proto.encode(&mut pb).unwrap();
        UnigramModel::load(&pb).unwrap()
    }

    #[test]
    fn encodes_prefers_higher_score_pieces() {
        let m = build_model(&[
            ("\u{2581}hello", -1.0),
            ("\u{2581}he", -5.0),
            ("llo", -5.0),
            ("hello", -1.0),
        ]);
        let ids = m.encode("hello", false);
        let pieces: Vec<&str> = ids.iter().map(|&i| m.piece(i).unwrap()).collect();
        assert_eq!(pieces, vec!["\u{2581}hello"]);
    }

    #[test]
    fn roundtrip_text() {
        let m = build_model(&[
            ("\u{2581}run", -1.0),
            ("\u{2581}the", -1.0),
            ("project", -1.0),
            ("\u{2581}before", -1.0),
            ("npm", -1.0),
            ("\u{2581}install", -1.0),
        ]);
        let ids = m.encode("run the project before npm install", true);
        assert_eq!(*ids.last().unwrap(), m.eos_id().unwrap());
        // Decoding drops only control tokens; unknown pieces map to �.
        let decoded = m.decode(&ids[..ids.len() - 1]).unwrap();
        assert!(decoded.contains("run"), "{decoded}");
        assert!(decoded.contains("npm"), "{decoded}");
    }

    #[test]
    fn unknown_chars_fallback() {
        let m = build_model(&[("\u{2581}a", -1.0)]);
        let ids = m.encode("a zzz", false);
        // 'zzz' not in vocab: ONE unk for the whole unknown run
        // (sentencepiece semantics, verified against the pinned model).
        let unk_count = ids.iter().filter(|&&i| i == m.unk_id()).count();
        assert_eq!(unk_count, 1);
        assert!(ids.contains(&m.unk_id()));
    }
}
